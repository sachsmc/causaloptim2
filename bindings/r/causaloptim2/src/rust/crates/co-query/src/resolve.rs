//! Name and level resolution against a model, producing the resolved AST.
//!
//! Resolution checks every variable name (Q101), every level (Q102, including shorthand
//! options and the constant right-hand side of response-type constraints) and every
//! parameter (Q109), on top of the model-independent checks of [`check_query`] /
//! [`check_constraint`]. When there are no errors it builds the resolved form:
//!
//! * shorthands are expanded (§4.3), groups and coefficients are distributed, and repeated
//!   probabilities are added (§4.1), so a query becomes a [`LinearForm`];
//! * names become [`VarId`]/[`ParamId`] indices into the [`Vocabulary`];
//! * the arguments of every term are sorted by variable name (ASCII), identical duplicate
//!   arguments (W106) and identical events of one conjunction are merged.
//!
//! Path completion (Rule P, §5) needs the graph and is **not** done here (card E4).

use std::collections::HashMap;
use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::{
    check_constraint, check_query, did_you_mean, sort_diagnostics, Code, Diagnostic, Rational, Span,
};

/// A model variable: name and number of levels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    /// Name.
    pub name: String,
    /// Number of levels (at least 2 in a valid model).
    pub levels: u32,
}

/// What resolution needs from a model: variable names with level counts, and the declared
/// parameter names (`.cobound` `variables` and `parameters`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vocabulary {
    /// Variables; [`VarId`] indexes this list.
    pub variables: Vec<Variable>,
    /// Declared parameter names; [`ParamId`] indexes this list.
    pub parameters: Vec<String>,
}

/// Index of a variable in [`Vocabulary::variables`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VarId(pub usize);

/// Index of a parameter in [`Vocabulary::parameters`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ParamId(pub usize);

impl Vocabulary {
    /// From `(name, levels)` pairs, without parameters.
    pub fn new<S: Into<String>>(variables: impl IntoIterator<Item = (S, u32)>) -> Self {
        Vocabulary {
            variables: variables
                .into_iter()
                .map(|(n, l)| Variable {
                    name: n.into(),
                    levels: l,
                })
                .collect(),
            parameters: Vec::new(),
        }
    }

    /// Add declared parameters.
    pub fn with_parameters<S: Into<String>>(mut self, params: impl IntoIterator<Item = S>) -> Self {
        self.parameters.extend(params.into_iter().map(Into::into));
        self
    }

    /// From a `.cobound` document (`variables[].name/levels`, `parameters[].name`).
    pub fn from_cobound(doc: &serde_json::Value) -> Result<Self, String> {
        let vars = doc
            .get("variables")
            .and_then(|v| v.as_array())
            .ok_or("missing `variables` array")?;
        let mut variables = Vec::new();
        for v in vars {
            let name = v
                .get("name")
                .and_then(|n| n.as_str())
                .ok_or("variable without a `name`")?;
            let levels = v
                .get("levels")
                .and_then(|n| n.as_u64())
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| format!("variable `{name}` without a valid `levels`"))?;
            variables.push(Variable {
                name: name.to_string(),
                levels,
            });
        }
        let mut parameters = Vec::new();
        if let Some(ps) = doc.get("parameters").and_then(|p| p.as_array()) {
            for p in ps {
                let name = p
                    .get("name")
                    .and_then(|n| n.as_str())
                    .ok_or("parameter without a `name`")?;
                parameters.push(name.to_string());
            }
        }
        Ok(Vocabulary {
            variables,
            parameters,
        })
    }

    /// Look up a variable.
    pub fn var(&self, name: &str) -> Option<VarId> {
        self.variables
            .iter()
            .position(|v| v.name == name)
            .map(VarId)
    }

    /// Look up a parameter.
    pub fn param(&self, name: &str) -> Option<ParamId> {
        self.parameters.iter().position(|p| p == name).map(ParamId)
    }

    /// Name of a variable (`"?"` for an out-of-range id).
    pub fn name(&self, v: VarId) -> &str {
        self.variables.get(v.0).map_or("?", |x| x.name.as_str())
    }

    /// Level count of a variable (0 for an out-of-range id).
    pub fn levels(&self, v: VarId) -> u32 {
        self.variables.get(v.0).map_or(0, |x| x.levels)
    }

    /// Name of a parameter (`"?"` for an out-of-range id).
    pub fn param_name(&self, p: ParamId) -> &str {
        self.parameters.get(p.0).map_or("?", |x| x.as_str())
    }
}

