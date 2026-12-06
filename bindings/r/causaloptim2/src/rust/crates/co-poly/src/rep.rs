//! H- and V-representations of convex polyhedra, with cdd's text formats.
//!
//! Conventions follow cddlib (and therefore rcdd), so that matrices pass through the FFI
//! unchanged:
//!
//! * An [`HRep`] in dimension `d` is a list of rows `r = (r_0, r_1, …, r_d)`, each meaning
//!   `r_0 + r_1 x_1 + … + r_d x_d ≥ 0`, or `= 0` when the row is a *linearity* (equality). In
//!   cdd's notation a row is `[b, -A]` for `b - A x ≥ 0`.
//! * A [`VRep`] in dimension `d` is an ordered list of [`Generator`]s: points, rays and lines.
//!   In cdd's matrix form these are rows `[1, x]` (point), `[0, x]` (ray) and `[0, x]` marked as
//!   a linearity (line). The polyhedron is `conv(points) + cone(rays) + span(lines)`.
//!
//! rcdd prepends a linearity flag column (`"0"`/`"1"`) to each cdd row; [`HRep::from_rcdd_rows`]
//! and [`VRep::from_rcdd_rows`] read that layout (which is how the golden corpus stores dual
//! H-representations and scdd output).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::error::PolyError;
use crate::rational::Rational;

/// H-representation `{x ∈ Q^d : r_0 + r·x ≥ 0 for every row r, = 0 for linearity rows}`.
///
/// Serialised as `{"dim": d, "rows": [["b", "a_1", …], …], "linearity": [i, …]}` (0-based
/// indices); deserialisation validates like [`HRep::new`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "HRepData")]
pub struct HRep {
    dim: usize,
    rows: Vec<Vec<Rational>>,
    linearity: BTreeSet<usize>,
}

impl HRep {
    /// Build from cdd rows (`d + 1` entries each) and the 0-based indices of the equality rows.
    pub fn new(
        dim: usize,
        rows: Vec<Vec<Rational>>,
        linearity: impl IntoIterator<Item = usize>,
    ) -> Result<Self, PolyError> {
        check_rows(dim, &rows)?;
        let linearity: BTreeSet<usize> = linearity.into_iter().collect();
        if let Some(&i) = linearity.iter().find(|&&i| i >= rows.len()) {
            return Err(PolyError::InvalidInput(format!(
                "linearity index {i} out of range ({} rows)",
                rows.len()
            )));
        }
        Ok(HRep {
            dim,
            rows,
            linearity,
        })
    }

    /// Build from `b - A x ≥ 0` (and `b_E - A_E x = 0` for the rows listed in `linearity`).
    pub fn from_ab(
        a: &[Vec<Rational>],
        b: &[Rational],
        linearity: impl IntoIterator<Item = usize>,
    ) -> Result<Self, PolyError> {
        if a.len() != b.len() {
            return Err(PolyError::InvalidInput(format!(
                "A has {} rows but b has {}",
                a.len(),
                b.len()
            )));
        }
        let dim = a.first().map_or(0, Vec::len);
        let rows = a
            .iter()
            .zip(b)
            .map(|(ai, bi)| {
                std::iter::once(bi.clone())
                    .chain(ai.iter().map(|x| -x))
                    .collect()
            })
            .collect();
        HRep::new(dim, rows, linearity)
    }

    /// Read rcdd's layout: each row is `[linearity flag "0"/"1", b, -A…]` as strings.
    pub fn from_rcdd_rows<S: AsRef<str>>(rows: &[Vec<S>]) -> Result<Self, PolyError> {
        let (dim, lin, cdd) = parse_rcdd(rows)?;
        HRep::new(dim, cdd, lin)
    }

    /// The ambient dimension `d`.
    pub fn dim(&self) -> usize {
        self.dim
    }

