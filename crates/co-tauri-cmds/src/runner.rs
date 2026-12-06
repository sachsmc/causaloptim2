//! [`EngineRunner`]: the single engine worker thread, job queue and registry.
//!
//! Why one worker: `co-poly` serialises *every* cddlib call behind one process-wide
//! mutex (`crates/co-poly/src/cdd.rs`), so parallel engine threads gain nothing and
//! would only queue on that mutex (and would also assume the facade is safe to call
//! concurrently, which is not documented). One worker gives strict FIFO ordering.
//! The cost: cheap calls (`parse`, `version`, …) submitted while a long `solve` is
//! enumerating wait behind it — see the crate-level cancellation docs.
//!
//! # Cancel/timeout mechanics (short version; full rationale in crate docs)
//!
//! * The worker runs the backend synchronously. There is no cooperative cancellation
//!   point inside the facade — in particular not inside the cddlib enumeration, which
//!   is one uninterrupted C call — so a **running** job's cancel flag is only observed
//!   *after* the backend returns, at which point the result is discarded. The caller-
//!   facing promptness comes from the command layer racing the reply against the
//!   deadline ([`crate::commands::run_engine_call`]), not from preemption.
//! * A **queued** job is removed from the queue on cancel (or skipped on pop if its
//!   deadline passed); the backend is never invoked for it.
//! * The backend is invoked inside `catch_unwind`, so a panicking backend cannot kill
//!   the worker (every later call would hang).
//! * [`EngineRunner::stop`] is best-effort shutdown for tests/embedders (call it when
//!   idle). The production global runner lives for the process lifetime.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use crate::backend::EngineBackend;
use crate::envelope::{cancelled_envelope, duplicate_job_envelope, timed_out_envelope};
use crate::{EngineFn, CODE_BACKEND_PANICKED};

/// The outcome of one submitted job, as seen by the submitting caller.
#[derive(Debug)]
pub enum JobOutcome {
    /// The backend returned; the string is the exact §12 response.
    Completed(String),
    /// Cancel was requested before the backend returned; any (late) result is discarded.
    Cancelled,
    /// The deadline elapsed before the backend returned; any (late) result is discarded.
    TimedOut,
}

impl JobOutcome {
    /// The §12 response string for this outcome. `timeout` is only used for
    /// [`JobOutcome::TimedOut`] (in the message).
    pub fn into_response(self, job_id: &str, timeout: Option<Duration>) -> String {
        match self {
            JobOutcome::Completed(s) => s,
            JobOutcome::Cancelled => cancelled_envelope(job_id),
            JobOutcome::TimedOut => {
                timed_out_envelope(job_id, timeout.unwrap_or(Duration::from_millis(0)))
            }
        }
    }
}

/// Job lifecycle states (stored in an [`AtomicU8`]; all transitions happen while
/// holding the runner's state mutex, so check-then-act in [`EngineRunner::cancel`]
/// and in the worker cannot interleave).
const QUEUED: u8 = 0;
const RUNNING: u8 = 1;
const DONE: u8 = 2;

struct Job {
    id: String,
    token: u64,
    f: EngineFn,
    request: String,
    /// Absolute deadline (submit + `timeout_ms`); `None` = no deadline.
    deadline: Option<Instant>,
    cancelled: AtomicBool,
    state: AtomicU8,
    /// The caller's reply channel. Owned (taken and sent) by exactly one party: whoever
    /// removes the job from the registry under the state mutex (cancel, or the worker
    /// in `finish`). Guarded by its own mutex so it can be taken without holding the
    /// state lock while sending.
    reply: Mutex<Option<oneshot::Sender<JobOutcome>>>,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Arc<Job>>,
    /// All queued + running jobs, by id. Entries are removed when the outcome is
    /// delivered (or when a queued job is cancelled), so `engine_cancel` on a
    /// finished id correctly returns `false`.
    registry: HashMap<String, Arc<Job>>,
}

struct Inner {
    state: Mutex<State>,
    cvar: Condvar,
    next_id: AtomicU64,
    next_token: AtomicU64,
    backend: Mutex<Arc<dyn EngineBackend>>,
    stopped: AtomicBool,
}

/// Owns the worker thread and the job queue/registry. Cheap to clone (the handle is
/// an `Arc`); all clones share the one worker.
///
/// [`EngineRunner::new`] spawns the worker immediately. The shell path uses the
/// process-global runner via [`crate::commands`]; tests construct local runners and
/// should [`EngineRunner::stop`] them when done.
#[derive(Clone)]
pub struct EngineRunner {
    inner: Arc<Inner>,
}

