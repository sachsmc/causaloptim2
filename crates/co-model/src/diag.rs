//! Structured diagnostics: model validation errors and condition explanations.
//!
//! The JSON shape is the diagnostic object of `spec/api.md` ("Envelope"): `code`, `severity`,
//! `message`, `span`, `path`, `fix`, `theorem`. co-model adds the offending elements (`nodes`,
//! `edges`, `latent_sets`) for highlighting in the graph editor, and the machine-readable
//! `fixes` (each with a human-readable `description`; `fix` is the first description).

use serde::Serialize;

/// Diagnostic codes of co-model (`M###`, spec/api.md). Query codes (`Q###`) belong to co-query.
pub mod codes {
    /// The document is not valid JSON or does not match the `.cobound` schema shape.
    pub const INVALID_DOCUMENT: &str = "M001";
    /// Unsupported `schema_version` (newer minor or other major version).
    pub const SCHEMA_VERSION: &str = "M002";
    /// Two variables share a name.
    pub const DUPLICATE_VARIABLE: &str = "M010";
    /// A name violates the name rule `[A-Za-z][A-Za-z0-9]*`, is longer than 64 or is reserved.
    pub const INVALID_NAME: &str = "M011";
    /// A variable has fewer than two levels.
    pub const TOO_FEW_LEVELS: &str = "M012";
    /// `labels` does not have one entry per level.
    pub const LABEL_COUNT: &str = "M013";
    /// An edge names an undeclared variable.
    pub const UNKNOWN_EDGE_ENDPOINT: &str = "M020";
    /// An edge from a variable to itself.
    pub const SELF_LOOP: &str = "M021";
    /// The same edge is listed twice.
    pub const DUPLICATE_EDGE: &str = "M022";
    /// The directed graph has a cycle.
    pub const CYCLE: &str = "M023";
    /// A latent-set member is undeclared.
    pub const UNKNOWN_LATENT_MEMBER: &str = "M030";
    /// A latent set has fewer than two distinct members, or repeats a member.
    pub const BAD_LATENT_SET: &str = "M031";
    /// A monotone edge names an undeclared variable, is not listed in `edges`, or is repeated.
    pub const BAD_MONOTONE_EDGE: &str = "M040";
    /// `sides` names an undeclared variable.
    pub const UNKNOWN_SIDE_VARIABLE: &str = "M050";
    /// `sides.left` and `sides.right` do not partition the variables.
    pub const SIDES_NOT_PARTITION: &str = "M051";
    /// Malformed `observation` object for its regime.
    pub const BAD_OBSERVATION: &str = "M060";
    /// The observation regime is not implemented by this engine.
    pub const UNSUPPORTED_REGIME: &str = "M061";
    /// The observation regime names an undeclared variable or an out-of-range level (selection
    /// condition, table, missing cell or experimental arm).
    pub const BAD_OBSERVATION_REFERENCE: &str = "M062";
    /// Former name of [`BAD_OBSERVATION_REFERENCE`] (schema 1.0: selection conditions only).
    pub const BAD_SELECTION_CONDITION: &str = BAD_OBSERVATION_REFERENCE;
    /// The observation regime uses a feature of `.cobound` 1.1 (the regimes `marginal`,
    /// `missing_cells`, `experimental` or the `arms` field) in a file declaring 1.0.
    pub const OBSERVATION_NEEDS_1_1: &str = "M063";
    /// Parameter name problems: duplicate, invalid, or clashing with a variable.
    pub const BAD_PARAMETER_NAME: &str = "M070";
    /// A parameter value is not a reduced rational (or is too large to check).
    pub const BAD_RATIONAL: &str = "M071";
    /// A parameter violates `lower <= default <= upper`.
    pub const PARAMETER_ORDER: &str = "M072";
    /// A variable name passed to the side-assignment API is undeclared.
    pub const UNKNOWN_VARIABLE: &str = "M080";
    /// Condition 1: an edge goes from the right (outcome) side to the left (conditioning) side.
    pub const CONDITION_1: &str = "M101";
    /// Condition 2: a latent set has members on both sides.
    pub const CONDITION_2: &str = "M102";
    /// Condition 5: a query outcome variable is on the left side.
    pub const OUTCOME_ON_LEFT: &str = "M103";
    /// No outcome variables are known, so the automatic side assignment is undetermined.
    pub const NO_OUTCOMES: &str = "M104";
    /// Condition 4 imposed: the engine adds right-side confounding the drawn model does not
    /// assert (Corollary 2: valid, sharpness not guaranteed).
    pub const R_CONFOUNDING_ADDED: &str = "M110";
    /// Condition 3 imposed: the engine adds left-side confounding (does not affect sharpness).
    pub const L_CONFOUNDING_ADDED: &str = "M111";
    /// The `sides` override has a larger right side than the automatic assignment.
    pub const OVERRIDE_LARGER_THAN_AUTO: &str = "M112";
    /// The right side was enlarged beyond the minimal one (e.g. because OnlyR failed).
    pub const RIGHT_SIDE_ENLARGED: &str = "M113";
}

/// Lean theorem names cited by condition explanations (`causaloptim-lean`).
pub mod theorems {
    /// Condition 1: parents of left-side variables are left-side variables.
    pub const CONDITION_1: &str = "CausalOptim.LR.parents_left";
    /// Condition 2: the response-function distribution is a product across the split.
    pub const CONDITION_2: &str = "CausalOptim.LR.obs_spliceDist_eq_mulVec";
    /// Conditions 3-4: every q in the simplex is realisable (the "no other constraints" clause).
    pub const CONDITIONS_3_4: &str = "CausalOptim.LR.condObs_realizable";
    /// Corollary 2: validity of the bounds without Conditions 3-4.
    pub const COROLLARY_2: &str = "CausalOptim.Bound.proposition4_valid";
    /// Condition 5/6 (OnlyR) and Proposition 3.
    pub const PROPOSITION_3: &str = "CausalOptim.Query.AtomicQuery.proposition3";
}

