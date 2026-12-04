//! The validated causal model: variables, DAG, latent sets, and graph queries.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use crate::diag::{codes, join_names, Diagnostic, FixAction, LoadError, Severity};
use crate::file::{CoboundFile, Role};

/// Index of a variable in declaration order.
pub type VarId = usize;
/// A set of variables.
pub type VarSet = BTreeSet<VarId>;

/// The newest `.cobound` minor version this reader implements (schema 1.0.x).
pub const SUPPORTED_MINOR: u64 = 0;

/// Reserved words of the query grammar that cannot be names.
pub const RESERVED_WORDS: [&str; 7] = ["p", "ATE", "CDE", "NDE", "NIE", "PNS", "via"];

/// An observed categorical variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// Name.
    pub name: String,
    /// Number of levels (at least 2); levels are `0..levels`.
    pub levels: u32,
    /// Optional display labels.
    pub labels: Option<Vec<String>>,
    /// Optional UI role.
    pub role: Option<Role>,
}

/// A drawn latent set (one unmeasured common cause of its members).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatentSet {
    /// Members (at least two).
    pub members: VarSet,
    /// Optional display name.
    pub name: Option<String>,
}

/// An explicit `sides` override.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidesOverride {
    /// Conditioning side.
    pub left: VarSet,
    /// Outcome side.
    pub right: VarSet,
}

/// Observation regime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observation {
    /// The full joint distribution of all observed variables.
    Joint,
    /// Only units with the given levels of the selection variables are observed
    /// (provisional, card X1).
    Selection {
        /// Variable -> observed level.
        condition: BTreeMap<VarId, u32>,
    },
}

/// A sensitivity parameter (exact rational bounds as `(numerator, denominator)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// Name.
    pub name: String,
    /// Lower bound.
    pub lower: (i128, i128),
    /// Upper bound.
    pub upper: (i128, i128),
    /// Default value (lower if absent).
    pub default: (i128, i128),
}

/// A validated model. Construct with [`Model::from_json_str`], [`Model::from_path`] or
/// [`Model::from_cobound`]; the raw document is kept for lossless saving.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    variables: Vec<Variable>,
    index: HashMap<String, VarId>,
    edges: Vec<(VarId, VarId)>,
    parents: Vec<VarSet>,
    children: Vec<VarSet>,
    latent_sets: Vec<LatentSet>,
    monotone_edges: Vec<(VarId, VarId)>,
    sides: Option<SidesOverride>,
    observation: Observation,
    parameters: Vec<Parameter>,
    document: CoboundFile,
}

/// The name rule of the schema: `[A-Za-z][A-Za-z0-9]*`, at most 64 characters, not reserved.
pub fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    first_ok
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric())
        && !RESERVED_WORDS.contains(&name)
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Parse a canonical reduced rational string (`"0"`, `"-3"`, `"1/10"`). Returns `None` if the
/// string is malformed, not reduced, or does not fit in `i128`.
pub fn parse_rational(s: &str) -> Option<(i128, i128)> {
    fn int_ok(t: &str, allow_neg: bool) -> bool {
        let digits = if allow_neg {
            t.strip_prefix('-').unwrap_or(t)
        } else {
            t
        };
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        digits == "0" && t == "0" || !digits.starts_with('0')
    }
    let (n, d) = match s.split_once('/') {
        Some((n, d)) => (n, Some(d)),
        None => (s, None),
    };
    if !int_ok(n, true) {
        return None;
    }
    let num: i128 = n.parse().ok()?;
    match d {
        None => Some((num, 1)),
        Some(d) => {
            if !int_ok(d, false) || num == 0 {
                return None;
            }
            let den: i128 = d.parse().ok()?;
            if den < 2 || gcd(num, den) != 1 {
                return None;
            }
            Some((num, den))
        }
    }
}

fn rational_le(a: (i128, i128), b: (i128, i128)) -> Option<bool> {
    Some(a.0.checked_mul(b.1)? <= b.0.checked_mul(a.1)?)
}