impl EngineRunner {
    /// Create a runner with `backend` and spawn its worker thread eagerly.
    pub fn new(backend: Arc<dyn EngineBackend>) -> Self {
        let inner = Arc::new(Inner {
            state: Mutex::new(State::default()),
            cvar: Condvar::new(),
            next_id: AtomicU64::new(1),
            next_token: AtomicU64::new(1),
            backend: Mutex::new(backend),
            stopped: AtomicBool::new(false),
        });
        let worker_inner = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("co-engine-worker".to_string())
            .spawn(move || worker_loop(worker_inner))
            .expect("failed to spawn the co-engine worker thread");
        Self { inner }
    }

    /// Replace the backend (the shell does this via [`crate::install_backend`] once
    /// the facade exists). In-flight jobs keep the backend they started with: the
    /// worker clones the current `Arc` when it starts a job.
    pub fn set_backend(&self, backend: Arc<dyn EngineBackend>) {
        *self.inner.backend.lock().unwrap() = backend;
    }

    /// Generate an id for a request without one (`job-1`, `job-2`, …).
    fn generate_id(&self) -> String {
        format!("job-{}", self.inner.next_id.fetch_add(1, Ordering::Relaxed))
    }

    /// Submit one call; the job is queued FIFO behind any running job.
    ///
    /// Returns `(job_id, receiver)`. If `job_id` comes from the request and is
    /// already active, returns `Err` holding the `T004` duplicate envelope string
    /// (immediately, without queueing) — the caller returns it verbatim.
    pub fn submit(
        &self,
        f: EngineFn,
        request: String,
        job_id: Option<String>,
        timeout: Option<Duration>,
    ) -> Result<(String, oneshot::Receiver<JobOutcome>), String> {
        let (id, rx, _) = self.submit_with_token(f, request, job_id, timeout)?;
        Ok((id, rx))
    }

    pub(crate) fn submit_with_token(
        &self,
        f: EngineFn,
        request: String,
        job_id: Option<String>,
        timeout: Option<Duration>,
    ) -> Result<(String, oneshot::Receiver<JobOutcome>, u64), String> {
        let deadline =
            match timeout {
                Some(d) => Some(Instant::now().checked_add(d).ok_or_else(|| {
                    crate::envelope::error_envelope("E001", "timeout is too large")
                })?),
                None => None,
            };
        let mut state = self.inner.state.lock().unwrap();
        let id = match job_id {
            Some(id) => id,
            None => loop {
                let candidate = self.generate_id();
                if !state.registry.contains_key(&candidate) {
                    break candidate;
                }
            },
        };
        let token = self.inner.next_token.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        let job = Arc::new(Job {
            id: id.clone(),
            token,
            f,
            request,
            deadline,
            cancelled: AtomicBool::new(false),
            state: AtomicU8::new(QUEUED),
            reply: Mutex::new(Some(tx)),
        });
        if state.registry.contains_key(&id) {
            return Err(duplicate_job_envelope(&id));
        }
        state.registry.insert(id.clone(), Arc::clone(&job));
        state.queue.push_back(job);
        self.inner.cvar.notify_one();
        Ok((id, rx, token))
    }

    /// Request cancellation of `job_id`.
    ///
    /// Returns `true` if an active (queued or running) job with that id was found and
    /// cancellation was accepted, `false` if it is unknown, already finished, or
    /// already cancelled.
    ///
    /// * Queued: removed from the queue; its caller is woken with
    ///   [`JobOutcome::Cancelled`] immediately and the backend never runs it.
    /// * Running: the caller is woken immediately, but the backend call is *not*
    ///   interrupted. Its result is discarded; it occupies the worker until it ends.
    pub fn cancel(&self, job_id: &str) -> bool {
        self.cancel_matching(job_id, None)
    }

    pub(crate) fn cancel_matching(&self, job_id: &str, token: Option<u64>) -> bool {
        let mut state = self.inner.state.lock().unwrap();
        let Some(job) = state.registry.get(job_id).cloned() else {
            return false;
        };
        if token.is_some_and(|token| token != job.token) {
            return false;
        }
        if job.cancelled.load(Ordering::SeqCst) {
            return false;
        }
        job.cancelled.store(true, Ordering::SeqCst);
        if job.state.load(Ordering::SeqCst) == QUEUED {
            state.queue.retain(|j| j.id != job_id);
            state.registry.remove(job_id);
        }
        // Serialize reply delivery with finish: once cancel returns true a success
        // cannot race ahead. Running jobs stay registered until the backend exits.
        deliver(&job, JobOutcome::Cancelled);
        true
    }

