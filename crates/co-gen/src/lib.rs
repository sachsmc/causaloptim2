//! `co-gen`: random bounding problems for differential and property testing (card E6,
//! proposal §4.2).
//!
//! A [`Problem`] is a DAG with 2–6 categorical variables (2–4 levels), an explicit (or
//! automatic) side assignment with latent sets inside each side, a query built from a template
//! (ATE, controlled effects, joint events, nested counterfactuals, sums, factual events) and
//! optional monotonicity restrictions. [`Problem::to_cobound`] writes it as a `.cobound` v1
//! document; `causaloptim2 gen` is the command-line front end.
//!
//! Randomness comes from a [`Source`] of bounded choices:
//!
//! * [`SplitMix64`]: a seeded generator, so `(seed, options)` names a problem reproducibly
//!   ([`from_seed`]; `causaloptim2 gen --seed N`);
//! * [`Tape`]: a fixed list of choices, used by the proptest strategies ([`strategy`], feature
//!   `proptest`). Shrinking the tape (shorter, smaller values) shrinks the problem, because choice
//!   `0` is always the simplest option (fewer variables, binary levels, no edge, no left side, no
//!   restriction).
//!
//! By default the problems stay inside what causaloptim 1.1.0 can express (`compat_1x`): queries
//! use only `p{…}` terms with unit coefficients, restrictions name every parent of the
//! restricted variable, and monotone edges are emitted only where 1.1.0's `edge.monotone`
//! handling is defined (binary tail, single-parent head).
//!
//! ```
//! use co_gen::{from_seed, GenOptions};
//! let p = from_seed(7, &GenOptions::default());
//! assert!(p.n_response_types() <= 4096);
//! let model = p.model().unwrap();
//! assert!(model.query().is_some());
//! ```

use co_model::file::{
    CoboundFile, EdgeSpec, LatentSetSpec, MonotoneEdgeSpec, SidesSpec, VariableSpec,
};
use serde_json::{json, Map, Value};

/// Name of this crate.
pub const CRATE_NAME: &str = "co-gen";

/// Version of the generator algorithm. A `(seed, options)` pair names the same problem for as
/// long as this does not change. Version 3 repairs problems whose sampled levels/sides made
/// the caps infeasible (no edge fits, or the edgeless baseline already exceeded `max_q` /
/// `max_all`) and makes template fallbacks stay inside the requested templates; version 2
/// problems that already satisfied the caps are unchanged.
pub const GENERATOR_VERSION: u32 = 3;

// ------------------------------------------------------------------------------- sources

/// A source of bounded random choices.
pub trait Source {
    /// A choice in `0..n` (`n >= 1`). `0` must be the simplest option at every call site.
    fn below(&mut self, n: u32) -> u32;
}

/// True with probability `num/den`; choice `0` gives `false`.
fn chance(src: &mut dyn Source, num: u32, den: u32) -> bool {
    src.below(den) >= den - num
}

fn pick<T: Copy>(src: &mut dyn Source, v: &[T]) -> T {
    v[src.below(v.len() as u32) as usize]
}

fn shuffle<T>(src: &mut dyn Source, v: &mut [T]) {
    for i in 0..v.len() {
        let j = i + src.below((v.len() - i) as u32) as usize;
        v.swap(i, j);
    }
}

/// SplitMix64 (Steele, Lea & Flood 2014): a small seeded generator.
#[derive(Clone, Debug)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator for `seed`.
    pub fn new(seed: u64) -> SplitMix64 {
        SplitMix64 { state: seed }
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A uniform number in the open interval `(0, 1)`.
    pub fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
}

impl Source for SplitMix64 {
    fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "below(0)");
        (self.next_u64() % n as u64) as u32
    }
}

/// A fixed list of choices (`0` once exhausted); the proptest strategies shrink it.
#[derive(Clone, Debug)]
pub struct Tape {
    data: Vec<u32>,
    pos: usize,
}

impl Tape {
    /// A tape with these choices.
    pub fn new(data: Vec<u32>) -> Tape {
        Tape { data, pos: 0 }
    }
}

impl Source for Tape {
    fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "below(0)");
        let v = self.data.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        v % n
    }
}

// ------------------------------------------------------------------------------- options

/// How the generated `.cobound` assigns sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidesMode {
    /// Write `sides` explicitly (the partition is the generator's; required for comparisons
    /// with causaloptim 1.1.0, which takes the sides as input).
    Explicit,
    /// Omit `sides`: the engine assigns them (and may enlarge the right side).
    Automatic,
}

/// Query templates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Template {
    /// `p{Y(X = a) = y} - p{Y(X = b) = y}`, X any ancestor of Y (path completion applies).
    Ate,
    /// A controlled effect: several arguments set, `p{Y(X = a, M = m) = y} - p{Y(X = b, M = m) = y}`.
    Cde,
    /// One probability `p{Y(X = a) = y}`.
    Single,
    /// A joint event of one outcome under two interventions, `p{Y(X = a) = y1; Y(X = b) = y0}`.
    Pns,
    /// A joint event of two outcomes, `p{Y(X = a) = y; W(X = b) = w}`.
    Joint,
    /// Nested counterfactuals: natural direct effects, `p{Y(X = a, M(X = b)) = y}`, `p{Y(M(X = b)) = y}`.
    Nested,
    /// A sum of two or three probabilities with signs.
    Sum,
    /// Factual events, `p{Y = y}` or `p{Y = y; W = w}`.
    Factual,
}

impl Template {
    /// Every template.
    pub const ALL: [Template; 8] = [
        Template::Ate,
        Template::Cde,
        Template::Single,
        Template::Pns,
        Template::Joint,
        Template::Nested,
        Template::Sum,
        Template::Factual,
    ];

    /// The template's name.
    pub fn name(self) -> &'static str {
        match self {
            Template::Ate => "ate",
            Template::Cde => "cde",
            Template::Single => "single",
            Template::Pns => "pns",
            Template::Joint => "joint",
            Template::Nested => "nested",
            Template::Sum => "sum",
            Template::Factual => "factual",
        }
    }

    /// The template named `s`.
    pub fn from_name(s: &str) -> Option<Template> {
        Template::ALL.into_iter().find(|t| t.name() == s)
    }

    fn weight(self) -> u32 {
        match self {
            Template::Ate => 30,
            Template::Cde => 10,
            Template::Single => 10,
            Template::Pns => 10,
            Template::Joint => 10,
            Template::Nested => 20,
            Template::Sum => 5,
            Template::Factual => 5,
        }
    }
}

