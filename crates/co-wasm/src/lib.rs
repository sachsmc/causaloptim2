//! `co-wasm`: WebAssembly bindings for the causaloptim2 engine.
//!
//! The engine itself lives in `co-engine` (module `co_engine::api`); this crate
//! only forwards string-in/string-out calls across the wasm-bindgen boundary,
//! in a Web Worker. Every exported function takes a `&str` and returns a `String`
//! (JSON text), mirroring `co_engine::api` so the web app, the native CLI and the
//! R/Python bindings all speak the same protocol.
//!
//! **Licence: GPL-2.0-or-later.** This crate depends on `co-engine`, which calls
//! `co-poly`, which vendors cddlib (decision D2, see `LICENSING.md`). As a
//! distributed binary this crate is therefore GPL-2.0-or-later, even though the
//! thin forwarding layer itself is trivial.
//!
//! **Arithmetic: full GMP, on every target including wasm.** See
//! `spec/decisions/wasm.md`: mini-gmp is kept only as a correctness-preserving
//! fallback feature of `co-poly`, never as the production default. The wasm
//! build in `scripts/build_wasm.sh` links the static `libgmp.a` built by
//! `scripts/build_gmp_wasm.sh` (GMP 6.3.0, `--host=none --disable-assembly`).
//!
//! **The wasm32-unknown-unknown link.** `co-poly`'s `build.rs` compiles the C
//! code (cddlib + GMP) as `wasm32-wasip1` objects against the wasi-sdk sysroot
//! and links wasi-sdk's `libc.a` to give the C code a libc. Two things must then
//! be supplied here, both proven in `spikes/wasm-cdd`:
//!
//! * the C allocator (`malloc`/`calloc`/`realloc`/`free`), routed to Rust's
//!   global allocator with a 16-byte size header. If wasi-libc's own dlmalloc
//!   were linked into the cdylib instead, every C allocation would fail;
//! * WASI stubs for the `__imported_wasi_snapshot_preview1_*` symbols wasi-libc
//!   calls, so the final module has **no imports** other than wasm-bindgen's
//!   own and drops into a Vite/Web Worker bundle without a WASI shim.
//!
//! Nothing on the enumeration path does real I/O; stdout/stderr bytes are
//! dropped and `proc_exit` traps, exactly as in the spike.

use wasm_bindgen::prelude::wasm_bindgen;

/// Name of this crate, used by the workspace smoke tests.
pub const CRATE_NAME: &str = "co-wasm";

/// Return the version response envelope for a versioned request.
#[wasm_bindgen]
pub fn version(input: &str) -> String {
    co_engine::api::version(input)
}

/// Parse a query or constraint from the JSON request.
#[wasm_bindgen]
pub fn parse(input: &str) -> String {
    co_engine::api::parse(input)
}

/// Compile a model from the JSON request without enumerating vertices.
#[wasm_bindgen]
pub fn compile(input: &str) -> String {
    co_engine::api::compile(input)
}

/// Solve a model for exact bounds; certificates are optional.
#[wasm_bindgen]
pub fn solve(input: &str) -> String {
    co_engine::api::solve(input)
}

/// Evaluate the bounds at a concrete parameter point.
#[wasm_bindgen]
pub fn evaluate(input: &str) -> String {
    co_engine::api::evaluate(input)
}

/// Evaluate a single parameter point.
#[wasm_bindgen]
pub fn evaluate_with_parameters(input: &str) -> String {
    co_engine::api::evaluate_with_parameters(input)
}

/// Evaluate a grid of parameter points.
#[wasm_bindgen]
pub fn evaluate_parameter_grid(input: &str) -> String {
    co_engine::api::evaluate_parameter_grid(input)
}

/// Export a result in a requested format.
/// NOTE: `export` is a JavaScript reserved word, so wasm-bindgen exposes this
/// function as `_export` in the generated JS/TS package (verified with
/// wasm-bindgen 0.2.130: `#[wasm_bindgen(js_name = "export")]` still emits
/// `_export`, because `export function export(...)` is a syntax error in a JS
/// module). The Rust-side name matches `co_engine::api::export` exactly.
#[wasm_bindgen]
pub fn export(input: &str) -> String {
    co_engine::api::export(input)
}

/// Human-readable explanation data for a result.
#[wasm_bindgen]
pub fn explain_data(input: &str) -> String {
    co_engine::api::explain_data(input)
}