    /// The cdd rows (`d + 1` entries each).
    pub fn rows(&self) -> &[Vec<Rational>] {
        &self.rows
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether there are no rows (the whole space).
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 0-based indices of the equality rows.
    pub fn linearity(&self) -> &BTreeSet<usize> {
        &self.linearity
    }

    /// Whether row `i` is an equality.
    pub fn is_linearity(&self, i: usize) -> bool {
        self.linearity.contains(&i)
    }

    /// Whether `x` satisfies every row exactly.
    pub fn contains(&self, x: &[Rational]) -> bool {
        x.len() == self.dim
            && self.rows.iter().enumerate().all(|(i, r)| {
                let v = &r[0] + crate::rational::dot(&r[1..], x);
                if self.is_linearity(i) {
                    v.is_zero()
                } else {
                    !v.is_negative()
                }
            })
    }

    /// rcdd's layout: `[flag, b, -A…]` as canonical strings.
    pub fn to_rcdd_rows(&self) -> Vec<Vec<String>> {
        to_rcdd(&self.rows, &self.linearity)
    }

    /// cdd's `.ine` text format.
    pub fn to_ine(&self, name: &str) -> String {
        write_cdd_text(name, "H", &self.rows, &self.linearity, self.dim + 1)
    }

    /// Parse cdd's `.ine` text format (rational or integer number type).
    pub fn from_ine(text: &str) -> Result<Self, PolyError> {
        let (kind, ncol, rows, lin) = read_cdd_text(text)?;
        if kind == Some('V') {
            return Err(PolyError::InvalidInput(
                "expected an H-representation, found a V-representation".into(),
            ));
        }
        HRep::new(ncol - 1, rows, lin)
    }
}

/// One generator of a V-representation.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "coords", rename_all = "lowercase")]
pub enum Generator {
    /// A point (vertex, for a pointed polyhedron in canonical form).
    Point(Vec<Rational>),
    /// An extreme ray direction.
    Ray(Vec<Rational>),
    /// A lineality direction (both signs).
    Line(Vec<Rational>),
}

impl Generator {
    /// The coordinates.
    pub fn coords(&self) -> &[Rational] {
        match self {
            Generator::Point(x) | Generator::Ray(x) | Generator::Line(x) => x,
        }
    }

    /// The cdd row: `[1, x]` for a point, `[0, x]` for a ray or line.
    pub fn cdd_row(&self) -> Vec<Rational> {
        let t = match self {
            Generator::Point(_) => Rational::one(),
            _ => Rational::zero(),
        };
        std::iter::once(t)
            .chain(self.coords().iter().cloned())
            .collect()
    }
}

/// V-representation `conv(points) + cone(rays) + span(lines)`, with generators in order.
///
/// Serialised as `{"dim": d, "generators": [{"kind": "point"|"ray"|"line", "coords": […]}, …]}`;
/// deserialisation validates like [`VRep::new`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "VRepData")]
pub struct VRep {
    dim: usize,
    generators: Vec<Generator>,
}

impl VRep {
    /// Build from generators, each of length `dim`.
    pub fn new(dim: usize, generators: Vec<Generator>) -> Result<Self, PolyError> {
        if let Some(g) = generators.iter().find(|g| g.coords().len() != dim) {
            return Err(PolyError::InvalidInput(format!(
                "generator has {} coordinates, expected {dim}",
                g.coords().len()
            )));
        }
        Ok(VRep { dim, generators })
    }

    /// Build from cdd rows `[t, x…]` and the 0-based indices of the linearity rows.
    ///
    /// `t > 0` gives the point `x / t`; `t = 0` a ray, or a line for a linearity row. Rows with
    /// `t < 0`, and linearity rows with `t ≠ 0`, are rejected.
    pub fn from_cdd_rows(
        dim: usize,
        rows: Vec<Vec<Rational>>,
        linearity: &BTreeSet<usize>,
    ) -> Result<Self, PolyError> {
        check_rows(dim, &rows)?;
        let mut gens = Vec::with_capacity(rows.len());
        for (i, mut r) in rows.into_iter().enumerate() {
            let t = r.remove(0);
            let lin = linearity.contains(&i);
            gens.push(if t.is_zero() {
                if lin {
                    Generator::Line(r)
                } else {
                    Generator::Ray(r)
                }
            } else if t.is_positive() && !lin {
                if t == Rational::one() {
                    Generator::Point(r)
                } else {
                    Generator::Point(r.iter().map(|x| x / &t).collect())
                }
            } else {
                return Err(PolyError::InvalidInput(format!(
                    "V-row {i}: leading entry {t} is not allowed{}",
                    if lin { " on a linearity row" } else { "" }
                )));
            });
        }
        VRep::new(dim, gens)
    }

