//! Builds the vendored cddlib (exact `GMPRATIONAL` arithmetic) and the C shim with `cc`.
//!
//! Everything compiled here lives in this crate (`vendor/`, `csrc/`); the build never touches
//! the network. The arithmetic comes from one of two Cargo features:
//!
//! * `gmp` (default): full GMP.
//!   - `GMP_PREFIX` unset: link the system GMP (`-lgmp`). Its header must be on the C
//!     compiler's default include path (Debian/Ubuntu: `libgmp-dev`).
//!   - `GMP_PREFIX=<prefix>`: use `<prefix>/include/gmp.h` and link `<prefix>/lib/libgmp.a`
//!     statically (redistributable app/wheel builds, wasm builds).
//! * `mini-gmp`: compile the vendored mini-gmp/mini-mpq from GMP 6.3.0. Exact and
//!   dependency-free, but about 8x slower than GMP (spec/decisions/wasm.md). It takes
//!   precedence when both features are enabled.
//!
//! For `wasm32-unknown-unknown` the C code is compiled as `wasm32-wasip1` objects against the
//! wasi-sdk sysroot given in `WASI_SYSROOT` (see spec/decisions/wasm.md); the Rust crate that
//! produces the final module (co-wasm) must supply `malloc`/`free` and the WASI stubs.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// The cddlib sources compiled twice: as is (exact, `dd_*`) and as the generated
/// floating-point twin (`ddf_*`), exactly as `lib-src/Makefile.gmp.am` builds `libcddgmp`.
const CDD_C: [&str; 6] = [
    "cddcore.c",
    "cddlp.c",
    "cddmp.c",
    "cddio.c",
    "cddlib.c",
    "cddproj.c",
];
const CDD_H: [&str; 3] = ["cdd.h", "cddmp.h", "cddtypes.h"];

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target = env::var("TARGET").unwrap();
    let crate_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let mini = env::var("CARGO_FEATURE_MINI_GMP").is_ok();
    let gmp = env::var("CARGO_FEATURE_GMP").is_ok();
    if !mini && !gmp {
        panic!("co-poly: enable one arithmetic feature: `gmp` (default) or `mini-gmp`");
    }
    for v in ["GMP_PREFIX", "WASI_SYSROOT"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=vendor");

    let cdd = crate_dir.join("vendor/cddlib/lib-src");
    let gen = out.join("cddgen");
    fs::create_dir_all(&gen).unwrap();

    let mut b = cc::Build::new();
    // Vendored third-party C: do not drown the build log in its warnings.
    b.warnings(false).opt_level(3);
    if !target.starts_with("wasm32") && env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
    {
        // cddlib calls into GMP for every arithmetic operation; with a shared libgmp, calling
        // through the GOT instead of the PLT is measurably faster (~2.5% on the IV-ternary
        // H->V benchmark). Ignored where the compiler does not support it.
        b.flag_if_supported("-fno-plt");
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // cddlib 0.94n uses C11 `_Thread_local`, which MSVC's C compiler does not accept;
        // `__declspec(thread)` is its equivalent for these static variables.
        b.define("_Thread_local", Some("__declspec(thread)"));
    }

    if target == "wasm32-unknown-unknown" {
        let sysroot = PathBuf::from(env::var("WASI_SYSROOT").expect(
            "co-poly: WASI_SYSROOT (wasi-sdk sysroot) is required for wasm32-unknown-unknown",
        ));
        // No libc on this target: compile the C as wasm32-wasip1 objects (same C ABI; the
        // later --target wins over cc's) and link wasi-sdk's libc.a into the module.
        b.flag("--target=wasm32-wasip1");
        b.flag(format!("--sysroot={}", sysroot.display()));
        println!(
            "cargo:rustc-link-search=native={}",
            sysroot.join("lib/wasm32-wasip1").display()
        );
        println!("cargo:rustc-link-lib=static=c");
        if !mini {
            // Full GMP's invalid.c/errno.c call raise(SIGFPE): wasi-libc's signal emulation.
            println!("cargo:rustc-link-lib=static=wasi-emulated-signal");
            println!("cargo:rustc-link-lib=static=wasi-emulated-getpid");
        }
    }

    for f in CDD_H.iter().chain(CDD_C.iter()) {
        let src = fs::read_to_string(cdd.join(f)).unwrap();
        let twin = f.replace(".h", "_f.h").replace(".c", "_f.c");
        fs::write(gen.join(&twin), sed_gmp(&src, f)).unwrap();
        if f.ends_with(".c") {
            b.file(cdd.join(f));
            b.file(gen.join(&twin));
        }
    }
    b.file(cdd.join("setoper.c"));
    b.file(crate_dir.join("csrc/shim_cdd.c"));
    b.include(&gen).include(&cdd).define("GMPRATIONAL", None);

    let gmp_prefix = env::var("GMP_PREFIX").ok().filter(|s| !s.is_empty());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    // Without GMP_PREFIX, full GMP comes from the system. Two platforms need help:
    // * macOS: Homebrew's GMP is not on Apple clang's default search paths. Use it for
    //   local builds (the binary then needs Homebrew's libgmp dylib at run time; release
    //   builds set GMP_PREFIX to a static GMP, see scripts/build_gmp_native.sh).
    // * Windows/MSVC: there is no system GMP; fail early with the two ways out instead of
    //   a missing-header error deep inside cddlib.
    let mut system_gmp_dirs: Option<PathBuf> = None;
    if !mini && gmp_prefix.is_none() && !target.starts_with("wasm32") {
        if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
            system_gmp_dirs = ["/opt/homebrew/opt/gmp", "/usr/local/opt/gmp"]
                .iter()
                .map(PathBuf::from)
                .find(|p| p.join("include/gmp.h").is_file());
            if let Some(p) = &system_gmp_dirs {
                println!(
                    "cargo:warning=co-poly: using Homebrew GMP at {} (dynamic). Set GMP_PREFIX to a static GMP (scripts/build_gmp_native.sh) for a redistributable build.",
                    p.display()
                );
            }
        } else if msvc {
            panic!(
                "co-poly: the `gmp` feature on Windows/MSVC needs GMP_PREFIX pointing at a static \
                 GMP (include/gmp.h and lib/gmp.lib), e.g. from vcpkg: \
                 `vcpkg install gmp:x64-windows-static-md`, then \
                 GMP_PREFIX=<vcpkg>/installed/x64-windows-static-md. Alternatively enable \
                 co-poly's `mini-gmp` feature (exact, no dependency, about 8x slower)."
            );
        }
    }
    if mini {
        let mg = crate_dir.join("vendor/mini-gmp");
        // csrc/mini/gmp.h is a stand-in that includes mini-gmp.h and mini-mpq.h, so the
        // unmodified cddlib sources compile against mini-gmp.
        b.include(crate_dir.join("csrc/mini")).include(&mg);
        b.file(mg.join("mini-gmp.c")).file(mg.join("mini-mpq.c"));
    } else if let Some(p) = &gmp_prefix {
        b.include(Path::new(p).join("include"));
    } else if let Some(p) = &system_gmp_dirs {
        b.include(p.join("include"));
    }
    // lrslib first: with `mini-gmp` it needs the mini-gmp objects in libcopolycdd, and static
    // archives are searched in link order.
    if env::var("CARGO_FEATURE_LRS").is_ok() {
        // lrslib only needs GMP's header location; Homebrew's works as well as a prefix.
        let lrs_gmp = gmp_prefix
            .clone()
            .or_else(|| system_gmp_dirs.as_ref().map(|p| p.display().to_string()));
        build_lrs(&crate_dir, &out, &target, mini, lrs_gmp.as_deref());
    }
    b.compile("copolycdd");

    if !mini {
        match &gmp_prefix {
            Some(p) => {
                let lib = Path::new(p).join("lib");
                println!("cargo:rustc-link-search=native={}", lib.display());
                // MSVC looks for `<name>.lib`: vcpkg installs `gmp.lib` (some versions
                // `libgmp.lib`); an MSYS2/MinGW build is `libgmp.a`. Elsewhere `libgmp.a`.
                if msvc && !lib.join("gmp.lib").is_file() {
                    if lib.join("libgmp.lib").is_file() {
                        println!("cargo:rustc-link-lib=static=libgmp");
                    } else {
                        println!("cargo:rustc-link-lib=static:+verbatim=libgmp.a");
                    }
                } else {
                    println!("cargo:rustc-link-lib=static=gmp");
                }
            }
            None => {
                if let Some(p) = &system_gmp_dirs {
                    println!("cargo:rustc-link-search=native={}", p.join("lib").display());
                }
                println!("cargo:rustc-link-lib=gmp");
            }
        }
    }
}