/// Generator options.
#[derive(Clone, Debug, PartialEq)]
pub struct GenOptions {
    /// Minimum number of variables (at least 2).
    pub min_vars: usize,
    /// Maximum number of variables (at most 16).
    pub max_vars: usize,
    /// Maximum number of levels of a variable (2–4 in the differential run).
    pub max_levels: u32,
    /// Maximum |q|: right-side response types before restrictions, Π c_j^(Π c_pa(j)).
    pub max_q: u128,
    /// Maximum |p|: product of all levels (observable cells).
    pub max_p: u128,
    /// With `compat_1x`: maximum product over **all** variables of their numbers of response
    /// functions (causaloptim 1.1.0 enumerates the conditioning side's response functions too,
    /// so this bounds its run time).
    pub max_all: u128,
    /// Explicit or automatic sides.
    pub sides: SidesMode,
    /// Generate monotonicity restrictions (in about 30% of the problems).
    pub monotonicity: bool,
    /// Templates to draw the query from (weighted; empty means all).
    pub templates: Vec<Template>,
    /// Stay inside what causaloptim 1.1.0 can express (see the crate documentation).
    pub compat_1x: bool,
}

impl Default for GenOptions {
    fn default() -> Self {
        GenOptions {
            min_vars: 2,
            max_vars: 6,
            max_levels: 4,
            max_q: 4096,
            max_p: 256,
            max_all: 16384,
            sides: SidesMode::Explicit,
            monotonicity: true,
            templates: Template::ALL.to_vec(),
            compat_1x: true,
        }
    }
}

/// Variable names (no `T`/`F`, which are `TRUE`/`FALSE` in R, and no `U*`, which 1.x reserves
/// for latent nodes).
const NAMES: [&str; 16] = [
    "A", "B", "G", "H", "K", "L", "M", "N", "W", "X", "Y", "Z", "M1", "M2", "Z1", "Z2",
];

// ------------------------------------------------------------------------------- problem

/// A generated bounding problem. Variables are in a topological order (every parent precedes
/// its children), and the left side is a prefix of that order, so no edge goes from the right
/// side to the left side.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// Variable names.
    pub names: Vec<String>,
    /// Number of levels of each variable.
    pub levels: Vec<u32>,
    /// Parents of each variable (indices, ascending).
    pub parents: Vec<Vec<usize>>,
    /// `left[v]`: v is on the conditioning side.
    pub left: Vec<bool>,
    /// Latent sets (each inside one side, at least two members).
    pub latent_sets: Vec<Vec<usize>>,
    /// Monotone edges `(from, to)`.
    pub monotone_edges: Vec<(usize, usize)>,
    /// Response-type restrictions (constraint strings).
    pub constraints: Vec<String>,
    /// The query.
    pub query: String,
    /// The template the query came from.
    pub template: Template,
    /// Whether `sides` is written explicitly.
    pub explicit_sides: bool,
}

fn n_q_of(levels: &[u32], parents: &[Vec<usize>], left: &[bool]) -> u128 {
    n_functions(levels, parents, |v| !left[v])
}

/// Π over the variables `keep` of the number of response functions c_j^(Π c_pa(j)).
fn n_functions(levels: &[u32], parents: &[Vec<usize>], keep: impl Fn(usize) -> bool) -> u128 {
    let mut total: u128 = 1;
    for v in 0..levels.len() {
        if !keep(v) {
            continue;
        }
        let mut configs: u32 = 1;
        for &p in &parents[v] {
            configs = match configs.checked_mul(levels[p]) {
                Some(c) => c,
                None => return u128::MAX,
            };
        }
        let f = match (levels[v] as u128).checked_pow(configs) {
            Some(f) => f,
            None => return u128::MAX,
        };
        total = match total.checked_mul(f) {
            Some(t) => t,
            None => return u128::MAX,
        };
    }
    total
}

impl Problem {
    /// Number of variables.
    pub fn n(&self) -> usize {
        self.names.len()
    }

    /// |q| before restrictions: Π over right-side variables of c_j^(Π c_pa(j)).
    pub fn n_response_types(&self) -> u128 {
        n_q_of(&self.levels, &self.parents, &self.left)
    }

    /// |p|: the product of all levels.
    pub fn n_observables(&self) -> u128 {
        self.levels.iter().map(|&l| l as u128).product()
    }

    /// Number of edges.
    pub fn n_edges(&self) -> usize {
        self.parents.iter().map(Vec::len).sum()
    }

    fn sorted_names(&self, it: impl Iterator<Item = usize>) -> Vec<String> {
        let mut v: Vec<String> = it.map(|i| self.names[i].clone()).collect();
        v.sort();
        v
    }

    /// The left-side variable names (sorted).
    pub fn left_names(&self) -> Vec<String> {
        self.sorted_names((0..self.n()).filter(|&v| self.left[v]))
    }

    /// The right-side variable names (sorted).
    pub fn right_names(&self) -> Vec<String> {
        self.sorted_names((0..self.n()).filter(|&v| !self.left[v]))
    }