    /// Read rcdd's layout: each row is `[linearity flag, t, x…]` as strings.
    pub fn from_rcdd_rows<S: AsRef<str>>(rows: &[Vec<S>]) -> Result<Self, PolyError> {
        let (dim, lin, cdd) = parse_rcdd(rows)?;
        VRep::from_cdd_rows(dim, cdd, &lin)
    }

    /// The ambient dimension.
    pub fn dim(&self) -> usize {
        self.dim
    }

    /// The generators, in order (for cddlib output: cddlib's order).
    pub fn generators(&self) -> &[Generator] {
        &self.generators
    }

    /// Number of generators.
    pub fn len(&self) -> usize {
        self.generators.len()
    }

    /// Whether there are no generators (the empty set).
    pub fn is_empty(&self) -> bool {
        self.generators.is_empty()
    }

    /// The points, in order.
    pub fn points(&self) -> impl Iterator<Item = &[Rational]> {
        self.generators.iter().filter_map(|g| match g {
            Generator::Point(x) => Some(x.as_slice()),
            _ => None,
        })
    }

    /// The rays, in order.
    pub fn rays(&self) -> impl Iterator<Item = &[Rational]> {
        self.generators.iter().filter_map(|g| match g {
            Generator::Ray(x) => Some(x.as_slice()),
            _ => None,
        })
    }

    /// The lines, in order.
    pub fn lines(&self) -> impl Iterator<Item = &[Rational]> {
        self.generators.iter().filter_map(|g| match g {
            Generator::Line(x) => Some(x.as_slice()),
            _ => None,
        })
    }

    /// cdd rows and the linearity set (lines).
    pub fn to_cdd_rows(&self) -> (Vec<Vec<Rational>>, BTreeSet<usize>) {
        let rows = self.generators.iter().map(Generator::cdd_row).collect();
        let lin = self
            .generators
            .iter()
            .enumerate()
            .filter(|(_, g)| matches!(g, Generator::Line(_)))
            .map(|(i, _)| i)
            .collect();
        (rows, lin)
    }

    /// rcdd's layout: `[flag, t, x…]` as canonical strings.
    pub fn to_rcdd_rows(&self) -> Vec<Vec<String>> {
        let (rows, lin) = self.to_cdd_rows();
        to_rcdd(&rows, &lin)
    }

    /// cdd's `.ext` text format.
    pub fn to_ext(&self, name: &str) -> String {
        let (rows, lin) = self.to_cdd_rows();
        write_cdd_text(name, "V", &rows, &lin, self.dim + 1)
    }