/// Whether lrslib's 128-bit arithmetic (`__int128`) is available on this target.
fn has_int128(target: &str) -> bool {
    env::var("CARGO_CFG_TARGET_POINTER_WIDTH").as_deref() == Ok("64")
        && !target.starts_with("wasm32")
        && env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
}

/// Feature `lrs`: the vendored lrslib 7.3a (`vendor/lrslib`), compiled as lrslib's own hybrid
/// `lrs` binary is (makefile target `lrs`): one copy per arithmetic with `-DMA`, 64-bit and
/// 128-bit integers with overflow checks (`-DSAFE -DLRSLONG [-DB128]`) and GMP (`-DGMP`). Each
/// copy is `csrc/shim_lrs.c`, which `#include`s `lrslib.c`. The GMP copy uses the same GMP
/// as cddlib (system, `GMP_PREFIX`, or the vendored mini-gmp with `mini-gmp`).
fn build_lrs(crate_dir: &Path, out: &Path, target: &str, mini: bool, gmp_prefix: Option<&str>) {
    if target.starts_with("wasm32") {
        panic!("co-poly: the `lrs` feature is native-only (spec/decisions/wasm.md)");
    }
    let lrs = crate_dir.join("vendor/lrslib");
    let arith = lrs.join("lrsarith-011");
    let gen = out.join("lrsgen");
    fs::create_dir_all(&gen).unwrap();
    let shim = crate_dir.join("csrc/shim_lrs.c");
    let int128 = has_int128(target);
    println!(
        "cargo:rustc-cfg=co_lrs_b128_{}",
        if int128 { "yes" } else { "no" }
    );
    println!("cargo::rustc-check-cfg=cfg(co_lrs_b128_yes)");
    println!("cargo::rustc-check-cfg=cfg(co_lrs_b128_no)");

    let gmpdef = if mini {
        "#define GMP\n#define MGMP\n"
    } else {
        "#define GMP\n"
    };
    let mut units: Vec<(&str, String, PathBuf)> = vec![
        (
            "co_lrs_1.c",
            "#define SAFE\n#define LRSLONG\n".into(),
            shim.clone(),
        ),
        (
            "co_lrslong_1.c",
            "#define SAFE\n#define LRSLONG\n".into(),
            arith.join("lrslong.c"),
        ),
        ("co_lrs_gmp.c", gmpdef.into(), shim.clone()),
        ("co_lrsgmp.c", gmpdef.into(), arith.join("lrsgmp.c")),
        ("co_lrsdriver.c", String::new(), lrs.join("lrsdriver.c")),
    ];
    if int128 {
        units.push((
            "co_lrs_2.c",
            "#define SAFE\n#define B128\n#define LRSLONG\n".into(),
            shim.clone(),
        ));
        units.push((
            "co_lrslong_2.c",
            "#define SAFE\n#define B128\n#define LRSLONG\n".into(),
            arith.join("lrslong.c"),
        ));
    }
    let mut b = cc::Build::new();
    b.warnings(false).opt_level(3);
    for (name, defs, src) in units {
        // SIGNALS / TIMES defined = lrslib's signal handlers and getrusage timing *off* (sic);
        // LRS_QUIET: no banners; no OpenMP. lrslib relies on glibc's implicit
        // stdlib/unistd includes.
        let body = format!(
            "#include <stdlib.h>\n#include <unistd.h>\n#define MA\n#define SIGNALS\n#define TIMES\n#define LRS_QUIET\n{defs}#include \"{}\"\n",
            src.display()
        );
        fs::write(gen.join(name), body).unwrap();
        b.file(gen.join(name));
    }
    b.include(&lrs).include(&arith);
    if mini {
        // lrsgmp.h includes "mini-gmp.h" with MGMP; use co-poly's vendored copy (compiled
        // once, in the cddlib library).
        b.include(crate_dir.join("vendor/mini-gmp"));
    } else if let Some(p) = gmp_prefix {
        b.include(Path::new(p).join("include"));
    }
    b.compile("copolylrs");
}