    /// The problem as a `.cobound` v1 document. `generator` is recorded in
    /// `metadata.generator` (e.g. the seed).
    pub fn to_cobound(&self, title: &str, generator: Value) -> CoboundFile {
        let mut edges: Vec<EdgeSpec> = Vec::new();
        for (v, ps) in self.parents.iter().enumerate() {
            for &p in ps {
                edges.push(EdgeSpec {
                    from: self.names[p].clone(),
                    to: self.names[v].clone(),
                });
            }
        }
        edges.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
        let mut mono: Vec<MonotoneEdgeSpec> = self
            .monotone_edges
            .iter()
            .map(|&(f, t)| MonotoneEdgeSpec {
                from: self.names[f].clone(),
                to: self.names[t].clone(),
                direction: None,
            })
            .collect();
        mono.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
        let mut latent: Vec<LatentSetSpec> = self
            .latent_sets
            .iter()
            .map(|s| LatentSetSpec {
                members: self.sorted_names(s.iter().copied()),
                name: None,
                description: None,
            })
            .collect();
        latent.sort_by(|a, b| a.members.cmp(&b.members));
        for (i, l) in latent.iter_mut().enumerate() {
            l.name = Some(format!("U{}", i + 1));
        }
        let mut meta = Map::new();
        meta.insert("title".into(), json!(title));
        meta.insert(
            "description".into(),
            json!(format!(
                "Random problem from co-gen (card E6): {} variables, {} edges, |q| = {} before restrictions, |p| = {}, query template '{}'.",
                self.n(),
                self.n_edges(),
                self.n_response_types(),
                self.n_observables(),
                self.template.name()
            )),
        );
        meta.insert("generator".into(), generator);
        CoboundFile {
            schema: None,
            schema_version: "1.0.0".into(),
            metadata: Some(meta),
            variables: self
                .names
                .iter()
                .zip(&self.levels)
                .map(|(n, &l)| VariableSpec {
                    name: n.clone(),
                    levels: l as i64,
                    labels: None,
                    description: None,
                    role: None,
                })
                .collect(),
            edges,
            latent_sets: latent,
            sides: self.explicit_sides.then(|| SidesSpec {
                left: self.left_names(),
                right: self.right_names(),
            }),
            monotone_edges: mono,
            observation: None,
            constraints: self.constraints.clone(),
            query: Some(self.query.clone()),
            parameters: Vec::new(),
            layout: None,
            extensions: None,
        }
    }

    /// Pretty JSON of [`Problem::to_cobound`] with a trailing newline.
    pub fn to_json_string(&self, title: &str, generator: Value) -> String {
        let mut s = serde_json::to_string_pretty(&self.to_cobound(title, generator))
            .expect("a .cobound document serializes");
        s.push('\n');
        s
    }

    /// The validated model.
    pub fn model(&self) -> Result<co_model::Model, co_model::LoadError> {
        co_model::Model::from_cobound(self.to_cobound("co-gen problem", Value::Null))
    }

    fn ancestors(&self, v: usize) -> Vec<usize> {
        let mut seen = vec![false; self.n()];
        let mut stack = self.parents[v].clone();
        while let Some(u) = stack.pop() {
            if !seen[u] {
                seen[u] = true;
                stack.extend(self.parents[u].iter().copied());
            }
        }
        (0..self.n()).filter(|&u| seen[u]).collect()
    }
}

