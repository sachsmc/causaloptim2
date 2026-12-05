//! Canonical printer (`spec/query-language.md` §8). Byte-identical to
//! `spec/tools/ebnf.py::canonicalize` on every string the grammar derives (checked by the
//! inventory and corpus tests).

use std::fmt::{self, Display, Formatter, Write};

use crate::ast::*;

fn join<T: Display>(f: &mut Formatter<'_>, items: &[T], sep: &str) -> fmt::Result {
    for (i, x) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(sep)?;
        }
        write!(f, "{x}")?;
    }
    Ok(())
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl Display for Level {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}

impl Display for Query {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.expr)
    }
}

impl Display for LinExpr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (i, t) in self.terms.iter().enumerate() {
            match (i, t.sign) {
                (0, Sign::Plus) => {}
                (0, Sign::Minus) => f.write_char('-')?,
                (_, Sign::Plus) => f.write_str(" + ")?,
                (_, Sign::Minus) => f.write_str(" - ")?,
            }
            write!(f, "{}", t.body)?;
        }
        Ok(())
    }
}

impl Display for TermBody {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            TermBody::Constant { value, .. } => write!(f, "{value}"),
            TermBody::Product {
                coefficient,
                factor,
                ..
            } => {
                if !coefficient.is_one() {
                    write!(f, "{coefficient}*")?;
                }
                write!(f, "{factor}")
            }
        }
    }
}

impl Display for Factor {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Factor::Prob(p) => write!(f, "{p}"),
            Factor::Shorthand(s) => write!(f, "{s}"),
            Factor::Group(g) => write!(f, "({})", g.expr),
            Factor::Parameter(n) => write!(f, "{n}"),
        }
    }
}

impl Display for Prob {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("p{")?;
        join(f, &self.events, "; ")?;
        f.write_char('}')
    }
}

impl Display for Event {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Event::Counterfactual { term, level, .. } => write!(f, "{term} = {level}"),
            Event::Factual { var, level, .. } => write!(f, "{var} = {level}"),
        }
    }
}

impl Display for CfTerm {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}(", self.var)?;
        join(f, &self.args, ", ")?;
        f.write_char(')')
    }
}

impl Display for CfArg {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            CfArg::Set(s) => write!(f, "{s}"),
            CfArg::Nested(t) => write!(f, "{t}"),
            CfArg::Forall { var, bound, .. } => write!(f, "{var} = {bound}"),
        }
    }
}

impl Display for SetArg {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.var, self.level)
    }
}

impl Display for Shorthand {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}({} -> {}",
            self.kind.keyword(),
            self.treatment,
            self.outcome
        )?;
        match self.kind {
            ShorthandKind::Cde => {
                f.write_str(" | ")?;
                join(f, &self.fixed, ", ")?;
            }
            ShorthandKind::Nde | ShorthandKind::Nie => {
                f.write_str(" via ")?;
                join(f, &self.mediators, ", ")?;
            }
            ShorthandKind::Ate | ShorthandKind::Pns => {}
        }
        if !self.options.is_empty() {
            f.write_str("; ")?;
            join(f, &self.options, ", ")?;
        }
        f.write_char(')')
    }
}

impl Display for ShOption {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} = {}", self.name.keyword(), self.value)
    }
}

impl Display for Rel {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Display for Constraint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Constraint::ResponseType(c) => write!(f, "{c}"),
            Constraint::Probability(c) => write!(f, "{c}"),
        }
    }
}

impl Display for RtConstraint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} ", self.lhs, self.rel.rel)?;
        match &self.rhs {
            RtRhs::Term(t) => write!(f, "{t}"),
            RtRhs::Level(l) => write!(f, "{l}"),
        }
    }
}

impl Display for ProbConstraint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.lhs, self.rel.rel, self.rhs)
    }
}