/// Severity of a diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Blocks loading or solving.
    Error,
    /// Solving proceeds, but the user should look.
    Warning,
    /// Informational (e.g. confounding added by Conditions 3-4).
    Info,
}

/// A directed edge by variable names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct EdgeRef {
    /// Tail.
    pub from: String,
    /// Head.
    pub to: String,
}

/// Which side of the partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The conditioning side `W_L`.
    Left,
    /// The outcome side `W_R`.
    Right,
}

/// A machine-readable suggested fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum FixAction {
    /// Move these variables to the right (outcome) side (with a `sides` override, or by
    /// enlarging the right side).
    MoveToRight {
        /// Variables to move (the whole forced closure, sorted by name).
        variables: Vec<String>,
    },
    /// Move these variables to the left (conditioning) side.
    MoveToLeft {
        /// Variables to move (the whole forced closure, sorted by name).
        variables: Vec<String>,
    },
    /// Delete a directed edge from the graph.
    DeleteEdge {
        /// Tail.
        from: String,
        /// Head.
        to: String,
    },
    /// Remove some members from a latent set (deleting the set if fewer than two remain).
    RemoveFromLatentSet {
        /// Index into `latent_sets`.
        latent_set: usize,
        /// Members to remove.
        variables: Vec<String>,
    },
    /// Remove the `sides` override and use the automatic assignment.
    UseAutomaticSides,
}

/// A suggested fix with its human-readable description.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fix {
    /// One sentence, e.g. "Move Z to the outcome side."
    pub description: String,
    /// What to do, for the editor's quick-fix buttons.
    #[serde(flatten)]
    pub action: FixAction,
}

/// One diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// Stable code, see [`codes`].
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// Full explanation in plain English.
    pub message: String,
    /// Always `null` for model diagnostics (spans are for query strings).
    pub span: Option<()>,
    /// JSON pointer into the `.cobound` document, e.g. `/edges/2`.
    pub path: Option<String>,
    /// First fix's description (the `fix` field of the API envelope).
    pub fix: Option<String>,
    /// Lean theorem behind the condition, if any.
    pub theorem: Option<&'static str>,
    /// Offending or relevant variables (for highlighting), sorted by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// Offending edges (for highlighting).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeRef>,
    /// Offending latent sets (indices into `latent_sets`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub latent_sets: Vec<usize>,
    /// Suggested fixes, most natural first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fixes: Vec<Fix>,
}

impl Diagnostic {
    /// A new diagnostic with no path, elements or fixes.
    pub fn new(code: &'static str, severity: Severity, message: impl Into<String>) -> Self {
        Diagnostic {
            code,
            severity,
            message: message.into(),
            span: None,
            path: None,
            fix: None,
            theorem: None,
            nodes: Vec::new(),
            edges: Vec::new(),
            latent_sets: Vec::new(),
            fixes: Vec::new(),
        }
    }

    /// Shorthand for an error.
    pub fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, message)
    }

    /// Set the JSON pointer.
    pub fn at(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Add highlighted nodes (kept sorted and unique).
    pub fn with_nodes<I, S>(mut self, nodes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.nodes.extend(nodes.into_iter().map(Into::into));
        self.nodes.sort();
        self.nodes.dedup();
        self
    }

    /// Add a highlighted edge.
    pub fn with_edge(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.edges.push(EdgeRef {
            from: from.into(),
            to: to.into(),
        });
        self
    }

    /// Add a highlighted latent set.
    pub fn with_latent_set(mut self, index: usize) -> Self {
        self.latent_sets.push(index);
        self
    }

    /// Cite a Lean theorem.
    pub fn with_theorem(mut self, theorem: &'static str) -> Self {
        self.theorem = Some(theorem);
        self
    }

    /// Append a suggested fix; the first one also fills `fix`.
    pub fn with_fix(mut self, description: impl Into<String>, action: FixAction) -> Self {
        let description = description.into();
        if self.fix.is_none() {
            self.fix = Some(description.clone());
        }
        self.fixes.push(Fix {
            description,
            action,
        });
        self
    }

    /// True for [`Severity::Error`].
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ", self.code)?;
        if let Some(p) = &self.path {
            write!(f, "at {p}: ")?;
        }
        write!(f, "{}", self.message)?;
        if let Some(fix) = &self.fix {
            write!(f, " Fix: {fix}")?;
        }
        Ok(())
    }
}

/// A list of diagnostics returned when loading fails (at least one error).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    /// All problems found, errors first.
    pub diagnostics: Vec<Diagnostic>,
}

impl LoadError {
    /// The codes of all diagnostics, in order (handy in tests).
    pub fn codes(&self) -> Vec<&'static str> {
        self.diagnostics.iter().map(|d| d.code).collect()
    }
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "invalid .cobound model ({} problem(s)):",
            self.diagnostics.len()
        )?;
        for d in &self.diagnostics {
            writeln!(f, "  {d}")?;
        }
        Ok(())
    }
}

impl std::error::Error for LoadError {}

/// Join names as "A, B and C".
pub(crate) fn join_names<S: AsRef<str>>(names: &[S]) -> String {
    match names.len() {
        0 => String::new(),
        1 => names[0].as_ref().to_string(),
        n => {
            let head: Vec<&str> = names[..n - 1].iter().map(AsRef::as_ref).collect();
            format!("{} and {}", head.join(", "), names[n - 1].as_ref())
        }
    }
}