    /// Best-effort shutdown: the worker starts no new jobs after this; a running job
    /// still runs to completion (its caller still gets its outcome). Call when idle.
    /// Intended for tests; the production runner is never stopped.
    pub fn stop(&self) {
        self.inner.stopped.store(true, Ordering::SeqCst);
        self.inner.cvar.notify_one();
    }
}

/// Take the job's reply sender (if still present) and send `outcome`.
/// Sending fails silently if the caller already went away (timed out) — the result
/// is discarded, which is exactly the running-job cancel/timeout semantics.
fn deliver(job: &Job, outcome: JobOutcome) {
    let sender = job.reply.lock().unwrap().take();
    let _ = sender.map(|s| s.send(outcome));
}

/// Remove `job` from the registry (if still there) and deliver `outcome` — but only
/// if this caller removed it. Registry removal under the state lock is the single-
/// owner rule for reply delivery: exactly one of `cancel` / `finish` sends.
fn finish(inner: &Inner, job: &Arc<Job>, outcome: JobOutcome) {
    let mut state = inner.state.lock().unwrap();
    let owned = state.registry.remove(&job.id).is_some();
    job.state.store(DONE, Ordering::SeqCst);
    if owned {
        deliver(job, outcome);
    }
}

fn worker_loop(inner: Arc<Inner>) {
    loop {
        // Pop the next job (FIFO). State transitions happen under the state mutex.
        let job: Arc<Job> = {
            let mut state = inner.state.lock().unwrap();
            loop {
                if inner.stopped.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(job) = state.queue.pop_front() {
                    job.state.store(RUNNING, Ordering::SeqCst);
                    break job;
                }
                state = inner.cvar.wait(state).unwrap();
            }
        };

        // Queue-side skip: cancelled/expired while queued — never call the backend.
        // (Cancel of a queued job normally removes it from the queue outright, so
        // the cancelled branch here is a belt-and-braces re-check; the deadline
        // branch is the common path for a head-of-line timeout.)
        if job.cancelled.load(Ordering::SeqCst) {
            finish(&inner, &job, JobOutcome::Cancelled);
            continue;
        }
        if job.deadline.is_some_and(|d| Instant::now() >= d) {
            finish(&inner, &job, JobOutcome::TimedOut);
            continue;
        }

        let backend = Arc::clone(&inner.backend.lock().unwrap());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            backend.call(job.f, &job.request)
        }));
        let outcome = match result {
            Err(_) => JobOutcome::Completed(crate::envelope::error_envelope(
                CODE_BACKEND_PANICKED,
                format!(
                    "{}: the engine backend panicked; the call was aborted",
                    job.f.name()
                ),
            )),
            Ok(response) => {
                if job.cancelled.load(Ordering::SeqCst) {
                    // Cancelled while running: discard the (late) result. The caller
                    // was already answered promptly by the command layer; this send
                    // (if anyone still listens) reports Cancelled.
                    JobOutcome::Cancelled
                } else if job.deadline.is_some_and(|d| Instant::now() >= d) {
                    JobOutcome::TimedOut
                } else {
                    JobOutcome::Completed(response)
                }
            }
        };
        finish(&inner, &job, outcome);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{boxed, FnBackend};

    #[test]
    fn stale_timeout_cannot_cancel_reused_id() {
        let runner = EngineRunner::new(boxed(FnBackend::new(|_: EngineFn, _: &str| {
            std::thread::sleep(Duration::from_millis(30));
            "done".to_owned()
        })));
        let (id, rx, old) = runner
            .submit_with_token(EngineFn::Solve, "{}".into(), Some("same".into()), None)
            .unwrap();
        assert!(matches!(
            rx.blocking_recv().unwrap(),
            JobOutcome::Completed(_)
        ));
        let (_, rx, new) = runner
            .submit_with_token(EngineFn::Solve, "{}".into(), Some(id.clone()), None)
            .unwrap();
        assert_ne!(old, new);
        assert!(!runner.cancel_matching(&id, Some(old)));
        assert!(matches!(
            rx.blocking_recv().unwrap(),
            JobOutcome::Completed(_)
        ));
        runner.stop();
    }
}