/// Generate a problem from the choices of `src`.
pub fn generate(src: &mut dyn Source, o: &GenOptions) -> Problem {
    // A binary variable contributes at least two observable cells; cap the variable
    // count before sampling levels so max_p remains a genuine bound.
    let max_cells = o.max_p.max(4);
    let feasible_vars = (127 - max_cells.leading_zeros()) as usize;
    let max_vars = o.max_vars.clamp(2, NAMES.len()).min(feasible_vars);
    let min_vars = o.min_vars.clamp(2, max_vars);
    let max_levels = o.max_levels.max(2);
    let mut n = min_vars + src.below((max_vars - min_vars + 1) as u32) as usize;

    // names: a random selection, in a random order
    let mut pool: Vec<&str> = NAMES.to_vec();
    shuffle(src, &mut pool);
    let mut names: Vec<String> = pool[..n].iter().map(|s| s.to_string()).collect();

    // levels: mostly binary
    let mut levels: Vec<u32> = (0..n)
        .map(|_| match src.below(10) {
            0..=6 => 2,
            7 | 8 => 3,
            _ => 4,
        })
        .map(|l: u32| l.min(max_levels))
        .collect();
    while levels.iter().map(|&l| l as u128).product::<u128>() > o.max_p.max(4) {
        let (i, _) = levels
            .iter()
            .enumerate()
            .max_by_key(|(_, &l)| l)
            .expect("variables");
        if levels[i] == 2 {
            break;
        }
        levels[i] -= 1;
    }

    // sides: the left side is a prefix of the topological order
    let mut k_left = src.below(n as u32) as usize;
    let mut left: Vec<bool> = (0..n).map(|v| v < k_left).collect();

    // Repair the sampled levels/sides when they make the caps infeasible. The edgeless
    // baseline can already exceed max_q / max_all (e.g. max_q = 64 with a right-side level
    // product of 72), and a sampled level pattern can make every single edge exceed a cap
    // (e.g. two 4-level variables with max_q = 64: the only edge needs 256 response types),
    // in which case the old code silently emitted an edgeless or over-cap problem. Downgrade
    // levels, move the side border right, then drop variables, deterministically and without
    // consuming more of `src`, until the baseline fits and some edge fits. This is a no-op
    // for problems that already satisfied the caps. It cannot find a problem when the caps
    // are infeasible even for two binary variables (e.g. max_q < 4); those keep the previous
    // best-effort behaviour.
    {
        let edge_fits =
            |levels: &[u32], parents: &[Vec<usize>], left: &[bool], i: usize, j: usize| {
                let mut trial = parents.to_vec();
                trial[j].push(i);
                n_q_of(levels, &trial, left) <= o.max_q
                    && (!o.compat_1x || n_functions(levels, &trial, |_| true) <= o.max_all)
            };
        loop {
            let empty: Vec<Vec<usize>> = vec![Vec::new(); n];
            let baseline_ok = n_q_of(&levels, &empty, &left) <= o.max_q
                && levels.iter().map(|&l| l as u128).product::<u128>() <= o.max_p.max(4)
                && (!o.compat_1x || n_functions(&levels, &empty, |_| true) <= o.max_all);
            let any_edge = (1..n).any(|j| (0..j).any(|i| edge_fits(&levels, &empty, &left, i, j)));
            if baseline_ok && any_edge {
                break;
            }
            if let Some(i) = levels
                .iter()
                .enumerate()
                .filter(|(_, &l)| l > 2)
                .max_by_key(|(_, &l)| l)
                .map(|(i, _)| i)
            {
                levels[i] -= 1;
                continue;
            }
            if k_left + 1 < n {
                k_left += 1;
                left = (0..n).map(|v| v < k_left).collect();
                continue;
            }
            if n > 2 {
                n -= 1;
                names.pop();
                levels.pop();
                if k_left >= n {
                    k_left = n - 1;
                }
                left = (0..n).map(|v| v < k_left).collect();
                continue;
            }
            break;
        }
    }

    // edges within a random |q| budget (log-uniform in 4 .. max_q)
    let budget = (1u128 << (2 + src.below(11))).min(o.max_q.max(1));
    let mut pairs: Vec<(usize, usize)> = (1..n).flat_map(|j| (0..j).map(move |i| (i, j))).collect();
    shuffle(src, &mut pairs);
    let fits = |parents: &[Vec<usize>], budget: u128| {
        n_q_of(&levels, parents, &left) <= budget
            && (!o.compat_1x || n_functions(&levels, parents, |_| true) <= o.max_all)
    };
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(i, j) in &pairs {
        if src.below(5) >= 2 {
            parents[j].push(i);
            if !fits(&parents, budget) {
                parents[j].pop();
            }
        }
    }
    if parents.iter().all(Vec::is_empty) {
        for &(i, j) in &pairs {
            parents[j].push(i);
            if fits(&parents, o.max_q) {
                break;
            }
            parents[j].pop();
        }
    }
    for ps in &mut parents {
        ps.sort_unstable();
    }

    // With a restricted template set, the sampled graph may admit none of the requested
    // templates (e.g. `cde` alone on a graph whose outcomes have fewer than two ancestors,
    // `nested` alone without a chain of length two, or `joint` alone with a single
    // outcome), in which case `query` could only fall back outside the set. Add edges
    // greedily until some requested template is constructible on the graph, downgrading
    // levels / moving the side border / dropping variables as above when no improving
    // edge fits the caps. This runs before monotonicity so restrictions name every
    // parent. Sets containing `factual` are always constructible and need no repair.
    if !o.templates.is_empty() && !o.templates.contains(&Template::Factual) {
        fn ancestors_of(parents: &[Vec<usize>], v: usize) -> Vec<usize> {
            let mut seen = vec![false; parents.len()];
            let mut stack = parents[v].clone();
            while let Some(u) = stack.pop() {
                if !seen[u] {
                    seen[u] = true;
                    stack.extend(parents[u].iter().copied());
                }
            }
            (0..parents.len()).filter(|&u| seen[u]).collect()
        }
        // (number of outcomes, max #ancestors of an outcome, whether a nested chain
        // exists); a requested template is constructible iff one of these thresholds
        // is met, so maximising the tuple drives the graph towards feasibility.
        fn score(left: &[bool], parents: &[Vec<usize>]) -> (usize, usize, u8) {
            let outcomes: Vec<usize> = (0..parents.len())
                .filter(|&v| !left[v] && !parents[v].is_empty())
                .collect();
            let max_anc = outcomes
                .iter()
                .map(|&v| ancestors_of(parents, v).len())
                .max()
                .unwrap_or(0);
            let chain = outcomes.iter().any(|&y| {
                ancestors_of(parents, y)
                    .iter()
                    .any(|&m| !ancestors_of(parents, m).is_empty())
            });
            (outcomes.len(), max_anc, chain as u8)
        }
        fn constructible(left: &[bool], parents: &[Vec<usize>], templates: &[Template]) -> bool {
            let (n_out, max_anc, chain) = score(left, parents);
            templates.iter().any(|&t| match t {
                Template::Ate | Template::Single | Template::Pns | Template::Sum => n_out >= 1,
                Template::Cde => max_anc >= 2,
                Template::Joint => n_out >= 2,
                Template::Nested => chain == 1,
                Template::Factual => true,
            })
        }
        let mut vars_added = false;
        let mut k_decreased = false;
        while !constructible(&left, &parents, &o.templates) {
            // Some templates need at least three variables whatever the edges (`cde` and
            // `nested` need a chain, `joint` needs two outcomes, impossible with two
            // variables), so add a binary variable first when the sampled count cannot
            // support them and the requested maximum allows it. At most one such
            // addition per repair, so it cannot cycle with dropping.
            let needs_three_vars = n < 3
                && o.templates
                    .iter()
                    .any(|t| matches!(t, Template::Cde | Template::Nested | Template::Joint));
            if vars_added || !needs_three_vars || n >= max_vars {
                // fall through to the edge search below
            } else {
                let mut added = false;
                while n < NAMES.len() && n < max_vars && n < 3 {
                    let mut trial_levels = levels.clone();
                    trial_levels.push(2);
                    let mut trial_left = left.clone();
                    trial_left.push(false);
                    let trial_empty: Vec<Vec<usize>> = vec![Vec::new(); n + 1];
                    let np: u128 = trial_levels.iter().map(|&l| l as u128).product();
                    if n_q_of(&trial_levels, &trial_empty, &trial_left) > o.max_q
                        || np > o.max_p.max(4)
                        || (o.compat_1x
                            && n_functions(&trial_levels, &trial_empty, |_| true) > o.max_all)
                    {
                        break;
                    }
                    names.push(pool[n].to_string());
                    levels.push(2);
                    parents.push(Vec::new());
                    left.push(false);
                    n += 1;
                    added = true;
                }
                vars_added = true;
                if added && constructible(&left, &parents, &o.templates) {
                    break;
                }
            }
            let cur = score(&left, &parents);
            // Among cap-fitting edges that improve the score, take the best score, then
            // the smallest resulting caps usage, then the smallest (i, j).
            type ScoredEdge = ((usize, usize, u8), u128, u128, usize, usize);
            let mut best: Option<ScoredEdge> = None;
            for j in 1..n {
                for i in 0..j {
                    if parents[j].contains(&i) {
                        continue;
                    }
                    let mut trial = parents.clone();
                    trial[j].push(i);
                    let sc = score(&left, &trial);
                    if sc <= cur {
                        continue;
                    }
                    let nq = n_q_of(&levels, &trial, &left);
                    let all = n_functions(&levels, &trial, |_| true);
                    if nq > o.max_q || (o.compat_1x && all > o.max_all) {
                        continue;
                    }
                    // `Reverse` on the score makes the largest score the smallest key.
                    let key = (std::cmp::Reverse(sc), nq, all, i, j);
                    if best.is_none_or(|b| key < (std::cmp::Reverse(b.0), b.1, b.2, b.3, b.4)) {
                        best = Some((sc, nq, all, i, j));
                    }
                }
            }
            if let Some((_, _, _, i, j)) = best {
                parents[j].push(i);
                parents[j].sort_unstable();
                continue;
            }
            if let Some(i) = levels
                .iter()
                .enumerate()
                .filter(|(_, &l)| l > 2)
                .max_by_key(|(_, &l)| l)
                .map(|(i, _)| i)
            {
                levels[i] -= 1;
                continue;
            }
            // `joint` needs two right-side outcomes: move one variable from the left
            // side to the right side if there is only one right-side variable. Done
            // once per repair so it cannot cycle with moving the border right below.
            if !k_decreased
                && o.templates.contains(&Template::Joint)
                && (n - k_left) < 2
                && k_left > 0
            {
                k_left -= 1;
                k_decreased = true;
                left = (0..n).map(|v| v < k_left).collect();
                continue;
            }
            if k_left + 1 < n {
                k_left += 1;
                left = (0..n).map(|v| v < k_left).collect();
                continue;
            }
            if n > 2 {
                n -= 1;
                names.pop();
                levels.pop();
                parents.pop();
                if k_left >= n {
                    k_left = n - 1;
                }
                left = (0..n).map(|v| v < k_left).collect();
                continue;
            }
            break;
        }
    }

    // latent sets inside each side
    let mut latent_sets: Vec<Vec<usize>> = Vec::new();
    for side_left in [true, false] {
        let members: Vec<usize> = (0..n).filter(|&v| left[v] == side_left).collect();
        if members.len() < 2 || !chance(src, 1, 2) {
            continue;
        }
        let k = 1 + src.below(2);
        for _ in 0..k {
            let mut s: Vec<usize> = members
                .iter()
                .copied()
                .filter(|_| chance(src, 1, 2))
                .collect();
            while s.len() < 2 {
                let rest: Vec<usize> = members.iter().copied().filter(|v| !s.contains(v)).collect();
                s.push(pick(src, &rest));
            }
            s.sort_unstable();
            if !latent_sets.contains(&s) {
                latent_sets.push(s);
            }
        }
    }

    let mut p = Problem {
        names,
        levels,
        parents,
        left,
        latent_sets,
        monotone_edges: Vec::new(),
        constraints: Vec::new(),
        query: String::new(),
        template: Template::Factual,
        explicit_sides: o.sides == SidesMode::Explicit,
    };
    if o.monotonicity && src.below(10) >= 7 {
        monotonicity(src, o, &mut p);
    }
    let (q, t) = query(src, o, &p);
    p.query = q;
    p.template = t;
    p
}