/// Certificates (dual/Farkas) for a result.
#[wasm_bindgen]
pub fn certificates(input: &str) -> String {
    co_engine::api::certificates(input)
}

/// Covariate bounds and audits.
#[wasm_bindgen]
pub fn covariates(input: &str) -> String {
    co_engine::api::covariates(input)
}

/// Check a model's graph and structural conditions.
#[wasm_bindgen]
pub fn check(input: &str) -> String {
    co_engine::api::check(input)
}

// ------------------------------------------------------------------ C allocator
// wasm32-unknown-unknown only: the C code (cddlib/GMP/wasi-libc) allocates
// through malloc/calloc/realloc/free. Route those to Rust's global allocator
// so the module has ONE heap. A 16-byte header stores the requested size.
// (Copied from spikes/wasm-cdd/src/lib.rs `c_alloc`, which is proven.)
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod c_alloc {
    use std::alloc::{alloc, alloc_zeroed, dealloc, realloc as re, Layout};
    const H: usize = 16;
    unsafe fn layout(n: usize) -> Layout {
        Layout::from_size_align_unchecked(n + H, H)
    }
    #[no_mangle]
    pub unsafe extern "C" fn malloc(n: usize) -> *mut u8 {
        let p = alloc(layout(n));
        if p.is_null() {
            return p;
        }
        *(p as *mut usize) = n;
        p.add(H)
    }
    #[no_mangle]
    pub unsafe extern "C" fn calloc(k: usize, n: usize) -> *mut u8 {
        let t = k.saturating_mul(n);
        let p = alloc_zeroed(layout(t));
        if p.is_null() {
            return p;
        }
        *(p as *mut usize) = t;
        p.add(H)
    }
    #[no_mangle]
    pub unsafe extern "C" fn free(q: *mut u8) {
        if !q.is_null() {
            let p = q.sub(H);
            dealloc(p, layout(*(p as *mut usize)));
        }
    }
    #[no_mangle]
    pub unsafe extern "C" fn realloc(q: *mut u8, n: usize) -> *mut u8 {
        if q.is_null() {
            return malloc(n);
        }
        let p = q.sub(H);
        let r = re(p, layout(*(p as *mut usize)), n + H);
        if r.is_null() {
            return r;
        }
        *(r as *mut usize) = n;
        r.add(H)
    }
}

// ------------------------------------------------------------------ WASI stubs
// wasi-libc (linked only to give the C code a libc) calls into WASI through
// symbols named __imported_wasi_snapshot_preview1_<fn>. Defining them here
// satisfies the linker, so the module has NO imports other than
// wasm-bindgen's. Nothing on the enumeration path does real I/O.
// (Copied from spikes/wasm-cdd/src/lib.rs `wasi_stubs`, which is proven.)
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod wasi_stubs {
    const ENOSYS: i32 = 52;
    const EBADF: i32 = 8;
    #[no_mangle]
    pub unsafe extern "C" fn __imported_wasi_snapshot_preview1_fd_write(
        _fd: i32,
        iovs: *const [u32; 2],
        n: i32,
        nwritten: *mut u32,
    ) -> i32 {
        let mut t = 0;
        for k in 0..n as usize {
            t += (*iovs.add(k))[1];
        }
        *nwritten = t;
        0
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_fd_read(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        ENOSYS
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_fd_close(_: i32) -> i32 {
        0
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_fd_seek(
        _: i32,
        _: i64,
        _: i32,
        _: i32,
    ) -> i32 {
        ENOSYS
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_fd_fdstat_get(_: i32, _: i32) -> i32 {
        ENOSYS
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_fd_prestat_get(_: i32, _: i32) -> i32 {
        EBADF // no preopened directories
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_fd_prestat_dir_name(
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        EBADF
    }
    #[no_mangle]
    pub unsafe extern "C" fn __imported_wasi_snapshot_preview1_clock_time_get(
        _: i32,
        _: i64,
        t: *mut u64,
    ) -> i32 {
        *t = 0; // cddlib only stamps dd_statStartTime with time(NULL)
        0
    }
    #[no_mangle]
    pub extern "C" fn __imported_wasi_snapshot_preview1_proc_exit(_: i32) -> ! {
        core::arch::wasm32::unreachable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }
}