    /// Parse cdd's `.ext` text format.
    pub fn from_ext(text: &str) -> Result<Self, PolyError> {
        let (kind, ncol, rows, lin) = read_cdd_text(text)?;
        if kind == Some('H') {
            return Err(PolyError::InvalidInput(
                "expected a V-representation, found an H-representation".into(),
            ));
        }
        VRep::from_cdd_rows(ncol - 1, rows, &lin)
    }
}

#[derive(Deserialize)]
struct HRepData {
    dim: usize,
    rows: Vec<Vec<Rational>>,
    #[serde(default)]
    linearity: BTreeSet<usize>,
}

impl TryFrom<HRepData> for HRep {
    type Error = PolyError;
    fn try_from(d: HRepData) -> Result<Self, PolyError> {
        HRep::new(d.dim, d.rows, d.linearity)
    }
}

#[derive(Deserialize)]
struct VRepData {
    dim: usize,
    generators: Vec<Generator>,
}

impl TryFrom<VRepData> for VRep {
    type Error = PolyError;
    fn try_from(d: VRepData) -> Result<Self, PolyError> {
        VRep::new(d.dim, d.generators)
    }
}

fn check_rows(dim: usize, rows: &[Vec<Rational>]) -> Result<(), PolyError> {
    if let Some((i, r)) = rows.iter().enumerate().find(|(_, r)| r.len() != dim + 1) {
        return Err(PolyError::InvalidInput(format!(
            "row {i} has {} entries, expected {} (dimension {dim} + 1)",
            r.len(),
            dim + 1
        )));
    }
    Ok(())
}

type ParsedRcdd = (usize, BTreeSet<usize>, Vec<Vec<Rational>>);

fn parse_rcdd<S: AsRef<str>>(rows: &[Vec<S>]) -> Result<ParsedRcdd, PolyError> {
    let ncol = rows.first().map_or(2, Vec::len);
    if ncol < 2 {
        return Err(PolyError::InvalidInput(
            "rcdd rows need a flag and at least one cdd column".into(),
        ));
    }
    let mut lin = BTreeSet::new();
    let mut out = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        if r.len() != ncol {
            return Err(PolyError::InvalidInput(format!(
                "rcdd row {i} has {} entries, expected {ncol}",
                r.len()
            )));
        }
        match r[0].as_ref() {
            "0" => {}
            "1" => {
                lin.insert(i);
            }
            f => {
                return Err(PolyError::InvalidInput(format!(
                    "rcdd row {i}: linearity flag {f:?} is not \"0\" or \"1\""
                )))
            }
        }
        out.push(
            r[1..]
                .iter()
                .map(|s| s.as_ref().parse::<Rational>())
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    Ok((ncol - 2, lin, out))
}

fn to_rcdd(rows: &[Vec<Rational>], lin: &BTreeSet<usize>) -> Vec<Vec<String>> {
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            std::iter::once(if lin.contains(&i) { "1" } else { "0" }.to_string())
                .chain(r.iter().map(Rational::to_string))
                .collect()
        })
        .collect()
}

fn write_cdd_text(
    name: &str,
    kind: &str,
    rows: &[Vec<Rational>],
    lin: &BTreeSet<usize>,
    ncol: usize,
) -> String {
    let mut s = String::new();
    if !name.is_empty() {
        let _ = writeln!(s, "{name}");
    }
    let _ = writeln!(s, "{kind}-representation");
    if !lin.is_empty() {
        let idx: Vec<String> = lin.iter().map(|i| (i + 1).to_string()).collect();
        let _ = writeln!(s, "linearity {} {}", lin.len(), idx.join(" "));
    }
    let _ = writeln!(s, "begin");
    let _ = writeln!(s, "{} {} rational", rows.len(), ncol);
    for r in rows {
        let line: Vec<String> = r.iter().map(Rational::to_string).collect();
        let _ = writeln!(s, "{}", line.join(" "));
    }
    let _ = writeln!(s, "end");
    s
}

type ParsedText = (Option<char>, usize, Vec<Vec<Rational>>, BTreeSet<usize>);