impl Model {
    /// Parse and validate a `.cobound` JSON string.
    pub fn from_json_str(text: &str) -> Result<Model, LoadError> {
        let doc: CoboundFile = serde_json::from_str(text).map_err(|e| LoadError {
            diagnostics: vec![Diagnostic::error(
                codes::INVALID_DOCUMENT,
                format!("not a valid .cobound document: {e}"),
            )],
        })?;
        Model::from_cobound(doc)
    }

    /// Parse and validate a JSON value.
    pub fn from_json_value(value: Value) -> Result<Model, LoadError> {
        let doc: CoboundFile = serde_json::from_value(value).map_err(|e| LoadError {
            diagnostics: vec![Diagnostic::error(
                codes::INVALID_DOCUMENT,
                format!("not a valid .cobound document: {e}"),
            )],
        })?;
        Model::from_cobound(doc)
    }

    /// Read, parse and validate a `.cobound` file.
    pub fn from_path(path: impl AsRef<std::path::Path>) -> Result<Model, LoadError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|e| LoadError {
            diagnostics: vec![Diagnostic::error(
                codes::INVALID_DOCUMENT,
                format!("cannot read {}: {e}", path.display()),
            )],
        })?;
        Model::from_json_str(&text)
    }

    /// Validate a parsed document. All problems are collected, not just the first.
    ///
    /// Query and constraint strings are carried along but not parsed here: that is co-query's
    /// job (unknown names and levels inside them are reported by co-query with spans).
    pub fn from_cobound(doc: CoboundFile) -> Result<Model, LoadError> {
        let mut diags: Vec<Diagnostic> = Vec::new();

        check_schema_version(&doc.schema_version, &mut diags);

        // Variables.
        let mut variables = Vec::with_capacity(doc.variables.len());
        let mut index: HashMap<String, VarId> = HashMap::new();
        for (i, v) in doc.variables.iter().enumerate() {
            let path = format!("/variables/{i}");
            if !is_valid_name(&v.name) {
                diags.push(
                    Diagnostic::error(
                        codes::INVALID_NAME,
                        format!(
                            "Variable name '{}' is not allowed: names start with a letter, contain only letters \
                             and digits, have at most 64 characters and are not one of {}.",
                            v.name,
                            RESERVED_WORDS.join(", ")
                        ),
                    )
                    .at(format!("{path}/name"))
                    .with_nodes([v.name.clone()]),
                );
            }
            if index.contains_key(&v.name) {
                diags.push(
                    Diagnostic::error(
                        codes::DUPLICATE_VARIABLE,
                        format!("Variable '{}' is declared more than once.", v.name),
                    )
                    .at(format!("{path}/name"))
                    .with_nodes([v.name.clone()]),
                );
                continue;
            }
            let levels = if v.levels < 2 || v.levels > i64::from(u32::MAX) {
                diags.push(
                    Diagnostic::error(
                        codes::TOO_FEW_LEVELS,
                        format!(
                            "Variable '{}' has {} level(s); every variable needs at least 2 levels (0 and 1).",
                            v.name, v.levels
                        ),
                    )
                    .at(format!("{path}/levels"))
                    .with_nodes([v.name.clone()]),
                );
                2
            } else {
                v.levels as u32
            };
            if let Some(labels) = &v.labels {
                if labels.len() as i64 != v.levels {
                    diags.push(
                        Diagnostic::error(
                            codes::LABEL_COUNT,
                            format!(
                                "Variable '{}' has {} label(s) for {} level(s).",
                                v.name,
                                labels.len(),
                                v.levels
                            ),
                        )
                        .at(format!("{path}/labels"))
                        .with_nodes([v.name.clone()]),
                    );
                }
            }
            index.insert(v.name.clone(), variables.len());
            variables.push(Variable {
                name: v.name.clone(),
                levels,
                labels: v.labels.clone(),
                role: v.role,
            });
        }
        let n = variables.len();
        let unknown = |name: &str| !index.contains_key(name);

        // Edges.
        let mut edges: Vec<(VarId, VarId)> = Vec::new();
        let mut edge_pos: HashMap<(VarId, VarId), usize> = HashMap::new();
        for (i, e) in doc.edges.iter().enumerate() {
            let path = format!("/edges/{i}");
            let missing: Vec<&str> = [e.from.as_str(), e.to.as_str()]
                .into_iter()
                .filter(|s| unknown(s))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            if !missing.is_empty() {
                diags.push(
                    Diagnostic::error(
                        codes::UNKNOWN_EDGE_ENDPOINT,
                        format!(
                            "Edge {} → {} refers to undeclared variable(s) {}.",
                            e.from,
                            e.to,
                            join_names(&missing)
                        ),
                    )
                    .at(path)
                    .with_edge(e.from.clone(), e.to.clone()),
                );
                continue;
            }
            let (a, b) = (index[&e.from], index[&e.to]);
            if a == b {
                diags.push(
                    Diagnostic::error(
                        codes::SELF_LOOP,
                        format!("Edge {} → {} is a self-loop.", e.from, e.to),
                    )
                    .at(path)
                    .with_nodes([e.from.clone()])
                    .with_edge(e.from.clone(), e.to.clone())
                    .with_fix(
                        format!("Delete edge {} → {}.", e.from, e.to),
                        FixAction::DeleteEdge {
                            from: e.from.clone(),
                            to: e.to.clone(),
                        },
                    ),
                );
                continue;
            }
            if let Some(first) = edge_pos.get(&(a, b)) {
                diags.push(
                    Diagnostic::error(
                        codes::DUPLICATE_EDGE,
                        format!(
                            "Edge {} → {} is listed twice (also at /edges/{first}).",
                            e.from, e.to
                        ),
                    )
                    .at(path)
                    .with_edge(e.from.clone(), e.to.clone()),
                );
                continue;
            }
            edge_pos.insert((a, b), i);
            edges.push((a, b));
        }
        let mut parents = vec![VarSet::new(); n];
        let mut children = vec![VarSet::new(); n];
        for &(a, b) in &edges {
            parents[b].insert(a);
            children[a].insert(b);
        }
        if let Some(cycle) = find_cycle(&children) {
            let names: Vec<&str> = cycle.iter().map(|&v| variables[v].name.as_str()).collect();
            let mut text = names.join(" → ");
            text.push_str(" → ");
            text.push_str(names[0]);
            let mut d = Diagnostic::error(
                codes::CYCLE,
                format!("The directed graph has a cycle: {text}. A causal model must be acyclic."),
            )
            .with_nodes(names.iter().map(|s| s.to_string()));
            for k in 0..cycle.len() {
                let (a, b) = (cycle[k], cycle[(k + 1) % cycle.len()]);
                d = d.with_edge(variables[a].name.clone(), variables[b].name.clone());
            }
            for k in 0..cycle.len() {
                let (a, b) = (cycle[k], cycle[(k + 1) % cycle.len()]);
                let (fa, fb) = (variables[a].name.clone(), variables[b].name.clone());
                d = d.with_fix(
                    format!("Delete edge {fa} → {fb}."),
                    FixAction::DeleteEdge { from: fa, to: fb },
                );
            }
            if let Some(&pos) = edge_pos.get(&(cycle[cycle.len() - 1], cycle[0])) {
                d = d.at(format!("/edges/{pos}"));
            }
            diags.push(d);
        }

        // Latent sets.
        let mut latent_sets = Vec::new();
        for (i, ls) in doc.latent_sets.iter().enumerate() {
            let path = format!("/latent_sets/{i}");
            let missing: Vec<&str> = ls
                .members
                .iter()
                .map(String::as_str)
                .filter(|s| unknown(s))
                .collect();
            if !missing.is_empty() {
                diags.push(
                    Diagnostic::error(
                        codes::UNKNOWN_LATENT_MEMBER,
                        format!(
                            "Latent set {} has undeclared member(s) {}.",
                            i,
                            join_names(&missing)
                        ),
                    )
                    .at(format!("{path}/members"))
                    .with_latent_set(i),
                );
                continue;
            }
            let members: VarSet = ls.members.iter().map(|m| index[m]).collect();
            if members.len() != ls.members.len() || members.len() < 2 {
                diags.push(
                    Diagnostic::error(
                        codes::BAD_LATENT_SET,
                        format!(
                            "Latent set {} must list at least two distinct variables (a latent with one child is \
                             just that variable's own error term).",
                            i
                        ),
                    )
                    .at(format!("{path}/members"))
                    .with_latent_set(i)
                    .with_nodes(ls.members.iter().cloned()),
                );
                continue;
            }
            latent_sets.push(LatentSet {
                members,
                name: ls.name.clone(),
            });
        }

        // Monotone edges.
        let mut monotone_edges = Vec::new();
        let mut mono_seen = BTreeSet::new();
        for (i, e) in doc.monotone_edges.iter().enumerate() {
            let path = format!("/monotone_edges/{i}");
            let ok = !unknown(&e.from) && !unknown(&e.to);
            let pair = if ok {
                Some((index[&e.from], index[&e.to]))
            } else {
                None
            };
            match pair {
                Some(p) if edge_pos.contains_key(&p) => {
                    if !mono_seen.insert(p) {
                        diags.push(
                            Diagnostic::error(
                                codes::BAD_MONOTONE_EDGE,
                                format!("Monotone edge {} → {} is listed twice.", e.from, e.to),
                            )
                            .at(path),
                        );
                    } else {
                        monotone_edges.push(p);
                    }
                }
                _ => diags.push(
                    Diagnostic::error(
                        codes::BAD_MONOTONE_EDGE,
                        format!(
                            "Monotone edge {} → {} is not an edge of the graph; every monotone edge must also \
                             be listed in `edges`.",
                            e.from, e.to
                        ),
                    )
                    .at(path)
                    .with_edge(e.from.clone(), e.to.clone()),
                ),
            }
        }

        // Sides override.
        let mut sides = None;
        if let Some(s) = &doc.sides {
            let mut bad = false;
            for (key, list) in [("left", &s.left), ("right", &s.right)] {
                for (j, name) in list.iter().enumerate() {
                    if unknown(name) {
                        bad = true;
                        diags.push(
                            Diagnostic::error(
                                codes::UNKNOWN_SIDE_VARIABLE,
                                format!("sides.{key} names undeclared variable '{name}'."),
                            )
                            .at(format!("/sides/{key}/{j}")),
                        );
                    }
                }
            }
            if !bad {
                let left: VarSet = s.left.iter().map(|m| index[m]).collect();
                let right: VarSet = s.right.iter().map(|m| index[m]).collect();
                let both: Vec<String> = left
                    .intersection(&right)
                    .map(|&v| variables[v].name.clone())
                    .collect();
                let neither: Vec<String> = (0..n)
                    .filter(|v| !left.contains(v) && !right.contains(v))
                    .map(|v| variables[v].name.clone())
                    .collect();
                let dup = left.len() != s.left.len() || right.len() != s.right.len();
                if !both.is_empty() || !neither.is_empty() || dup {
                    let mut msg =
                        String::from("sides.left and sides.right must partition the variables:");
                    if !both.is_empty() {
                        msg.push_str(&format!(" {} on both sides;", join_names(&both)));
                    }
                    if !neither.is_empty() {
                        msg.push_str(&format!(" {} on neither side;", join_names(&neither)));
                    }
                    if dup {
                        msg.push_str(" a name is repeated;");
                    }
                    msg.pop();
                    msg.push('.');
                    diags.push(
                        Diagnostic::error(codes::SIDES_NOT_PARTITION, msg)
                            .at("/sides")
                            .with_nodes(both.into_iter().chain(neither))
                            .with_fix(
                                "Remove the sides override and use the automatic assignment.",
                                FixAction::UseAutomaticSides,
                            ),
                    );
                } else {
                    sides = Some(SidesOverride { left, right });
                }
            }
        }

        // Observation regime.
        let observation = check_observation(&doc, &index, &variables, &mut diags);

        // Parameters.
        let parameters = check_parameters(&doc, &index, &mut diags);

        diags.sort_by_key(|d| d.severity);
        if diags.iter().any(Diagnostic::is_error) {
            return Err(LoadError { diagnostics: diags });
        }
        Ok(Model {
            variables,
            index,
            edges,
            parents,
            children,
            latent_sets,
            monotone_edges,
            sides,
            observation,
            parameters,
            document: doc,
        })
    }

    /// The raw document (with metadata, layout and extensions preserved).
    pub fn document(&self) -> &CoboundFile {
        &self.document
    }

    /// Serialize the document back to pretty JSON.
    pub fn to_json_string(&self) -> String {
        serde_json::to_string_pretty(&self.document).expect("a CoboundFile always serializes")
    }

    /// Number of variables.
    pub fn n_vars(&self) -> usize {
        self.variables.len()
    }

    /// All variables in declaration order.
    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    /// The variable with this id.
    pub fn var(&self, v: VarId) -> &Variable {
        &self.variables[v]
    }

    /// Name of a variable.
    pub fn name(&self, v: VarId) -> &str {
        &self.variables[v].name
    }

    /// Id of a variable name.
    pub fn id(&self, name: &str) -> Option<VarId> {
        self.index.get(name).copied()
    }

    /// Resolve names to a set; unknown names give an [`codes::UNKNOWN_VARIABLE`] diagnostic.
    pub fn var_set<S: AsRef<str>>(&self, names: &[S]) -> Result<VarSet, Box<Diagnostic>> {
        let mut set = VarSet::new();
        let mut missing = Vec::new();
        for n in names {
            match self.id(n.as_ref()) {
                Some(v) => {
                    set.insert(v);
                }
                None => missing.push(n.as_ref().to_string()),
            }
        }
        if missing.is_empty() {
            Ok(set)
        } else {
            Err(Box::new(
                Diagnostic::error(
                    codes::UNKNOWN_VARIABLE,
                    format!("Unknown variable(s) {}.", join_names(&missing)),
                )
                .with_nodes(missing),
            ))
        }
    }

    /// Names of a set, sorted by name (ASCII), the canonical order of the spec.
    pub fn names(&self, set: &VarSet) -> Vec<String> {
        let mut v: Vec<String> = set
            .iter()
            .map(|&i| self.variables[i].name.clone())
            .collect();
        v.sort();
        v
    }

    /// Variables with role `outcome` (a hint for a default query).
    pub fn role_outcomes(&self) -> VarSet {
        (0..self.n_vars())
            .filter(|&v| self.variables[v].role == Some(Role::Outcome))
            .collect()
    }

    /// All variables.
    pub fn all_vars(&self) -> VarSet {
        (0..self.n_vars()).collect()
    }

    /// Directed edges (validated, deduplicated, in declaration order).
    pub fn edges(&self) -> &[(VarId, VarId)] {
        &self.edges
    }

    /// Parents of `v`.
    pub fn parents(&self, v: VarId) -> &VarSet {
        &self.parents[v]
    }

    /// Children of `v`.
    pub fn children(&self, v: VarId) -> &VarSet {
        &self.children[v]
    }

    /// Drawn latent sets.
    pub fn latent_sets(&self) -> &[LatentSet] {
        &self.latent_sets
    }

    /// Monotone edges.
    pub fn monotone_edges(&self) -> &[(VarId, VarId)] {
        &self.monotone_edges
    }

    /// The explicit `sides` override, if any.
    pub fn sides_override(&self) -> Option<&SidesOverride> {
        self.sides.as_ref()
    }

    /// Observation regime.
    pub fn observation(&self) -> &Observation {
        &self.observation
    }

    /// Sensitivity parameters.
    pub fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }

    /// The query string, if any (unparsed).
    pub fn query(&self) -> Option<&str> {
        self.document.query.as_deref()
    }

    /// The constraint strings (unparsed).
    pub fn constraints(&self) -> &[String] {
        &self.document.constraints
    }

    /// `set` together with all its descendants.
    pub fn descendants(&self, set: &VarSet) -> VarSet {
        let mut out = set.clone();
        let mut stack: Vec<VarId> = set.iter().copied().collect();
        while let Some(v) = stack.pop() {
            for &c in &self.children[v] {
                if out.insert(c) {
                    stack.push(c);
                }
            }
        }
        out
    }

    /// `set` together with all its ancestors.
    pub fn ancestors(&self, set: &VarSet) -> VarSet {
        let mut out = set.clone();
        let mut stack: Vec<VarId> = set.iter().copied().collect();
        while let Some(v) = stack.pop() {
            for &p in &self.parents[v] {
                if out.insert(p) {
                    stack.push(p);
                }
            }
        }
        out
    }

    /// Confounding districts: the connected components of "shares a latent set" (each variable
    /// is in exactly one district; unconfounded variables are singletons). Sorted by smallest id.
    pub fn districts(&self) -> Vec<VarSet> {
        let n = self.n_vars();
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for ls in &self.latent_sets {
            let mut it = ls.members.iter();
            if let Some(&first) = it.next() {
                for &m in it {
                    let (a, b) = (find(&mut parent, first), find(&mut parent, m));
                    if a != b {
                        parent[a.max(b)] = a.min(b);
                    }
                }
            }
        }
        let mut groups: BTreeMap<usize, VarSet> = BTreeMap::new();
        for v in 0..n {
            let r = find(&mut parent, v);
            groups.entry(r).or_default().insert(v);
        }
        let mut out: Vec<VarSet> = groups.into_values().collect();
        out.sort_by_key(|s| *s.iter().next().expect("districts are non-empty"));
        out
    }

    /// The district containing `v`.
    pub fn district_of(&self, v: VarId) -> VarSet {
        self.districts()
            .into_iter()
            .find(|d| d.contains(&v))
            .expect("every variable has a district")
    }

    /// A topological order (parents before children; ties by declaration order).
    pub fn topological_order(&self) -> Vec<VarId> {
        let n = self.n_vars();
        let mut indeg: Vec<usize> = (0..n).map(|v| self.parents[v].len()).collect();
        let mut ready: BTreeSet<VarId> = (0..n).filter(|&v| indeg[v] == 0).collect();
        let mut out = Vec::with_capacity(n);
        while let Some(v) = ready.pop_first() {
            out.push(v);
            for &c in &self.children[v] {
                indeg[c] -= 1;
                if indeg[c] == 0 {
                    ready.insert(c);
                }
            }
        }
        out
    }
}

