//! Typed surface AST (the parse tree of `spec/query-grammar.ebnf`, with byte spans).
//!
//! The AST keeps exactly what the canonical printer needs (`spec/query-language.md` §8):
//! argument and event order as written, shorthands unexpanded, groups kept. Normalisations
//! that the canonical form makes anyway are applied at parse time: a missing coefficient is
//! stored as `1`, a leading `+` as [`Sign::Plus`], `=` and `==` as [`Rel::Eq`], `≥`/`≤` as
//! [`Rel::Ge`]/[`Rel::Le`], levels as integers.
//!
//! JSON shape: enums are internally tagged with `"type"`; rationals are strings (`"1/2"`).

use serde::{Deserialize, Serialize};

use crate::{Rational, Span};

/// A variable, parameter or option name with its span.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Name {
    /// The identifier (`[A-Za-z][A-Za-z0-9]*`).
    pub name: String,
    /// Where it was written.
    pub span: Span,
}

/// A level index (`LEVEL ::= [0-9]+`; leading zeros are tolerated and dropped).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Level {
    /// The level.
    pub value: u32,
    /// Where it was written.
    pub span: Span,
}

/// A query: the target functional (start symbol `query`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    /// The linear expression.
    pub expr: LinExpr,
}

/// `lin_expr ::= first_term ( add_op term )*`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinExpr {
    /// At least one term.
    pub terms: Vec<Term>,
    /// Whole expression.
    pub span: Span,
}

/// The sign in front of a term (`add_op`, or the optional leading `sign`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sign {
    /// `+`, or no sign on the first term.
    Plus,
    /// `-`.
    Minus,
}

/// One signed term of a linear expression.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Term {
    /// Sign of the term.
    pub sign: Sign,
    /// Constant or `coefficient * factor`.
    pub body: TermBody,
    /// The term including its sign/operator.
    pub span: Span,
}

/// `term ::= coefficient "*"? factor | factor | constant`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TermBody {
    /// A rational constant `c` (meaning `c · Σ q`).
    Constant {
        /// Non-negative value.
        value: Rational,
        /// The literal.
        span: Span,
    },
    /// `coefficient * factor`; the coefficient is `1` if none was written.
    Product {
        /// Non-negative coefficient.
        coefficient: Rational,
        /// The coefficient literal, if one was written.
        coefficient_span: Option<Span>,
        /// The factor.
        factor: Factor,
    },
}

/// `factor ::= prob | shorthand | group | parameter`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Factor {
    /// `p{...}`.
    Prob(Prob),
    /// `ATE(...)`, `CDE(...)`, `NDE(...)`, `NIE(...)`, `PNS(...)`.
    Shorthand(Shorthand),
    /// `( lin_expr )`.
    Group(Group),
    /// A named sensitivity parameter (only valid in probability constraints, Q108).
    Parameter(Name),
}

/// `group ::= "(" lin_expr ")"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    /// Inner expression.
    pub expr: LinExpr,
    /// Including the parentheses.
    pub span: Span,
}

/// `prob ::= "p" "{" event ( ";" event )* "}"`: probability of the conjunction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prob {
    /// At least one event, in the order written.
    pub events: Vec<Event>,
    /// From `p` to `}`.
    pub span: Span,
}

/// `event ::= cf_event | obs_event`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// `V(args) = v`: a potential-outcome statement.
    Counterfactual {
        /// `V(args)`.
        term: CfTerm,
        /// `v`.
        level: Level,
        /// Whole event.
        span: Span,
    },
    /// `V = v`: a factual statement.
    Factual {
        /// `V`.
        var: Name,
        /// `v`.
        level: Level,
        /// Whole event.
        span: Span,
    },
}

impl Event {
    /// Span of the whole event.
    pub fn span(&self) -> Span {
        match self {
            Event::Counterfactual { span, .. } | Event::Factual { span, .. } => *span,
        }
    }

    /// The level the event asserts.
    pub fn level(&self) -> &Level {
        match self {
            Event::Counterfactual { level, .. } | Event::Factual { level, .. } => level,
        }
    }
}

/// `cf_term ::= IDENT "(" cf_arg ( "," cf_arg )* ")"` (and `rt_term`, which differs only
/// in also allowing [`CfArg::Forall`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfTerm {
    /// The outcome variable `V`.
    pub var: Name,
    /// At least one argument, in the order written.
    pub args: Vec<CfArg>,
    /// From `V` to `)`.
    pub span: Span,
}