/// Minimal reader for cdd's `.ine`/`.ext` files: an optional name line, an optional
/// `H-representation`/`V-representation` line, an optional `linearity k i_1 … i_k` line (1-based),
/// `begin`, `m n rational|integer`, `m` rows, `end`. Comment lines start with `*`; any options after
/// `end` are ignored.
fn read_cdd_text(text: &str) -> Result<ParsedText, PolyError> {
    let bad = |m: String| PolyError::InvalidInput(m);
    let mut kind = None;
    let mut lin = BTreeSet::new();
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('*'));
    loop {
        let l = lines
            .next()
            .ok_or_else(|| bad("missing `begin` line".into()))?;
        if l == "begin" {
            break;
        } else if l == "H-representation" {
            kind = Some('H');
        } else if l == "V-representation" {
            kind = Some('V');
        } else if let Some(rest) = l.strip_prefix("linearity") {
            let nums: Vec<usize> = rest
                .split_whitespace()
                .map(|t| t.parse::<usize>())
                .collect::<Result<_, _>>()
                .map_err(|e| bad(format!("bad linearity line {l:?}: {e}")))?;
            let (&k, idx) = nums
                .split_first()
                .ok_or_else(|| bad(format!("bad linearity line {l:?}")))?;
            if idx.len() != k || idx.contains(&0) {
                return Err(bad(format!("bad linearity line {l:?}")));
            }
            lin.extend(idx.iter().map(|i| i - 1));
        }
        // anything else before `begin` is the name or an option: ignored
    }
    let header = lines
        .next()
        .ok_or_else(|| bad("missing size line".into()))?;
    let h: Vec<&str> = header.split_whitespace().collect();
    if h.len() != 3 || !(h[2] == "rational" || h[2] == "integer") {
        return Err(bad(format!(
            "size line {header:?} must be `m n rational` or `m n integer`"
        )));
    }
    let m: usize = h[0]
        .parse()
        .map_err(|_| bad(format!("bad row count in {header:?}")))?;
    let n: usize = h[1]
        .parse()
        .map_err(|_| bad(format!("bad column count in {header:?}")))?;
    if n == 0 {
        return Err(bad("zero columns".into()));
    }
    let mut rows = Vec::with_capacity(m);
    let mut toks: Vec<Rational> = Vec::new();
    for l in lines.by_ref() {
        if l == "end" {
            break;
        }
        for t in l.split_whitespace() {
            toks.push(t.parse()?);
        }
    }
    if toks.len() != m * n {
        return Err(bad(format!(
            "expected {m} x {n} = {} numbers, found {}",
            m * n,
            toks.len()
        )));
    }
    let mut it = toks.into_iter();
    for _ in 0..m {
        rows.push(it.by_ref().take(n).collect());
    }
    if let Some(&i) = lin.iter().find(|&&i| i >= m) {
        return Err(bad(format!("linearity row {} out of range", i + 1)));
    }
    Ok((kind, n, rows, lin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(s: &str) -> Rational {
        s.parse().unwrap()
    }

    #[test]
    fn ine_roundtrip() {
        let h = HRep::new(
            2,
            vec![
                vec![q("1"), q("-1"), q("0")],
                vec![q("0"), q("1/2"), q("0")],
                vec![q("-1"), q("1"), q("1")],
            ],
            [2],
        )
        .unwrap();
        let text = h.to_ine("t");
        assert!(text.contains("linearity 1 3"));
        assert_eq!(HRep::from_ine(&text).unwrap(), h);
        assert_eq!(HRep::from_rcdd_rows(&h.to_rcdd_rows()).unwrap(), h);
        assert!(h.contains(&[q("1/2"), q("1/2")]));
        assert!(!h.contains(&[q("1/2"), q("1/3")]));
    }

    #[test]
    fn vrep_rows() {
        let rows = vec![
            vec![q("2"), q("1"), q("4")],
            vec![q("0"), q("1"), q("0")],
            vec![q("0"), q("0"), q("1")],
        ];
        let lin: BTreeSet<usize> = [2].into();
        let v = VRep::from_cdd_rows(2, rows, &lin).unwrap();
        assert_eq!(
            v.generators(),
            &[
                Generator::Point(vec![q("1/2"), q("2")]),
                Generator::Ray(vec![q("1"), q("0")]),
                Generator::Line(vec![q("0"), q("1")]),
            ]
        );
        let text = v.to_ext("");
        assert_eq!(VRep::from_ext(&text).unwrap(), v);
        assert_eq!(VRep::from_rcdd_rows(&v.to_rcdd_rows()).unwrap(), v);
        let json = serde_json::to_string(&v).unwrap();
        assert!(json.contains(r#"{"kind":"point","coords":["1/2","2"]}"#));
        assert_eq!(serde_json::from_str::<VRep>(&json).unwrap(), v);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(HRep::new(2, vec![vec![q("1")]], []).is_err());
        assert!(HRep::new(1, vec![vec![q("1"), q("1")]], [1]).is_err());
        let lin: BTreeSet<usize> = [0].into();
        assert!(VRep::from_cdd_rows(1, vec![vec![q("1"), q("1")]], &lin).is_err());
        assert!(VRep::from_cdd_rows(1, vec![vec![q("-1"), q("1")]], &BTreeSet::new()).is_err());
        assert!(HRep::from_ine("begin\n1 2 rational\n1\nend").is_err());
        assert!(HRep::from_rcdd_rows(&[vec!["2", "1", "1"]]).is_err());
    }
}