fn check_schema_version(version: &str, diags: &mut Vec<Diagnostic>) {
    let parts: Vec<&str> = version.split('.').collect();
    let nums: Option<Vec<u64>> = if parts.len() == 3 {
        parts
            .iter()
            .map(|p| {
                if p.is_empty() || (p.len() > 1 && p.starts_with('0')) {
                    None
                } else {
                    p.parse().ok()
                }
            })
            .collect()
    } else {
        None
    };
    let msg = match nums.as_deref() {
        Some([1, m, _]) if m.cmp(&SUPPORTED_MINOR) != std::cmp::Ordering::Greater => return,
        Some([1, _, _]) => format!(
            "This file uses .cobound format {version}, which is newer than the 1.{SUPPORTED_MINOR} format this \
             version reads. Upgrade causaloptim2."
        ),
        Some(_) => format!("Unsupported .cobound major version {version}; this version reads format 1.x."),
        None => format!("schema_version '{version}' is not of the form 1.m.p."),
    };
    diags.push(Diagnostic::error(codes::SCHEMA_VERSION, msg).at("/schema_version"));
}

fn check_observation(
    doc: &CoboundFile,
    index: &HashMap<String, VarId>,
    variables: &[Variable],
    diags: &mut Vec<Diagnostic>,
) -> Observation {
    let Some(obs) = &doc.observation else {
        return Observation::Joint;
    };
    match obs.regime.as_str() {
        "joint" => {
            if let Some(k) = obs.fields.keys().next() {
                diags.push(
                    Diagnostic::error(
                        codes::BAD_OBSERVATION,
                        format!("The joint observation regime has no field '{k}'."),
                    )
                    .at(format!("/observation/{k}")),
                );
            }
            Observation::Joint
        }
        "selection" => {
            for k in obs.fields.keys().filter(|k| k.as_str() != "condition") {
                diags.push(
                    Diagnostic::error(
                        codes::BAD_OBSERVATION,
                        format!("The selection observation regime has no field '{k}'."),
                    )
                    .at(format!("/observation/{k}")),
                );
            }
            let mut condition = BTreeMap::new();
            match obs.fields.get("condition") {
                Some(Value::Object(map)) if !map.is_empty() => {
                    for (var, lv) in map {
                        let path = format!("/observation/condition/{var}");
                        let Some(&v) = index.get(var) else {
                            diags.push(
                                Diagnostic::error(
                                    codes::BAD_SELECTION_CONDITION,
                                    format!("Selection condition names undeclared variable '{var}'."),
                                )
                                .at(path),
                            );
                            continue;
                        };
                        match lv.as_u64() {
                            Some(l) if l < u64::from(variables[v].levels) => {
                                condition.insert(v, l as u32);
                            }
                            _ => diags.push(
                                Diagnostic::error(
                                    codes::BAD_SELECTION_CONDITION,
                                    format!(
                                        "Selection condition {var} = {lv} is not a level of {var} (0 to {}).",
                                        variables[v].levels - 1
                                    ),
                                )
                                .at(path)
                                .with_nodes([var.clone()]),
                            ),
                        }
                    }
                }
                _ => diags.push(
                    Diagnostic::error(
                        codes::BAD_OBSERVATION,
                        "The selection regime needs a non-empty `condition` object such as {\"S\": 1}.",
                    )
                    .at("/observation"),
                ),
            }
            Observation::Selection { condition }
        }
        other => {
            diags.push(
                Diagnostic::error(
                    codes::UNSUPPORTED_REGIME,
                    format!("Observation regime '{other}' is not implemented (supported: joint, selection)."),
                )
                .at("/observation/regime"),
            );
            Observation::Joint
        }
    }
}

