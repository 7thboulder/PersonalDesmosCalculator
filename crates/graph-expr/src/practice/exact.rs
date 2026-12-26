//! Exact numbers for practice answers: fractions, and sums of fractions
//! times named constants (π, √2, ln 3, e²), written as LaTeX.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Div, Mul, Neg, Sub};

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// A fraction in lowest terms with a positive denominator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Q {
    pub n: i128,
    pub d: i128,
}

impl Q {
    pub fn new(n: i128, d: i128) -> Q {
        assert!(d != 0, "fraction with denominator 0");
        let g = gcd(n, d).max(1);
        let s = if d < 0 { -1 } else { 1 };
        Q {
            n: s * n / g,
            d: s * d / g,
        }
    }

    pub fn int(n: i64) -> Q {
        Q::new(n as i128, 1)
    }

    pub const ZERO: Q = Q { n: 0, d: 1 };
    pub const ONE: Q = Q { n: 1, d: 1 };

    pub fn is_zero(self) -> bool {
        self.n == 0
    }

    pub fn is_int(self) -> bool {
        self.d == 1
    }

    pub fn f(self) -> f64 {
        self.n as f64 / self.d as f64
    }

    pub fn abs(self) -> Q {
        Q::new(self.n.abs(), self.d)
    }

    pub fn recip(self) -> Q {
        Q::new(self.d, self.n)
    }

    pub fn pow(self, k: i32) -> Q {
        let mut out = Q::ONE;
        let base = if k < 0 { self.recip() } else { self };
        for _ in 0..k.unsigned_abs() {
            out = out * base;
        }
        out
    }

    /// As LaTeX: `3`, `-\frac{2}{5}`.
    pub fn latex(self) -> String {
        if self.d == 1 {
            self.n.to_string()
        } else if self.n < 0 {
            format!("-\\frac{{{}}}{{{}}}", -self.n, self.d)
        } else {
            format!("\\frac{{{}}}{{{}}}", self.n, self.d)
        }
    }

    /// As LaTeX in a bracket when it is negative or a fraction, for use
    /// as a factor or a power's base: `\left(-3\right)`.
    pub fn paren(self) -> String {
        if self.n < 0 || self.d != 1 {
            format!("\\left({}\\right)", self.latex())
        } else {
            self.latex()
        }
    }

    /// Times something written after it: `3x`, `-x`, `\frac{2x}{3}`.
    pub fn times(self, what: &str) -> String {
        if what.is_empty() {
            return self.latex();
        }
        if self.n == 0 {
            return "0".into();
        }
        let sign = if self.n < 0 { "-" } else { "" };
        let n = self.n.abs();
        let top = if n == 1 {
            what.to_string()
        } else {
            format!("{n}{what}")
        };
        if self.d == 1 {
            format!("{sign}{top}")
        } else {
            format!("{sign}\\frac{{{top}}}{{{}}}", self.d)
        }
    }
}

impl fmt::Display for Q {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.latex())
    }
}

impl From<i64> for Q {
    fn from(n: i64) -> Q {
        Q::int(n)
    }
}

impl Add for Q {
    type Output = Q;
    fn add(self, o: Q) -> Q {
        Q::new(self.n * o.d + o.n * self.d, self.d * o.d)
    }
}

impl Sub for Q {
    type Output = Q;
    fn sub(self, o: Q) -> Q {
        Q::new(self.n * o.d - o.n * self.d, self.d * o.d)
    }
}

impl Mul for Q {
    type Output = Q;
    fn mul(self, o: Q) -> Q {
        Q::new(self.n * o.n, self.d * o.d)
    }
}

impl Div for Q {
    type Output = Q;
    fn div(self, o: Q) -> Q {
        Q::new(self.n * o.d, self.d * o.n)
    }
}

impl Neg for Q {
    type Output = Q;
    fn neg(self) -> Q {
        Q::new(-self.n, self.d)
    }
}

impl PartialOrd for Q {
    fn partial_cmp(&self, o: &Q) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Q {
    fn cmp(&self, o: &Q) -> Ordering {
        (self.n * o.d).cmp(&(o.n * self.d))
    }
}

/// A named constant to take multiples of: its LaTeX, as a factor after a
/// number, and its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Basis {
    pub latex: String,
    pub value: f64,
}

/// A sum of fractions times constants, kept in the order added, with like
/// terms gathered: `\frac{3\pi}{4}-\ln\left(2\right)+1`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lin {
    terms: Vec<(Q, Basis)>,
}

impl Lin {
    pub fn new() -> Lin {
        Lin::default()
    }

    pub fn q(q: Q) -> Lin {
        let mut l = Lin::new();
        l.add(q, one());
        l
    }