// ---- resolved AST -----------------------------------------------------------------------

/// A resolved counterfactual term `V(args)`; arguments sorted by variable name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RTerm {
    /// Outcome.
    pub var: VarId,
    /// Arguments, sorted by variable name, without duplicates.
    pub args: Vec<RArg>,
    /// Source span (for shorthand expansions: the shorthand).
    pub span: Span,
}

/// A resolved argument.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RArg {
    /// `W = w`.
    Set {
        /// `W`.
        var: VarId,
        /// `w` (checked against `W`'s levels).
        level: u32,
        /// Source span.
        span: Span,
    },
    /// `W(...)`.
    Nested(RTerm),
    /// `W = V` (response-type constraints only): `W` ranges over its levels; arguments
    /// with the same `bound` are paired (§6.1).
    Forall {
        /// `W`.
        var: VarId,
        /// `V`.
        bound: VarId,
        /// Source span.
        span: Span,
    },
}

impl RArg {
    /// The argument variable.
    pub fn var(&self) -> VarId {
        match self {
            RArg::Set { var, .. } | RArg::Forall { var, .. } => *var,
            RArg::Nested(t) => t.var,
        }
    }

    /// Source span.
    pub fn span(&self) -> Span {
        match self {
            RArg::Set { span, .. } | RArg::Forall { span, .. } => *span,
            RArg::Nested(t) => t.span,
        }
    }
}

/// A resolved event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum REvent {
    /// `V(args) = v` (Lean `PotTerm`).
    Counterfactual {
        /// `V(args)`.
        term: RTerm,
        /// `v`.
        level: u32,
        /// Source span.
        span: Span,
    },
    /// `V = v` (Lean `FactTerm`).
    Factual {
        /// `V`.
        var: VarId,
        /// `v`.
        level: u32,
        /// Source span.
        span: Span,
    },
}

/// A resolved `p{...}`: the conjunction of its events (identical events merged).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RProb {
    /// Events in the order first written.
    pub events: Vec<REvent>,
    /// Source span of the first occurrence.
    pub span: Span,
}

/// `coefficient · p{...}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RLinTerm {
    /// Non-zero coefficient.
    pub coefficient: Rational,
    /// The probability.
    pub prob: RProb,
}

/// `coefficient · θ`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RParamTerm {
    /// Non-zero coefficient.
    pub coefficient: Rational,
    /// The parameter.
    pub param: ParamId,
    /// Source span of the first occurrence.
    pub span: Span,
}

/// `Σ c_k · p_k + Σ e_j · θ_j + c_0` with like terms combined and zero terms dropped.
/// Probabilities that differ only in event order are like terms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinearForm {
    /// Probability terms in order of first occurrence.
    pub terms: Vec<RLinTerm>,
    /// Parameter terms in order of first occurrence (probability constraints only).
    pub parameters: Vec<RParamTerm>,
    /// Constant `c_0` (meaning `c_0 · Σ q`).
    pub constant: Rational,
}

/// A resolved query.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedQuery {
    /// The query as a linear form.
    pub form: LinearForm,
}

/// Right-hand side of a resolved response-type constraint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RRhs {
    /// A term.
    Term(RTerm),
    /// A level of the left-hand outcome.
    Level {
        /// The level.
        level: u32,
    },
}

/// A resolved constraint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ResolvedConstraint {
    /// Response-type restriction.
    ResponseType {
        /// Left-hand term.
        lhs: RTerm,
        /// Relation.
        rel: Rel,
        /// Right-hand side.
        rhs: RRhs,
        /// Source span.
        span: Span,
    },
    /// Linear constraint on probabilities.
    Probability {
        /// Left-hand side.
        lhs: LinearForm,
        /// Relation (never strict).
        rel: Rel,
        /// Right-hand side.
        rhs: LinearForm,
        /// Source span.
        span: Span,
    },
}