fn check_parameters(
    doc: &CoboundFile,
    index: &HashMap<String, VarId>,
    diags: &mut Vec<Diagnostic>,
) -> Vec<Parameter> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (i, p) in doc.parameters.iter().enumerate() {
        let path = format!("/parameters/{i}");
        if !is_valid_name(&p.name) {
            diags.push(
                Diagnostic::error(
                    codes::BAD_PARAMETER_NAME,
                    format!("Parameter name '{}' is not allowed.", p.name),
                )
                .at(format!("{path}/name")),
            );
        }
        if index.contains_key(&p.name) {
            diags.push(
                Diagnostic::error(
                    codes::BAD_PARAMETER_NAME,
                    format!("Parameter '{}' has the same name as a variable.", p.name),
                )
                .at(format!("{path}/name")),
            );
        }
        if !seen.insert(p.name.clone()) {
            diags.push(
                Diagnostic::error(
                    codes::BAD_PARAMETER_NAME,
                    format!("Parameter '{}' is declared twice.", p.name),
                )
                .at(format!("{path}/name")),
            );
        }
        let mut vals = Vec::new();
        for (key, s) in [
            ("lower", Some(&p.lower)),
            ("default", p.default.as_ref()),
            ("upper", Some(&p.upper)),
        ] {
            let Some(s) = s else { continue };
            match parse_rational(s) {
                Some(r) => vals.push((key, r)),
                None => diags.push(
                    Diagnostic::error(
                        codes::BAD_RATIONAL,
                        format!(
                            "Parameter '{}': {key} = \"{s}\" is not a reduced rational such as \"1/10\" or \"-2\".",
                            p.name
                        ),
                    )
                    .at(format!("{path}/{key}")),
                ),
            }
        }
        if vals.len() == 2 + usize::from(p.default.is_some()) {
            let ordered = vals
                .windows(2)
                .map(|w| rational_le(w[0].1, w[1].1))
                .collect::<Option<Vec<bool>>>();
            match ordered {
                Some(v) if v.iter().all(|&b| b) => {
                    let get = |k: &str| vals.iter().find(|(kk, _)| *kk == k).map(|x| x.1);
                    out.push(Parameter {
                        name: p.name.clone(),
                        lower: get("lower").expect("present"),
                        upper: get("upper").expect("present"),
                        default: get("default").or(get("lower")).expect("present"),
                    });
                }
                Some(_) => diags.push(
                    Diagnostic::error(
                        codes::PARAMETER_ORDER,
                        format!("Parameter '{}' needs lower <= default <= upper.", p.name),
                    )
                    .at(path),
                ),
                None => diags.push(
                    Diagnostic::new(
                        codes::BAD_RATIONAL,
                        Severity::Error,
                        format!(
                            "Parameter '{}': values too large to compare exactly.",
                            p.name
                        ),
                    )
                    .at(path),
                ),
            }
        }
    }
    out
}

