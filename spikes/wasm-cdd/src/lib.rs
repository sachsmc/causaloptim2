//! F4 spike: Rust driving cddlib (or lrslib) with exact arithmetic, native and wasm32.
//!
//! Rationals cross the C boundary as strings (`"p/q"`), so this file is identical for
//! the GMP and mini-gmp builds. Exactly one backend feature is enabled per build.

#[allow(unused_imports)] // some are only used by the cddlib backends
use std::ffi::{CStr, CString};
#[allow(unused_imports)]
use std::os::raw::{c_char, c_int, c_long, c_void};

/// A parsed cdd/lrs `.ine` H-representation: rows of `[b | -A]` as rational strings.
pub struct HRep {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    pub linearity: Vec<usize>, // 0-based row indices of equations
}

/// Generators returned by a backend: rows of `[t | x]` (t = 1 vertex, 0 ray/line).
pub struct VRep {
    pub rows: Vec<Vec<String>>,
    pub linearity: Vec<usize>, // 0-based row indices of lines
}

pub fn parse_ine(text: &str) -> Result<HRep, String> {
    let mut name = String::new();
    let mut linearity = Vec::new();
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('*'));
    loop {
        let l = lines.next().ok_or("no 'begin' line")?;
        if l == "begin" {
            break;
        } else if let Some(rest) = l.strip_prefix("linearity") {
            let v: Vec<usize> = rest
                .split_whitespace()
                .map(|t| t.parse().unwrap())
                .collect();
            linearity = v[1..].iter().map(|i| i - 1).collect();
        } else if l != "H-representation" && name.is_empty() {
            name = l.to_string();
        }
    }
    let hdr: Vec<&str> = lines
        .next()
        .ok_or("no size line")?
        .split_whitespace()
        .collect();
    let m: usize = hdr[0].parse().map_err(|e| format!("{e}"))?;
    let d: usize = hdr[1].parse().map_err(|e| format!("{e}"))?;
    let mut toks = Vec::with_capacity(m * d);
    for l in lines.by_ref() {
        if l == "end" {
            break;
        }
        toks.extend(l.split_whitespace().map(String::from));
    }
    if toks.len() != m * d {
        return Err(format!("expected {} entries, got {}", m * d, toks.len()));
    }
    let rows = toks.chunks(d).map(|c| c.to_vec()).collect();
    Ok(HRep {
        name,
        rows,
        linearity,
    })
}

pub fn write_ext(v: &VRep, name: &str) -> String {
    let mut s = format!("{name}\nV-representation\n");
    if !v.linearity.is_empty() {
        s += &format!("linearity {}", v.linearity.len());
        for i in &v.linearity {
            s += &format!(" {}", i + 1);
        }
        s += "\n";
    }
    let d = v.rows.first().map_or(0, Vec::len);
    s += &format!("begin\n{} {} rational\n", v.rows.len(), d);
    for r in &v.rows {
        s += &r.join(" ");
        s += "\n";
    }
    s += "end\n";
    s
}

// ---------------------------------------------------------------- cddlib backend
#[cfg(any(feature = "cdd-mini", feature = "cdd-gmp"))]
mod cdd_ffi {
    use super::*;
    extern "C" {
        pub fn shim_cdd_init() -> c_int;
        pub fn shim_cdd_arith() -> *const c_char;
        pub fn shim_cdd_hnew(m: c_long, d: c_long) -> *mut c_void;
        pub fn shim_cdd_set(m: *mut c_void, i: c_long, j: c_long, q: *const c_char) -> c_int;
        pub fn shim_cdd_set_lin(m: *mut c_void, i: c_long);
        pub fn shim_cdd_dd(m: *mut c_void, err: *mut c_int) -> *mut c_void;
        pub fn shim_cdd_rows(m: *mut c_void) -> c_long;
        pub fn shim_cdd_cols(m: *mut c_void) -> c_long;
        pub fn shim_cdd_is_lin(m: *mut c_void, i: c_long) -> c_int;
        pub fn shim_cdd_get(m: *mut c_void, i: c_long, j: c_long) -> *mut c_char;
        pub fn shim_cdd_free_str(s: *mut c_char);
        pub fn shim_cdd_free_matrix(m: *mut c_void);
    }
}

#[cfg(any(feature = "cdd-mini", feature = "cdd-gmp"))]
pub fn backend_name() -> String {
    unsafe {
        let a = CStr::from_ptr(cdd_ffi::shim_cdd_arith()).to_string_lossy();
        let flavour = if cfg!(feature = "cdd-mini") {
            "mini-gmp"
        } else {
            "GMP"
        };
        format!("cddlib ({a}, {flavour})")
    }
}