    pub fn of(q: Q, b: Basis) -> Lin {
        let mut l = Lin::new();
        l.add(q, b);
        l
    }

    pub fn add(&mut self, q: Q, b: Basis) -> &mut Lin {
        if q.is_zero() {
            return self;
        }
        if let Some(t) = self.terms.iter_mut().find(|t| t.1.latex == b.latex) {
            t.0 = t.0 + q;
        } else {
            self.terms.push((q, b));
        }
        self.terms.retain(|t| !t.0.is_zero());
        self
    }

    pub fn plus(mut self, o: &Lin) -> Lin {
        for (q, b) in &o.terms {
            self.add(*q, b.clone());
        }
        self
    }

    pub fn scale(mut self, k: Q) -> Lin {
        for t in &mut self.terms {
            t.0 = t.0 * k;
        }
        self.terms.retain(|t| !t.0.is_zero());
        self
    }

    pub fn value(&self) -> f64 {
        self.terms.iter().map(|(q, b)| q.f() * b.value).sum()
    }

    pub fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    /// Just a fraction (no constants), if it is one.
    pub fn rational(&self) -> Option<Q> {
        match self.terms.as_slice() {
            [] => Some(Q::ZERO),
            [(q, b)] if b.latex.is_empty() => Some(*q),
            _ => None,
        }
    }

    pub fn latex(&self) -> String {
        if self.terms.is_empty() {
            return "0".into();
        }
        let mut out = String::new();
        for (i, (q, b)) in self.terms.iter().enumerate() {
            let t = q.times(&b.latex);
            if i > 0 && !t.starts_with('-') {
                out.push('+');
            }
            out.push_str(&t);
        }
        out
    }

    /// The LaTeX in a bracket when it is more than one term or negative.
    pub fn paren(&self) -> String {
        let l = self.latex();
        if self.terms.len() > 1 || l.starts_with('-') {
            format!("\\left({l}\\right)")
        } else {
            l
        }
    }
}

pub fn one() -> Basis {
    Basis {
        latex: String::new(),
        value: 1.0,
    }
}

pub fn pi() -> Basis {
    Basis {
        latex: "\\pi".into(),
        value: std::f64::consts::PI,
    }
}

/// πⁿ.
pub fn pi_pow(n: i32) -> Basis {
    if n == 1 {
        return pi();
    }
    Basis {
        latex: format!("\\pi^{{{n}}}"),
        value: std::f64::consts::PI.powi(n),
    }
}

pub fn named(latex: impl Into<String>, value: f64) -> Basis {
    Basis {
        latex: latex.into(),
        value,
    }
}

/// eᵠ for a fraction q (e for 1).
pub fn exp(q: Q) -> Basis {
    if q.is_zero() {
        return one();
    }
    if q == Q::ONE {
        return named("e", std::f64::consts::E);
    }
    named(format!("e^{{{}}}", q.latex()), q.f().exp())
}

/// e^{qπ}.
pub fn exp_pi(q: Q) -> Basis {
    if q.is_zero() {
        return one();
    }
    named(
        format!("e^{{{}}}", q.times("\\pi")),
        (q.f() * std::f64::consts::PI).exp(),
    )
}

/// ln q for a positive fraction q (not 1).
pub fn ln(q: Q) -> Basis {
    assert!(q.n > 0, "ln of {q}");
    named(format!("\\ln\\left({}\\right)", q.latex()), q.f().ln())
}

/// ln q as a sum, with ln 1 = 0 left out.
pub fn ln_lin(q: Q) -> Lin {
    if q == Q::ONE {
        Lin::new()
    } else {
        Lin::of(Q::ONE, ln(q))
    }
}

/// √k for a whole k with no square factor, other than 1.
fn root(k: i128) -> Basis {
    named(format!("\\sqrt{{{k}}}"), (k as f64).sqrt())
}

/// √q as a fraction times √k with k free of squares: √(8/3) = (2/3)√6.
pub fn sqrt_parts(q: Q) -> (Q, i128) {
    assert!(q.n >= 0, "square root of {q}");
    // √(n/d) = √(n d) / d.
    let mut k = q.n * q.d;
    let mut outside: i128 = 1;
    let mut f = 2;
    while f * f <= k {
        while k % (f * f) == 0 {
            k /= f * f;
            outside *= f;
        }
        f += 1;
    }
    (Q::new(outside, q.d), k)
}

/// √q as a sum: a fraction alone when q is a square.
pub fn sqrt_lin(q: Q) -> Lin {
    let (c, k) = sqrt_parts(q);
    if k == 1 || c.is_zero() {
        Lin::q(c)
    } else {
        Lin::of(c, root(k))
    }
}

