//! Lexer: source text to tokens. Implements the lexical productions of the grammar
//! (`IDENT`, `NUMBER`/`LEVEL`, `REL`) with maximal munch. The grammar's `IDENT` is not
//! maximal, but the only place where that changes the language is an NDE/NIE outcome
//! glued to `via` (`Yvia M` = `Y via M`), which the parser splits.

use crate::{Code, Diagnostic, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tok {
    Ident,
    /// `NUMBER` (a `LEVEL` is a `NUMBER` made of digits only).
    Number,
    LBrace,
    RBrace,
    LParen,
    RParen,
    Semi,
    Comma,
    Plus,
    Minus,
    Star,
    Pipe,
    Arrow,
    /// `=` (assignment, or the relation `=`).
    Eq,
    EqEq,
    Ge,
    Le,
    Gt,
    Lt,
    Eof,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub kind: Tok,
    pub span: Span,
}

/// At most this many unexpected-character diagnostics are reported.
const MAX_CHAR_ERRORS: usize = 10;

pub(crate) fn lex(src: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    let b = src.as_bytes();
    let n = b.len();
    let mut toks = Vec::new();
    let mut errs = Vec::new();
    let mut i = 0;
    let digit = |j: usize| j < n && b[j].is_ascii_digit();
    while i < n {
        let c = match src[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        let one = |kind| (kind, 1usize);
        let (kind, len) = match c {
            ' ' | '\t' | '\r' | '\n' => {
                i += 1;
                continue;
            }
            'A'..='Z' | 'a'..='z' => {
                let mut j = i + 1;
                while j < n && b[j].is_ascii_alphanumeric() {
                    j += 1;
                }
                (Tok::Ident, j - i)
            }
            '0'..='9' | '.' if c != '.' || digit(i + 1) => {
                let mut j = i;
                while digit(j) {
                    j += 1;
                }
                if j < n && b[j] == b'.' && digit(j + 1) {
                    j += 1;
                    while digit(j) {
                        j += 1;
                    }
                }
                if j < n && b[j] == b'/' && digit(j + 1) {
                    j += 1;
                    while digit(j) {
                        j += 1;
                    }
                }
                (Tok::Number, j - i)
            }
            '{' => one(Tok::LBrace),
            '}' => one(Tok::RBrace),
            '(' => one(Tok::LParen),
            ')' => one(Tok::RParen),
            ';' => one(Tok::Semi),
            ',' => one(Tok::Comma),
            '+' => one(Tok::Plus),
            '*' => one(Tok::Star),
            '|' => one(Tok::Pipe),
            '-' if i + 1 < n && b[i + 1] == b'>' => (Tok::Arrow, 2),
            '-' => one(Tok::Minus),
            '=' if i + 1 < n && b[i + 1] == b'=' => (Tok::EqEq, 2),
            '=' => one(Tok::Eq),
            '>' if i + 1 < n && b[i + 1] == b'=' => (Tok::Ge, 2),
            '>' => one(Tok::Gt),
            '<' if i + 1 < n && b[i + 1] == b'=' => (Tok::Le, 2),
            '<' => one(Tok::Lt),
            '≥' => (Tok::Ge, c.len_utf8()),
            '≤' => (Tok::Le, c.len_utf8()),
            _ => {
                let span = Span::new(i, i + c.len_utf8());
                if errs.len() < MAX_CHAR_ERRORS {
                    errs.push(unexpected_char(c, span));
                }
                i += c.len_utf8();
                continue;
            }
        };
        toks.push(Token {
            kind,
            span: Span::new(i, i + len),
        });
        i += len;
    }
    toks.push(Token {
        kind: Tok::Eof,
        span: Span::new(n, n),
    });
    if errs.is_empty() {
        Ok(toks)
    } else {
        Err(errs)
    }
}

fn unexpected_char(c: char, span: Span) -> Diagnostic {
    let shown = if c.is_control() || c.is_whitespace() {
        format!("U+{:04X}", c as u32)
    } else {
        format!("`{c}`")
    };
    let d = Diagnostic::new(
        Code::UnexpectedChar,
        span,
        format!("unexpected character {shown}"),
    );
    match c {
        '!' | '≠' => {
            d.with_hint("`!=` (not equal) is not supported; use `>=`, `<=`, `==`, `>` or `<`")
        }
        '_' => {
            d.with_hint("names may contain only ASCII letters and digits (`[A-Za-z][A-Za-z0-9]*`)")
        }
        '[' | ']' => {
            d.with_hint("use `p{...}` for probabilities and `( ... )` for groups and arguments")
        }
        '−' | '–' | '—' => d.with_fix("use the ASCII minus sign `-`", span, "-"),
        '×' | '·' => d.with_fix("use `*` for multiplication", span, "*"),
        '/' => d.with_hint(
            "`/` is only allowed inside a rational number written without spaces, like `1/2`",
        ),
        '.' => d.with_hint("a decimal point must be followed by digits, like `0.5` or `.5`"),
        '"' | '\'' | '`' => d.with_hint("query strings are written without quotes"),
        '&' => d.with_hint("join events inside `p{...}` with `;`"),
        '^' => {
            d.with_hint("queries are linear: powers and products of probabilities are not allowed")
        }
        '\u{a0}' => d.with_fix(
            "replace the non-breaking space by a normal space",
            span,
            " ",
        ),
        c if c.is_alphabetic() => d.with_hint("names may contain only ASCII letters and digits"),
        _ => d,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(s: &str) -> Vec<Tok> {
        lex(s).unwrap().into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn tokens() {
        use Tok::*;
        assert_eq!(
            kinds("p{Y(X=1)=1}"),
            [Ident, LBrace, Ident, LParen, Ident, Eq, Number, RParen, Eq, Number, RBrace, Eof]
        );
        assert_eq!(kinds("X->Y"), [Ident, Arrow, Ident, Eof]);
        assert_eq!(
            kinds(">= <= == = > < ≥ ≤"),
            [Ge, Le, EqEq, Eq, Gt, Lt, Ge, Le, Eof]
        );
        assert_eq!(
            kinds("1/2 0.5 .25 2p"),
            [Number, Number, Number, Number, Ident, Eof]
        );
        assert!(lex("1 /2").is_err());
        assert_eq!(kinds("pX1"), [Ident, Eof]);
    }

    #[test]
    fn lex_errors() {
        let e = lex("Y_1 != 2").unwrap_err();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].span, Some(Span::new(1, 2)));
        assert_eq!(e[1].span, Some(Span::new(4, 5)));
        assert!(lex("1.").is_err());
        assert!(lex("a − b").unwrap_err()[0]
            .suggestion
            .as_ref()
            .unwrap()
            .edit
            .is_some());
    }
}