/// [`generate`] with a [`SplitMix64`] seeded by `seed`.
pub fn from_seed(seed: u64, o: &GenOptions) -> Problem {
    generate(&mut SplitMix64::new(seed), o)
}

/// The `metadata.generator` object of a seeded problem.
pub fn seed_metadata(seed: u64, p: &Problem, o: &GenOptions) -> Value {
    json!({
        "name": "co-gen",
        "version": GENERATOR_VERSION,
        "seed": seed,
        "template": p.template.name(),
        "options": {
            "min_vars": o.min_vars,
            "max_vars": o.max_vars,
            "max_levels": o.max_levels,
            "max_q": o.max_q.to_string(),
            "max_p": o.max_p.to_string(),
            "max_all": o.max_all.to_string(),
            "sides": if o.sides == SidesMode::Explicit { "explicit" } else { "automatic" },
            "monotonicity": o.monotonicity,
            "compat_1x": o.compat_1x,
            "templates": o.templates.iter().map(|t| t.name()).collect::<Vec<_>>(),
        },
        "command": gen_command(seed, o),
    })
}

/// The `causaloptim2 gen` command line that reproduces the problem of `seed` under `o`.
pub fn gen_command(seed: u64, o: &GenOptions) -> String {
    let mut s = format!(
        "causaloptim2 gen --seed {seed} --min-vars {} --max-vars {} --max-levels {} --max-q {} --max-p {} --max-all {}",
        o.min_vars, o.max_vars, o.max_levels, o.max_q, o.max_p, o.max_all
    );
    if o.sides == SidesMode::Automatic {
        s.push_str(" --auto-sides");
    }
    if !o.monotonicity {
        s.push_str(" --no-monotonicity");
    }
    if !o.compat_1x {
        s.push_str(" --no-compat-1x");
    }
    if !o.templates.is_empty() && o.templates.len() < Template::ALL.len() {
        for t in &o.templates {
            s.push_str(&format!(" --template {}", t.name()));
        }
    }
    s
}

fn set_arg(p: &Problem, v: usize, level: u32) -> String {
    format!("{} = {level}", p.names[v])
}

fn level(src: &mut dyn Source, p: &Problem, v: usize) -> u32 {
    src.below(p.levels[v])
}

/// Two distinct levels of `v`.
fn two_levels(src: &mut dyn Source, p: &Problem, v: usize) -> (u32, u32) {
    let a = level(src, p, v);
    let b = (a + 1 + src.below(p.levels[v] - 1)) % p.levels[v];
    (a, b)
}

