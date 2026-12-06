use co_bounds::num::Q;
use co_bounds::{solve, CddBackend, Side, SolveOptions};
use co_cert::{
    active_vertex, attach_certificates, cell_certificate_at_p, certify_at, lp_of_result,
    prepare_certificates, verify, verify_bound_result, BoundsLp,
};
use co_model::Model;

fn model(constraint: bool) -> Model {
    let extra = if constraint {
        r#", "constraints": ["p{X(Z = 1) = 0; X(Z = 0) = 1} <= 1/10"]"#
    } else {
        ""
    };
    Model::from_json_str(&format!(
        r#"{{
        "schema_version":"1.0.0",
        "variables":[{{"name":"Z","levels":2}},{{"name":"X","levels":2}},{{"name":"Y","levels":2}}],
        "edges":[{{"from":"Z","to":"X"}},{{"from":"X","to":"Y"}}],
        "latent_sets":[{{"members":["X","Y"]}}],
        "sides":{{"left":["Z"],"right":["X","Y"]}},
        "query":"p{{Y(X = 1) = 1}}" {extra}
    }}"#
    ))
    .unwrap()
}

#[test]
fn certificate_cell_and_matrix_mappings_across_reductions() {
    for constraint in [false, true] {
        let model = model(constraint);
        for hyperarc in [false, true] {
            for prune in [false, true] {
                let opts = SolveOptions {
                    hyperarc_max_work: hyperarc.then_some(100_000),
                    prune,
                    ..Default::default()
                };
                let mut s = solve(&model, &opts, &CddBackend).unwrap();
                let lp = lp_of_result(&model, &s.result).unwrap();
                assert_eq!(lp, BoundsLp::from_problem(s.compiled.problem()).unwrap());
                attach_certificates(&mut s, &CddBackend).unwrap();
                let report = verify_bound_result(&s.result, &lp).unwrap();
                assert_eq!(report.validity, report.terms);
                let matrices = co_bounds::matrices::to_json(&s);
                let csv = co_bounds::matrices::to_csv(&s);
                for (side, name, ds) in [
                    (Side::Lower, "lower", &s.lower),
                    (Side::Upper, "upper", &s.upper),
                ] {
                    let ctx = prepare_certificates(&s, side).unwrap();
                    let problem = match (&s.hyperarc, side) {
                        (Some(h), Side::Lower) => &h.lower,
                        (Some(h), Side::Upper) => &h.upper,
                        (None, _) => s.compiled.problem(),
                    };
                    assert_eq!(ctx.lp, BoundsLp::from_problem(problem).unwrap());
                    for i in 0..ctx.vertices.len() {
                        let expected = ds.result_term_of_vertex(i);

                        assert_eq!(ctx.term_of_vertex[i], expected);
                        assert_eq!(
                            matrices["dual"][name]["term_of_vertex"][i],
                            serde_json::json!(expected)
                        );
                        assert_eq!(
                            matrices["dual"][name]["unpruned_term_of_vertex"][i],
                            ds.term_of_vertex[i]
                        );
                    }
                    if let Some(h) = &s.hyperarc {
                        let reps = if side == Side::Lower {
                            &h.lower_representatives
                        } else {
                            &h.upper_representatives
                        };
                        assert_eq!(
                            matrices["hyperarc"][name]["representatives_full"],
                            serde_json::json!(reps)
                        );
                        assert_eq!(
                            matrices["hyperarc"][name]["alpha"],
                            serde_json::json!(problem
                                .objective
                                .as_ref()
                                .unwrap()
                                .alpha
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>())
                        );
                        assert!(csv
                            .iter()
                            .any(|(n, _)| n == &format!("hyperarc_{name}_P.csv")));
                    }
                    // A certificate witness supplies a feasible point even with constraints.
                    let certs = co_cert::Certificates::from_json(
                        s.result.certificates.as_ref().unwrap(),
                        &lp,
                    )
                    .unwrap();
                    let w = certs.sharpness.iter().find(|w| w.side == side).unwrap();
                    let p = &w.at;
                    let (_, v) = active_vertex(&ctx, p).unwrap();
                    let cell = cell_certificate_at_p(&ctx, v, p, &CddBackend).unwrap();
                    assert_eq!(cell.term, ds.result_term_of_vertex(v));
                    assert!(verify(&ctx.lp, &cell, p).all());
                    assert_eq!(certify_at(&lp, &s.result, p, &CddBackend).unwrap().len(), 2);
                    assert!(certify_at(&lp, &s.result, &[] as &[Q], &CddBackend).is_err());
                }
            }
        }
    }
}

#[test]
fn removed_and_shifted_vertex_indices_are_explicit() {
    // Exercise mapping independently of the dominance algorithm, which may retain all IV terms.
    let mut s = solve(&model(false), &SolveOptions::default(), &CddBackend).unwrap();
    let ds = &mut s.lower;
    assert!(ds.old_to_new.len() > 1);
    ds.old_to_new = (0..ds.old_to_new.len()).map(|i| i.checked_sub(1)).collect();
    s.result.lower.terms.remove(0);
    let ctx = prepare_certificates(&s, Side::Lower).unwrap();
    let json = co_bounds::matrices::to_json(&s);
    let csv = co_bounds::matrices::to_csv(&s);
    let content = &csv
        .iter()
        .find(|(n, _)| n == "dual_lower_vertices.csv")
        .unwrap()
        .1;
    for (i, line) in content.lines().skip(1).enumerate() {
        let expected = ds_mapping(&s, i);
        assert_eq!(ctx.term_of_vertex[i], expected);
        assert_eq!(
            json["dual"]["lower"]["term_of_vertex"][i],
            serde_json::json!(expected)
        );
        assert_eq!(
            line.split(',').next().unwrap(),
            expected.map_or(String::new(), |v| v.to_string())
        );
    }
    assert!(ctx.term_of_vertex.contains(&None));
    assert!(ctx.term_of_vertex.contains(&Some(0)));
}

fn ds_mapping(s: &co_bounds::Solved, i: usize) -> Option<usize> {
    s.lower.result_term_of_vertex(i)
}
