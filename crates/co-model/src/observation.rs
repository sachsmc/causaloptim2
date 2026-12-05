//! Observation regimes (Tier A2, card X1): which linear functionals of the distribution of the
//! observed variables are available as data.
//!
//! Every regime normalises to the same form, a list of **observed tables** plus a list of
//! **experimental arms**:
//!
//! * an [`ObservedTable`] observes the cells `p{T_R = t_R | T_L = t_L}` of the variables `T` of
//!   the table that satisfy its `condition`, except its `missing` cells (`T_R`, `T_L` are the
//!   outcome-side and conditioning-side variables of the table; the split is made by co-lp once
//!   the sides are known). Each such cell is a sum of joint cells within one conditioning
//!   stratum, so its row of `P` is 0/1;
//! * an [`ExperimentalArm`] `do(V = v)` observing `O` gives `p{O(V = v) = o}` for every level
//!   combination `o`: rows `α` of the counterfactual events (they must satisfy `OnlyR`).
//!
//! | regime | tables | arms |
//! |---|---|---|
//! | `joint` (default) | one table with every variable | optional `arms` |
//! | `selection` `{condition}` | one table with every variable and that condition | optional |
//! | `marginal` `{tables}` | the listed tables | optional |
//! | `missing_cells` `{cells}` | one table with every variable, minus the cells | optional |
//! | `experimental` `{arms}` | none (no observational data) | required |
//!
//! Selection follows causaloptim 1.1.0 exactly (`p.vals` restricted to `S = 1`): the known
//! quantities are the population probabilities `p{W_R = w_R, S = 1 | W_L = w_L}` of the
//! selected cells, not the distribution conditional on `S = 1`. It is therefore the joint table
//! with every `S ≠ 1` cell missing.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::diag::{codes, Diagnostic};
use crate::file::CoboundFile;
use crate::model::{VarId, VarSet, Variable};

/// An assignment of levels to variables.
pub type Assignment = BTreeMap<VarId, u32>;

/// The regime named in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Regime {
    /// The full joint distribution of all observed variables.
    Joint,
    /// Only the cells with given levels of selection variables (1.x outcome-dependent
    /// sampling).
    Selection,
    /// Marginal tables, optionally per stratum.
    Marginal,
    /// The joint distribution with some cells unobserved.
    MissingCells,
    /// Experimental arms only.
    Experimental,
}

impl Regime {
    /// The `regime` string.
    pub fn as_str(self) -> &'static str {
        match self {
            Regime::Joint => "joint",
            Regime::Selection => "selection",
            Regime::Marginal => "marginal",
            Regime::MissingCells => "missing_cells",
            Regime::Experimental => "experimental",
        }
    }
}

/// One observed table: the cells of the distribution of `variables` that match `condition`
/// and no pattern in `missing`, per conditioning stratum.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservedTable {
    /// The observed variables (including the condition's variables).
    pub variables: VarSet,
    /// Only cells with these levels are observed (selection, or one stratum).
    pub condition: Assignment,
    /// Unobserved cells: partial assignments over `variables`; every cell that matches one is
    /// not observed.
    pub missing: Vec<Assignment>,
}

/// One experimental arm `do(intervention)` observing `observe`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExperimentalArm {
    /// The intervention.
    pub intervention: Assignment,
    /// The variables observed in the arm (disjoint from the intervened ones).
    pub observe: VarSet,
}

/// A validated observation regime in normal form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    /// The regime named in the file.
    pub regime: Regime,
    /// Observational tables (canonical order, deduplicated).
    pub tables: Vec<ObservedTable>,
    /// Experimental arms (canonical order, deduplicated).
    pub arms: Vec<ExperimentalArm>,
}

impl Observation {
    /// The joint regime over `n_vars` variables.
    pub fn joint(n_vars: usize) -> Observation {
        Observation {
            regime: Regime::Joint,
            tables: vec![ObservedTable {
                variables: (0..n_vars).collect(),
                condition: Assignment::new(),
                missing: Vec::new(),
            }],
            arms: Vec::new(),
        }
    }

    /// True for the default: the full joint distribution and no experimental arms.
    pub fn is_joint(&self) -> bool {
        self.regime == Regime::Joint && self.arms.is_empty()
    }

