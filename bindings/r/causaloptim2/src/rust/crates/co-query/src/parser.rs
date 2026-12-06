//! Recursive-descent parser for `spec/query-grammar.ebnf`.
//!
//! The grammar is LL(4) on the token stream (the only look-ahead beyond one token decides
//! between a response-type constraint whose outcome is named like a shorthand keyword and
//! a shorthand), so a hand-written parser gives exact, stable diagnostics without a parser
//! combinator dependency. Every function either consumes at least one token or returns an
//! error, recursion is bounded by [`MAX_DEPTH`], and all slicing is on token boundaries
//! produced by the lexer, so the parser cannot loop, overflow the stack or panic.

use crate::ast::*;
use crate::lexer::{lex, Tok, Token};
use crate::rational::{NumberError, Rational};
use crate::{did_you_mean, Code, Diagnostic, Span};

/// Maximum nesting depth of groups, counterfactual arguments and shorthands (Q006).
pub const MAX_DEPTH: usize = 64;

type R<T> = Result<T, Diagnostic>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    /// Inside a query or a probability constraint: arguments are `set_arg | nested_arg`.
    Prob,
    /// Inside a response-type constraint: `forall_arg` is also allowed.
    Rt,
}

struct Parser<'s> {
    src: &'s str,
    toks: Vec<Token>,
    pos: usize,
    depth: usize,
}

/// Parse a query (start symbol `query`). Syntax errors only (Q001–Q004, Q006, Q103); see
/// [`check_query`](crate::check_query) for well-formedness.
pub fn parse_query_ast(src: &str) -> Result<Query, Vec<Diagnostic>> {
    let mut p = Parser::new(src)?;
    let expr = p.lin_expr().map_err(|d| vec![d])?;
    p.expect_end("`+`, `-` or the end of the query", true)
        .map_err(|d| vec![d])?;
    Ok(Query { expr })
}

/// Parse one constraint (start symbol `constraint`). Syntax errors only.
pub fn parse_constraint_ast(src: &str) -> Result<Constraint, Vec<Diagnostic>> {
    let mut p = Parser::new(src)?;
    let c = p.constraint().map_err(|d| vec![d])?;
    p.expect_end("the end of the constraint", false)
        .map_err(|d| vec![d])?;
    Ok(c)
}

fn closer(open: Tok) -> &'static str {
    if open == Tok::LParen {
        ")"
    } else {
        "}"
    }
}