/// √q times another constant (written after the root).
pub fn sqrt_times(q: Q, b: &Basis) -> Lin {
    let (c, k) = sqrt_parts(q);
    if k == 1 {
        Lin::of(c, b.clone())
    } else {
        Lin::of(
            c,
            named(
                format!("\\sqrt{{{k}}}{}", b.latex),
                (k as f64).sqrt() * b.value,
            ),
        )
    }
}

// ---- LaTeX for the problems -------------------------------------------------

/// A polynomial from its coefficients, highest power first: [3, 0, -2] in x
/// is `3x^{2}-2`.
pub fn poly(coeffs: &[Q], var: &str) -> String {
    let deg = coeffs.len().saturating_sub(1);
    let mut out = String::new();
    for (i, c) in coeffs.iter().enumerate() {
        if c.is_zero() {
            continue;
        }
        let p = deg - i;
        let v = match p {
            0 => String::new(),
            1 => var.to_string(),
            _ => format!("{var}^{{{p}}}"),
        };
        let t = c.times(&v);
        if !out.is_empty() && !t.starts_with('-') {
            out.push('+');
        }
        out.push_str(&t);
    }
    if out.is_empty() {
        "0".into()
    } else {
        out
    }
}

pub fn polyi(coeffs: &[i64], var: &str) -> String {
    let q: Vec<Q> = coeffs.iter().map(|&c| Q::int(c)).collect();
    poly(&q, var)
}

/// `x+3`, `x-2`, `x` for x + c.
pub fn shift(var: &str, c: Q) -> String {
    if c.is_zero() {
        var.to_string()
    } else if c.n < 0 {
        format!("{var}-{}", (-c).latex())
    } else {
        format!("{var}+{}", c.latex())
    }
}

/// The value of a polynomial (highest power first) at x.
pub fn eval(coeffs: &[Q], x: Q) -> Q {
    coeffs.iter().fold(Q::ZERO, |acc, &c| acc * x + c)
}

/// The derivative's coefficients, highest power first.
pub fn deriv(coeffs: &[Q]) -> Vec<Q> {
    let deg = coeffs.len().saturating_sub(1);
    coeffs[..deg]
        .iter()
        .enumerate()
        .map(|(i, &c)| c * Q::int((deg - i) as i64))
        .collect()
}

/// The antiderivative's coefficients (constant 0), highest power first.
pub fn antideriv(coeffs: &[Q]) -> Vec<Q> {
    let deg = coeffs.len().saturating_sub(1);
    let mut out: Vec<Q> = coeffs
        .iter()
        .enumerate()
        .map(|(i, &c)| c / Q::int((deg - i + 1) as i64))
        .collect();
    out.push(Q::ZERO);
    out
}

pub fn factorial(n: i64) -> i128 {
    (1..=n as i128).product::<i128>().max(1)
}

/// n!! (1 for n ≤ 0).
pub fn double_factorial(n: i64) -> i128 {
    let mut out: i128 = 1;
    let mut k = n as i128;
    while k > 1 {
        out *= k;
        k -= 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_reduce() {
        assert_eq!(Q::new(6, -4), Q::new(-3, 2));
        assert_eq!((Q::new(1, 2) + Q::new(1, 3)).latex(), "\\frac{5}{6}");
        assert_eq!(Q::new(-3, 4).times("\\pi"), "-\\frac{3\\pi}{4}");
        assert_eq!(Q::int(-1).times("x"), "-x");
    }

    #[test]
    fn sums_gather_like_terms() {
        let mut l = Lin::q(Q::int(1));
        l.add(Q::new(3, 4), pi())
            .add(Q::new(1, 4), pi())
            .add(Q::int(-1), one());
        assert_eq!(l.latex(), "\\pi");
        let mut l = Lin::new();
        l.add(Q::int(2), ln(Q::int(3))).add(Q::int(-1), one());
        assert_eq!(l.latex(), "2\\ln\\left(3\\right)-1");
    }

    #[test]
    fn square_roots_simplify() {
        assert_eq!(sqrt_parts(Q::int(8)), (Q::int(2), 2));
        assert_eq!(sqrt_parts(Q::new(8, 3)), (Q::new(2, 3), 6));
        assert_eq!(sqrt_lin(Q::new(9, 4)).latex(), "\\frac{3}{2}");
    }

    #[test]
    fn polynomials_read_naturally() {
        assert_eq!(polyi(&[3, 0, -2], "x"), "3x^{2}-2");
        assert_eq!(polyi(&[1, -1, 0], "x"), "x^{2}-x");
        assert_eq!(
            poly(&antideriv(&[Q::int(3), Q::int(2)]), "x"),
            "\\frac{3x^{2}}{2}+2x"
        );
    }
}