/// Result of resolution: the resolved AST if there were no errors, and all diagnostics
/// (well-formedness and resolution), sorted by position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved<T> {
    /// `Some` iff `diagnostics` contains no error.
    pub resolved: Option<T>,
    /// Errors and warnings.
    pub diagnostics: Vec<Diagnostic>,
}

/// Resolve a parsed query against a model.
pub fn resolve_query(q: &Query, vocab: &Vocabulary) -> Resolved<ResolvedQuery> {
    let mut r = Resolver {
        vocab,
        diags: check_query(q),
        in_query: true,
    };
    r.check_lin_expr(&q.expr);
    let resolved = if r.diags.iter().any(Diagnostic::is_error) {
        None
    } else {
        r.build_form(&q.expr.expand_shorthands())
            .map(|form| ResolvedQuery { form })
    };
    sort_diagnostics(&mut r.diags);
    Resolved {
        resolved,
        diagnostics: r.diags,
    }
}

/// Resolve a parsed constraint against a model.
pub fn resolve_constraint(c: &Constraint, vocab: &Vocabulary) -> Resolved<ResolvedConstraint> {
    let mut r = Resolver {
        vocab,
        diags: check_constraint(c),
        in_query: false,
    };
    match c {
        Constraint::ResponseType(rt) => {
            let v = r.check_term(&rt.lhs);
            match &rt.rhs {
                RtRhs::Level(l) => r.check_level(v, l),
                RtRhs::Term(t) => {
                    r.check_term(t);
                }
            }
        }
        Constraint::Probability(p) => {
            r.check_lin_expr(&p.lhs);
            r.check_lin_expr(&p.rhs);
        }
    }
    let resolved = if r.diags.iter().any(Diagnostic::is_error) {
        None
    } else {
        match c {
            Constraint::ResponseType(rt) => (|| {
                let lhs = r.build_term(&rt.lhs)?;
                let rhs = match &rt.rhs {
                    RtRhs::Level(l) => RRhs::Level { level: l.value },
                    RtRhs::Term(t) => RRhs::Term(r.build_term(t)?),
                };
                Some(ResolvedConstraint::ResponseType {
                    lhs,
                    rel: rt.rel.rel,
                    rhs,
                    span: rt.span,
                })
            })(),
            Constraint::Probability(p) => (|| {
                let lhs = r.build_form(&p.lhs.expand_shorthands())?;
                let rhs = r.build_form(&p.rhs.expand_shorthands())?;
                Some(ResolvedConstraint::Probability {
                    lhs,
                    rel: p.rel.rel,
                    rhs,
                    span: p.span,
                })
            })(),
        }
    };
    sort_diagnostics(&mut r.diags);
    Resolved {
        resolved,
        diagnostics: r.diags,
    }
}

struct Resolver<'v> {
    vocab: &'v Vocabulary,
    diags: Vec<Diagnostic>,
    in_query: bool,
}