/// Bracket balance is checked before parsing so that the diagnostic points at the
/// offending bracket rather than at the token where the parser gives up.
fn check_brackets(src: &str, toks: &[Token]) -> Result<(), Diagnostic> {
    let mut stack: Vec<Token> = Vec::new();
    for t in toks {
        match t.kind {
            Tok::LParen | Tok::LBrace => stack.push(*t),
            Tok::RParen | Tok::RBrace => {
                let found = if t.kind == Tok::RParen { ")" } else { "}" };
                match stack.pop() {
                    Some(open) if closer(open.kind) == found => {}
                    Some(open) => {
                        let want = closer(open.kind);
                        let opened = if open.kind == Tok::LParen { "(" } else { "{" };
                        return Err(Diagnostic::new(
                            Code::UnbalancedBracket,
                            t.span,
                            format!("mismatched brackets: expected `{want}` to close the `{opened}` opened before, found `{found}`"),
                        )
                        .with_fix(format!("replace `{found}` by `{want}`"), t.span, want));
                    }
                    None => {
                        return Err(Diagnostic::new(
                            Code::UnbalancedBracket,
                            t.span,
                            format!("unmatched `{found}`"),
                        )
                        .with_fix(
                            format!("remove this `{found}`"),
                            t.span,
                            "",
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(open) = stack.pop() {
        let want = closer(open.kind);
        let opened = if open.kind == Tok::LParen { "(" } else { "{" };
        let end = src.trim_end().len();
        return Err(Diagnostic::new(
            Code::UnbalancedBracket,
            open.span,
            format!("unclosed `{opened}`"),
        )
        .with_fix(format!("add `{want}`"), Span::new(end, end), want));
    }
    Ok(())
}

impl<'s> Parser<'s> {
    fn new(src: &'s str) -> Result<Self, Vec<Diagnostic>> {
        let toks = lex(src)?;
        check_brackets(src, &toks).map_err(|d| vec![d])?;
        Ok(Parser {
            src,
            toks,
            pos: 0,
            depth: 0,
        })
    }

    // ---- token helpers ---------------------------------------------------------------

    fn peek(&self) -> Token {
        self.toks[self.pos.min(self.toks.len() - 1)]
    }

    fn peek_at(&self, k: usize) -> Token {
        self.toks[(self.pos + k).min(self.toks.len() - 1)]
    }

    fn bump(&mut self) -> Token {
        let t = self.peek();
        if t.kind != Tok::Eof {
            self.pos += 1;
        }
        t
    }

    fn last_end(&self) -> usize {
        if self.pos == 0 {
            0
        } else {
            self.toks[self.pos - 1].span.end
        }
    }

    fn text(&self, t: Token) -> &'s str {
        t.span.slice(self.src)
    }

    fn describe(&self, t: Token) -> String {
        match t.kind {
            Tok::Eof => "the end of the input".to_string(),
            Tok::Number => format!("the number `{}`", self.text(t)),
            _ => format!("`{}`", self.text(t)),
        }
    }

    fn enter(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Diagnostic::new(
                Code::LimitExceeded,
                self.peek().span,
                format!("nesting is deeper than {MAX_DEPTH} levels"),
            ));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    /// "expected X, found Y" (Q003), or "unexpected end of input" (Q004) at the last token.
    fn expected(&self, what: &str) -> Diagnostic {
        let t = self.peek();
        if t.kind != Tok::Eof {
            return Diagnostic::new(
                Code::UnexpectedToken,
                t.span,
                format!("expected {what}, found {}", self.describe(t)),
            );
        }
        if self.pos == 0 {
            return Diagnostic::new(
                Code::UnexpectedEnd,
                Span::new(0, self.src.len()),
                format!("empty input: expected {what}"),
            );
        }
        let prev = self.toks[self.pos - 1];
        Diagnostic::new(
            Code::UnexpectedEnd,
            prev.span,
            format!(
                "unexpected end of input after {}: expected {what}",
                self.describe(prev)
            ),
        )
    }

    fn expect(&mut self, kind: Tok, what: &str) -> R<Token> {
        if self.peek().kind == kind {
            Ok(self.bump())
        } else if kind == Tok::Eq && self.peek().kind == Tok::EqEq {
            let t = self.peek();
            Err(self
                .expected(what)
                .with_fix("use a single `=` here", t.span, "="))
        } else if kind == Tok::Arrow
            && self.peek().kind == Tok::Minus
            && self.peek_at(1).kind == Tok::Gt
        {
            let span = self.peek().span.join(self.peek_at(1).span);
            Err(self
                .expected(what)
                .with_fix("write `->` without a space", span, "->"))
        } else {
            Err(self.expected(what))
        }
    }

    fn name(&mut self, what: &str) -> R<Name> {
        if self.peek().kind == Tok::Ident {
            let t = self.bump();
            Ok(Name {
                name: self.text(t).to_string(),
                span: t.span,
            })
        } else {
            Err(self.expected(what))
        }
    }

    fn expect_end(&mut self, what: &str, query: bool) -> R<()> {
        let t = self.peek();
        if t.kind == Tok::Eof {
            return Ok(());
        }
        let d = self.expected(what);
        Err(match t.kind {
            Tok::Ge | Tok::Le | Tok::EqEq | Tok::Eq | Tok::Gt | Tok::Lt if query => {
                d.with_hint("a query is a linear expression; relations belong in constraints")
            }
            Tok::Ge | Tok::Le | Tok::EqEq | Tok::Eq | Tok::Gt | Tok::Lt => {
                d.with_hint("a constraint has exactly one relation")
            }
            Tok::Ident | Tok::Number | Tok::LParen if query => d.with_fix(
                "join terms with `+` or `-`",
                Span::new(t.span.start, t.span.start),
                "+ ",
            ),
            _ => d,
        })
    }

    // ---- lexical values --------------------------------------------------------------

    fn number(&mut self) -> R<(Rational, Span)> {
        let t = self.bump();
        match Rational::parse_number(self.text(t)) {
            Ok(r) => Ok((r, t.span)),
            Err(NumberError::ZeroDenominator) => Err(Diagnostic::new(
                Code::ZeroDenominator,
                t.span,
                format!("zero denominator in the rational number `{}`", self.text(t)),
            )),
            Err(NumberError::Malformed) => Err(Diagnostic::new(
                Code::UnexpectedToken,
                t.span,
                format!("malformed number `{}`", self.text(t)),
            )),
        }
    }

    fn level(&mut self) -> R<Level> {
        let t = self.peek();
        let what = "a level (0, 1, ...)";
        match t.kind {
            Tok::Number => {
                let txt = self.text(t);
                if !txt.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(Diagnostic::new(
                        Code::UnexpectedToken,
                        t.span,
                        format!("expected {what}, found the number `{txt}`: levels are non-negative integers"),
                    ));
                }
                self.bump();
                let digits = txt.trim_start_matches('0');
                let value = if digits.is_empty() {
                    Ok(0)
                } else {
                    digits.parse::<u32>()
                };
                match value {
                    Ok(value) => Ok(Level {
                        value,
                        span: t.span,
                    }),
                    Err(_) => Err(Diagnostic::new(
                        Code::LimitExceeded,
                        t.span,
                        format!("level `{txt}` is too large"),
                    )),
                }
            }
            Tok::Minus => Err(self
                .expected(what)
                .with_hint("levels are non-negative integers 0, 1, ..., levels - 1")),
            _ => Err(self.expected(what)),
        }
    }

    fn rel(&mut self, what: &str) -> R<RelOp> {
        let t = self.peek();
        let rel = match t.kind {
            Tok::Ge => Rel::Ge,
            Tok::Le => Rel::Le,
            Tok::Eq | Tok::EqEq => Rel::Eq,
            Tok::Gt => Rel::Gt,
            Tok::Lt => Rel::Lt,
            _ => return Err(self.expected(what)),
        };
        self.bump();
        Ok(RelOp { rel, span: t.span })
    }

    // ---- linear expressions ----------------------------------------------------------

    fn lin_expr(&mut self) -> R<LinExpr> {
        self.enter()?;
        let start = self.peek().span.start;
        let mut terms = Vec::new();
        let (sign, op) = match self.peek().kind {
            Tok::Plus => (Sign::Plus, Some(self.bump().span)),
            Tok::Minus => (Sign::Minus, Some(self.bump().span)),
            _ => (Sign::Plus, None),
        };
        terms.push(self.term(sign, op)?);
        loop {
            let sign = match self.peek().kind {
                Tok::Plus => Sign::Plus,
                Tok::Minus => Sign::Minus,
                _ => break,
            };
            let op = self.bump().span;
            terms.push(self.term(sign, Some(op))?);
        }
        self.leave();
        Ok(LinExpr {
            terms,
            span: Span::new(start, self.last_end()),
        })
    }

    fn term(&mut self, sign: Sign, op: Option<Span>) -> R<Term> {
        let start = op.map_or(self.peek().span.start, |s| s.start);
        let body = if self.peek().kind == Tok::Number {
            let (value, span) = self.number()?;
            match self.peek().kind {
                Tok::Star => {
                    self.bump();
                    let factor = self.factor(
                        "a probability `p{...}`, a shorthand, a parameter or `(` after `*`",
                    )?;
                    TermBody::Product {
                        coefficient: value,
                        coefficient_span: Some(span),
                        factor,
                    }
                }
                Tok::Ident | Tok::LParen => {
                    let factor = self.factor("a term")?;
                    TermBody::Product {
                        coefficient: value,
                        coefficient_span: Some(span),
                        factor,
                    }
                }
                _ => TermBody::Constant { value, span },
            }
        } else {
            let what = if op.is_some() {
                "a term (a probability `p{...}`, a number, a shorthand, a parameter or `(`)"
            } else {
                "a probability `p{...}`, a number, a shorthand, a parameter or `(`"
            };
            let factor = self.factor(what)?;
            TermBody::Product {
                coefficient: Rational::one(),
                coefficient_span: None,
                factor,
            }
        };
        Ok(Term {
            sign,
            body,
            span: Span::new(start, self.last_end()),
        })
    }

    fn factor(&mut self, what: &str) -> R<Factor> {
        let t = self.peek();
        match t.kind {
            Tok::Ident => {
                let name = self.text(t);
                let next = self.peek_at(1);
                if name == "p" && next.kind == Tok::LBrace {
                    return Ok(Factor::Prob(self.prob()?));
                }
                if next.kind == Tok::LParen {
                    if let Some(kind) = ShorthandKind::from_keyword(name) {
                        return Ok(Factor::Shorthand(self.shorthand(kind)?));
                    }
                    let d = Diagnostic::new(
                        Code::UnexpectedToken,
                        t.span.join(next.span),
                        format!("expected {what}, found the counterfactual `{name}(...)`"),
                    );
                    return Err(if name == "p" {
                        d.with_hint("probabilities are written with braces: `p{...}`")
                    } else {
                        d.with_hint(format!("a counterfactual must be inside an event, as in `p{{{name}(...) = 1}}`"))
                    });
                }
                if next.kind == Tok::LBrace {
                    return Err(Diagnostic::new(
                        Code::UnexpectedToken,
                        t.span,
                        format!(
                            "expected {what}, found `{name}{{`: only `p` is followed by braces"
                        ),
                    )
                    .with_fix("write `p{...}`", t.span, "p"));
                }
                self.bump();
                Ok(Factor::Parameter(Name {
                    name: name.to_string(),
                    span: t.span,
                }))
            }
            Tok::LParen => {
                let open = self.bump();
                let expr = self.lin_expr()?;
                let close = self.expect(Tok::RParen, "`+`, `-` or `)`")?;
                Ok(Factor::Group(Group {
                    expr,
                    span: open.span.join(close.span),
                }))
            }
            _ => Err(self.expected(what)),
        }
    }

    // ---- probabilities and events ----------------------------------------------------

    fn prob(&mut self) -> R<Prob> {
        let p = self.bump();
        self.bump(); // `{`
        let mut events = vec![self.event()?];
        loop {
            match self.peek().kind {
                Tok::Semi => {
                    self.bump();
                    events.push(self.event()?);
                }
                Tok::RBrace => break,
                Tok::Comma => {
                    let t = self.peek();
                    return Err(self.expected("`;` or `}`").with_fix(
                        "join events with `;`",
                        t.span,
                        ";",
                    ));
                }
                _ => return Err(self.expected("`;` or `}`")),
            }
        }
        let close = self.bump();
        Ok(Prob {
            events,
            span: p.span.join(close.span),
        })
    }

    fn event(&mut self) -> R<Event> {
        let var = self.name("an event such as `Y = 1` or `Y(X = 1) = 1`")?;
        match self.peek().kind {
            Tok::LParen => {
                let term = self.cf_term_rest(var, Ctx::Prob)?;
                self.expect(Tok::Eq, "`=` and the level of the counterfactual")?;
                let level = self.level()?;
                let span = term.span.join(level.span);
                Ok(Event::Counterfactual { term, level, span })
            }
            Tok::Eq => {
                self.bump();
                let level = self.level()?;
                let span = var.span.join(level.span);
                Ok(Event::Factual { var, level, span })
            }
            _ => Err({
                let t = self.peek();
                let d = self.expected("`(` or `=` after the variable name");
                if t.kind == Tok::EqEq {
                    d.with_fix("use a single `=` inside `p{...}`", t.span, "=")
                } else {
                    d
                }
            }),
        }
    }

    /// `IDENT "(" arg ("," arg)* ")"` with the name already consumed.
    fn cf_term_rest(&mut self, var: Name, ctx: Ctx) -> R<CfTerm> {
        self.enter()?;
        self.bump(); // `(`
        let mut args = Vec::new();
        loop {
            args.push(self.cf_arg(ctx)?);
            match self.peek().kind {
                Tok::Comma => {
                    self.bump();
                }
                Tok::RParen => break,
                _ => return Err(self.expected("`,` or `)`")),
            }
        }
        let close = self.bump();
        self.leave();
        let span = var.span.join(close.span);
        Ok(CfTerm { var, args, span })
    }

    fn cf_arg(&mut self, ctx: Ctx) -> R<CfArg> {
        let var = self.name("an argument such as `X = 1` or `M(X = 0)`")?;
        match self.peek().kind {
            Tok::LParen => Ok(CfArg::Nested(self.cf_term_rest(var, ctx)?)),
            Tok::Eq => {
                self.bump();
                let t = self.peek();
                if t.kind == Tok::Ident {
                    if ctx == Ctx::Rt {
                        let bound = self.name("a level or a variable name")?;
                        let span = var.span.join(bound.span);
                        return Ok(CfArg::Forall { var, bound, span });
                    }
                    return Err(self.expected("a level (0, 1, ...)").with_hint(
                        "level quantifiers `W = V` are only allowed in response-type constraints",
                    ));
                }
                let level = self.level()?;
                let span = var.span.join(level.span);
                Ok(CfArg::Set(SetArg { var, level, span }))
            }
            _ => Err({
                let t = self.peek();
                let d = self.expected("`=` or `(` after the argument name");
                if t.kind == Tok::EqEq {
                    d.with_fix("use a single `=` in an argument", t.span, "=")
                } else {
                    d
                }
            }),
        }
    }

    fn set_arg(&mut self) -> R<SetArg> {
        let var = self.name("a fixed mediator such as `M = 0`")?;
        self.expect(Tok::Eq, "`=`")?;
        let level = self.level()?;
        let span = var.span.join(level.span);
        Ok(SetArg { var, level, span })
    }

    // ---- shorthands ------------------------------------------------------------------

    fn shorthand(&mut self, kind: ShorthandKind) -> R<Shorthand> {
        self.enter()?;
        let kw = self.bump();
        self.bump(); // `(`
        let treatment = self.name("the treatment variable, as in `X -> Y`")?;
        self.expect(Tok::Arrow, "`->`")?;
        let mut outcome = self.name("the outcome variable, as in `X -> Y`")?;
        let mut fixed = Vec::new();
        let mut mediators = Vec::new();
        let mut after = "`;` (options) or `)`";
        match kind {
            ShorthandKind::Cde => {
                self.expect(
                    Tok::Pipe,
                    "`|` and the fixed mediators, as in `CDE(X -> Y | M = 0)`",
                )?;
                fixed.push(self.set_arg()?);
                while self.peek().kind == Tok::Comma {
                    self.bump();
                    fixed.push(self.set_arg()?);
                }
                after = "`,`, `;` (options) or `)`";
            }
            ShorthandKind::Nde | ShorthandKind::Nie => {
                let t = self.peek();
                if t.kind == Tok::Ident && self.text(t) == "via" {
                    self.bump();
                } else if outcome.name.len() > 3
                    && outcome.name.ends_with("via")
                    && t.kind == Tok::Ident
                {
                    // `IDENT` is not maximal in the grammar (only keywords must not be followed
                    // by an alphanumeric character), so `Yvia M` derives as `Y via M`; the
                    // reference recogniser accepts it. Split the outcome token accordingly.
                    let cut = outcome.name.len() - 3;
                    outcome = Name {
                        name: outcome.name[..cut].to_string(),
                        span: Span::new(outcome.span.start, outcome.span.start + cut),
                    };
                } else {
                    return Err(self.expected("`via` and the mediators, as in `NDE(X -> Y via M)`"));
                }
                mediators.push(self.name("a mediator name")?);
                while self.peek().kind == Tok::Comma {
                    self.bump();
                    mediators.push(self.name("a mediator name")?);
                }
                after = "`,`, `;` (options) or `)`";
            }
            ShorthandKind::Ate | ShorthandKind::Pns => {}
        }
        let mut options = Vec::new();
        if self.peek().kind == Tok::Semi {
            self.bump();
            options.push(self.sh_option()?);
            while self.peek().kind == Tok::Comma {
                self.bump();
                options.push(self.sh_option()?);
            }
            after = "`,` or `)`";
        }
        let close = self.expect(Tok::RParen, after)?;
        self.leave();
        Ok(Shorthand {
            kind,
            treatment,
            outcome,
            fixed,
            mediators,
            options,
            span: kw.span.join(close.span),
        })
    }

    fn sh_option(&mut self) -> R<ShOption> {
        let what = "an option (`treat`, `control`, `level`, `level0` or `ref`)";
        let t = self.peek();
        if t.kind != Tok::Ident {
            return Err(self.expected(what));
        }
        let txt = self.text(t);
        let Some(name) = OptionName::from_keyword(txt) else {
            let d = Diagnostic::new(
                Code::UnexpectedToken,
                t.span,
                format!("unknown shorthand option `{txt}`"),
            );
            return Err(
                match did_you_mean(txt, OptionName::ALL.iter().map(|o| o.keyword())) {
                    Some(s) => d.with_fix(format!("did you mean `{s}`?"), t.span, s),
                    None => {
                        d.with_hint("options are `treat`, `control`, `level`, `level0` and `ref`")
                    }
                },
            );
        };
        self.bump();
        self.expect(Tok::Eq, "`=`")?;
        let value = self.level()?;
        Ok(ShOption {
            name,
            name_span: t.span,
            span: t.span.join(value.span),
            value,
        })
    }

    // ---- constraints -----------------------------------------------------------------

    fn constraint(&mut self) -> R<Constraint> {
        let t0 = self.peek();
        let looks_like_shorthand = ShorthandKind::from_keyword(self.text(t0)).is_some()
            && self.peek_at(2).kind == Tok::Ident
            && self.peek_at(3).kind == Tok::Arrow;
        let rel_what = "a relation (`>=`, `<=`, `==`, `>` or `<`)";
        if t0.kind == Tok::Ident && self.peek_at(1).kind == Tok::LParen && !looks_like_shorthand {
            let start = t0.span.start;
            let var = self.name("a variable")?;
            let lhs = self.cf_term_rest(var, Ctx::Rt)?;
            let rel = match self.rel(rel_what) {
                Ok(r) => r,
                Err(d) if matches!(self.peek().kind, Tok::Plus | Tok::Minus) => {
                    return Err(d.with_hint(
                        "a response-type constraint compares two terms; write linear constraints with `p{...}`",
                    ))
                }
                Err(d) => return Err(d),
            };
            let t = self.peek();
            let rhs = match t.kind {
                Tok::Number => RtRhs::Level(self.level()?),
                Tok::Ident if self.peek_at(1).kind == Tok::LParen => {
                    let var = self.name("a variable")?;
                    RtRhs::Term(self.cf_term_rest(var, Ctx::Rt)?)
                }
                _ => return Err(self.expected("a term such as `X(Z = 0)` or a level")),
            };
            Ok(Constraint::ResponseType(RtConstraint {
                lhs,
                rel,
                rhs,
                span: Span::new(start, self.last_end()),
            }))
        } else {
            let start = t0.span.start;
            let lhs = self.lin_expr()?;
            let rel = self.rel(rel_what)?;
            let rhs = self.lin_expr()?;
            Ok(Constraint::Probability(ProbConstraint {
                lhs,
                rel,
                rhs,
                span: Span::new(start, self.last_end()),
            }))
        }
    }
}
