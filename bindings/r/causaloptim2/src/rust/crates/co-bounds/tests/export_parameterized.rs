use co_bounds::ast::{JointConstraint, ParameterRange, Rat, Relation, Term};
use co_bounds::export::{export, ExportOptions, Format, TextStyle};
use co_bounds::num::Q;
use co_bounds::BoundResult;
use std::collections::BTreeMap;
use std::process::Command;

#[test]
fn joint_checks_and_parameter_terms() {
    let mut b = BoundResult::from_json_str(include_str!("data/export/iv_ate.bounds.json")).unwrap();
    let key = b.observables.0[0].0.clone();
    let q = |n: i64, d: i64| Q::new(n.into(), d.into());
    b.schema_version = "1.2.0".into();
    b.parameters.insert(
        "delta".into(),
        ParameterRange {
            lower: Rat(q(0, 1)),
            upper: Rat(q(1, 1)),
        },
    );
    let term = Term {
        constant: Rat(q(0, 1)),
        coefficients: [(key.clone(), Rat(q(1, 1)))].into_iter().collect(),
        parameter_coefficients: [("delta".into(), Rat(q(1, 2)))].into_iter().collect(),
        label: None,
        active: None,
    };
    b.lower.terms = vec![term.clone()];
    b.upper.terms = vec![term];
    b.joint_domain = Some(vec![
        JointConstraint {
            relation: Relation::Ge,
            constant: Rat(q(0, 1)),
            coefficients: [(key.clone(), Rat(q(-1, 1)))].into_iter().collect(),
            parameter_coefficients: [("delta".into(), Rat(q(1, 1)))].into_iter().collect(),
        },
        JointConstraint {
            relation: Relation::Eq,
            constant: Rat(q(-1, 4)),
            coefficients: [(key.clone(), Rat(q(1, 1)))].into_iter().collect(),
            parameter_coefficients: Default::default(),
        },
    ]);
    let legacy = ExportOptions {
        style: TextStyle::Causaloptim1x,
        ..Default::default()
    };
    assert!(export(&b, Format::Text, &legacy).is_err());
    let unused = b.observables.0[1].0.clone();
    let p: BTreeMap<String, Q> = b
        .observables
        .symbols()
        .map(|s| (s.to_string(), q(1, 4)))
        .collect();
    let theta = |n| BTreeMap::from([("delta".to_string(), q(n, 2))]);
    let exact = co_bounds::evaluate_with_parameters(&b, &p, &theta(1)).unwrap();
    assert_eq!((exact.lower, exact.upper), (q(1, 2), q(1, 2)));
    assert!(co_bounds::evaluate_with_parameters(&b, &p, &theta(0)).is_err());
    assert!(co_bounds::evaluate_with_parameters(&b, &p, &theta(4)).is_err());
    let mut badp = p.clone();
    badp.insert(key.clone(), q(0, 1));
    assert!(co_bounds::evaluate_with_parameters(&b, &badp, &theta(1)).is_err());
    for f in [
        Format::Latex,
        Format::Mathml,
        Format::Markdown,
        Format::Text,
    ] {
        let s = export(&b, f, &ExportOptions::default()).unwrap().text;
        assert!(
            s.contains("delta") && s.contains("Joint feasibility"),
            "{f}: {s}"
        );
        assert!(
            s.contains(&key) || (f == Format::Latex && s.contains(&key.replace('_', "\\_"))),
            "{f}: {s}"
        );
    }
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("export_parameterized");
    std::fs::create_dir_all(&dir).unwrap();
    let options = ExportOptions {
        standalone: true,
        ..Default::default()
    };
    let tex = dir.join("parameterized.tex");
    std::fs::write(&tex, export(&b, Format::Latex, &options).unwrap().text).unwrap();
    if Command::new("pdflatex")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let out = Command::new("pdflatex")
            .args(["-interaction=nonstopmode", "-halt-on-error"])
            .arg(format!("-output-directory={}", dir.display()))
            .arg(&tex)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "pdflatex: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    let xml = dir.join("parameterized.html");
    std::fs::write(&xml, export(&b, Format::Mathml, &options).unwrap().text).unwrap();
    let out = Command::new("/usr/bin/python3")
        .args([
            "-c",
            "import sys,xml.etree.ElementTree as ET; ET.parse(sys.argv[1])",
        ])
        .arg(&xml)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "MathML: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let inputs: Vec<String> = b
        .observables
        .symbols()
        .map(|s| format!("\"{s}\":0.25"))
        .collect();
    let json = format!("{{{},\"p_ExportParameter_0\":0.5}}", inputs.join(","));
    let values = vec!["0.25"; b.observables.0.len()].join(", ");
    let python = std::env::var("CO_PYTHON").unwrap_or_else(|_| "/usr/bin/python3".into());
    for (f, prog) in [
        (Format::Python, python.as_str()),
        (Format::Js, "node"),
        (Format::R, "Rscript"),
        (Format::Julia, "julia"),
    ] {
        if !Command::new(prog)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            eprintln!("SKIP {prog}");
            continue;
        }
        if f == Format::Python
            && !Command::new(prog)
                .args(["-c", "import numpy"])
                .status()
                .is_ok_and(|s| s.success())
        {
            eprintln!("SKIP numpy");
            continue;
        }
        let code = export(&b, f, &ExportOptions::default()).unwrap().text;
        let suffix = match f {
            Format::Python => format!("\np = {json}\nr = bounds(p)\nassert r['lower'] == 0.5 and r['upper'] == 0.5 and r['valid']\np['p_ExportParameter_0']=0\nassert not bounds(p)['valid']\np['p_ExportParameter_0']=2\nassert not bounds(p)['valid']\np['p_ExportParameter_0']=0.5\np['{key}']=0\nassert not bounds(p)['valid']\n"),
            Format::Js => format!("\nconst testp = {json};\nlet test = bounds(testp);\nif (test.lower !== 0.5 || test.upper !== 0.5 || !test.valid) throw Error('valid');\ntestp.p_ExportParameter_0=0; if (bounds(testp).valid) throw Error('joint');\ntestp.p_ExportParameter_0=2; if (bounds(testp).valid) throw Error('range');\ntestp.p_ExportParameter_0=0.5; testp['{key}']=0; if (bounds(testp).valid) throw Error('equality');\n"),
            Format::R => format!("\na <- list({values}, 0.5)\nstopifnot(do.call(bounds_lower,a)==0.5, do.call(bounds_upper,a)==0.5, do.call(bounds_check,a))\na[[length(a)]] <- 0; stopifnot(!do.call(bounds_check,a))\na[[length(a)]] <- 2; stopifnot(!do.call(bounds_check,a))\na[[length(a)]] <- 0.5; a[[1]] <- 0; stopifnot(!do.call(bounds_check,a))\n"),
            Format::Julia => format!("\na = [{values}, 0.5]\n@assert bounds_lower(a...) == 0.5 && bounds_upper(a...) == 0.5 && bounds_check(a...)\na[end]=0; @assert !bounds_check(a...)\na[end]=2; @assert !bounds_check(a...)\na[end]=0.5; a[1]=0; @assert !bounds_check(a...)\n"),
            _ => unreachable!(),
        };
        let invalid = match f {
            Format::Python => format!("\np = {json}\nfor v in [float('nan'), float('inf'), -float('inf')]:\n p['{unused}'] = v\n assert not bounds(p)['valid']\n p['{unused}'] = 0.25\n p['p_ExportParameter_0'] = v\n assert not bounds(p)['valid']\n p['p_ExportParameter_0'] = 0.5\ndel p['{unused}']\ntry: bounds(p); assert False\nexcept KeyError: pass\n"),
            Format::Js => format!("\nconst bad = {json};\nfor (const v of [NaN, Infinity, -Infinity, null, '0.25']) {{ bad['{unused}']=v; if (bounds_check(bad) || bounds(bad).valid) throw Error('bad coordinate'); }}\ndelete bad['{unused}']; if (bounds_check(bad) || bounds(bad).valid) throw Error('missing');\nbad['{unused}']=0.25; for (const v of [NaN, Infinity, -Infinity]) {{bad.p_ExportParameter_0=v; if (bounds_check(bad)) throw Error('bad parameter');}}\nbad.p_ExportParameter_0=0.5; for (const t of [NaN, Infinity, -1]) if (bounds_check(bad,t)) throw Error('bad tolerance');\n"),
            Format::R => format!("\na <- list({values}, 0.5)\nfor (v in c(NA_real_, NaN, Inf, -Inf)) {{ a[[2]] <- v; stopifnot(identical(do.call(bounds_check,a), FALSE)); a[[2]] <- 0.25; a[[length(a)]] <- v; stopifnot(identical(do.call(bounds_check,a), FALSE)); a[[length(a)]] <- 0.5 }}\n"),
            Format::Julia => format!("\na = [{values}, 0.5]\nfor v in [NaN, Inf, -Inf]\n a[2]=v; @assert !bounds_check(a...); a[2]=0.25; a[end]=v; @assert !bounds_check(a...); a[end]=0.5\nend\n"),
            _ => unreachable!(),
        };
        let path = dir.join(format!("test.{}", f.extension()));
        std::fs::write(&path, code + &suffix + &invalid).unwrap();
        let result = Command::new(prog).arg(path).output().unwrap();
        assert!(
            result.status.success(),
            "{prog}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        eprintln!("verified {prog}");
    }
    let stan = export(&b, Format::Stan, &ExportOptions::default())
        .unwrap()
        .text;
    assert!(stan.contains("p_ExportParameter_0"));
    assert!(stan.contains("is_nan(p[i]) || is_inf(p[i])"));
    assert!(stan.contains("is_nan(tol) || is_inf(tol)"));
    if let Ok(stanc) = std::env::var("CO_STANC") {
        let path = dir.join("bounds.stan");
        std::fs::write(&path, stan).unwrap();
        assert!(Command::new(stanc)
            .args(["--o", "/dev/null"])
            .arg(path)
            .status()
            .unwrap()
            .success());
    } else {
        eprintln!("SKIP Stan: CO_STANC not set");
    }
}