impl Resolver<'_> {
    // ---- checks (on the AST as written, so spans point at the user's text) -----------

    fn check_var(&mut self, n: &Name) -> Option<VarId> {
        if let Some(v) = self.vocab.var(&n.name) {
            return Some(v);
        }
        if is_reserved(&n.name) {
            return None; // Q005 already reported
        }
        let mut d = Diagnostic::new(
            Code::UnknownVariable,
            n.span,
            format!("unknown variable `{}`", n.name),
        );
        let names = self.vocab.variables.iter().map(|v| v.name.as_str());
        d = match did_you_mean(&n.name, names) {
            Some(s) => d.with_fix(format!("did you mean `{s}`?"), n.span, s),
            None => {
                let all: Vec<&str> = self
                    .vocab
                    .variables
                    .iter()
                    .map(|v| v.name.as_str())
                    .collect();
                d.with_hint(format!("the model's variables are {}", all.join(", ")))
            }
        };
        self.diags.push(d);
        None
    }

    fn check_level(&mut self, var: Option<VarId>, l: &Level) {
        let Some(v) = var else { return };
        let k = self.vocab.levels(v);
        if l.value >= k {
            let name = self.vocab.name(v);
            let range = if k == 0 {
                "no levels".to_string()
            } else {
                format!("levels 0 to {}", k - 1)
            };
            self.diags.push(
                Diagnostic::new(
                    Code::LevelOutOfRange,
                    l.span,
                    format!(
                        "level {} is out of range for `{name}`, which has {range}",
                        l.value
                    ),
                )
                .with_hint(format!("`{name}` has {k} levels")),
            );
        }
    }

    fn check_lin_expr(&mut self, e: &LinExpr) {
        for t in &e.terms {
            if let TermBody::Product { factor, .. } = &t.body {
                match factor {
                    Factor::Prob(p) => {
                        for ev in &p.events {
                            match ev {
                                Event::Counterfactual { term, level, .. } => {
                                    let v = self.check_term(term);
                                    self.check_level(v, level);
                                }
                                Event::Factual { var, level, .. } => {
                                    let v = self.check_var(var);
                                    self.check_level(v, level);
                                }
                            }
                        }
                    }
                    Factor::Shorthand(s) => self.check_shorthand(s),
                    Factor::Group(g) => self.check_lin_expr(&g.expr),
                    Factor::Parameter(n) => self.check_param(n),
                }
            }
        }
    }

    fn check_param(&mut self, n: &Name) {
        if self.in_query || is_reserved(&n.name) || self.vocab.param(&n.name).is_some() {
            return; // Q108 / Q005 are reported by the checker
        }
        let mut d = Diagnostic::new(
            Code::UndeclaredParameter,
            n.span,
            format!("undeclared parameter `{}`", n.name),
        );
        d = if self.vocab.var(&n.name).is_some() {
            d.with_hint(format!(
                "`{0}` is a variable, not a parameter; a probability is written like `p{{{0} = 1}}`",
                n.name
            ))
        } else if let Some(s) =
            did_you_mean(&n.name, self.vocab.parameters.iter().map(String::as_str))
        {
            d.with_fix(format!("did you mean `{s}`?"), n.span, s)
        } else {
            d.with_hint("declare it in the model's `parameters`")
        };
        self.diags.push(d);
    }

    fn check_term(&mut self, t: &CfTerm) -> Option<VarId> {
        let v = self.check_var(&t.var);
        for a in &t.args {
            match a {
                CfArg::Set(s) => {
                    let w = self.check_var(&s.var);
                    self.check_level(w, &s.level);
                }
                CfArg::Nested(n) => {
                    self.check_term(n);
                }
                CfArg::Forall { var, bound, .. } => {
                    self.check_var(var);
                    self.check_var(bound);
                }
            }
        }
        v
    }

    fn check_shorthand(&mut self, s: &Shorthand) {
        let x = self.check_var(&s.treatment);
        let y = self.check_var(&s.outcome);
        for m in &s.fixed {
            let w = self.check_var(&m.var);
            self.check_level(w, &m.level);
        }
        for m in &s.mediators {
            self.check_var(m);
        }
        for o in &s.options {
            let target = match o.name {
                OptionName::Treat | OptionName::Control | OptionName::Ref => x,
                OptionName::Level | OptionName::Level0 => y,
            };
            self.check_level(target, &o.value);
        }
    }

    // ---- building (only called when there are no errors) ----------------------------

    fn build_term(&self, t: &CfTerm) -> Option<RTerm> {
        let var = self.vocab.var(&t.var.name)?;
        let mut args = Vec::with_capacity(t.args.len());
        for a in &t.args {
            args.push(match a {
                CfArg::Set(s) => RArg::Set {
                    var: self.vocab.var(&s.var.name)?,
                    level: s.level.value,
                    span: s.span,
                },
                CfArg::Nested(n) => RArg::Nested(self.build_term(n)?),
                CfArg::Forall { var, bound, span } => RArg::Forall {
                    var: self.vocab.var(&var.name)?,
                    bound: self.vocab.var(&bound.name)?,
                    span: *span,
                },
            });
        }
        // Stable sort by name; identical duplicates (W106) are then adjacent and merged
        // (conflicting duplicates are Q105 errors, so they never reach this point).
        args.sort_by(|a, b| self.vocab.name(a.var()).cmp(self.vocab.name(b.var())));
        args.dedup_by(|a, b| a.var() == b.var());
        Some(RTerm {
            var,
            args,
            span: t.span,
        })
    }

    fn build_prob(&self, p: &Prob) -> Option<RProb> {
        let mut events: Vec<REvent> = Vec::with_capacity(p.events.len());
        for e in &p.events {
            let ev = match e {
                Event::Counterfactual { term, level, span } => REvent::Counterfactual {
                    term: self.build_term(term)?,
                    level: level.value,
                    span: *span,
                },
                Event::Factual { var, level, span } => REvent::Factual {
                    var: self.vocab.var(&var.name)?,
                    level: level.value,
                    span: *span,
                },
            };
            let k = event_key(&ev);
            if !events.iter().any(|x| event_key(x) == k) {
                events.push(ev);
            }
        }
        Some(RProb {
            events,
            span: p.span,
        })
    }

    fn build_form(&self, e: &LinExpr) -> Option<LinearForm> {
        let mut b = FormBuilder::default();
        self.add_expr(e, &Rational::one(), &mut b)?;
        Some(b.finish())
    }

    fn add_expr(&self, e: &LinExpr, mult: &Rational, b: &mut FormBuilder) -> Option<()> {
        for t in &e.terms {
            let m = if t.sign == Sign::Minus {
                -mult.clone()
            } else {
                mult.clone()
            };
            match &t.body {
                TermBody::Constant { value, .. } => b.constant = &b.constant + &(&m * value),
                TermBody::Product {
                    coefficient,
                    factor,
                    ..
                } => {
                    let m = &m * coefficient;
                    match factor {
                        Factor::Prob(p) => b.add_prob(m, self.build_prob(p)?),
                        Factor::Group(g) => self.add_expr(&g.expr, &m, b)?,
                        Factor::Shorthand(s) => self.add_expr(&s.expand(), &m, b)?,
                        Factor::Parameter(n) => b.add_param(m, self.vocab.param(&n.name)?, n.span),
                    }
                }
            }
        }
        Some(())
    }
}

