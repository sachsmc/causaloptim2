//! Runner semantics: cancellation, timeout, duplicates, panic survival.
//!
//! These use local [`EngineRunner`]s with fake backends, so they need neither the
//! facade crate nor the process-global runner (see `tests/commands.rs` for that).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use co_tauri_cmds::backend::FnBackend;
use co_tauri_cmds::commands::run_engine_call_on;
use co_tauri_cmds::{boxed, EngineBackend, EngineFn, EngineRunner};

fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tauri::async_runtime::block_on(f)
}

/// A backend that echoes `ok:<fn>:<request>` and counts calls.
fn echo_backend(calls: Arc<AtomicUsize>) -> Arc<dyn EngineBackend> {
    boxed(FnBackend::new(move |f: EngineFn, req: &str| {
        calls.fetch_add(1, Ordering::SeqCst);
        format!("ok:{}:{}", f.name(), req)
    }))
}

/// A backend that signals `entered`, sleeps `delay`, then echoes (counting calls).
fn slow_backend(
    calls: Arc<AtomicUsize>,
    entered: Arc<AtomicBool>,
    delay: Duration,
) -> Arc<dyn EngineBackend> {
    boxed(FnBackend::new(move |f: EngineFn, req: &str| {
        calls.fetch_add(1, Ordering::SeqCst);
        entered.store(true, Ordering::SeqCst);
        std::thread::sleep(delay);
        format!("ok:{}:{}", f.name(), req)
    }))
}

fn wait_entered(entered: &AtomicBool) {
    let start = Instant::now();
    while !entered.load(Ordering::SeqCst) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "backend never started"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn json_of(s: &str) -> serde_json::Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn passthrough_verbatim_and_generated_id() {
    let calls = Arc::new(AtomicUsize::new(0));
    let runner = EngineRunner::new(echo_backend(Arc::clone(&calls)));
    let (id, rx) = runner
        .submit(
            EngineFn::Version,
            r#"{"api_version":"1"}"#.into(),
            None,
            None,
        )
        .unwrap();
    assert!(id.starts_with("job-"), "generated id, got {id}");
    let outcome = rx.blocking_recv().unwrap();
    match outcome {
        co_tauri_cmds::JobOutcome::Completed(s) => {
            assert_eq!(s, r#"ok:version:{"api_version":"1"}"#);
        }
        other => panic!("expected Completed, got {other:?}"),
    }
    // Finished jobs are gone from the registry.
    assert!(!runner.cancel(&id));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    runner.stop();
}

#[test]
fn generated_id_skips_active_user_supplied_id() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let runner = EngineRunner::new(slow_backend(
        calls,
        Arc::clone(&entered),
        Duration::from_millis(100),
    ));
    let (_, first) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("job-1".into()), None)
        .unwrap();
    wait_entered(&entered);
    let (id, second) = runner
        .submit(EngineFn::Version, "{}".into(), None, None)
        .unwrap();
    assert_eq!(id, "job-2");
    first.blocking_recv().unwrap();
    second.blocking_recv().unwrap();
    runner.stop();
}

#[test]
fn cancel_queued_job_never_runs_backend() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let runner = EngineRunner::new(slow_backend(
        Arc::clone(&calls),
        Arc::clone(&entered),
        Duration::from_millis(400),
    ));
    // A occupies the worker for ~400 ms; B queues behind it.
    let (_id_a, rx_a) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("a".into()), None)
        .unwrap();
    wait_entered(&entered);
    let (_id_b, rx_b) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("b".into()), None)
        .unwrap();

    let start = Instant::now();
    assert!(runner.cancel("b"), "queued cancel must be accepted");
    let outcome_b = rx_b.blocking_recv().unwrap();
    assert!(matches!(outcome_b, co_tauri_cmds::JobOutcome::Cancelled));
    assert!(
        start.elapsed() < Duration::from_millis(300),
        "queued cancel must be prompt, took {:?}",
        start.elapsed()
    );
    // Double-cancel and unknown id.
    assert!(!runner.cancel("b"));
    assert!(!runner.cancel("no-such-job"));

    // A still completes normally; B never reached the backend.
    let outcome_a = rx_a.blocking_recv().unwrap();
    assert!(matches!(outcome_a, co_tauri_cmds::JobOutcome::Completed(_)));
    assert_eq!(calls.load(Ordering::SeqCst), 1, "only A ran");
    runner.stop();
}

#[test]
fn cancel_running_job_answers_promptly_and_discards_result() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let runner = EngineRunner::new(slow_backend(
        Arc::clone(&calls),
        Arc::clone(&entered),
        Duration::from_millis(400),
    ));
    let (_id, rx) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("run".into()), None)
        .unwrap();
    wait_entered(&entered);

    let start = Instant::now();
    assert!(runner.cancel("run"), "running cancel must be accepted");
    let outcome = rx.blocking_recv().unwrap();
    assert!(matches!(outcome, co_tauri_cmds::JobOutcome::Cancelled));
    assert!(start.elapsed() < Duration::from_millis(300));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "backend ran to completion in the background (not preempted)"
    );
    runner.stop();
}