fn monotonicity(src: &mut dyn Source, o: &GenOptions, p: &mut Problem) {
    let heads: Vec<usize> = (0..p.n())
        .filter(|&v| !p.left[v] && !p.parents[v].is_empty())
        .collect();
    if heads.is_empty() {
        return;
    }
    let k = 1 + src.below(2);
    for _ in 0..k {
        let h = pick(src, &heads);
        let t = pick(src, &p.parents[h]);
        let edge_ok = !o.compat_1x || (p.parents[h].len() == 1 && p.levels[t] == 2);
        if edge_ok && chance(src, 1, 2) {
            if !p.monotone_edges.contains(&(t, h)) {
                p.monotone_edges.push((t, h));
            }
            continue;
        }
        // one instance: H(T = a, others) >= H(T = b, same others), a > b
        let a = 1 + src.below(p.levels[t] - 1);
        let b = src.below(a);
        let mut args: Vec<usize> = p.parents[h].clone();
        shuffle(src, &mut args);
        let others: Vec<(usize, u32)> = args
            .iter()
            .filter(|&&u| u != t)
            .map(|&u| (u, level(src, p, u)))
            .collect();
        let term = |lt: u32| {
            let parts: Vec<String> = args
                .iter()
                .map(|&u| {
                    if u == t {
                        set_arg(p, t, lt)
                    } else {
                        let l = others.iter().find(|(w, _)| *w == u).expect("parent").1;
                        set_arg(p, u, l)
                    }
                })
                .collect();
            format!("{}({})", p.names[h], parts.join(", "))
        };
        let c = format!("{} >= {}", term(a), term(b));
        if !p.constraints.contains(&c) {
            p.constraints.push(c);
        }
    }
}

/// `V(args) = v` with the arguments in a random order.
fn cf(src: &mut dyn Source, p: &Problem, v: usize, mut args: Vec<String>, value: u32) -> String {
    shuffle(src, &mut args);
    if args.is_empty() {
        format!("{} = {value}", p.names[v])
    } else {
        format!("{}({}) = {value}", p.names[v], args.join(", "))
    }
}

fn query(src: &mut dyn Source, o: &GenOptions, p: &Problem) -> (String, Template) {
    let right: Vec<usize> = (0..p.n()).filter(|&v| !p.left[v]).collect();
    let outcomes: Vec<usize> = right
        .iter()
        .copied()
        .filter(|&v| !p.ancestors(v).is_empty())
        .collect();
    let templates: Vec<Template> = if o.templates.is_empty() {
        Template::ALL.to_vec()
    } else {
        o.templates.clone()
    };
    if outcomes.is_empty() {
        // Only a factual query is constructible on this graph. `generate` adds an edge
        // beforehand when the requested templates exclude `factual` and the caps allow
        // one, so this is a last resort for infeasible caps (or the full template set).
        let y = pick(src, &right);
        return (factual(src, p, y, &right), Template::Factual);
    }
    let total: u32 = templates.iter().map(|t| t.weight()).sum();
    let mut r = src.below(total);
    let mut t = templates[0];
    for &c in &templates {
        if r < c.weight() {
            t = c;
            break;
        }
        r -= c.weight();
    }
    let y = pick(src, &outcomes);
    // Try the drawn template first. On failure the fallbacks are tried in an order that
    // preserves the historical behaviour for the full set (cde -> ate, joint -> pns,
    // nested -> ate) but restricted to the requested templates: the old code fell back
    // to `ate` / `pns` / `factual` even when they were not in `o.templates`, so e.g.
    // `--templates cde` produced mostly `ate` problems. As a second attempt a fallback
    // template is also tried at the other outcomes (a cde / nested query may exist for a
    // different outcome than the drawn one).
    fn try_template(
        src: &mut dyn Source,
        p: &Problem,
        y: usize,
        t: Template,
        outcomes: &[usize],
        right: &[usize],
    ) -> Option<String> {
        match t {
            Template::Ate => Some(ate(src, p, y)),
            Template::Single => Some(single(src, p, y)),
            Template::Cde => cde(src, p, y),
            Template::Pns => Some(pns(src, p, y)),
            Template::Joint => joint(src, p, y, outcomes),
            Template::Nested => nested(src, p, y),
            Template::Sum => Some(sum(src, p, y)),
            Template::Factual => Some(factual(src, p, y, right)),
        }
    }
    if let Some(q) = try_template(src, p, y, t, &outcomes, &right) {
        return (q, t);
    }
    // The historical fallbacks are cde -> ate, joint -> pns, nested -> ate; put the
    // primary template's own fallback first so the full template set is unchanged.
    let first_fallback = if t == Template::Joint {
        Template::Pns
    } else {
        Template::Ate
    };
    let mut fallbacks: Vec<Template> = vec![first_fallback];
    for &f in &[
        Template::Ate,
        Template::Pns,
        Template::Single,
        Template::Sum,
        Template::Factual,
        Template::Joint,
        Template::Nested,
        Template::Cde,
    ] {
        if f != first_fallback {
            fallbacks.push(f);
        }
    }
    let mut tried: Vec<Template> = vec![t];
    for &f in &fallbacks {
        if !templates.contains(&f) {
            continue;
        }
        // The primary template was already tried at the drawn outcome; it is retried
        // only at the other outcomes below.
        let already = tried.contains(&f);
        if already && f != t {
            continue;
        }
        if !already {
            tried.push(f);
        }
        if !already {
            if let Some(q) = try_template(src, p, y, f, &outcomes, &right) {
                return (q, f);
            }
        }
        for &y2 in &outcomes {
            if y2 == y {
                continue;
            }
            if let Some(q) = try_template(src, p, y2, f, &outcomes, &right) {
                return (q, f);
            }
        }
        if already {
            // The primary template was retried above; the remaining fallbacks are new.
            continue;
        }
    }
    // No requested template is constructible on this graph (e.g. `joint` alone with a
    // single outcome); fall back to a factual query rather than emit no query.
    let y_last = pick(src, &right);
    (factual(src, p, y_last, &right), Template::Factual)
}

fn ate(src: &mut dyn Source, p: &Problem, y: usize) -> String {
    let x = pick(src, &p.ancestors(y));
    let (a, b) = two_levels(src, p, x);
    let yl = level(src, p, y);
    format!(
        "p{{{}}} - p{{{}}}",
        cf(src, p, y, vec![set_arg(p, x, a)], yl),
        cf(src, p, y, vec![set_arg(p, x, b)], yl)
    )
}

fn single_event(src: &mut dyn Source, p: &Problem, y: usize) -> String {
    let x = pick(src, &p.ancestors(y));
    let a = level(src, p, x);
    let yl = level(src, p, y);
    cf(src, p, y, vec![set_arg(p, x, a)], yl)
}

fn single(src: &mut dyn Source, p: &Problem, y: usize) -> String {
    format!("p{{{}}}", single_event(src, p, y))
}