#[derive(Default)]
struct FormBuilder {
    terms: Vec<RLinTerm>,
    keys: HashMap<String, usize>,
    params: Vec<RParamTerm>,
    constant: Rational,
}

impl FormBuilder {
    fn add_prob(&mut self, c: Rational, p: RProb) {
        let key = prob_key(&p);
        match self.keys.get(&key) {
            Some(&i) => self.terms[i].coefficient = &self.terms[i].coefficient + &c,
            None => {
                self.keys.insert(key, self.terms.len());
                self.terms.push(RLinTerm {
                    coefficient: c,
                    prob: p,
                });
            }
        }
    }

    fn add_param(&mut self, c: Rational, param: ParamId, span: Span) {
        match self.params.iter_mut().find(|x| x.param == param) {
            Some(x) => x.coefficient = &x.coefficient + &c,
            None => self.params.push(RParamTerm {
                coefficient: c,
                param,
                span,
            }),
        }
    }

    fn finish(mut self) -> LinearForm {
        self.terms.retain(|t| !t.coefficient.is_zero());
        self.params.retain(|t| !t.coefficient.is_zero());
        LinearForm {
            terms: self.terms,
            parameters: self.params,
            constant: self.constant,
        }
    }
}

fn term_key(t: &RTerm, out: &mut String) {
    let _ = write!(out, "v{}(", t.var.0);
    for (i, a) in t.args.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match a {
            RArg::Set { var, level, .. } => {
                let _ = write!(out, "v{}={level}", var.0);
            }
            RArg::Nested(n) => term_key(n, out),
            RArg::Forall { var, bound, .. } => {
                let _ = write!(out, "v{}=@v{}", var.0, bound.0);
            }
        }
    }
    out.push(')');
}

fn event_key(e: &REvent) -> String {
    let mut s = String::new();
    match e {
        REvent::Counterfactual { term, level, .. } => {
            term_key(term, &mut s);
            let _ = write!(s, "={level}");
        }
        REvent::Factual { var, level, .. } => {
            let _ = write!(s, "v{}={level}", var.0);
        }
    }
    s
}

fn prob_key(p: &RProb) -> String {
    let mut keys: Vec<String> = p.events.iter().map(event_key).collect();
    keys.sort();
    keys.join(";")
}

// ---- printing back to the surface AST -------------------------------------------------

fn name(vocab: &Vocabulary, v: VarId, span: Span) -> Name {
    Name {
        name: vocab.name(v).to_string(),
        span,
    }
}

fn level(value: u32, span: Span) -> Level {
    Level { value, span }
}