/// Port of the `SED_GMP` rule in cddlib's `lib-src/Makefile.gmp.am`, which generates the
/// floating-point twin (`*_f.c`, `*_f.h`) of each source file.
///
/// sed applies its expressions in order to each line; expressions with the `g` flag replace
/// every match, the others only the first match on the line. Both are reproduced here, so the
/// output is byte-identical to the Makefile's (the header comment names the bare file).
fn sed_gmp(src: &str, from: &str) -> String {
    // (pattern, replacement, global)
    let reps: [(&str, &str, bool); 13] = [
        ("dd_", "ddf_", true),
        ("cddf_", "cdd_", true),
        ("mytype", "myfloat", true),
        ("#include \"cdd.h\"", "#include \"cdd_f.h\"", false),
        (
            "#include \"cddtypes.h\"",
            "#include \"cddtypes_f.h\"",
            false,
        ),
        ("#include \"cddmp.h\"", "#include \"cddmp_f.h\"", false),
        ("__CDD_H", "__CDD_HF", false),
        ("__CDD_HFF", "__CDD_HF", false),
        ("__CDDMP_H", "_CDDMP_HF", false),
        ("__CDDTYPES_H", "_CDDTYPES_HF", false),
        ("GMPRATIONAL", "ddf_GMPRATIONAL", true),
        ("ARITHMETIC", "ddf_ARITHMETIC", true),
        ("CDOUBLE", "ddf_CDOUBLE", true),
    ];
    let mut out = format!("/* generated automatically from {from} */\n");
    for line in src.split_inclusive('\n') {
        let mut s = line.to_string();
        for (pat, rep, global) in reps {
            s = if global {
                s.replace(pat, rep)
            } else {
                s.replacen(pat, rep, 1)
            };
        }
        out.push_str(&s);
    }
    out
}