/// H -> V with cddlib's double description method (lexmin row order, as rcdd::scdd).
#[cfg(any(feature = "cdd-mini", feature = "cdd-gmp"))]
pub fn enumerate(h: &HRep) -> Result<VRep, String> {
    use cdd_ffi::*;
    static INIT: std::sync::Once = std::sync::Once::new();
    unsafe {
        INIT.call_once(|| {
            shim_cdd_init();
        });
        let m = h.rows.len();
        let d = h.rows[0].len();
        let mat = shim_cdd_hnew(m as c_long, d as c_long);
        for (i, r) in h.rows.iter().enumerate() {
            for (j, q) in r.iter().enumerate() {
                let c = CString::new(q.as_str()).unwrap();
                if shim_cdd_set(mat, i as c_long, j as c_long, c.as_ptr()) != 0 {
                    return Err(format!("bad rational {q:?}"));
                }
            }
        }
        for &i in &h.linearity {
            shim_cdd_set_lin(mat, i as c_long);
        }
        let mut err: c_int = 0;
        let g = shim_cdd_dd(mat, &mut err);
        shim_cdd_free_matrix(mat);
        if g.is_null() {
            return Err(format!("cddlib error code {err}"));
        }
        let (gm, gd) = (shim_cdd_rows(g), shim_cdd_cols(g));
        let mut rows = Vec::with_capacity(gm as usize);
        let mut linearity = Vec::new();
        for i in 0..gm {
            if shim_cdd_is_lin(g, i) == 1 {
                linearity.push(i as usize);
            }
            let mut row = Vec::with_capacity(gd as usize);
            for j in 0..gd {
                let p = shim_cdd_get(g, i, j);
                row.push(CStr::from_ptr(p).to_string_lossy().into_owned());
                shim_cdd_free_str(p);
            }
            rows.push(row);
        }
        shim_cdd_free_matrix(g);
        Ok(VRep { rows, linearity })
    }
}

// ---------------------------------------------------------------- lrslib backend
// lrs is file based (and its overflow restarts go through a temp file), so the spike
// drives lrs's own hybrid-arithmetic `main` (renamed spike_lrs_main) on file paths.
#[cfg(any(feature = "lrs-gmp", feature = "lrs-mini"))]
extern "C" {
    fn spike_lrs_main(argc: c_int, argv: *mut *mut c_char) -> c_int;
}

#[cfg(any(feature = "lrs-gmp", feature = "lrs-mini"))]
pub fn backend_name() -> String {
    let flavour = if cfg!(feature = "lrs-mini") {
        "mini-gmp"
    } else {
        "GMP"
    };
    format!("lrslib 7.3a (hybrid 64/128-bit -> {flavour})")
}

#[cfg(any(feature = "lrs-gmp", feature = "lrs-mini"))]
pub fn run_lrs(input: &str, output: &str) -> Result<(), String> {
    let args: Vec<CString> = ["lrs", input, output]
        .iter()
        .map(|s| CString::new(*s).unwrap())
        .collect();
    let mut argv: Vec<*mut c_char> = args.iter().map(|a| a.as_ptr() as *mut c_char).collect();
    argv.push(std::ptr::null_mut());
    let rc = unsafe { spike_lrs_main(3, argv.as_mut_ptr()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("lrs returned {rc}"))
    }
}

// ------------------------------------------- wasm32-unknown-unknown (browser ABI) exports
// The C code's malloc/calloc/realloc/free are routed to Rust's global allocator, so the
// module has ONE heap. (Linking wasi-libc's dlmalloc next to Rust's allocator made every
// C allocation fail in this cdylib.) A 16-byte header stores the allocation size.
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

// wasi-libc (linked only to give the C code a libc) calls into WASI through symbols named
// __imported_wasi_snapshot_preview1_<fn>. Defining them here satisfies the linker, so the
// module has NO imports and a plain wasm-bindgen / browser build works without a WASI shim.
// Nothing in cddlib's enumeration path does real I/O; stdout/stderr bytes are dropped.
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

// Raw exports used by scripts/run_unknown.mjs to check that the C code links into the
// same kind of module wasm-bindgen produces. Input: .ine text; output: .ext text.
#[cfg(any(feature = "cdd-mini", feature = "cdd-gmp"))]
mod wasm_exports {
    use super::*;
    static mut OUT: Vec<u8> = Vec::new();

    #[no_mangle]
    pub extern "C" fn spike_alloc(len: usize) -> *mut u8 {
        let mut v = Vec::<u8>::with_capacity(len);
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }

    /// Returns the length of the result (read via spike_out_ptr), or -1 on error.
    #[no_mangle]
    pub extern "C" fn spike_enumerate(ptr: *mut u8, len: usize) -> isize {
        let text = unsafe { String::from_raw_parts(ptr, len, len) };
        let res = parse_ine(&text).and_then(|h| enumerate(&h).map(|v| write_ext(&v, &h.name)));
        match res {
            Ok(s) => unsafe {
                OUT = s.into_bytes();
                #[allow(static_mut_refs)]
                let n = OUT.len() as isize;
                n
            },
            Err(_) => -1,
        }
    }

    #[no_mangle]
    #[allow(static_mut_refs)]
    pub extern "C" fn spike_out_ptr() -> *const u8 {
        unsafe { OUT.as_ptr() }
    }
}

/// wasm-bindgen entry point (the B2 shape): `.ine` text in, `.ext` text out.
#[cfg(all(feature = "bindgen", any(feature = "cdd-mini", feature = "cdd-gmp")))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn enumerate_ine(text: &str) -> Result<String, String> {
    let h = parse_ine(text)?;
    enumerate(&h).map(|v| write_ext(&v, &h.name))
}
