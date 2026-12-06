//! Exact rational numbers (coefficients and constants).

use std::fmt;
use std::str::FromStr;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An exact rational number. Always reduced; prints canonically as `a` or `a/b`
/// (`spec/query-language.md` §8). Serialises as that string.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rational(pub BigRational);

impl Rational {
    /// Zero.
    pub fn zero() -> Self {
        Rational(BigRational::zero())
    }

    /// One.
    pub fn one() -> Self {
        Rational(BigRational::one())
    }

    /// `n / d` (reduced). Panics if `d == 0`.
    pub fn new(n: i64, d: i64) -> Self {
        Rational(BigRational::new(BigInt::from(n), BigInt::from(d)))
    }

    /// From an integer.
    pub fn from_int(n: i64) -> Self {
        Rational(BigRational::from_integer(BigInt::from(n)))
    }

    /// True for zero.
    pub fn is_zero(&self) -> bool {
        self.0.is_zero()
    }

    /// True for one.
    pub fn is_one(&self) -> bool {
        self.0.is_one()
    }

    /// True if strictly negative.
    pub fn is_negative(&self) -> bool {
        self.0.is_negative()
    }

    /// Absolute value.
    pub fn abs(&self) -> Self {
        Rational(self.0.abs())
    }

    /// Parse the text of a `NUMBER` token (`DECIMAL ( "/" [0-9]+ )?`, with `DECIMAL ::=
    /// [0-9]+ ( "." [0-9]+ )? | "." [0-9]+`). Returns `Err(ZeroDenominator)` for `a/0` and
    /// `Err(Malformed)` for anything else that is not a `NUMBER`.
    pub fn parse_number(text: &str) -> Result<Rational, NumberError> {
        let (dec, den) = match text.split_once('/') {
            Some((a, b)) => (a, Some(b)),
            None => (text, None),
        };
        let (int, frac) = match dec.split_once('.') {
            Some((i, f)) => (i, f),
            None => (dec, ""),
        };
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        let ok = digits(int)
            && digits(frac)
            && (!int.is_empty() || !frac.is_empty())
            && (!dec.contains('.') || !frac.is_empty())
            && den.is_none_or(|d| !d.is_empty() && digits(d));
        if !ok {
            return Err(NumberError::Malformed);
        }
        let mut numer_digits = String::with_capacity(int.len() + frac.len());
        numer_digits.push_str(int);
        numer_digits.push_str(frac);
        let numer = BigInt::from_str(&numer_digits).map_err(|_| NumberError::Malformed)?;
        let mut denom = num_traits::pow(BigInt::from(10u32), frac.len());
        if let Some(d) = den {
            let d = BigInt::from_str(d).map_err(|_| NumberError::Malformed)?;
            if d.is_zero() {
                return Err(NumberError::ZeroDenominator);
            }
            denom *= d;
        }
        Ok(Rational(BigRational::new(numer, denom)))
    }
}

/// Why a number literal could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberError {
    /// `a/0`.
    ZeroDenominator,
    /// Not a `NUMBER`.
    Malformed,
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.denom().is_one() {
            write!(f, "{}", self.0.numer())
        } else {
            write!(f, "{}/{}", self.0.numer(), self.0.denom())
        }
    }
}

impl FromStr for Rational {
    type Err = NumberError;
    /// Accepts an optional leading `-` followed by a `NUMBER`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.strip_prefix('-') {
            Some(rest) => Rational::parse_number(rest).map(|r| -r),
            None => Rational::parse_number(s),
        }
    }
}

impl Serialize for Rational {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Rational {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse()
            .map_err(|_| serde::de::Error::custom(format!("not a rational number: {s:?}")))
    }
}

impl Default for Rational {
    fn default() -> Self {
        Rational::zero()
    }
}

impl std::ops::Neg for Rational {
    type Output = Rational;
    fn neg(self) -> Rational {
        Rational(-self.0)
    }
}

impl std::ops::Add for &Rational {
    type Output = Rational;
    fn add(self, o: &Rational) -> Rational {
        Rational(&self.0 + &o.0)
    }
}

impl std::ops::Mul for &Rational {
    type Output = Rational;
    fn mul(self, o: &Rational) -> Rational {
        Rational(&self.0 * &o.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals() {
        assert_eq!(Rational::parse_number("2").unwrap(), Rational::from_int(2));
        assert_eq!(Rational::parse_number("0.5").unwrap(), Rational::new(1, 2));
        assert_eq!(Rational::parse_number(".25").unwrap(), Rational::new(1, 4));
        assert_eq!(Rational::parse_number("2/4").unwrap(), Rational::new(1, 2));
        assert_eq!(
            Rational::parse_number("0.5/2").unwrap(),
            Rational::new(1, 4)
        );
        assert_eq!(
            Rational::parse_number("007").unwrap(),
            Rational::from_int(7)
        );
        assert_eq!(
            Rational::parse_number("1/0"),
            Err(NumberError::ZeroDenominator)
        );
        assert_eq!(
            Rational::parse_number("1/00"),
            Err(NumberError::ZeroDenominator)
        );
        for bad in ["", ".", "1.", "1/", "/2", "1.2.3", "a", "-1", "1/2/3"] {
            assert_eq!(
                Rational::parse_number(bad),
                Err(NumberError::Malformed),
                "{bad}"
            );
        }
        assert_eq!(Rational::new(6, 4).to_string(), "3/2");
        assert_eq!(Rational::from_int(0).to_string(), "0");
        assert_eq!("-3/2".parse::<Rational>().unwrap(), Rational::new(-3, 2));
        let big = Rational::parse_number("0.000000000000000000000000000000001").unwrap();
        assert_eq!(big.to_string(), format!("1/1{}", "0".repeat(33)));
    }
}