impl RTerm {
    /// Back to a surface term (names from `vocab`).
    pub fn to_ast(&self, vocab: &Vocabulary) -> CfTerm {
        let args = self
            .args
            .iter()
            .map(|a| match a {
                RArg::Set {
                    var,
                    level: l,
                    span,
                } => CfArg::Set(SetArg {
                    var: name(vocab, *var, *span),
                    level: level(*l, *span),
                    span: *span,
                }),
                RArg::Nested(t) => CfArg::Nested(t.to_ast(vocab)),
                RArg::Forall { var, bound, span } => CfArg::Forall {
                    var: name(vocab, *var, *span),
                    bound: name(vocab, *bound, *span),
                    span: *span,
                },
            })
            .collect();
        CfTerm {
            var: name(vocab, self.var, self.span),
            args,
            span: self.span,
        }
    }
}

impl RProb {
    /// Back to a surface `p{...}`.
    pub fn to_ast(&self, vocab: &Vocabulary) -> Prob {
        let events = self
            .events
            .iter()
            .map(|e| match e {
                REvent::Counterfactual {
                    term,
                    level: l,
                    span,
                } => Event::Counterfactual {
                    term: term.to_ast(vocab),
                    level: level(*l, *span),
                    span: *span,
                },
                REvent::Factual {
                    var,
                    level: l,
                    span,
                } => Event::Factual {
                    var: name(vocab, *var, *span),
                    level: level(*l, *span),
                    span: *span,
                },
            })
            .collect();
        Prob {
            events,
            span: self.span,
        }
    }
}

impl LinearForm {
    /// True if the form is identically zero.
    pub fn is_zero(&self) -> bool {
        self.terms.is_empty() && self.parameters.is_empty() && self.constant.is_zero()
    }

    /// Back to a surface linear expression: probability terms, then parameters, then the
    /// constant; `0` for the zero form.
    pub fn to_ast(&self, vocab: &Vocabulary) -> LinExpr {
        let sp = Span::DUMMY;
        let mut terms = Vec::new();
        let mut push = |c: &Rational, factor: Option<Factor>| {
            let sign = if c.is_negative() {
                Sign::Minus
            } else {
                Sign::Plus
            };
            let body = match factor {
                Some(factor) => TermBody::Product {
                    coefficient: c.abs(),
                    coefficient_span: None,
                    factor,
                },
                None => TermBody::Constant {
                    value: c.abs(),
                    span: sp,
                },
            };
            terms.push(Term {
                sign,
                body,
                span: sp,
            });
        };
        for t in &self.terms {
            push(&t.coefficient, Some(Factor::Prob(t.prob.to_ast(vocab))));
        }
        for p in &self.parameters {
            let n = Name {
                name: vocab.param_name(p.param).to_string(),
                span: p.span,
            };
            push(&p.coefficient, Some(Factor::Parameter(n)));
        }
        if !self.constant.is_zero() || (self.terms.is_empty() && self.parameters.is_empty()) {
            push(&self.constant, None);
        }
        LinExpr { terms, span: sp }
    }

    /// Canonical text of the form (parses back as a `lin_expr`).
    pub fn print(&self, vocab: &Vocabulary) -> String {
        self.to_ast(vocab).to_string()
    }
}

impl ResolvedQuery {
    /// Canonical text of the resolved query: shorthands expanded, like terms combined,
    /// arguments sorted by name. (The `query_expanded` of the bound result additionally
    /// applies path completion, card E4.)
    pub fn print(&self, vocab: &Vocabulary) -> String {
        self.form.print(vocab)
    }
}

impl ResolvedConstraint {
    /// Canonical text of the resolved constraint.
    pub fn print(&self, vocab: &Vocabulary) -> String {
        match self {
            ResolvedConstraint::ResponseType { lhs, rel, rhs, .. } => {
                let rhs = match rhs {
                    RRhs::Term(t) => t.to_ast(vocab).to_string(),
                    RRhs::Level { level } => level.to_string(),
                };
                format!("{} {} {}", lhs.to_ast(vocab), rel, rhs)
            }
            ResolvedConstraint::Probability { lhs, rel, rhs, .. } => {
                format!("{} {} {}", lhs.print(vocab), rel, rhs.print(vocab))
            }
        }
    }
}