/// One argument of a counterfactual term.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CfArg {
    /// `W = w`.
    Set(SetArg),
    /// `W(...)`.
    Nested(CfTerm),
    /// `W = V` (level quantifier). Only produced inside response-type constraints
    /// (`forall_arg`); never inside a query or a probability constraint.
    Forall {
        /// `W`.
        var: Name,
        /// `V`, the name binding the quantified level.
        bound: Name,
        /// Whole argument.
        span: Span,
    },
}

impl CfArg {
    /// The argument variable `W`.
    pub fn var(&self) -> &Name {
        match self {
            CfArg::Set(s) => &s.var,
            CfArg::Nested(t) => &t.var,
            CfArg::Forall { var, .. } => var,
        }
    }

    /// Span of the whole argument.
    pub fn span(&self) -> Span {
        match self {
            CfArg::Set(s) => s.span,
            CfArg::Nested(t) => t.span,
            CfArg::Forall { span, .. } => *span,
        }
    }
}

/// `set_arg ::= IDENT "=" LEVEL`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetArg {
    /// `W`.
    pub var: Name,
    /// `w`.
    pub level: Level,
    /// Whole argument.
    pub span: Span,
}

/// Which named shorthand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShorthandKind {
    /// Average treatment effect.
    #[serde(rename = "ATE")]
    Ate,
    /// Controlled direct effect.
    #[serde(rename = "CDE")]
    Cde,
    /// Natural direct effect.
    #[serde(rename = "NDE")]
    Nde,
    /// Natural indirect effect.
    #[serde(rename = "NIE")]
    Nie,
    /// Probability of necessity and sufficiency.
    #[serde(rename = "PNS")]
    Pns,
}

impl ShorthandKind {
    /// The keyword.
    pub const fn keyword(self) -> &'static str {
        match self {
            ShorthandKind::Ate => "ATE",
            ShorthandKind::Cde => "CDE",
            ShorthandKind::Nde => "NDE",
            ShorthandKind::Nie => "NIE",
            ShorthandKind::Pns => "PNS",
        }
    }

    /// From the keyword.
    pub fn from_keyword(s: &str) -> Option<Self> {
        Some(match s {
            "ATE" => ShorthandKind::Ate,
            "CDE" => ShorthandKind::Cde,
            "NDE" => ShorthandKind::Nde,
            "NIE" => ShorthandKind::Nie,
            "PNS" => ShorthandKind::Pns,
            _ => return None,
        })
    }

    /// Whether the option is allowed for this shorthand (`spec/query-language.md` §4.3).
    pub fn allows(self, opt: OptionName) -> bool {
        match opt {
            OptionName::Treat | OptionName::Control | OptionName::Level => true,
            OptionName::Level0 => self == ShorthandKind::Pns,
            OptionName::Ref => matches!(self, ShorthandKind::Nde | ShorthandKind::Nie),
        }
    }
}

/// A named shorthand, e.g. `NDE(X -> Y via M; ref = 1)`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shorthand {
    /// Which shorthand.
    pub kind: ShorthandKind,
    /// `X` in `X -> Y`.
    pub treatment: Name,
    /// `Y` in `X -> Y`.
    pub outcome: Name,
    /// CDE only: the fixed mediators `M1 = m1, ...` (empty otherwise).
    pub fixed: Vec<SetArg>,
    /// NDE/NIE only: the mediators after `via` (empty otherwise).
    pub mediators: Vec<Name>,
    /// Options after `;`, in the order written.
    pub options: Vec<ShOption>,
    /// From the keyword to `)`.
    pub span: Span,
}

impl Shorthand {
    /// The value of an option: the first occurrence if written, else `None`.
    pub fn option(&self, name: OptionName) -> Option<&Level> {
        self.options
            .iter()
            .find(|o| o.name == name)
            .map(|o| &o.value)
    }
}

/// An option name (`OPTION_NAME`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptionName {
    /// Treatment level `t` of X (default 1).
    Treat,
    /// Control level `c` of X (default 0).
    Control,
    /// Outcome level `y` of Y (default 1).
    Level,
    /// PNS only: outcome level `y0` under control (default 0).
    Level0,
    /// NDE/NIE only: reference level `r` of X (NDE: `c`, NIE: `t`).
    Ref,
}

