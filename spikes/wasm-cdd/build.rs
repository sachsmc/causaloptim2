//! Compiles cddlib (or lrslib) + the chosen arithmetic into one static library.
//!
//! Env (set by run.sh):
//!   CDDLIB_DIR    cddlib checkout (lib-src/ is compiled; _f files are generated here)
//!   LRSLIB_DIR    lrslib-073a source tree
//!   MINI_GMP_DIR  gmp-6.3.0/mini-gmp (mini-gmp.c, mini-mpq.c)
//!   GMP_PREFIX    optional: GMP install prefix to link statically (wasm builds);
//!                 unset = system libgmp (native)
//!   WASI_SYSROOT  wasi-sdk sysroot; only used for wasm32-unknown-unknown, where
//!                 wasi-libc is linked in to give the C code a libc.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let feats: Vec<&str> = ["cdd-mini", "cdd-gmp", "lrs-gmp", "lrs-mini"]
        .into_iter()
        .filter(|f| {
            env::var(format!(
                "CARGO_FEATURE_{}",
                f.to_uppercase().replace('-', "_")
            ))
            .is_ok()
        })
        .collect();
    if feats.len() != 1 {
        panic!("enable exactly one backend feature, got {feats:?}");
    }
    let feat = feats[0];
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    let crate_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    for v in [
        "CDDLIB_DIR",
        "LRSLIB_DIR",
        "MINI_GMP_DIR",
        "GMP_PREFIX",
        "WASI_SYSROOT",
    ] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    println!("cargo:rerun-if-changed=csrc");

    let mut b = cc::Build::new();
    b.warnings(false).opt_level(3);
    let sysroot = env::var("WASI_SYSROOT").ok().map(PathBuf::from);
    if target == "wasm32-unknown-unknown" {
        // No libc on this target: compile the C as wasm32-wasip1 objects (same C ABI; the
        // later --target wins over cc's) and link wasi-sdk's libc.a into the module.
        let sysroot = sysroot.clone().expect("WASI_SYSROOT");
        b.flag("--target=wasm32-wasip1");
        b.flag(format!("--sysroot={}", sysroot.display()));
        println!(
            "cargo:rustc-link-search=native={}",
            sysroot.join("lib/wasm32-wasip1").display()
        );
        println!("cargo:rustc-link-lib=static=c");
    }
    let mini = feat.ends_with("mini");
    if target.starts_with("wasm32") && target != "wasm32-unknown-unknown" {
        // Only copy the few wasi-sdk emulation archives we need into OUT_DIR. Putting the
        // whole wasi-sdk lib dir on the search path makes rust-lld pick wasi-sdk's libc.a
        // over Rust's self-contained one, mismatching crt1/libc and breaking malloc.
        let sysroot = sysroot.clone().expect("WASI_SYSROOT");
        let emu = out.join("wasi-emu");
        fs::create_dir_all(&emu).unwrap();
        for l in [
            "wasi-emulated-signal",
            "wasi-emulated-getpid",
            "wasi-emulated-process-clocks",
        ] {
            let f = format!("lib{l}.a");
            fs::copy(sysroot.join("lib/wasm32-wasip1").join(&f), emu.join(&f)).unwrap();
        }
        println!("cargo:rustc-link-search=native={}", emu.display());
    }
    if target.starts_with("wasm32") && !mini {
        // Full GMP's invalid.c/errno.c raise(SIGFPE): wasi-libc's signal emulation.
        println!("cargo:rustc-link-lib=static=wasi-emulated-signal");
        println!("cargo:rustc-link-lib=static=wasi-emulated-getpid");
    }

    let gmp_prefix = env::var("GMP_PREFIX").ok().filter(|s| !s.is_empty());
    if let (false, Some(p)) = (mini, &gmp_prefix) {
        b.include(Path::new(p).join("include"));
    }

    if feat.starts_with("cdd") {
        let cdd = PathBuf::from(env::var("CDDLIB_DIR").expect("CDDLIB_DIR")).join("lib-src");
        let gen = out.join("cddgen");
        fs::create_dir_all(&gen).unwrap();
        // Same transformation as cddlib's lib-src/Makefile.gmp.am (SED_GMP): the GMP
        // library also contains a floating-point copy (ddf_*) used for LP warm starts.
        for f in [
            "cdd.h",
            "cddmp.h",
            "cddtypes.h",
            "cddcore.c",
            "cddlp.c",
            "cddmp.c",
            "cddio.c",
            "cddlib.c",
            "cddproj.c",
        ] {
            let src = fs::read_to_string(cdd.join(f)).unwrap();
            let fname = f.replace(".h", "_f.h").replace(".c", "_f.c");
            fs::write(gen.join(&fname), sed_gmp(&src, f)).unwrap();
            if f.ends_with(".c") {
                b.file(gen.join(&fname));
                b.file(cdd.join(f));
            }
        }
        b.file(cdd.join("setoper.c"));
        b.file(crate_dir.join("csrc/shim_cdd.c"));
        b.include(&gen).include(&cdd).define("GMPRATIONAL", None);
        if mini {
            let mg = PathBuf::from(env::var("MINI_GMP_DIR").expect("MINI_GMP_DIR"));
            b.include(crate_dir.join("csrc/mini")).include(&mg);
            b.file(mg.join("mini-gmp.c")).file(mg.join("mini-mpq.c"));
        }
        b.compile("spikecdd");
    } else {
        let lrs = PathBuf::from(env::var("LRSLIB_DIR").expect("LRSLIB_DIR"));
        let arith = lrs.join("lrsarith-011");
        let gen = out.join("lrsgen");
        fs::create_dir_all(&gen).unwrap();
        let gmpdef = if mini {
            "#define GMP\n#define MGMP\n"
        } else {
            "#define GMP\n"
        };
        // One wrapper per object of lrslib's `make lrs` (hybrid, B128, no OpenMP).
        let units: Vec<(&str, String, PathBuf)> = vec![
            (
                "lrs_main.c",
                "#define MA\n#define B128\n#define main spike_lrs_main\n".into(),
                lrs.join("lrs.c"),
            ),
            (
                "lrslong1.c",
                "#define MA\n#define SAFE\n#define LRSLONG\n".into(),
                arith.join("lrslong.c"),
            ),
            (
                "lrslib1.c",
                "#define MA\n#define SAFE\n#define LRSLONG\n".into(),
                lrs.join("lrslib.c"),
            ),
            (
                "lrslong2.c",
                "#define MA\n#define SAFE\n#define B128\n#define LRSLONG\n".into(),
                arith.join("lrslong.c"),
            ),
            (
                "lrslib2.c",
                "#define MA\n#define SAFE\n#define B128\n#define LRSLONG\n".into(),
                lrs.join("lrslib.c"),
            ),
            (
                "lrslibgmp.c",
                format!("#define MA\n{gmpdef}"),
                lrs.join("lrslib.c"),
            ),
            (
                "lrsgmp.c",
                format!("#define MA\n{gmpdef}"),
                arith.join("lrsgmp.c"),
            ),
            ("lrsdriver.c", String::new(), lrs.join("lrsdriver.c")),
        ];
        let wasm_defs = if target.starts_with("wasm32") {
            "#define TIMES\nint mkstemp(char *);\n"
        } else {
            ""
        };
        for (name, defs, src) in units {
            // SIGNALS / TIMES defined = signal handling / getrusage timing *off* in lrslib
            // (sic); no OpenMP. stdlib/unistd: lrslib relies on glibc's implicit includes.
            let body = format!(
                "#include <stdlib.h>\n#include <unistd.h>\n#define SIGNALS\n#define OMIT_SIGNALS\n{wasm_defs}{defs}#include \"{}\"\n",
                src.display()
            );
            fs::write(gen.join(name), body).unwrap();
            b.file(gen.join(name));
        }
        if mini {
            b.file(arith.join("mini-gmp.c"));
        }
        b.include(&lrs).include(&arith);
        if target.starts_with("wasm32") {
            b.include(crate_dir.join("csrc/wasm-shims"));
            b.file(crate_dir.join("csrc/wasm-shims/mkstemp.c"));
            b.define("_WASI_EMULATED_PROCESS_CLOCKS", None);
            b.define("_WASI_EMULATED_GETPID", None);
            if target == "wasm32-wasip1" {
                println!("cargo:rustc-link-lib=static=wasi-emulated-process-clocks");
                println!("cargo:rustc-link-lib=static=wasi-emulated-getpid");
            }
        }
        b.compile("spikelrs");
    }

    if !mini {
        match &gmp_prefix {
            Some(p) => {
                let p = Path::new(p);
                println!("cargo:rustc-link-search=native={}", p.join("lib").display());
                println!("cargo:rustc-link-lib=static=gmp");
            }
            None => println!("cargo:rustc-link-lib=gmp"),
        }
    }
}

/// Port of the sed script in cddlib's lib-src/Makefile.gmp.am (applied in order, /g).
fn sed_gmp(src: &str, from: &str) -> String {
    let reps: [(&str, &str); 13] = [
        ("dd_", "ddf_"),
        ("cddf_", "cdd_"),
        ("mytype", "myfloat"),
        ("#include \"cdd.h\"", "#include \"cdd_f.h\""),
        ("#include \"cddtypes.h\"", "#include \"cddtypes_f.h\""),
        ("#include \"cddmp.h\"", "#include \"cddmp_f.h\""),
        ("__CDD_H", "__CDD_HF"),
        ("__CDD_HFF", "__CDD_HF"),
        ("__CDDMP_H", "_CDDMP_HF"),
        ("__CDDTYPES_H", "_CDDTYPES_HF"),
        ("GMPRATIONAL", "ddf_GMPRATIONAL"),
        ("ARITHMETIC", "ddf_ARITHMETIC"),
        ("CDOUBLE", "ddf_CDOUBLE"),
    ];
    let mut s = src.to_string();
    for (a, b) in reps {
        s = s.replace(a, b);
    }
    format!("/* generated automatically from {from} */\n{s}")
}