    /// True if the regime needs `.cobound` format 1.1 (everything except `joint` and
    /// `selection` without arms).
    pub fn needs_format_1_1(&self) -> bool {
        !self.arms.is_empty() || !matches!(self.regime, Regime::Joint | Regime::Selection)
    }

    /// The selection condition (selection regime only).
    pub fn selection_condition(&self) -> Option<&Assignment> {
        (self.regime == Regime::Selection).then(|| &self.tables[0].condition)
    }
}

struct Ctx<'a> {
    index: &'a std::collections::HashMap<String, VarId>,
    variables: &'a [Variable],
    diags: &'a mut Vec<Diagnostic>,
}

impl Ctx<'_> {
    fn bad(&mut self, path: impl Into<String>, msg: impl Into<String>) {
        self.diags
            .push(Diagnostic::error(codes::BAD_OBSERVATION, msg).at(path));
    }

    fn var(&mut self, name: &str, path: &str) -> Option<VarId> {
        match self.index.get(name) {
            Some(&v) => Some(v),
            None => {
                self.diags.push(
                    Diagnostic::error(
                        codes::BAD_OBSERVATION_REFERENCE,
                        format!("The observation regime names undeclared variable '{name}'."),
                    )
                    .at(path.to_string()),
                );
                None
            }
        }
    }

    /// A non-empty `{name: level}` object.
    fn assignment(&mut self, v: Option<&Value>, path: &str, what: &str) -> Option<Assignment> {
        let Some(Value::Object(map)) = v else {
            self.bad(
                path,
                format!(
                    "{what} must be a non-empty object of variable levels such as {{\"S\": 1}}."
                ),
            );
            return None;
        };
        if map.is_empty() {
            self.bad(
                path,
                format!(
                    "{what} must be a non-empty object of variable levels such as {{\"S\": 1}}."
                ),
            );
            return None;
        }
        let mut out = Assignment::new();
        let mut ok = true;
        for (name, lv) in map {
            let p = format!("{path}/{name}");
            let Some(v) = self.var(name, &p) else {
                ok = false;
                continue;
            };
            let levels = self.variables[v].levels;
            match lv.as_u64() {
                Some(l) if l < u64::from(levels) => {
                    out.insert(v, l as u32);
                }
                _ => {
                    ok = false;
                    self.diags.push(
                        Diagnostic::error(
                            codes::BAD_OBSERVATION_REFERENCE,
                            format!(
                                "{what}: {name} = {lv} is not a level of {name} (0 to {}).",
                                levels - 1
                            ),
                        )
                        .at(p)
                        .with_nodes([name.clone()]),
                    );
                }
            }
        }
        ok.then_some(out)
    }

    /// A non-empty array of distinct variable names.
    fn name_set(&mut self, v: Option<&Value>, path: &str, what: &str) -> Option<VarSet> {
        let Some(Value::Array(a)) = v else {
            self.bad(
                path,
                format!("{what} must be a non-empty array of variable names."),
            );
            return None;
        };
        if a.is_empty() {
            self.bad(
                path,
                format!("{what} must be a non-empty array of variable names."),
            );
            return None;
        }
        let mut out = VarSet::new();
        let mut ok = true;
        for (i, x) in a.iter().enumerate() {
            let p = format!("{path}/{i}");
            let Some(name) = x.as_str() else {
                self.bad(p, format!("{what}: entries must be variable names."));
                ok = false;
                continue;
            };
            match self.var(name, &p) {
                Some(v) => {
                    if !out.insert(v) {
                        self.bad(p, format!("{what}: variable '{name}' is listed twice."));
                        ok = false;
                    }
                }
                None => ok = false,
            }
        }
        ok.then_some(out)
    }

    fn unknown_fields(
        &mut self,
        obj: &Map<String, Value>,
        allowed: &[&str],
        path: &str,
        what: &str,
    ) {
        for k in obj.keys().filter(|k| !allowed.contains(&k.as_str())) {
            self.bad(format!("{path}/{k}"), format!("{what} has no field '{k}'."));
        }
    }

    fn missing_cells(
        &mut self,
        v: Option<&Value>,
        path: &str,
        table: &VarSet,
    ) -> Option<Vec<Assignment>> {
        let Some(Value::Array(a)) = v else {
            self.bad(
                path,
                "Missing cells must be a non-empty array of cells such as [{\"X\": 1, \"Y\": 0}].",
            );
            return None;
        };
        if a.is_empty() {
            self.bad(
                path,
                "Missing cells must be a non-empty array of cells such as [{\"X\": 1, \"Y\": 0}].",
            );
            return None;
        }
        let mut out = Vec::new();
        let mut ok = true;
        for (i, c) in a.iter().enumerate() {
            let p = format!("{path}/{i}");
            match self.assignment(Some(c), &p, "A missing cell") {
                Some(cell) => {
                    if let Some(&v) = cell.keys().find(|v| !table.contains(v)) {
                        let name = self.variables[v].name.clone();
                        self.diags.push(
                            Diagnostic::error(
                                codes::BAD_OBSERVATION_REFERENCE,
                                format!("A missing cell names {name}, which the table does not observe."),
                            )
                            .at(p)
                            .with_nodes([name]),
                        );
                        ok = false;
                    } else {
                        out.push(cell);
                    }
                }
                None => ok = false,
            }
        }
        out.sort();
        out.dedup();
        ok.then_some(out)
    }

    fn table(&mut self, v: &Value, path: &str) -> Option<ObservedTable> {
        let Value::Object(obj) = v else {
            self.bad(path, "A table must be an object with `variables`.");
            return None;
        };
        self.unknown_fields(
            obj,
            &["variables", "condition", "missing_cells", "description"],
            path,
            "A table",
        );
        let mut variables = self.name_set(
            obj.get("variables"),
            &format!("{path}/variables"),
            "Table variables",
        )?;
        let condition = match obj.get("condition") {
            None => Assignment::new(),
            Some(c) => {
                self.assignment(Some(c), &format!("{path}/condition"), "A table condition")?
            }
        };
        variables.extend(condition.keys().copied());
        let missing = match obj.get("missing_cells") {
            None => Vec::new(),
            Some(m) => self.missing_cells(Some(m), &format!("{path}/missing_cells"), &variables)?,
        };
        Some(ObservedTable {
            variables,
            condition,
            missing,
        })
    }

    fn arms(&mut self, v: Option<&Value>, path: &str) -> Option<Vec<ExperimentalArm>> {
        let Some(Value::Array(a)) = v else {
            self.bad(
                path,
                "`arms` must be a non-empty array of experimental arms such as [{\"do\": {\"X\": 1}, \"observe\": [\"Y\"]}].",
            );
            return None;
        };
        if a.is_empty() {
            self.bad(
                path,
                "`arms` must be a non-empty array of experimental arms such as [{\"do\": {\"X\": 1}, \"observe\": [\"Y\"]}].",
            );
            return None;
        }
        let mut out = Vec::new();
        let mut ok = true;
        for (i, arm) in a.iter().enumerate() {
            let p = format!("{path}/{i}");
            let Value::Object(obj) = arm else {
                self.bad(
                    p,
                    "An experimental arm must be an object with `do` and `observe`.",
                );
                ok = false;
                continue;
            };
            self.unknown_fields(
                obj,
                &["do", "observe", "description"],
                &p,
                "An experimental arm",
            );
            let intervention =
                self.assignment(obj.get("do"), &format!("{p}/do"), "The intervention `do`");
            let observe = self.name_set(
                obj.get("observe"),
                &format!("{p}/observe"),
                "The observed variables of an arm",
            );
            match (intervention, observe) {
                (Some(intervention), Some(observe)) => {
                    if let Some(&v) = observe.iter().find(|v| intervention.contains_key(v)) {
                        let name = self.variables[v].name.clone();
                        self.diags.push(
                            Diagnostic::error(
                                codes::BAD_OBSERVATION,
                                format!("Experimental arm {i} both sets and observes {name}."),
                            )
                            .at(format!("{p}/observe"))
                            .with_nodes([name]),
                        );
                        ok = false;
                    } else {
                        out.push(ExperimentalArm {
                            intervention,
                            observe,
                        });
                    }
                }
                _ => ok = false,
            }
        }
        out.sort();
        out.dedup();
        ok.then_some(out)
    }
}