fn cde(src: &mut dyn Source, p: &Problem, y: usize) -> Option<String> {
    let pool = if p.parents[y].len() >= 2 {
        p.parents[y].clone()
    } else {
        p.ancestors(y)
    };
    if pool.len() < 2 {
        return None;
    }
    let x = pick(src, &pool);
    let mut others: Vec<usize> = pool.iter().copied().filter(|&u| u != x).collect();
    shuffle(src, &mut others);
    let k = 1 + src.below(others.len() as u32) as usize;
    let fixed: Vec<String> = others[..k]
        .iter()
        .map(|&u| set_arg(p, u, level(src, p, u)))
        .collect();
    let (a, b) = two_levels(src, p, x);
    let yl = level(src, p, y);
    let mut args_a = fixed.clone();
    args_a.push(set_arg(p, x, a));
    let mut args_b = fixed;
    args_b.push(set_arg(p, x, b));
    Some(format!(
        "p{{{}}} - p{{{}}}",
        cf(src, p, y, args_a, yl),
        cf(src, p, y, args_b, yl)
    ))
}

fn pns(src: &mut dyn Source, p: &Problem, y: usize) -> String {
    let x = pick(src, &p.ancestors(y));
    let (a, b) = two_levels(src, p, x);
    let y1 = level(src, p, y);
    let y0 = level(src, p, y);
    format!(
        "p{{{}; {}}}",
        cf(src, p, y, vec![set_arg(p, x, a)], y1),
        cf(src, p, y, vec![set_arg(p, x, b)], y0)
    )
}

fn joint(src: &mut dyn Source, p: &Problem, y: usize, outcomes: &[usize]) -> Option<String> {
    let others: Vec<usize> = outcomes.iter().copied().filter(|&w| w != y).collect();
    if others.is_empty() {
        return None;
    }
    let w = pick(src, &others);
    let ay = p.ancestors(y);
    let aw = p.ancestors(w);
    let common: Vec<usize> = ay.iter().copied().filter(|u| aw.contains(u)).collect();
    let (xy, xw) = if !common.is_empty() && chance(src, 2, 3) {
        let x = pick(src, &common);
        (x, x)
    } else {
        (pick(src, &ay), pick(src, &aw))
    };
    let a = level(src, p, xy);
    let b = level(src, p, xw);
    let yl = level(src, p, y);
    let wl = level(src, p, w);
    let e1 = cf(src, p, y, vec![set_arg(p, xy, a)], yl);
    let e2 = cf(src, p, w, vec![set_arg(p, xw, b)], wl);
    Some(if chance(src, 1, 2) {
        format!("p{{{e1}; {e2}}}")
    } else {
        format!("p{{{e2}; {e1}}}")
    })
}

/// `M(X = b)` or, sometimes, `M(M0(X = b))` for a chain X ⇝ M0 ⇝ M.
fn nested_arg(src: &mut dyn Source, p: &Problem, m: usize, x: usize, b: u32) -> String {
    let inner: Vec<usize> = p
        .ancestors(m)
        .into_iter()
        .filter(|&u| u != x && p.ancestors(u).contains(&x))
        .collect();
    if !inner.is_empty() && chance(src, 1, 4) {
        let m0 = pick(src, &inner);
        format!("{}({}({}))", p.names[m], p.names[m0], set_arg(p, x, b))
    } else {
        format!("{}({})", p.names[m], set_arg(p, x, b))
    }
}

fn nested(src: &mut dyn Source, p: &Problem, y: usize) -> Option<String> {
    let mut cands: Vec<(usize, usize)> = Vec::new();
    for m in p.ancestors(y) {
        for x in p.ancestors(m) {
            cands.push((x, m));
        }
    }
    if cands.is_empty() {
        return None;
    }
    let (x, m) = pick(src, &cands);
    let yl = level(src, p, y);
    let b = level(src, p, x);
    Some(match src.below(3) {
        0 => {
            let (a, c) = two_levels(src, p, x);
            let na = nested_arg(src, p, m, x, b);
            format!(
                "p{{{}}} - p{{{}}}",
                cf(src, p, y, vec![set_arg(p, x, a), na.clone()], yl),
                cf(src, p, y, vec![set_arg(p, x, c), na], yl)
            )
        }
        1 => {
            let a = level(src, p, x);
            let na = nested_arg(src, p, m, x, b);
            format!("p{{{}}}", cf(src, p, y, vec![set_arg(p, x, a), na], yl))
        }
        _ => {
            let na = nested_arg(src, p, m, x, b);
            format!("p{{{}}}", cf(src, p, y, vec![na], yl))
        }
    })
}

fn sum(src: &mut dyn Source, p: &Problem, y: usize) -> String {
    let k = 2 + src.below(2);
    let mut out = String::new();
    for i in 0..k {
        let term = match src.below(3) {
            0 => single(src, p, y),
            1 => nested(src, p, y)
                .filter(|q| !q.contains(" - "))
                .unwrap_or_else(|| single(src, p, y)),
            _ => pns(src, p, y),
        };
        // 1.x parses a leading sign inconsistently, so the first term is always positive
        if i > 0 {
            out.push_str(if chance(src, 1, 2) { " - " } else { " + " });
        }
        out.push_str(&term);
    }
    out
}

fn factual(src: &mut dyn Source, p: &Problem, y: usize, right: &[usize]) -> String {
    let yl = level(src, p, y);
    let others: Vec<usize> = right.iter().copied().filter(|&w| w != y).collect();
    if !others.is_empty() && chance(src, 1, 2) {
        let w = pick(src, &others);
        let wl = level(src, p, w);
        format!("p{{{} = {yl}; {} = {wl}}}", p.names[y], p.names[w])
    } else {
        format!("p{{{} = {yl}}}", p.names[y])
    }
}

// ------------------------------------------------------------------------------- proptest

/// proptest strategies (feature `proptest`).
#[cfg(feature = "proptest")]
pub mod strategy {
    use super::{from_seed, generate, GenOptions, Problem, Tape};
    use proptest::prelude::*;