impl OptionName {
    /// The keyword.
    pub const fn keyword(self) -> &'static str {
        match self {
            OptionName::Treat => "treat",
            OptionName::Control => "control",
            OptionName::Level => "level",
            OptionName::Level0 => "level0",
            OptionName::Ref => "ref",
        }
    }

    /// All option names.
    pub const ALL: [OptionName; 5] = [
        OptionName::Treat,
        OptionName::Control,
        OptionName::Level,
        OptionName::Level0,
        OptionName::Ref,
    ];

    /// From the keyword.
    pub fn from_keyword(s: &str) -> Option<Self> {
        OptionName::ALL.into_iter().find(|o| o.keyword() == s)
    }
}

/// `sh_option ::= OPTION_NAME "=" LEVEL`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShOption {
    /// Which option.
    pub name: OptionName,
    /// The option keyword.
    pub name_span: Span,
    /// Its value.
    pub value: Level,
    /// Whole option.
    pub span: Span,
}

/// One constraint (start symbol `constraint`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Constraint {
    /// Response-type restriction, e.g. `X(Z = 1) >= X(Z = 0)`.
    ResponseType(RtConstraint),
    /// Linear constraint on probabilities, e.g. `p{X(Z = 1) = 0; X(Z = 0) = 1} <= delta`.
    Probability(ProbConstraint),
}

impl Constraint {
    /// Span of the whole constraint.
    pub fn span(&self) -> Span {
        match self {
            Constraint::ResponseType(c) => c.span,
            Constraint::Probability(c) => c.span,
        }
    }
}

/// `rt_constraint ::= rt_term REL rt_rhs`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RtConstraint {
    /// Left-hand term.
    pub lhs: CfTerm,
    /// Relation.
    pub rel: RelOp,
    /// Right-hand term or level.
    pub rhs: RtRhs,
    /// Whole constraint.
    pub span: Span,
}

/// `rt_rhs ::= rt_term | rt_level`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RtRhs {
    /// A term.
    Term(CfTerm),
    /// A level of the left-hand outcome.
    Level(Level),
}

/// `prob_constraint ::= lin_expr REL lin_expr`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbConstraint {
    /// Left-hand side.
    pub lhs: LinExpr,
    /// Relation (strict relations are Q110).
    pub rel: RelOp,
    /// Right-hand side.
    pub rhs: LinExpr,
    /// Whole constraint.
    pub span: Span,
}

/// A relation with its span.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelOp {
    /// Which relation.
    pub rel: Rel,
    /// The operator as written.
    pub span: Span,
}

/// A relation (`REL`). `=` and `==` are both [`Rel::Eq`]; `≥`/`≤` are [`Rel::Ge`]/[`Rel::Le`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rel {
    /// `>=`
    #[serde(rename = ">=")]
    Ge,
    /// `<=`
    #[serde(rename = "<=")]
    Le,
    /// `==` (or `=`)
    #[serde(rename = "==")]
    Eq,
    /// `>`
    #[serde(rename = ">")]
    Gt,
    /// `<`
    #[serde(rename = "<")]
    Lt,
}

impl Rel {
    /// Canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Rel::Ge => ">=",
            Rel::Le => "<=",
            Rel::Eq => "==",
            Rel::Gt => ">",
            Rel::Lt => "<",
        }
    }

    /// True for `>` and `<`.
    pub const fn is_strict(self) -> bool {
        matches!(self, Rel::Gt | Rel::Lt)
    }

    /// Whether `a REL b` holds for integers.
    pub fn holds(self, a: u32, b: u32) -> bool {
        match self {
            Rel::Ge => a >= b,
            Rel::Le => a <= b,
            Rel::Eq => a == b,
            Rel::Gt => a > b,
            Rel::Lt => a < b,
        }
    }
}

/// Reserved words (`spec/query-language.md` §2): never valid variable or parameter names.
pub const RESERVED: [&str; 7] = ["p", "ATE", "CDE", "NDE", "NIE", "PNS", "via"];

/// True if `s` is a reserved word.
pub fn is_reserved(s: &str) -> bool {
    RESERVED.contains(&s)
}

/// True if `s` is a valid identifier (`[A-Za-z][A-Za-z0-9]*`); reserved words included.
pub fn is_ident(s: &str) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphabetic()) && b.all(|c| c.is_ascii_alphanumeric())
}
