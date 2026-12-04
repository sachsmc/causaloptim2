"""Reference recogniser for spec/query-grammar.ebnf.

Reads the EBNF file directly (W3C-style notation, see the header of the
grammar) and parses strings against any production by exhaustive
backtracking, so a string is accepted iff the grammar as written derives it.

Conventions implemented (stated normatively in the grammar header):
  * UPPER_CASE productions are lexical (no inner whitespace);
  * in other productions optional whitespace may precede every literal,
    character class and reference to a lexical production;
  * an all-letter literal is a keyword (must not be followed by [A-Za-z0-9]).

This is a specification tool, not the engine parser (card E1 implements the
production parser in Rust). It also contains the canonical printer
(spec/query-language.md section 8), used for the inventory and the model hash.

Standard library only.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path

SPEC_DIR = Path(__file__).resolve().parent.parent
GRAMMAR_PATH = SPEC_DIR / "query-grammar.ebnf"

WS = " \t\r\n"


# --------------------------------------------------------------------------
# Grammar AST
# --------------------------------------------------------------------------

@dataclass(frozen=True)
class Lit:
    text: str


@dataclass(frozen=True)
class Cls:
    chars: frozenset


@dataclass(frozen=True)
class Ref:
    name: str


@dataclass(frozen=True)
class Seq:
    items: tuple


@dataclass(frozen=True)
class Alt:
    items: tuple


@dataclass(frozen=True)
class Rep:
    item: object
    lo: int
    hi: int | None  # None = unbounded


def _is_lexical(name: str) -> bool:
    return name.upper() == name and any(c.isalpha() for c in name)


# --------------------------------------------------------------------------
# EBNF reader
# --------------------------------------------------------------------------

_TOKEN_RE = re.compile(
    r"""
    (?P<ws>\s+)
  | (?P<define>::=)
  | (?P<name>[A-Za-z_][A-Za-z0-9_]*)
  | (?P<str>"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')
  | (?P<cls>\[(?:[^\]\\]|\\.)*\])
  | (?P<op>[|()?*+])
    """,
    re.VERBOSE,
)


def _strip_comments(text: str) -> str:
    return re.sub(r"/\*.*?\*/", " ", text, flags=re.DOTALL)


def _tokenize(text: str):
    pos = 0
    toks = []
    while pos < len(text):
        m = _TOKEN_RE.match(text, pos)
        if not m:
            raise SyntaxError(f"EBNF: unexpected character {text[pos]!r} at {pos}")
        kind = m.lastgroup
        if kind != "ws":
            toks.append((kind, m.group()))
        pos = m.end()
    return toks


def _parse_class(src: str) -> frozenset:
    body = src[1:-1]
    chars = set()
    i = 0
    while i < len(body):
        c = body[i]
        if c == "\\":
            c = body[i + 1]
            i += 1
        if i + 2 < len(body) and body[i + 1] == "-":
            hi = body[i + 2]
            chars.update(chr(x) for x in range(ord(c), ord(hi) + 1))
            i += 3
        else:
            chars.add(c)
            i += 1
    return frozenset(chars)


def load_grammar(path: Path = GRAMMAR_PATH) -> dict:
    toks = _tokenize(_strip_comments(path.read_text(encoding="utf-8")))
    # split into rules at  name ::=
    rules: dict[str, object] = {}
    starts = [i for i in range(len(toks) - 1) if toks[i][0] == "name" and toks[i + 1][0] == "define"]
    for k, s in enumerate(starts):
        e = starts[k + 1] if k + 1 < len(starts) else len(toks)
        name = toks[s][1]
        body = toks[s + 2:e]
        expr, rest = _parse_alt(body, 0)
        if rest != len(body):
            raise SyntaxError(f"EBNF: trailing tokens in rule {name}: {body[rest:]}")
        if name in rules:
            raise SyntaxError(f"EBNF: duplicate rule {name}")
        rules[name] = expr
    # check references
    for name, expr in rules.items():
        for ref in _refs(expr):
            if ref not in rules:
                raise SyntaxError(f"EBNF: rule {name} references undefined {ref}")
    return rules


def _refs(e):
    if isinstance(e, Ref):
        yield e.name
    elif isinstance(e, (Seq, Alt)):
        for it in e.items:
            yield from _refs(it)
    elif isinstance(e, Rep):
        yield from _refs(e.item)


def _parse_alt(toks, i):
    items = []
    seq, i = _parse_seq(toks, i)
    items.append(seq)
    while i < len(toks) and toks[i] == ("op", "|"):
        seq, i = _parse_seq(toks, i + 1)
        items.append(seq)
    return (items[0] if len(items) == 1 else Alt(tuple(items))), i


def _parse_seq(toks, i):
    items = []
    while i < len(toks) and toks[i] not in (("op", "|"), ("op", ")")):
        prim, i = _parse_primary(toks, i)
        while i < len(toks) and toks[i][0] == "op" and toks[i][1] in "?*+":
            op = toks[i][1]
            prim = Rep(prim, 0 if op in "?*" else 1, 1 if op == "?" else None)
            i += 1
        items.append(prim)
    if not items:
        raise SyntaxError("EBNF: empty sequence")
    return (items[0] if len(items) == 1 else Seq(tuple(items))), i


def _parse_primary(toks, i):
    kind, val = toks[i]
    if kind == "name":
        return Ref(val), i + 1
    if kind == "str":
        return Lit(bytes(val[1:-1], "utf-8").decode("unicode_escape") if "\\" in val else val[1:-1]), i + 1
    if kind == "cls":
        return Cls(_parse_class(val)), i + 1
    if (kind, val) == ("op", "("):
        e, i = _parse_alt(toks, i + 1)
        if i >= len(toks) or toks[i] != ("op", ")"):
            raise SyntaxError("EBNF: missing )")
        return e, i + 1
    raise SyntaxError(f"EBNF: unexpected token {val!r}")


# --------------------------------------------------------------------------
# Recogniser (all-ends backtracking with memoisation)
# --------------------------------------------------------------------------

@dataclass
class Node:
    rule: str
    start: int
    end: int
    children: list  # Node or str (terminal text)

    def text(self, src: str) -> str:
        return src[self.start:self.end]


class Parser:
    def __init__(self, rules: dict):
        self.rules = rules

    def parse(self, start: str, src: str):
        """Return a Node for a full parse of src from `start`, else None."""
        self.src = src
        self.memo = {}
        ends = self._ref(start, 0, lexical_ctx=False)
        n = len(src)
        for end, tree in ends.items():
            j = end
            while j < n and src[j] in WS:
                j += 1
            if j == n:
                return tree[0]
        return None

    # each matcher returns dict: end -> list of children produced (first derivation)
    def _skip_ws(self, pos, lexical):
        if lexical:
            return pos
        while pos < len(self.src) and self.src[pos] in WS:
            pos += 1
        return pos

    def _match(self, e, pos, lexical):
        if isinstance(e, Lit):
            p = self._skip_ws(pos, lexical)
            if self.src.startswith(e.text, p):
                q = p + len(e.text)
                if e.text.isalpha() and q < len(self.src) and (self.src[q].isalnum() and self.src[q].isascii()):
                    return {}
                return {q: [e.text]}
            return {}
        if isinstance(e, Cls):
            p = self._skip_ws(pos, lexical)
            if p < len(self.src) and self.src[p] in e.chars:
                return {p + 1: [self.src[p]]}
            return {}
        if isinstance(e, Ref):
            if _is_lexical(e.name) and not lexical:
                p = self._skip_ws(pos, lexical)
            else:
                p = pos
            return self._ref(e.name, p, lexical)
        if isinstance(e, Seq):
            cur = {pos: []}
            for it in e.items:
                nxt = {}
                for p, kids in cur.items():
                    for q, k2 in self._match(it, p, lexical).items():
                        if q not in nxt:
                            nxt[q] = kids + k2
                cur = nxt
                if not cur:
                    break
            return cur
        if isinstance(e, Alt):
            out = {}
            for it in e.items:
                for q, k in self._match(it, pos, lexical).items():
                    if q not in out:
                        out[q] = k
            return out
        if isinstance(e, Rep):
            out = {}
            cur = {pos: []}
            count = 0
            if e.lo == 0:
                out[pos] = []
            while cur and (e.hi is None or count < e.hi):
                nxt = {}
                for p, kids in cur.items():
                    for q, k2 in self._match(e.item, p, lexical).items():
                        if q == p:
                            continue  # no progress
                        if q not in nxt:
                            nxt[q] = kids + k2
                count += 1
                if count >= e.lo:
                    for q, k in nxt.items():
                        if q not in out:
                            out[q] = k
                cur = nxt
            return out
        raise TypeError(e)

    def _ref(self, name, pos, lexical_ctx):
        key = (name, pos)
        if key in self.memo:
            return self.memo[key]
        self.memo[key] = {}  # guards accidental left recursion
        lexical = _is_lexical(name)
        res = self._match(self.rules[name], pos, lexical)
        out = {q: [Node(name, pos, q, kids)] for q, kids in res.items()}
        self.memo[key] = out
        return out


_RULES = None


def grammar() -> dict:
    global _RULES
    if _RULES is None:
        _RULES = load_grammar()
    return _RULES


def parse(start: str, text: str):
    return Parser(grammar()).parse(start, text)


def rules_used(tree: Node) -> list:
    seen = []

    def walk(n):
        if isinstance(n, Node):
            if n.rule not in seen:
                seen.append(n.rule)
            for c in n.children:
                walk(c)

    walk(tree)
    return seen


def count_rule(tree: Node, rule: str) -> int:
    if not isinstance(tree, Node):
        return 0
    return (tree.rule == rule) + sum(count_rule(c, rule) for c in tree.children)


# --------------------------------------------------------------------------
# Canonical printer (spec/query-language.md section 8)
# --------------------------------------------------------------------------

def _kids(n: Node, rule: str | None = None):
    return [c for c in n.children if isinstance(c, Node) and (rule is None or c.rule == rule)]


def _lex(n: Node, src: str) -> str:
    return src[n.start:n.end].strip()


def canonical_rational(fr: Fraction) -> str:
    return str(fr.numerator) if fr.denominator == 1 else f"{fr.numerator}/{fr.denominator}"


def number_value(text: str) -> Fraction:
    text = text.strip()
    if "/" in text:
        a, b = text.split("/")
        if int(b) == 0:
            raise ZeroDivisionError("zero denominator in rational literal")
        return Fraction(a) / Fraction(int(b))
    return Fraction(text)  # exact for finite decimals


def print_canonical(tree: Node, src: str) -> str:
    return _pr(tree, src)


def _pr(n: Node, src: str) -> str:
    r = n.rule
    if r in ("query", "constraint", "factor", "event", "cf_arg", "rt_arg", "rt_rhs",
             "nested_arg", "rt_nested", "shorthand", "coefficient", "constant"):
        if r in ("coefficient", "constant"):
            return canonical_rational(number_value(_lex(n, src)))
        return _pr(_kids(n)[0], src)
    if r == "lin_expr":
        out = []
        for c in _kids(n):
            if c.rule == "first_term":
                out.append(_pr(c, src))
            elif c.rule == "add_op":
                out.append(" " + _lex(c, src) + " ")
            else:
                out.append(_pr(c, src))
        return "".join(out)
    if r == "first_term":
        ks = _kids(n)
        if ks[0].rule == "sign":
            s = _lex(ks[0], src)
            return ("-" if s == "-" else "") + _pr(ks[1], src)
        return _pr(ks[0], src)
    if r == "term":
        ks = _kids(n)
        if len(ks) == 2:  # coefficient factor
            v = number_value(_lex(ks[0], src))
            f = _pr(ks[1], src)
            if v == 1:
                return f
            return canonical_rational(v) + "*" + f
        return _pr(ks[0], src)
    if r == "group":
        return "(" + _pr(_kids(n)[0], src) + ")"
    if r == "parameter":
        return _lex(n, src)
    if r == "prob":
        return "p{" + "; ".join(_pr(e, src) for e in _kids(n, "event")) + "}"
    if r == "cf_event":
        t, lv = _kids(n)
        return _pr(t, src) + " = " + str(int(_lex(lv, src)))
    if r == "obs_event":
        v, lv = _kids(n)
        return _lex(v, src) + " = " + str(int(_lex(lv, src)))
    if r in ("cf_term", "rt_term"):
        ks = _kids(n)
        return _lex(ks[0], src) + "(" + ", ".join(_pr(a, src) for a in ks[1:]) + ")"
    if r == "set_arg":
        v, lv = _kids(n)
        return _lex(v, src) + " = " + str(int(_lex(lv, src)))
    if r == "forall_arg":
        v, w = _kids(n)
        return _lex(v, src) + " = " + _lex(w, src)
    if r == "rt_level":
        return str(int(_lex(n, src)))
    if r in ("rt_constraint", "prob_constraint"):
        a, rel, b = _kids(n)
        relt = {"≥": ">=", "≤": "<=", "=": "=="}.get(_lex(rel, src), _lex(rel, src))
        return _pr(a, src) + " " + relt + " " + _pr(b, src)
    if r in ("ate", "cde", "nde", "nie", "pns"):
        ks = _kids(n)
        spec = _kids(ks[0])
        head = r.upper() + "(" + _lex(spec[0], src) + " -> " + _lex(spec[1], src)
        rest = ks[1:]
        opts = [k for k in rest if k.rule == "sh_options"]
        mids = [k for k in rest if k.rule != "sh_options"]
        if r == "cde":
            head += " | " + ", ".join(_pr(m, src) for m in mids)
        elif r in ("nde", "nie"):
            head += " via " + ", ".join(_lex(m, src) for m in mids)
        if opts:
            items = []
            for o in _kids(opts[0], "sh_option"):
                nm, lv = _kids(o)
                items.append(_lex(nm, src) + " = " + str(int(_lex(lv, src))))
            head += "; " + ", ".join(items)
        return head + ")"
    raise ValueError(f"no canonical printer for rule {r}")


def canonicalize(start: str, text: str) -> str:
    tree = parse(start, text)
    if tree is None:
        raise ValueError(f"does not parse as {start}: {text!r}")
    return print_canonical(tree, text)


if __name__ == "__main__":
    # usage: python ebnf.py <start> <string>
    start, s = sys.argv[1], sys.argv[2]
    t = parse(start, s)
    if t is None:
        print("NO PARSE")
        sys.exit(1)
    print(print_canonical(t, s))
    print(" ".join(rules_used(t)))