#[test]
fn timeout_running_job_returns_promptly_and_discards_late_result() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let runner = EngineRunner::new(slow_backend(
        Arc::clone(&calls),
        Arc::clone(&entered),
        Duration::from_millis(800),
    ));
    let request = r#"{"api_version":"1","job_id":"slow","options":{"timeout_ms":100}}"#;
    let start = Instant::now();
    let resp = block_on(run_engine_call_on(&runner, EngineFn::Solve, request.into()));
    let elapsed = start.elapsed();
    let v = json_of(&resp);
    assert_eq!(v["diagnostics"][0]["code"], "T002", "resp: {resp}");
    assert!(
        elapsed < Duration::from_millis(500),
        "caller must unblock at the deadline, took {elapsed:?}"
    );
    assert!(entered.load(Ordering::SeqCst), "backend did start");

    // The late result is discarded, but the worker is freed only when the backend
    // returns: a follow-up call completes after the slow job (FIFO, ~800 ms total).
    let resp2 = block_on(run_engine_call_on(
        &runner,
        EngineFn::Version,
        r#"{"api_version":"1"}"#.into(),
    ));
    assert!(resp2.starts_with("ok:version:"), "resp2: {resp2}");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "slow job ran to completion"
    );
    runner.stop();
}

#[test]
fn timeout_queued_job_never_runs_backend() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let runner = EngineRunner::new(slow_backend(
        Arc::clone(&calls),
        Arc::clone(&entered),
        Duration::from_millis(500),
    ));
    let (_id_a, rx_a) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("a".into()), None)
        .unwrap();
    wait_entered(&entered);

    // B queues behind A with a 100 ms deadline: it expires while queued.
    let start = Instant::now();
    let resp = block_on(run_engine_call_on(
        &runner,
        EngineFn::Solve,
        r#"{"api_version":"1","job_id":"b","timeout_ms":100}"#.into(),
    ));
    assert_eq!(json_of(&resp)["diagnostics"][0]["code"], "T002");
    assert!(start.elapsed() < Duration::from_millis(400));

    let outcome_a = rx_a.blocking_recv().unwrap();
    assert!(matches!(outcome_a, co_tauri_cmds::JobOutcome::Completed(_)));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "expired-while-queued job must never reach the backend"
    );
    runner.stop();
}

#[test]
fn duplicate_active_job_id_is_rejected_immediately() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let runner = EngineRunner::new(slow_backend(
        Arc::clone(&calls),
        Arc::clone(&entered),
        Duration::from_millis(300),
    ));
    let (_id, rx) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("dup".into()), None)
        .unwrap();
    wait_entered(&entered);

    let err = runner
        .submit(EngineFn::Solve, "{}".into(), Some("dup".into()), None)
        .expect_err("duplicate must be rejected");
    assert_eq!(json_of(&err)["diagnostics"][0]["code"], "T004");

    // The original still completes normally.
    let outcome = rx.blocking_recv().unwrap();
    assert!(matches!(outcome, co_tauri_cmds::JobOutcome::Completed(_)));
    // After completion the id is free again.
    let (id2, rx2) = runner
        .submit(EngineFn::Solve, "{}".into(), Some("dup".into()), None)
        .unwrap();
    assert_eq!(id2, "dup");
    let _ = rx2.blocking_recv().unwrap();
    runner.stop();
}

#[test]
fn backend_panic_becomes_t005_and_worker_survives() {
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = Arc::clone(&n);
    let runner = EngineRunner::new(boxed(FnBackend::new(move |_f: EngineFn, _req: &str| {
        if n2.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("simulated facade panic");
        }
        "recovered".to_string()
    })));
    let out1 = block_on(run_engine_call_on(
        &runner,
        EngineFn::Solve,
        r#"{"api_version":"1"}"#.into(),
    ));
    assert_eq!(json_of(&out1)["diagnostics"][0]["code"], "T005");
    let out2 = block_on(run_engine_call_on(
        &runner,
        EngineFn::Solve,
        r#"{"api_version":"1"}"#.into(),
    ));
    assert_eq!(out2, "recovered", "worker must survive the panic");
    runner.stop();
}

#[test]
fn full_pipeline_through_run_engine_call_on() {
    let calls = Arc::new(AtomicUsize::new(0));
    let runner = EngineRunner::new(echo_backend(Arc::clone(&calls)));
    let resp = block_on(run_engine_call_on(
        &runner,
        EngineFn::Check,
        r#"{"api_version":"1","job_id":"j1"}"#.into(),
    ));
    assert_eq!(resp, r#"ok:check:{"api_version":"1","job_id":"j1"}"#);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    runner.stop();
}