/// Find one directed cycle (as a vertex sequence) if the graph has any.
fn find_cycle(children: &[VarSet]) -> Option<Vec<VarId>> {
    let n = children.len();
    // 0 = unvisited, 1 = on stack, 2 = done
    let mut state = vec![0u8; n];
    let mut stack_path: Vec<VarId> = Vec::new();
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        // iterative DFS with explicit child iterators
        let mut iters: Vec<(VarId, Vec<VarId>, usize)> =
            vec![(start, children[start].iter().copied().collect(), 0)];
        state[start] = 1;
        stack_path.push(start);
        while let Some((v, kids, pos)) = iters.last_mut() {
            if *pos < kids.len() {
                let c = kids[*pos];
                *pos += 1;
                match state[c] {
                    0 => {
                        state[c] = 1;
                        stack_path.push(c);
                        iters.push((c, children[c].iter().copied().collect(), 0));
                    }
                    1 => {
                        let at = stack_path.iter().position(|&x| x == c).expect("on stack");
                        return Some(stack_path[at..].to_vec());
                    }
                    _ => {}
                }
            } else {
                state[*v] = 2;
                stack_path.pop();
                iters.pop();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rationals() {
        assert_eq!(parse_rational("0"), Some((0, 1)));
        assert_eq!(parse_rational("-3"), Some((-3, 1)));
        assert_eq!(parse_rational("1/10"), Some((1, 10)));
        assert_eq!(parse_rational("-7/12"), Some((-7, 12)));
        for bad in [
            "2/4", "1/1", "01", "-0", "0/3", "1/0", "1/01", "", "a", "1.5", "+1", "1/-2",
        ] {
            assert_eq!(parse_rational(bad), None, "{bad}");
        }
    }

    #[test]
    fn names() {
        assert!(is_valid_name("Z1"));
        assert!(!is_valid_name("1Z"));
        assert!(!is_valid_name("Z_1"));
        assert!(!is_valid_name("p"));
        assert!(!is_valid_name("via"));
        assert!(!is_valid_name(&"a".repeat(65)));
    }

    #[test]
    fn cycle_finder() {
        let ch = vec![VarSet::from([1]), VarSet::from([2]), VarSet::from([0])];
        let c = find_cycle(&ch).unwrap();
        assert_eq!(c.len(), 3);
        let dag = vec![VarSet::from([1, 2]), VarSet::from([2]), VarSet::new()];
        assert!(find_cycle(&dag).is_none());
    }
}