/// Parse and validate the `observation` object of a document (diagnostics `M060`–`M063`).
pub(crate) fn check_observation(
    doc: &CoboundFile,
    index: &std::collections::HashMap<String, VarId>,
    variables: &[Variable],
    minor: Option<u64>,
    diags: &mut Vec<Diagnostic>,
) -> Observation {
    let n = variables.len();
    let Some(obs) = &doc.observation else {
        return Observation::joint(n);
    };
    let n_before = diags.len();
    let mut cx = Ctx {
        index,
        variables,
        diags,
    };
    let fields = &obs.fields;
    let all: VarSet = (0..n).collect();
    let full = |condition: Assignment, missing: Vec<Assignment>| ObservedTable {
        variables: all.clone(),
        condition,
        missing,
    };
    let (regime, tables, allowed): (Regime, Vec<ObservedTable>, &[&str]) = match obs.regime.as_str()
    {
        "joint" => (
            Regime::Joint,
            vec![full(Assignment::new(), Vec::new())],
            &["arms"],
        ),
        "selection" => {
            let c = if fields.contains_key("condition") {
                cx.assignment(
                    fields.get("condition"),
                    "/observation/condition",
                    "The selection condition",
                )
            } else {
                cx.bad(
                    "/observation",
                    "The selection regime needs a non-empty `condition` object such as {\"S\": 1}.",
                );
                None
            };
            (
                Regime::Selection,
                c.map(|c| vec![full(c, Vec::new())]).unwrap_or_default(),
                &["condition", "arms"],
            )
        }
        "marginal" => {
            let tables = match fields.get("tables") {
                Some(Value::Array(a)) if !a.is_empty() => {
                    let mut ts = Vec::new();
                    for (i, t) in a.iter().enumerate() {
                        if let Some(t) = cx.table(t, &format!("/observation/tables/{i}")) {
                            ts.push(t);
                        }
                    }
                    ts.sort();
                    ts.dedup();
                    ts
                }
                _ => {
                    cx.bad(
                        "/observation",
                        "The marginal regime needs a non-empty `tables` array such as [{\"variables\": [\"X\", \"Z\"]}, {\"variables\": [\"Y\", \"Z\"]}].",
                    );
                    Vec::new()
                }
            };
            (Regime::Marginal, tables, &["tables", "arms"])
        }
        "missing_cells" => {
            let m = if fields.contains_key("cells") {
                cx.missing_cells(fields.get("cells"), "/observation/cells", &all)
            } else {
                cx.bad(
                    "/observation",
                    "The missing_cells regime needs a non-empty `cells` array such as [{\"X\": 1, \"Y\": 0, \"Z\": 1}].",
                );
                None
            };
            (
                Regime::MissingCells,
                m.map(|m| vec![full(Assignment::new(), m)])
                    .unwrap_or_default(),
                &["cells", "arms"],
            )
        }
        "experimental" => {
            if !fields.contains_key("arms") {
                cx.bad(
                    "/observation",
                    "The experimental regime needs a non-empty `arms` array such as [{\"do\": {\"X\": 1}, \"observe\": [\"Y\"]}].",
                );
            }
            (Regime::Experimental, Vec::new(), &["arms"])
        }
        other => {
            cx.diags.push(
                Diagnostic::error(
                    codes::UNSUPPORTED_REGIME,
                    format!(
                        "Observation regime '{other}' is not implemented (supported: joint, selection, marginal, missing_cells, experimental)."
                    ),
                )
                .at("/observation/regime"),
            );
            return Observation::joint(n);
        }
    };
    let what = format!("The {} observation regime", obs.regime);
    cx.unknown_fields(fields, allowed, "/observation", &what);
    let arms = if fields.contains_key("arms") {
        cx.arms(fields.get("arms"), "/observation/arms")
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let out = Observation {
        regime,
        tables,
        arms,
    };
    if out.needs_format_1_1() && minor == Some(0) {
        cx.diags.push(
            Diagnostic::error(
                codes::OBSERVATION_NEEDS_1_1,
                format!(
                    "{} needs .cobound format 1.1 (the regimes marginal, missing_cells and experimental and the `arms` field were added in 1.1.0); set \"schema_version\": \"1.1.0\".",
                    if out.arms.is_empty() {
                        format!("The {} regime", regime.as_str())
                    } else {
                        "An experimental arm".to_string()
                    }
                ),
            )
            .at("/schema_version"),
        );
    }
    if cx.diags.len() > n_before {
        return Observation::joint(n);
    }
    out
}