    /// Problems generated from a tape of choices: shrinking shortens the tape and lowers its
    /// values, which gives smaller problems.
    pub fn problems(opts: GenOptions) -> impl Strategy<Value = Problem> {
        proptest::collection::vec(any::<u32>(), 0..512)
            .prop_map(move |t| generate(&mut Tape::new(t), &opts))
    }

    /// `(seed, problem)` pairs: a failure is reproduced by `causaloptim2 gen --seed <seed>`
    /// with the same options.
    pub fn seeded(opts: GenOptions) -> impl Strategy<Value = (u64, Problem)> {
        any::<u64>().prop_map(move |s| (s, from_seed(s, &opts)))
    }

    /// Positive integer weights of a response-type distribution with `n` entries (normalised
    /// by the caller), some of them zero so that boundary points are covered.
    pub fn weights(n: usize) -> impl Strategy<Value = Vec<u32>> {
        proptest::collection::vec(prop_oneof![3 => 1u32..1000, 1 => Just(0u32)], n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
    }

    #[test]
    fn seeded_problems_are_deterministic_valid_and_within_limits() {
        let o = GenOptions::default();
        let mut templates = std::collections::BTreeSet::new();
        for seed in 0..3000u64 {
            let p = from_seed(seed, &o);
            assert_eq!(p, from_seed(seed, &o));
            assert!((2..=6).contains(&p.n()), "seed {seed}");
            assert!(p.levels.iter().all(|&l| (2..=4).contains(&l)));
            assert!(p.n_response_types() <= 4096, "seed {seed}");
            assert!(p.n_observables() <= 256, "seed {seed}");
            assert!(p.n_edges() >= 1, "seed {seed}");
            for (v, ps) in p.parents.iter().enumerate() {
                for &u in ps {
                    assert!(u < v);
                    assert!(!p.left[v] || p.left[u], "right -> left edge, seed {seed}");
                }
            }
            for s in &p.latent_sets {
                assert!(s.len() >= 2);
                assert!(s.iter().all(|&v| p.left[v] == p.left[s[0]]));
            }
            assert!(p.left.iter().any(|&l| !l));
            let m = p.model().unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
            assert_eq!(m.query(), Some(p.query.as_str()));
            templates.insert(p.template);
        }
        assert_eq!(templates.len(), Template::ALL.len());
    }

    #[test]
    fn small_observable_budget_is_respected() {
        let o = GenOptions {
            max_p: 16,
            ..GenOptions::default()
        };
        for seed in 0..1000 {
            let p = from_seed(seed, &o);
            assert!(p.n_observables() <= 16, "seed {seed}");
        }
    }

    #[test]
    fn caps_are_respected_whenever_the_caps_are_feasible() {
        // The edgeless baseline (product of the right-side levels) and the level pattern
        // itself can make a cap infeasible: e.g. with max_q = 64 two 4-level variables
        // need 256 response types for their only edge, and 41 of the first 2000 seeds
        // under the property-test options used to produce edgeless problems. The
        // generator must repair levels/sides/count until the caps hold with an edge.
        let cases = [
            GenOptions {
                max_vars: 4,
                max_q: 64,
                max_p: 16,
                ..GenOptions::default()
            },
            GenOptions {
                max_q: 64,
                ..GenOptions::default()
            },
            GenOptions {
                max_q: 16,
                ..GenOptions::default()
            },
            GenOptions {
                max_all: 256,
                ..GenOptions::default()
            },
            GenOptions {
                max_all: 16,
                ..GenOptions::default()
            },
            GenOptions {
                max_p: 96,
                ..GenOptions::default()
            },
            GenOptions {
                max_p: 8,
                ..GenOptions::default()
            },
        ];
        for o in &cases {
            for seed in 0..500u64 {
                let p = from_seed(seed, o);
                assert!(
                    p.n_response_types() <= o.max_q,
                    "seed {seed}: |q| {} > {}",
                    p.n_response_types(),
                    o.max_q
                );
                assert!(
                    p.n_observables() <= o.max_p,
                    "seed {seed}: |p| {} > {}",
                    p.n_observables(),
                    o.max_p
                );
                if o.compat_1x {
                    assert!(
                        n_functions(&p.levels, &p.parents, |_| true) <= o.max_all,
                        "seed {seed}: all-functions over max_all"
                    );
                }
                assert!(p.n_edges() >= 1, "seed {seed}: edgeless problem");
                assert!((o.min_vars..=o.max_vars).contains(&p.n()), "seed {seed}");
                assert!(p.model().is_ok(), "seed {seed}");
            }
        }
    }

    #[test]
    fn restricted_templates_are_respected() {
        // Fallbacks used to leave the requested set (cde -> ate, joint -> pns, and the
        // no-outcome case -> factual), so e.g. `--templates cde` mostly produced ate.
        for t in Template::ALL {
            let o = GenOptions {
                templates: vec![t],
                ..GenOptions::default()
            };
            for seed in 0..500u64 {
                let p = from_seed(seed, &o);
                assert_eq!(p.template, t, "seed {seed}: {:?}", p.template);
                assert!(p.model().is_ok(), "seed {seed}");
            }
        }
    }

    #[test]
    fn zero_tape_gives_the_smallest_problem() {
        let p = generate(&mut Tape::new(Vec::new()), &GenOptions::default());
        assert_eq!(p.n(), 2);
        assert_eq!(p.levels, vec![2, 2]);
        assert_eq!(p.n_edges(), 1);
        assert!(p.left.iter().all(|&l| !l));
        assert!(p.constraints.is_empty() && p.monotone_edges.is_empty());
    }

    #[test]
    fn json_round_trip() {
        let o = GenOptions::default();
        let p = from_seed(42, &o);
        let s = p.to_json_string("t", seed_metadata(42, &p, &o));
        let m = co_model::Model::from_json_str(&s).unwrap();
        assert_eq!(m.query(), Some(p.query.as_str()));
    }

    #[test]
    fn automatic_sides_omit_the_partition() {
        let o = GenOptions {
            sides: SidesMode::Automatic,
            ..GenOptions::default()
        };
        let p = from_seed(3, &o);
        assert!(p.to_cobound("t", Value::Null).sides.is_none());
    }
}
