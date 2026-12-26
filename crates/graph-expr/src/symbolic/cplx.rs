//! Complex letters in Solve. z and w (or the letters the wrench menu
//! names, or every letter) stand for complex numbers: equations in them
//! have complex answers, written a + bi and then re^{iθ}, with the general
//! solution in k ∈ ℤ and its principal value. A function of z can be
//! checked against the Cauchy–Riemann equations, expanded in a Laurent
//! series about a singular point, and have its residues found, and
//! ∮ f(z) dz around a circle or a curve on another row is worked out by
//! the residue theorem.

use std::cell::RefCell;

use super::convert::{to_sym, Defs};
use super::latex::{latex, name};
use super::sym::*;
use super::{nice, poly, Choice, Report, Steps};
use crate::ast::{Expr, Relation, Statement};
use crate::builtins::Builtin;

type Done = Result<(String, Option<String>), String>;

/// Which letters Solve takes as complex.
#[derive(Clone, Debug, PartialEq)]
pub struct ComplexLetters {
    pub letters: Vec<String>,
    /// Every letter is complex, except those a restriction makes real.
    pub all: bool,
}

impl Default for ComplexLetters {
    fn default() -> Self {
        Self {
            letters: vec!["z".into(), "w".into()],
            all: false,
        }
    }
}

impl ComplexLetters {
    /// The menu's field as typed: letters split by commas or spaces, in
    /// LaTeX (`\zeta`) or plain (`zeta`, `ζ`).
    pub fn parse(text: &str, all: bool) -> Self {
        let letters = text
            .split([',', ' ', ';'])
            .map(|t| t.trim().trim_start_matches('\\').trim())
            .filter(|t| !t.is_empty())
            .map(|t| match greek_name(t) {
                Some(g) => g.to_owned(),
                None => t.to_owned(),
            })
            .collect();
        Self { letters, all }
    }
}

fn greek_name(c: &str) -> Option<&'static str> {
    Some(match c {
        "α" => "alpha",
        "β" => "beta",
        "γ" => "gamma",
        "δ" => "delta",
        "ζ" => "zeta",
        "η" => "eta",
        "ξ" => "xi",
        "ω" => "omega",
        "λ" => "lambda",
        "μ" => "mu",
        "τ" => "tau",
        "φ" => "phi",
        "ψ" => "psi",
        "χ" => "chi",
        _ => return None,
    })
}

thread_local! {
    static LETTERS: RefCell<ComplexLetters> = RefCell::new(ComplexLetters::default());
    /// Letters a restriction marks real ({x∈ℝ}) or complex (w∈ℂ).
    static MARKED: RefCell<(Vec<String>, Vec<String>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// Sets the letters Solve takes as complex on this thread, as the graph's
/// or document's menu has them.
pub fn set_complex_letters(c: ComplexLetters) {
    LETTERS.with(|l| *l.borrow_mut() = c);
}

pub fn complex_letters() -> ComplexLetters {
    LETTERS.with(|l| l.borrow().clone())
}

/// Whether Solve takes `v` as a complex number here.
pub fn is_complex(v: &str) -> bool {
    if is_constant_name(v) || v == "k" || v == "n" {
        return false;
    }
    let (real, complex) = MARKED.with(|m| m.borrow().clone());
    if complex.iter().any(|c| c == v) {
        return true;
    }
    if real.iter().any(|c| c == v) {
        return false;
    }
    if let Some(d) = super::sets::domain_of(v) {
        return matches!(
            d.domain,
            crate::logic::Domain::Num(crate::logic::NumSet::Complex)
        );
    }
    let l = complex_letters();
    l.all || l.letters.iter().any(|x| x == v)
}

/// Takes `{x∈ℝ}` and `w∈ℂ` marks off the row (and reads them from other
/// rows), remembering which letters they make real or complex.
pub fn take_marks(source: &str, others: &[String]) -> String {
    let mut real = Vec::new();
    let mut complex = Vec::new();
    let mut read_mark = |text: &str| -> bool {
        let t = text.trim();
        let Some((vars, set)) = t.split_once("\\in") else {
            return false;
        };
        let set = set.trim();
        let is_real = matches!(set, "\\mathbb{R}" | "ℝ");
        let is_complex = matches!(set, "\\mathbb{C}" | "ℂ");
        if !is_real && !is_complex {
            return false;
        }
        let names: Vec<String> = vars
            .split(',')
            .map(|v| v.trim().trim_start_matches('\\').to_owned())
            .collect();
        if names
            .iter()
            .any(|n| n.is_empty() || !n.chars().all(|c| c.is_alphanumeric() || c == '_'))
        {
            return false;
        }
        for n in names {
            if is_real {
                real.push(n);
            } else {
                complex.push(n);
            }
        }
        true
    };
    for o in others {
        read_mark(o);
    }
    let mut s = source.trim().to_owned();
    // `…\left\{x\in\mathbb{R}\right\}` or `…\{x\in\mathbb{R}\}` at the end.
    for (open, close) in [("\\left\\{", "\\right\\}"), ("\\{", "\\}")] {
        if let Some(body) = s.strip_suffix(close) {
            if let Some(at) = body.rfind(open) {
                let inner = &body[at + open.len()..];
                if read_mark(inner) {
                    s = body[..at].trim_end().to_owned();
                    break;
                }
            }
        }
    }
    // `…, w\in\mathbb{C}` at the end.
    if let Some(at) = s.rfind(',') {
        let tail = s[at + 1..].to_owned();
        if read_mark(&tail) {
            s.truncate(at);
        }
    }
    MARKED.with(|m| *m.borrow_mut() = (real, complex));
    s
}

/// Forgets the marks once a Solve is done.
pub fn clear_marks() {
    MARKED.with(|m| *m.borrow_mut() = (Vec::new(), Vec::new()));
}

/// Whether an op is one of complex Solve's own (its answers are already in
/// their final form).
pub fn is_complex_op(op: &str) -> bool {
    op.starts_with("csolve")
        || op.starts_with("laurent")
        || matches!(op, "cvalue" | "cr" | "residues" | "contour" | "croots")
}

// ---- Complex numbers for checking ----------------------------------------

/// A complex number, for numeric checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C {
    pub re: f64,
    pub im: f64,
}

impl C {
    pub const fn new(re: f64, im: f64) -> C {
        C { re, im }
    }
    fn real(re: f64) -> C {
        C { re, im: 0.0 }
    }
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }
    fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: C) -> C {
        C::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: C) -> C {
        C::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
    fn div(self, o: C) -> C {
        let d = o.re * o.re + o.im * o.im;
        C::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }
    fn scale(self, k: f64) -> C {
        C::new(self.re * k, self.im * k)
    }
    fn exp(self) -> C {
        let r = self.re.exp();
        C::new(r * self.im.cos(), r * self.im.sin())
    }
    fn ln(self) -> C {
        C::new(self.abs().ln(), self.arg())
    }
    fn pow(self, w: C) -> C {
        if self.re == 0.0 && self.im == 0.0 {
            return if w.re > 0.0 {
                C::real(0.0)
            } else {
                C::real(f64::NAN)
            };
        }
        if w.im == 0.0 && w.re.fract() == 0.0 && w.re.abs() <= 64.0 {
            let mut acc = C::real(1.0);
            for _ in 0..w.re.abs() as i32 {
                acc = acc.mul(self);
            }
            return if w.re < 0.0 {
                C::real(1.0).div(acc)
            } else {
                acc
            };
        }
        w.mul(self.ln()).exp()
    }
    fn sin(self) -> C {
        C::new(
            self.re.sin() * self.im.cosh(),
            self.re.cos() * self.im.sinh(),
        )
    }
    fn cos(self) -> C {
        C::new(
            self.re.cos() * self.im.cosh(),
            -self.re.sin() * self.im.sinh(),
        )
    }
    fn sinh(self) -> C {
        C::new(
            self.re.sinh() * self.im.cos(),
            self.re.cosh() * self.im.sin(),
        )
    }
    fn cosh(self) -> C {
        C::new(
            self.re.cosh() * self.im.cos(),
            self.re.sinh() * self.im.sin(),
        )
    }
    fn sqrt(self) -> C {
        self.pow(C::real(0.5))
    }
    fn finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
}

const I: C = C::new(0.0, 1.0);

/// The value of `s` with complex arithmetic, letters from `env`.
pub fn ceval(s: &Sym, env: &dyn Fn(&str) -> Option<C>) -> C {
    let nan = C::real(f64::NAN);
    match s {
        Sym::Num(q) => C::real(q.to_f64()),
        Sym::Real(v) => C::real(*v),
        Sym::Var(v) => match v.as_str() {
            "pi" => C::real(std::f64::consts::PI),
            "e" => C::real(std::f64::consts::E),
            "i" => I,
            EULER => C::real(EULER_VALUE),
            other => env(other).unwrap_or(nan),
        },
        Sym::Add(xs) => xs
            .iter()
            .fold(C::real(0.0), |acc, x| acc.add(ceval(x, env))),
        Sym::Mul(xs) => xs
            .iter()
            .fold(C::real(1.0), |acc, x| acc.mul(ceval(x, env))),
        Sym::Pow(b, e) => {
            let w = ceval(e, env);
            if **b == var("e") {
                return w.exp();
            }
            ceval(b, env).pow(w)
        }
        Sym::Fn(f, a) => {
            let z = ceval(a, env);
            let one = C::real(1.0);
            match f {
                Func::Sin => z.sin(),
                Func::Cos => z.cos(),
                Func::Tan => z.sin().div(z.cos()),
                Func::Csc => one.div(z.sin()),
                Func::Sec => one.div(z.cos()),
                Func::Cot => z.cos().div(z.sin()),
                Func::Sinh => z.sinh(),
                Func::Cosh => z.cosh(),
                Func::Tanh => z.sinh().div(z.cosh()),
                Func::Ln => z.ln(),
                Func::Log => z.ln().scale(1.0 / std::f64::consts::LN_10),
                Func::Abs => C::real(z.abs()),
                // arcsin z = −i ln(iz + √(1 − z²)).
                Func::Asin => I
                    .mul(z)
                    .add(one.sub(z.mul(z)).sqrt())
                    .ln()
                    .mul(C::new(0.0, -1.0)),
                Func::Acos => C::real(std::f64::consts::FRAC_PI_2).sub(
                    I.mul(z)
                        .add(one.sub(z.mul(z)).sqrt())
                        .ln()
                        .mul(C::new(0.0, -1.0)),
                ),
                // arctan z = (i/2) ln((i + z)/(i − z)).
                Func::Atan => I.add(z).div(I.sub(z)).ln().mul(C::new(0.0, 0.5)),
                other if z.im == 0.0 => C::real(other.eval(z.re)),
                _ => nan,
            }
        }
    }
}

// ---- Exact real and imaginary parts --------------------------------------

/// |a + bi| exactly.
fn modulus(re: &Sym, im: &Sym) -> Sym {
    nice(&sqrt(add2(powi(re.clone(), 2), powi(im.clone(), 2))))
}

/// arg(a + bi) in (−π, π] for a number, exactly where the angle is a nice
/// one.
fn arg_of(re: &Sym, im: &Sym) -> Option<Sym> {
    if !re.is_constant() || !im.is_constant() {
        return None;
    }
    let (a, b) = (re.value(), im.value());
    if !(a.is_finite() && b.is_finite()) || (a == 0.0 && b == 0.0) {
        return None;
    }
    let tiny = 1e-13 * a.abs().max(b.abs());
    if b.abs() <= tiny {
        return Some(if a > 0.0 { n(0) } else { pi() });
    }
    if a.abs() <= tiny {
        return Some(mul2(pi(), frac(if b > 0.0 { 1 } else { -1 }, 2)));
    }
    let base = func(Func::Atan, div(im.clone(), re.clone()));
    let out = if a > 0.0 {
        base
    } else if b > 0.0 {
        add2(base, pi())
    } else {
        sub(base, pi())
    };
    let mut out = nice(&out);
    // tan⁻¹(sin 1/cos 1) is 1: a simple fraction (of π) when it is one.
    let angle = b.atan2(a);
    for d in 1..=12i128 {
        for (unit, scale) in [(n(1), 1.0), (pi(), std::f64::consts::PI)] {
            let k = angle / scale * d as f64;
            if (k - k.round()).abs() < 1e-11 && k.round().abs() < 1e6 {
                let q = mul2(frac(k.round() as i128, d), unit);
                if latex(&q).len() < latex(&out).len() {
                    out = nice(&q);
                }
            }
        }
    }
    if let Some(known) = super::identify(angle) {
        if latex(&known).len() < latex(&out).len() {
            out = known;
        }
    }
    // The angle must come out as the numbers say.
    (out.is_constant() && (out.value() - b.atan2(a)).abs() < 1e-9).then_some(out)
}

fn times((a, b): &(Sym, Sym), (c, d): &(Sym, Sym)) -> (Sym, Sym) {
    (
        sub(mul2(a.clone(), c.clone()), mul2(b.clone(), d.clone())),
        add2(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())),
    )
}

fn quotient((a, b): &(Sym, Sym), (c, d): &(Sym, Sym)) -> (Sym, Sym) {
    let size = add2(powi(c.clone(), 2), powi(d.clone(), 2));
    let (re, im) = times(&(a.clone(), b.clone()), &(c.clone(), neg(d.clone())));
    (div(re, size.clone()), div(im, size))
}

/// e^(a + bi) = e^a (cos b + i sin b).
fn exp_parts((a, b): &(Sym, Sym)) -> (Sym, Sym) {
    if b.is_zero() {
        return (exp(a.clone()), n(0));
    }
    let r = exp(a.clone());
    (
        mul2(r.clone(), func(Func::Cos, b.clone())),
        mul2(r, func(Func::Sin, b.clone())),
    )
}

/// The principal logarithm of a + bi, plus 2πik when `general`.
fn log_parts(re: &Sym, im: &Sym, general: bool) -> Option<(Sym, Sym)> {
    if im.is_zero() && !re.is_constant() {
        // A real letter: ln x, taken where x > 0.
        return Some((func(Func::Ln, re.clone()), n(0)));
    }
    let r = modulus(re, im);
    let theta = match arg_of(re, im) {
        Some(t) => t,
        // ln(x + iy) with letters: the angle in the right half plane.
        None if !re.is_constant() || !im.is_constant() => {
            func(Func::Atan, div(im.clone(), re.clone()))
        }
        None => return None,
    };
    let theta = if general {
        add2(theta, mul(vec![n(2), pi(), var("k")]))
    } else {
        theta
    };
    Some((nice(&func(Func::Ln, r)), theta))
}

/// (Re s, Im s) exactly, with every letter other than i taken as real and
/// many-valued functions on their principal branch (or every branch, in k,
/// when `general`).
pub fn cparts(s: &Sym, general: bool) -> Option<(Sym, Sym)> {
    let (re, im) = parts_raw(s, general)?;
    Some((nice(&re), nice(&im)))
}

fn parts_raw(s: &Sym, general: bool) -> Option<(Sym, Sym)> {
    Some(match s {
        Sym::Var(v) if v == "i" => (n(0), n(1)),
        Sym::Num(_) | Sym::Real(_) | Sym::Var(_) => (s.clone(), n(0)),
        Sym::Add(xs) => {
            let (mut re, mut im) = (Vec::new(), Vec::new());
            for x in xs {
                let (a, b) = parts_raw(x, general)?;
                re.push(a);
                im.push(b);
            }
            (add(re), add(im))
        }
        Sym::Mul(xs) => {
            let mut acc = (n(1), n(0));
            for x in xs {
                acc = times(&acc, &parts_raw(x, general)?);
                acc = (expand(&acc.0), expand(&acc.1));
            }
            acc
        }
        Sym::Pow(b, e) if **b == var("e") => exp_parts(&parts_raw(e, general)?),
        Sym::Pow(b, e) => {
            let w = parts_raw(b, general)?;
            if let Some(k) = e
                .as_q()
                .filter(|q| q.is_int() && q.n.abs() <= 64)
                .map(|q| q.n)
            {
                let mut acc = (n(1), n(0));
                for _ in 0..k.abs() {
                    acc = times(&acc, &w);
                    acc = (expand(&acc.0), expand(&acc.1));
                }
                return Some(if k < 0 {
                    quotient(&(n(1), n(0)), &acc)
                } else {
                    acc
                });
            }
            let p = parts_raw(e, general)?;
            let (br, bi) = (nice(&w.0), nice(&w.1));
            if bi.is_zero() && p.1.is_zero() {
                // A real power of a real number: real unless the number is
                // negative.
                if !br.is_constant() || br.value() >= 0.0 {
                    return Some((s.clone(), n(0)));
                }
            }
            if !br.is_constant() || !bi.is_constant() {
                return None;
            }
            // b^p = e^{p Log b}.
            let log = log_parts(&br, &bi, general)?;
            let w = times(&p, &log);
            exp_parts(&(expand(&w.0), expand(&w.1)))
        }
        Sym::Fn(f, a) => {
            let (x, y) = parts_raw(a, general)?;
            let (x, y) = (nice(&x), nice(&y));
            let real_arg = y.is_zero();
            match f {
                Func::Abs => (modulus(&x, &y), n(0)),
                Func::Ln if real_arg && (!x.is_constant() || x.value() > 0.0) => (s.clone(), n(0)),
                Func::Ln => log_parts(&x, &y, general)?,
                _ if real_arg => (s.clone(), n(0)),
                Func::Sin => (
                    mul2(func(Func::Sin, x.clone()), func(Func::Cosh, y.clone())),
                    mul2(func(Func::Cos, x), func(Func::Sinh, y)),
                ),
                Func::Cos => (
                    mul2(func(Func::Cos, x.clone()), func(Func::Cosh, y.clone())),
                    neg(mul2(func(Func::Sin, x), func(Func::Sinh, y))),
                ),
                Func::Sinh => (
                    mul2(func(Func::Sinh, x.clone()), func(Func::Cos, y.clone())),
                    mul2(func(Func::Cosh, x), func(Func::Sin, y)),
                ),
                Func::Cosh => (
                    mul2(func(Func::Cosh, x.clone()), func(Func::Cos, y.clone())),
                    mul2(func(Func::Sinh, x), func(Func::Sin, y)),
                ),
                Func::Tan | Func::Tanh => {
                    let (s_, c_) = if *f == Func::Tan {
                        (Func::Sin, Func::Cos)
                    } else {
                        (Func::Sinh, Func::Cosh)
                    };
                    let top = parts_raw(&func(s_, (**a).clone()), general)?;
                    let bottom = parts_raw(&func(c_, (**a).clone()), general)?;
                    quotient(&top, &bottom)
                }
                _ => return None,
            }
        }
    })
}

// ---- Showing complex numbers ----------------------------------------------

/// a + bi as one expression.
fn rect(re: &Sym, im: &Sym) -> Sym {
    nice(&add2(re.clone(), mul2(im.clone(), var("i"))))
}

/// a + bi written with the real part first.
fn rect_latex(re: &Sym, im: &Sym) -> String {
    if im.is_zero() {
        return latex(re);
    }
    let imag = if im.is_one() {
        "i".to_owned()
    } else if *im == n(-1) {
        "-i".to_owned()
    } else {
        let l = latex(im);
        if matches!(im, Sym::Add(_)) {
            format!("\\left({l}\\right)i")
        } else if l.ends_with("\\right)") {
            // i ln 2 rather than ln 2 · i.
            match l.strip_prefix('-') {
                Some(rest) => format!("-i{rest}"),
                None => format!("i{l}"),
            }
        } else if l.ends_with(|c: char| c.is_ascii_digit() || c == '}' || c == ' ') {
            format!("{l}i")
        } else if l.len() > 1
            && l.ends_with(|c: char| c.is_ascii_alphabetic())
            && !l[..l.len() - 1].ends_with(|c: char| c.is_ascii_alphabetic() || c == '\\')
        {
            // 2πk·i written 2πik.
            format!("{}i{}", &l[..l.len() - 1], &l[l.len() - 1..])
        } else {
            format!("{l}\\cdot i")
        }
    };
    if re.is_zero() {
        return imag;
    }
    if imag.starts_with('-') {
        format!("{}{imag}", latex(re))
    } else {
        format!("{}+{imag}", latex(re))
    }
}

/// The parts of a value when it is a number, shown a + bi; otherwise as
/// it is.
fn rect_of(s: &Sym) -> String {
    match number_parts(s) {
        Some((a, b)) => rect_latex(&a, &b),
        None => latex(s),
    }
}

/// Whether an angle is worth showing: no tan⁻¹ of anything but a number.
fn tidy_angle(theta: &Sym) -> bool {
    let mut ok = true;
    walk(theta, &mut |t| {
        if let Sym::Fn(Func::Atan, a) = t {
            ok &= a.as_q().is_some();
        }
    });
    ok
}

fn wrap(s: &Sym) -> String {
    let l = latex(s);
    if matches!(s, Sym::Add(_)) {
        format!("\\left({l}\\right)")
    } else {
        l
    }
}

/// r e^{iθ}.
fn polar_latex(r: &Sym, theta: &Sym) -> String {
    if theta.is_zero() {
        return latex(r);
    }
    let mut size = if r.is_one() { String::new() } else { wrap(r) };
    if size.ends_with('e') {
        size.push_str("\\cdot ");
    }
    let angle = latex(&nice(&mul2(theta.clone(), var("i"))));
    format!("{size}e^{{{angle}}}")
}

fn is_plain(s: &Sym) -> bool {
    s.as_q()
        .is_some_and(|q| q.is_int() || (q.d <= 1000 && q.n.abs() < 1_000_000))
}

/// ≈ a + bi in decimals, when either part isn't plain.
fn approx_latex(re: &Sym, im: &Sym) -> Option<String> {
    if is_plain(re) && is_plain(im) {
        return None;
    }
    let (a, b) = (re.value(), im.value());
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let short = |v: f64| {
        let r = (v * 1e4).round() / 1e4;
        crate::format::value_latex(if r == 0.0 { 0.0 } else { r })
    };
    let (sa, sb) = (short(a), short(b));
    Some(match (sa == "0", sb.as_str()) {
        (_, "0") => sa,
        (true, "1") => "i".into(),
        (true, "-1") => "-i".into(),
        (true, _) => format!("{sb}i"),
        (false, "1") => format!("{sa}+i"),
        (false, "-1") => format!("{sa}-i"),
        (false, _) if sb.starts_with('-') => format!("{sa}{sb}i"),
        (false, _) => format!("{sa}+{sb}i"),
    })
}

/// A number shown as a + bi, then r e^{iθ}, then ≈ when not plain.
fn show_number(re: &Sym, im: &Sym) -> String {
    let mut out = rect_latex(re, im);
    if let Some(theta) = arg_of(re, im).filter(|t| !im.is_zero() && tidy_angle(t)) {
        let r = modulus(re, im);
        let polar = polar_latex(&r, &theta);
        if polar != out {
            out = format!("{out}={polar}");
        }
    }
    if let Some(a) = approx_latex(re, im) {
        out = format!("{out}\\approx {a}");
    }
    out
}

fn value_of(s: &Sym) -> C {
    ceval(s, &|_| None)
}

/// The number's parts, or None when it isn't a number.
fn number_parts(s: &Sym) -> Option<(Sym, Sym)> {
    let (re, im) = cparts(s, false)?;
    (re.is_constant() && im.is_constant()).then_some((re, im))
}

// ---- Reading the row -------------------------------------------------------

/// Whether the LaTeX takes real or imaginary parts, conjugates, moduli or
/// arguments, which need z split into x + iy.
fn takes_parts(latex: &str) -> bool {
    [
        "\\overline",
        "\\operatorname{Re}",
        "\\operatorname{Im}",
        "\\operatorname{real}",
        "\\operatorname{imag}",
        "\\operatorname{conj}",
        "\\operatorname{arg}",
        "\\operatorname{Arg}",
        "\\arg",
        "\\Re",
        "\\Im",
        "\\left|",
        "|",
    ]
    .iter()
    .any(|t| latex.contains(t))
}

/// Replaces the variable `v` by `with` throughout.
fn replace_var(e: &Expr, v: &str, with: &Expr) -> Expr {
    let r = |x: &Expr| replace_var(x, v, with);
    let b = |x: &Expr| Box::new(replace_var(x, v, with));
    match e {
        Expr::Var(name) if name == v => with.clone(),
        Expr::Neg(a) => Expr::Neg(b(a)),
        Expr::Add(a, c) => Expr::Add(b(a), b(c)),
        Expr::Sub(a, c) => Expr::Sub(b(a), b(c)),
        Expr::Mul(a, c) => Expr::Mul(b(a), b(c)),
        Expr::Div(a, c) => Expr::Div(b(a), b(c)),
        Expr::Pow(a, c) => Expr::Pow(b(a), b(c)),
        Expr::Call(f, args) => Expr::Call(*f, args.iter().map(r).collect()),
        Expr::Apply(f, args) => Expr::Apply(f.clone(), args.iter().map(r).collect()),
        Expr::Factorial(a) => Expr::Factorial(b(a)),
        Expr::Shape(f, args) => Expr::Shape(*f, args.iter().map(r).collect()),
        Expr::Point(a, c) => Expr::Point(b(a), b(c)),
        other => other.clone(),
    }
}

/// x + iy as an expression.
fn split_expr(x: &str, y: &str) -> Expr {
    Expr::Add(
        Box::new(Expr::Var(x.into())),
        Box::new(Expr::Mul(
            Box::new(Expr::Var("i".into())),
            Box::new(Expr::Var(y.into())),
        )),
    )
}

/// Names for the real and imaginary parts of `v` that the row doesn't use.
fn part_names(v: &str, used: &[String]) -> (String, String) {
    let pairs: &[(&str, &str)] = if v == "w" {
        &[("u", "v"), ("x", "y"), ("a", "b"), ("p", "q")]
    } else {
        &[("x", "y"), ("a", "b"), ("u", "v"), ("p", "q")]
    };
    for (x, y) in pairs {
        if !used.iter().any(|u| u == x || u == y) {
            return ((*x).into(), (*y).into());
        }
    }
    ("x_{1}".into(), "y_{1}".into())
}

fn expr_names(e: &Expr) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    e.visit_names(&mut |n, called| {
        if !called && !out.iter().any(|o| o == n) {
            out.push(n.to_owned());
        }
    });
    out
}

/// The complex letters a statement uses (other than function names).
fn complex_in(names: &[String], defs: &Defs) -> Vec<String> {
    names
        .iter()
        .filter(|n| defs.function(n).is_none() && is_complex(n))
        .cloned()
        .collect()
}

fn choice(op: &str, label: &str) -> Choice {
    Choice {
        op: op.into(),
        label: label.into(),
    }
}

/// What complex Solve makes of a row: None leaves it to the rest of Solve.
pub fn run(source: &str, others: &[String], defs: &Defs, op: Option<&str>) -> Option<Report> {
    if source.contains("\\oint") || contour_named(source, others).is_some() {
        return Some(finish(
            contour(source, others, defs),
            "contour",
            vec![choice("contour", "Work out the contour integral")],
        ));
    }
    if let Some(rest) = source.trim().strip_prefix("\\operatorname{Res}_") {
        let mut st = Steps::new();
        let done = residue_row(rest, defs, &mut st);
        return Some(report(
            done,
            "residues",
            vec![choice("residues", "Residue")],
            st,
        ));
    }
    let statement = crate::parse(source).ok()?;
    match statement {
        Statement::Relation(l, Relation::Eq, r) => {
            // f(z) = … defines a function of z.
            if let Expr::Apply(f, args) = &l {
                if let [Expr::Var(v)] = args.as_slice() {
                    if is_complex(v) && !r.mentions(f) {
                        return function_ops(&r, v, source, defs, op);
                    }
                }
            }
            let mut names = expr_names(&l);
            for n in expr_names(&r) {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            let names: Vec<String> = names
                .into_iter()
                .filter(|n| defs.function(n).is_none() && !is_constant_name(n))
                .filter(|n| defs.constant_value(n).is_none())
                .collect();
            let complex = complex_in(&names, defs);
            if complex.len() != 1 || names.len() != 1 {
                return None;
            }
            let v = complex[0].clone();
            let ops = vec![choice(
                &format!("csolve:{v}"),
                &format!("Solve for ${}$ in ℂ", name(&v)),
            )];
            let mut st = Steps::new();
            st.push(
                format!("Solve for ${}$, a complex number", name(&v)),
                source.to_owned(),
            );
            let done = equation(&l, &r, &v, source, defs, &mut st);
            Some(report(done, &format!("csolve:{v}"), ops, st))
        }
        Statement::Expr(e) => {
            let names: Vec<String> = expr_names(&e)
                .into_iter()
                .filter(|n| defs.function(n).is_none() && !is_constant_name(n))
                .filter(|n| defs.constant_value(n).is_none())
                .collect();
            let calculus = matches!(
                e,
                Expr::Derivative(..) | Expr::Prime(..) | Expr::Integral(..) | Expr::Repeat(..)
            );
            if names.is_empty() && !calculus {
                // A number with i in it (or i^i, ln(−1), √−4 …).
                let s = to_sym(&e, defs).ok()?;
                if !s.names().iter().all(|n| is_constant_name(n)) {
                    return None;
                }
                let complex_value =
                    s.has("i") || cparts(&s, false).is_some_and(|(_, im)| !im.is_zero());
                if !complex_value {
                    return None;
                }
                let ops = vec![choice("cvalue", "Write as a + bi and re^{iθ}")];
                if op.is_some_and(|o| o != "cvalue") {
                    return None;
                }
                let mut st = Steps::new();
                st.push("Work out the complex number", source.to_owned());
                let done = number(&s, &mut st);
                return Some(report(done, "cvalue", ops, st));
            }
            let complex = complex_in(&names, defs);
            if complex.len() == 1 && names.len() == 1 {
                let v = complex[0].clone();
                return function_ops(&e, &v, source, defs, op);
            }
            None
        }
        _ => None,
    }
}

fn report(done: Done, op: &str, choices: Vec<Choice>, st: Steps) -> Report {
    let mut r = Report {
        op: op.into(),
        choices,
        steps: st.into_steps(),
        ..Default::default()
    };
    match done {
        Ok((result, answer)) => {
            r.result = Some(result);
            r.answer = answer;
        }
        Err(e) => r.error = Some(e),
    }
    r
}

fn finish(done: (Done, Steps), op: &str, choices: Vec<Choice>) -> Report {
    report(done.0, op, choices, done.1)
}

// ---- Numbers ---------------------------------------------------------------

fn number(s: &Sym, st: &mut Steps) -> Done {
    let (re, im) =
        cparts(s, false).ok_or("Solve can't split this into real and imaginary parts")?;
    if !re.is_constant() || !im.is_constant() {
        return Err("Solve can't work this out as a number".into());
    }
    let c = value_of(s);
    let shown = rect(&re, &im);
    st.push(
        "Multiply out with $i^2=-1$, using $e^{a+bi}=e^{a}(\\cos b+i\\sin b)$ and $z^{w}=e^{w\\operatorname{Log}z}$ (the principal value)",
        format!("={}", latex(&shown)),
    );
    if let Some(theta) = arg_of(&re, &im).filter(|t| !t.is_zero()) {
        let r = modulus(&re, &im);
        st.push(
            "The modulus is the distance from 0 and the argument the angle from the positive real axis",
            format!(
                "r=\\sqrt{{\\left({}\\right)^2+\\left({}\\right)^2}}={},\\quad \\theta={}",
                latex(&re),
                latex(&im),
                latex(&r),
                latex(&theta)
            ),
        );
        st.push(
            "In polar form, $re^{i\\theta}$",
            format!("={}", polar_latex(&r, &theta)),
        );
    }
    let mut result = show_number(&re, &im);
    // Many-valued: powers with complex or fractional exponents and logs.
    if let Some((gre, gim)) = cparts(s, true) {
        if gre.has("k") || gim.has("k") {
            let values = distinct_values(&gre, &gim);
            match values {
                Some(list) if list.len() > 1 => {
                    let shown: Vec<String> = list.iter().map(|(a, b)| rect_latex(a, b)).collect();
                    st.push(
                        "Every branch: the logarithm's angle can have any multiple of $2\\pi$ added, which gives these values",
                        shown.join(",\\quad "),
                    );
                    result = format!(
                        "{result}\\quad\\text{{(principal value); all values: }}{}",
                        shown.join(",\\ ")
                    );
                }
                Some(_) => {}
                None => {
                    let general = rect_latex(&gre, &gim);
                    st.push(
                        "Every branch: the logarithm's angle can have any multiple of $2\\pi$ added",
                        format!("{general},\\quad k\\in\\mathbb{{Z}}"),
                    );
                    result = format!(
                        "{result}\\quad\\text{{(principal value, }}k=0\\text{{); in general }}{general},\\ k\\in\\mathbb{{Z}}"
                    );
                }
            }
        }
    }
    if !c.finite() {
        return Err("This number is undefined".into());
    }
    let answer = rect_latex(&re, &im);
    Ok((result, Some(answer)))
}

/// The distinct values a general (in k) number takes, when there are few
/// of them (a fractional power), or None when there are infinitely many.
fn distinct_values(re: &Sym, im: &Sym) -> Option<Vec<(Sym, Sym)>> {
    let mut seen: Vec<C> = Vec::new();
    let mut out = Vec::new();
    for k in 0..12 {
        let at = |s: &Sym| s.subs_var("k", &n(k));
        let (a, b) = (nice(&at(re)), nice(&at(im)));
        let c = C::new(a.value(), b.value());
        if !c.finite() {
            return None;
        }
        if seen
            .iter()
            .any(|s| s.sub(c).abs() < 1e-9 * s.abs().max(c.abs()).max(1e-300))
        {
            // The values repeat: that's all of them.
            return Some(out);
        }
        seen.push(c);
        out.push((a, b));
    }
    None
}

// ---- Equations ------------------------------------------------------------

/// Solves l = r for the complex letter v.
fn equation(l: &Expr, r: &Expr, v: &str, source: &str, defs: &Defs, st: &mut Steps) -> Done {
    if takes_parts(source) {
        return by_parts(l, r, v, defs, st);
    }
    let ls = to_sym(l, defs)?;
    let rs = to_sym(r, defs)?;
    let f = nice(&sub(ls, rs));
    let roots = solve_for(&f, v, st)?;
    finish_roots(&f, v, roots, st)
}

/// The answers, checked by putting each back in, shown as a + bi then
/// re^{iθ}.
fn finish_roots(f: &Sym, v: &str, roots: Roots, st: &mut Steps) -> Done {
    let x = name(v);
    match roots {
        Roots::Every => Ok((format!("\\text{{every complex }}{x}"), None)),
        Roots::Exact(list) => {
            let list = checked(f, v, list, st);
            if list.is_empty() {
                return Ok((format!("\\text{{no complex }}{x}\\text{{ works}}"), None));
            }
            let general = list.iter().any(|s| s.has("k"));
            if !general {
                let shown: Vec<String> = list
                    .iter()
                    .map(|s| match number_parts(s) {
                        Some((a, b)) => format!("{x}={}", show_number(&a, &b)),
                        None => format!("{x}={}", latex(s)),
                    })
                    .collect();
                if list.len() > 1 {
                    st.push(
                        "Each answer as $a+bi$, then in polar form $re^{i\\theta}$",
                        shown.join(",\\quad "),
                    );
                }
                let answer = (list.len() == 1).then(|| format!("{x}={}", latex(&list[0])));
                return Ok((shown.join("\\quad\\text{or}\\quad "), answer));
            }
            let mut gen = Vec::new();
            let mut principal = Vec::new();
            for s in &list {
                let shown = match cparts(s, false) {
                    Some((a, b)) => rect_latex(&a, &b),
                    None => latex(s),
                };
                gen.push(format!("{x}={shown}"));
                let p = nice(&s.subs_var("k", &n(0)));
                let p = match number_parts(&p) {
                    Some((a, b)) => show_number(&a, &b),
                    None => latex(&p),
                };
                if !principal.contains(&p) {
                    principal.push(p);
                }
            }
            let principal: Vec<String> =
                principal.into_iter().map(|p| format!("{x}={p}")).collect();
            st.push(
                "The principal value takes $k=0$",
                principal.join(",\\quad "),
            );
            Ok((
                format!(
                    "{},\\ k\\in\\mathbb{{Z}}\\quad\\text{{principal: }}{}",
                    gen.join("\\quad\\text{or}\\quad "),
                    principal.join(",\\ ")
                ),
                None,
            ))
        }
        Roots::Numeric(list) => {
            if list.is_empty() {
                return Err(format!("Solve couldn't find a complex {x} that works"));
            }
            let shown: Vec<String> = list
                .iter()
                .map(|c| {
                    let (a, b) = (num_f64(round(c.re)), num_f64(round(c.im)));
                    let text = approx_latex(&Sym::Real(c.re), &Sym::Real(c.im))
                        .unwrap_or_else(|| rect_latex(&a, &b));
                    format!("{x}\\approx {text}")
                })
                .collect();
            Ok((shown.join("\\quad\\text{or}\\quad "), None))
        }
    }
}

fn round(v: f64) -> f64 {
    let r = (v * 1e10).round() / 1e10;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Keeps the answers that make f zero (for k = 0, 1 and −1).
fn checked(f: &Sym, v: &str, list: Vec<Sym>, st: &mut Steps) -> Vec<Sym> {
    let mut kept: Vec<Sym> = Vec::new();
    let mut dropped = Vec::new();
    for s in list {
        let mut ok = true;
        for k in [0, 1, -1] {
            let at = value_of(&s.subs_var("k", &n(k)));
            let r = ceval(f, &|name| (name == v).then_some(at));
            let scale = 1.0 + at.abs();
            if !(r.finite() && r.abs() < 1e-7 * scale.max(1.0)) {
                ok = false;
            }
            if !s.has("k") {
                break;
            }
        }
        if ok {
            if !kept.iter().any(|k| tidy_same(k, &s)) {
                kept.push(s);
            }
        } else {
            dropped.push(s);
        }
    }
    if !dropped.is_empty() {
        let shown: Vec<String> = dropped.iter().map(latex).collect();
        st.push(
            "Put each back in: these don't satisfy the equation (a branch of a root or logarithm that doesn't fit), so they go",
            shown.join(",\\quad "),
        );
    }
    kept
}

fn tidy_same(a: &Sym, b: &Sym) -> bool {
    if a == b {
        return true;
    }
    for k in [0, 1, 2] {
        let (x, y) = (
            value_of(&a.subs_var("k", &n(k))),
            value_of(&b.subs_var("k", &n(k))),
        );
        if !(x.sub(y).abs() < 1e-9 * (1.0 + x.abs())) {
            return false;
        }
    }
    true
}

enum Roots {
    Every,
    /// Exact answers, which may contain k for any whole number.
    Exact(Vec<Sym>),
    Numeric(Vec<C>),
}

/// Solves f = 0 for v.
fn solve_for(f: &Sym, v: &str, st: &mut Steps) -> Result<Roots, String> {
    if !f.has(v) {
        return Ok(if value_of(f).abs() < 1e-12 {
            Roots::Every
        } else {
            Roots::Exact(Vec::new())
        });
    }
    // A polynomial in v.
    if let Some(c) = poly::coeffs(f, v) {
        if c.iter().all(|x| x.names().is_empty()) && c.len() > 1 {
            return polynomial(&c, v, st);
        }
    }
    // v once: undo each operation in turn.
    let mut out = Vec::new();
    if super::solve::occurrences(f, v) == 1 && peel(f.clone(), n(0), v, st, &mut out, 0).is_ok() {
        return Ok(Roots::Exact(out));
    }
    // A polynomial in e^v.
    if let Some(r) = in_exponential(f, v, st) {
        return r;
    }
    numeric(f, v, st)
}

/// Solves Σ cₖ vᵏ = 0.
fn polynomial(c: &[Sym], v: &str, st: &mut Steps) -> Result<Roots, String> {
    let x = name(v);
    let d = c.len() - 1;
    let lead = c[d].clone();
    if d == 1 {
        let s = nice(&div(neg(c[0].clone()), lead.clone()));
        let (a, b) = number_parts(&s).ok_or("Solve can't divide these complex numbers")?;
        st.push(
            "Divide by the coefficient (multiply top and bottom by the conjugate to clear $i$ from the bottom)",
            format!("{x}={}", rect_latex(&a, &b)),
        );
        return Ok(Roots::Exact(vec![rect(&a, &b)]));
    }
    // vⁿ = w: n-th roots by De Moivre.
    if c[1..d].iter().all(Sym::is_zero) {
        let w = nice(&div(neg(c[0].clone()), lead));
        return Ok(Roots::Exact(nth_roots(&w, d, v, st)?));
    }
    if d == 2 {
        let (a, b, cc) = (c[2].clone(), c[1].clone(), c[0].clone());
        let disc = nice(&sub(powi(b.clone(), 2), mul(vec![n(4), a.clone(), cc])));
        let (p, q) = number_parts(&disc).ok_or("Solve can't work out the discriminant")?;
        st.push(
            "Use the quadratic formula; first the discriminant $b^2-4ac$",
            format!("\\Delta={}", rect_latex(&p, &q)),
        );
        let root = complex_sqrt(&p, &q);
        if !q.is_zero() || p.value() < 0.0 {
            st.push(
                if q.is_zero() {
                    "A negative number's square roots are imaginary: $\\sqrt{-a}=i\\sqrt{a}$"
                } else {
                    "Square root of a complex number: $\\sqrt{p+qi}=\\sqrt{\\frac{|\\Delta|+p}{2}}\\pm i\\sqrt{\\frac{|\\Delta|-p}{2}}$, with the sign of $q$"
                },
                format!("\\sqrt{{\\Delta}}={}", rect_latex(&root.0, &root.1)),
            );
        }
        let rs = rect(&root.0, &root.1);
        let mut out = Vec::new();
        for sign in [1, -1] {
            let top = add2(neg(b.clone()), mul2(n(sign), rs.clone()));
            let s = nice(&div(top, mul2(n(2), a.clone())));
            let (re, im) = number_parts(&s).ok_or("Solve can't divide these complex numbers")?;
            out.push(rect(&re, &im));
        }
        st.push(
            format!("${x}=\\frac{{-b\\pm\\sqrt{{\\Delta}}}}{{2a}}$"),
            out.iter()
                .map(|s| format!("{x}={}", rect_of(s)))
                .collect::<Vec<_>>()
                .join(",\\quad "),
        );
        return Ok(Roots::Exact(out));
    }
    // Real rational coefficients: take out rational roots, then what's left.
    if let Some(mut p) = poly::rational(c) {
        let mut found = Vec::new();
        while poly::deg(&p) > 2 {
            let Some(r) = poly::rational_root(&p) else {
                break;
            };
            found.push(Sym::Num(r));
            p = poly::deflate(&p, r).ok_or("Solve couldn't divide out a root")?;
        }
        if !found.is_empty() {
            st.push(
                "Rational roots (by the rational root test) divide out",
                found
                    .iter()
                    .map(|s| format!("{x}={}", rect_of(s)))
                    .collect::<Vec<_>>()
                    .join(",\\quad "),
            );
            let rest = poly::to_sym(&p);
            st.push(
                "What's left",
                format!("{}=0", latex(&nice(&poly::build(&rest, v)))),
            );
            match polynomial(&rest, v, st)? {
                Roots::Exact(mut more) => {
                    found.append(&mut more);
                    return Ok(Roots::Exact(found));
                }
                Roots::Numeric(more) => {
                    let mut all: Vec<C> = found.iter().map(value_of).collect();
                    all.extend(more);
                    return Ok(Roots::Numeric(all));
                }
                Roots::Every => return Ok(Roots::Every),
            }
        }
        // A quadratic in vᵐ: v⁴ + 5v² + 4 = 0.
        if let Some(r) = quadratic_in_power(c, v, st) {
            return r;
        }
    }
    let f = poly::build(c, v);
    numeric(&f, v, st)
}

/// a v^{2m} + b v^m + c = 0: a quadratic in u = v^m.
fn quadratic_in_power(c: &[Sym], v: &str, st: &mut Steps) -> Option<Result<Roots, String>> {
    let d = c.len() - 1;
    if !d.is_multiple_of(2) || d < 4 {
        return None;
    }
    let m = d / 2;
    if c.iter()
        .enumerate()
        .any(|(k, x)| k != 0 && k != m && k != d && !x.is_zero())
    {
        return None;
    }
    let x = name(v);
    st.push(
        format!("A quadratic in $u={x}^{{{m}}}$"),
        format!(
            "{}=0",
            latex(&nice(&poly::build(
                &[c[0].clone(), c[m].clone(), c[d].clone()],
                "u"
            )))
        ),
    );
    let us = match polynomial(&[c[0].clone(), c[m].clone(), c[d].clone()], "u", st) {
        Ok(Roots::Exact(us)) => us,
        Ok(_) => return None,
        Err(e) => return Some(Err(e)),
    };
    let mut out = Vec::new();
    for u in us {
        match nth_roots(&u, m, v, st) {
            Ok(mut r) => out.append(&mut r),
            Err(e) => return Some(Err(e)),
        }
    }
    Some(Ok(Roots::Exact(out)))
}

/// √(p + qi), the principal root.
fn complex_sqrt(p: &Sym, q: &Sym) -> (Sym, Sym) {
    if q.is_zero() {
        return if p.value() >= 0.0 {
            (nice(&sqrt(p.clone())), n(0))
        } else {
            (n(0), nice(&sqrt(neg(p.clone()))))
        };
    }
    let size = modulus(p, q);
    let a = nice(&sqrt(div(add2(size.clone(), p.clone()), n(2))));
    let b = nice(&sqrt(div(sub(size, p.clone()), n(2))));
    let b = if q.value() < 0.0 { neg(b) } else { b };
    (a, nice(&b))
}

/// The n n-th roots of w: |w|^{1/n} e^{i(θ + 2πk)/n} for k = 0 … n−1.
fn nth_roots(w: &Sym, d: usize, v: &str, st: &mut Steps) -> Result<Vec<Sym>, String> {
    let x = name(v);
    let (wr, wi) = number_parts(w).ok_or("Solve can't put this number in polar form")?;
    if wr.is_zero() && wi.is_zero() {
        st.push(format!("Only $0$ has ${x}^{{{d}}}=0$"), format!("{x}=0"));
        return Ok(vec![n(0)]);
    }
    let r = modulus(&wr, &wi);
    let theta = arg_of(&wr, &wi).ok_or("Solve can't find this number's angle exactly")?;
    st.push(
        "Write the right side in polar form $re^{i\\theta}$",
        format!("{x}^{{{d}}}={}", polar_latex(&r, &theta)),
    );
    let root_r = nice(&pow(r.clone(), frac(1, d as i128)));
    let general = nice(&div(
        add2(theta.clone(), mul(vec![n(2), pi(), var("k")])),
        n(d as i128),
    ));
    st.push(
        format!("Take {} (De Moivre): the size's root, and the angle plus any multiple of $2\\pi$, divided by ${d}$", ordinal_roots(d)),
        format!(
            "{x}={}e^{{i\\left({}\\right)}},\\quad k=0,1,\\dots,{}",
            if root_r.is_one() { String::new() } else { wrap(&root_r) },
            latex(&general),
            d - 1
        ),
    );
    let mut out = Vec::new();
    let mut polar = Vec::new();
    for k in 0..d as i128 {
        let mut angle = nice(&div(
            add2(theta.clone(), mul(vec![n(2), pi(), n(k)])),
            n(d as i128),
        ));
        // Angles in (−π, π].
        if angle.value() > std::f64::consts::PI + 1e-12 {
            angle = nice(&sub(angle, mul2(n(2), pi())));
        }
        polar.push(polar_latex(&root_r, &angle));
        let re = nice(&mul2(root_r.clone(), func(Func::Cos, angle.clone())));
        let im = nice(&mul2(root_r.clone(), func(Func::Sin, angle)));
        out.push(rect(&re, &im));
    }
    st.push(
        format!("$k=0,\\dots,{}$", d - 1),
        polar
            .iter()
            .map(|p| format!("{x}={p}"))
            .collect::<Vec<_>>()
            .join(",\\quad "),
    );
    Ok(out)
}

fn ordinal_roots(d: usize) -> String {
    match d {
        2 => "square roots".into(),
        3 => "cube roots".into(),
        _ => format!("${d}$th roots"),
    }
}

/// Undoes the operations around the only v in `u` = `c`, adding the
/// answers to `out`.
fn peel(
    u: Sym,
    c: Sym,
    v: &str,
    st: &mut Steps,
    out: &mut Vec<Sym>,
    depth: usize,
) -> Result<(), ()> {
    if depth > 12 {
        return Err(());
    }
    let x = name(v);
    match &u {
        Sym::Var(name) if name == v => {
            let c = match cparts(&c, false) {
                Some((a, b)) => rect(&a, &b),
                None => nice(&c),
            };
            out.push(c);
            Ok(())
        }
        Sym::Add(xs) => {
            let (with, without): (Vec<Sym>, Vec<Sym>) = xs.iter().cloned().partition(|t| t.has(v));
            if with.len() != 1 {
                return Err(());
            }
            let c = nice(&sub(c, add(without)));
            peel(with[0].clone(), c, v, st, out, depth + 1)
        }
        Sym::Mul(xs) => {
            let (with, without): (Vec<Sym>, Vec<Sym>) = xs.iter().cloned().partition(|t| t.has(v));
            if with.len() != 1 {
                return Err(());
            }
            let c = nice(&div(c, mul(without)));
            peel(with[0].clone(), c, v, st, out, depth + 1)
        }
        Sym::Pow(b, a) if **b == var("e") => {
            // e^a = c: a = ln|c| + i(arg c + 2πk).
            let (cr, ci) = cparts(&c, false).ok_or(())?;
            if cr.is_zero() && ci.is_zero() {
                st.push("$e^{w}$ is never $0$", format!("e^{{{}}}=0", latex(a)));
                return Ok(());
            }
            let (lr, li) = log_parts(&cr, &ci, true).ok_or(())?;
            let inner = rect(&lr, &li);
            st.push(
                "Take logarithms: $e^{w}=c$ means $w=\\ln|c|+i(\\arg c+2\\pi k)$ for any whole number $k$",
                format!("{}={},\\ k\\in\\mathbb{{Z}}", latex(a), latex(&inner)),
            );
            peel((**a).clone(), inner, v, st, out, depth + 1)
        }
        Sym::Pow(b, e) if !e.has(v) => {
            let q = e.as_q().ok_or(())?;
            if q.is_int() && q.n >= 2 && q.n <= 12 && !c.has("k") {
                let roots = nth_roots(&c, q.n as usize, "w", st).map_err(|_| ())?;
                for r in roots {
                    peel((**b).clone(), r, v, st, out, depth + 1)?;
                }
                return Ok(());
            }
            if q.is_int() && q.n < 0 {
                let c = nice(&div(n(1), c));
                return peel(powi((**b).clone(), -q.n), c, v, st, out, depth + 1);
            }
            if q.n == 1 && q.d >= 2 && q.d <= 12 {
                // b^{1/m} = c: b = c^m (kept if c is a principal root).
                let c = nice(&powi(c, q.d));
                st.push(
                    format!("Raise both sides to the power ${}$", q.d),
                    format!("{}={}", latex(b), latex(&c)),
                );
                return peel((**b).clone(), c, v, st, out, depth + 1);
            }
            Err(())
        }
        Sym::Fn(Func::Ln, a) => {
            let e_c = nice(&exp(c.clone()));
            let (r, i) = cparts(&e_c, false).ok_or(())?;
            st.push(
                "Undo the logarithm: $\\operatorname{Log}w=c$ means $w=e^{c}$",
                format!("{}={}", latex(a), rect_latex(&r, &i)),
            );
            peel((**a).clone(), rect(&r, &i), v, st, out, depth + 1)
        }
        Sym::Fn(
            f @ (Func::Sin | Func::Cos | Func::Tan | Func::Sinh | Func::Cosh | Func::Tanh),
            a,
        ) => trig(*f, (**a).clone(), c, v, st, out, depth),
        _ => {
            let _ = x;
            Err(())
        }
    }
}

/// sin a = c and the rest, by writing them with w = e^{ia} (or e^{a}),
/// solving the quadratic in w and taking logarithms.
fn trig(
    f: Func,
    a: Sym,
    c: Sym,
    v: &str,
    st: &mut Steps,
    out: &mut Vec<Sym>,
    depth: usize,
) -> Result<(), ()> {
    if c.has("k") {
        return Err(());
    }
    let hyper = matches!(f, Func::Sinh | Func::Cosh | Func::Tanh);
    let ic = mul2(var("i"), c.clone());
    let one = n(1);
    // The values of w, and the power of w that is e^{ia} (or e^{a}).
    let (ws, power, how): (Vec<Sym>, i128, &str) = match f {
        Func::Sin => {
            // w² − 2icw − 1 = 0
            let root = csqrt_sym(&sub(one.clone(), powi(c.clone(), 2)))?;
            (
                vec![add2(ic.clone(), root.clone()), sub(ic.clone(), root)],
                1,
                "$\\sin a=\\frac{w-w^{-1}}{2i}$ with $w=e^{ia}$, so $w^2-2icw-1=0$",
            )
        }
        Func::Cos => {
            let root = csqrt_sym(&sub(powi(c.clone(), 2), one.clone()))?;
            (
                vec![add2(c.clone(), root.clone()), sub(c.clone(), root)],
                1,
                "$\\cos a=\\frac{w+w^{-1}}{2}$ with $w=e^{ia}$, so $w^2-2cw+1=0$",
            )
        }
        Func::Tan => (
            vec![div(
                add2(one.clone(), ic.clone()),
                sub(one.clone(), ic.clone()),
            )],
            2,
            "$\\tan a=\\frac{w^2-1}{i(w^2+1)}$ with $w=e^{ia}$, so $w^2=\\frac{1+ic}{1-ic}$",
        ),
        Func::Sinh => {
            let root = csqrt_sym(&add2(powi(c.clone(), 2), one.clone()))?;
            (
                vec![add2(c.clone(), root.clone()), sub(c.clone(), root)],
                1,
                "$\\sinh a=\\frac{w-w^{-1}}{2}$ with $w=e^{a}$, so $w^2-2cw-1=0$",
            )
        }
        Func::Cosh => {
            let root = csqrt_sym(&sub(powi(c.clone(), 2), one.clone()))?;
            (
                vec![add2(c.clone(), root.clone()), sub(c.clone(), root)],
                1,
                "$\\cosh a=\\frac{w+w^{-1}}{2}$ with $w=e^{a}$, so $w^2-2cw+1=0$",
            )
        }
        _ => (
            vec![div(
                add2(one.clone(), c.clone()),
                sub(one.clone(), c.clone()),
            )],
            2,
            "$\\tanh a=\\frac{w^2-1}{w^2+1}$ with $w=e^{a}$, so $w^2=\\frac{1+c}{1-c}$",
        ),
    };
    let mut ws_shown = Vec::new();
    let mut values = Vec::new();
    for w in ws {
        let (wr, wi) = cparts(&w, false).ok_or(())?;
        if wr.is_zero() && wi.is_zero() {
            continue;
        }
        if !(wr.is_constant() && wi.is_constant()) {
            return Err(());
        }
        let w = rect(&wr, &wi);
        if values.iter().any(|x: &Sym| tidy_same(x, &w)) {
            continue;
        }
        ws_shown.push(format!(
            "w{}={}",
            if power == 2 { "^2" } else { "" },
            latex(&w)
        ));
        values.push(w);
    }
    if values.is_empty() {
        st.push("No value of $w$ works", String::new());
        return Ok(());
    }
    st.push(how, ws_shown.join(",\\quad "));
    let a_latex = latex(&a);
    for w in values {
        let (wr, wi) = cparts(&w, false).ok_or(())?;
        let (lr, li) = log_parts(&wr, &wi, true).ok_or(())?;
        let log = rect(&lr, &li);
        // power·(i·a or a) = Log w + 2πik.
        let scale = if hyper {
            n(power)
        } else {
            mul2(n(power), var("i"))
        };
        let inner = nice(&div(log, scale));
        let inner = match cparts(&inner, false) {
            Some((p, q)) => rect(&p, &q),
            None => inner,
        };
        st.push(
            "Take logarithms (any multiple of $2\\pi i$ can be added) and solve for the inside",
            format!("{a_latex}={}", latex(&inner)),
        );
        peel(a.clone(), inner, v, st, out, depth + 1)?;
    }
    Ok(())
}

/// √c as a complex expression.
fn csqrt_sym(c: &Sym) -> Result<Sym, ()> {
    let (p, q) = number_parts(&nice(c)).ok_or(())?;
    let (a, b) = complex_sqrt(&p, &q);
    Ok(rect(&a, &b))
}

/// A polynomial in e^v: e^{2v} − 3e^{v} + 2 = 0.
fn in_exponential(f: &Sym, v: &str, st: &mut Steps) -> Option<Result<Roots, String>> {
    let ev = exp(var(v));
    let w = "w_{e}";
    let g = expand(&replace_power(f, &ev, &var(w)));
    if g.has(v) {
        return None;
    }
    let c = poly::coeffs(&g, w)?;
    if c.len() < 3 || !c.iter().all(|x| x.names().is_empty()) {
        return None;
    }
    st.push(
        format!("A polynomial in $w=e^{{{}}}$", name(v)),
        format!("{}=0", latex(&nice(&poly::build(&c, "w")))),
    );
    let ws = match polynomial(&c, "w", st) {
        Ok(Roots::Exact(ws)) => ws,
        Ok(_) => return None,
        Err(e) => return Some(Err(e)),
    };
    let mut out = Vec::new();
    for w in ws {
        if peel(ev.clone(), w, v, st, &mut out, 0).is_err() {
            return None;
        }
    }
    Some(Ok(Roots::Exact(out)))
}

/// Newton's method from a grid of starting points, when nothing exact
/// works.
fn numeric(f: &Sym, v: &str, st: &mut Steps) -> Result<Roots, String> {
    let df = super::diff::derivative(f, v);
    let at = |s: &Sym, z: C| ceval(s, &|name| (name == v).then_some(z));
    let mut found: Vec<C> = Vec::new();
    for a in -4..=4 {
        for b in -4..=4 {
            let mut z = C::new(a as f64 * 1.3 + 0.1, b as f64 * 1.3 + 0.05);
            for _ in 0..80 {
                let fz = at(f, z);
                let d = at(&df, z);
                if !fz.finite() || !d.finite() || d.abs() < 1e-300 {
                    break;
                }
                let step = fz.div(d);
                z = z.sub(step);
                if step.abs() < 1e-14 * (1.0 + z.abs()) {
                    break;
                }
            }
            let fz = at(f, z);
            if z.finite()
                && fz.finite()
                && fz.abs() < 1e-9
                && z.abs() < 50.0
                && !found.iter().any(|g| g.sub(z).abs() < 1e-6)
            {
                found.push(z);
            }
        }
    }
    found.sort_by(|a, b| {
        a.abs()
            .total_cmp(&b.abs())
            .then(a.arg().total_cmp(&b.arg()))
    });
    st.push(
        format!(
            "No exact method fits, so use Newton's method ${0}\\to {0}-\\frac{{f({0})}}{{f'({0})}}$ from a grid of starting points in the plane",
            name(v)
        ),
        String::new(),
    );
    Ok(Roots::Numeric(found))
}

// ---- Equations with Re, Im, conjugates and moduli ---------------------------

/// Writes v = x + iy, splits the equation into real and imaginary parts
/// and solves the two real equations.
fn by_parts(l: &Expr, r: &Expr, v: &str, defs: &Defs, st: &mut Steps) -> Done {
    let mut used = expr_names(l);
    used.extend(expr_names(r));
    let (xn, yn) = part_names(v, &used);
    let with = split_expr(&xn, &yn);
    let (xs, ys, vs) = (name(&xn), name(&yn), name(v));
    st.push(
        format!("Write ${vs}={xs}+i{ys}$ with ${xs}$ and ${ys}$ real"),
        format!("\\overline{{{vs}}}={xs}-i{ys},\\quad |{vs}|=\\sqrt{{{xs}^2+{ys}^2}}"),
    );
    super::convert::take_notes();
    let ls = to_sym(&replace_var(l, v, &with), defs)?;
    let rs = to_sym(&replace_var(r, v, &with), defs)?;
    super::convert::take_notes();
    let d = sub(ls, rs);
    let (p, q) =
        cparts(&d, false).ok_or("Solve can't split this equation into real and imaginary parts")?;
    let (p, q) = (nice(&p), nice(&q));
    st.push(
        "The real parts and the imaginary parts must each agree",
        format!("{}=0,\\quad {}=0", latex(&p), latex(&q)),
    );
    let points = real_system(&p, &q, &xn, &yn, st)?;
    match points {
        System::Points(list) => {
            let mut kept = Vec::new();
            for (a, b) in list {
                let z = rect(&a, &b);
                if !kept.iter().any(|k| tidy_same(k, &z)) {
                    kept.push(z);
                }
            }
            if kept.is_empty() {
                return Ok((format!("\\text{{no complex }}{vs}\\text{{ works}}"), None));
            }
            let shown: Vec<String> = kept
                .iter()
                .map(|s| match number_parts(s) {
                    Some((a, b)) => format!("{vs}={}", show_number(&a, &b)),
                    None => format!("{vs}={}", latex(s)),
                })
                .collect();
            let answer = (kept.len() == 1).then(|| format!("{vs}={}", latex(&kept[0])));
            Ok((shown.join("\\quad\\text{or}\\quad "), answer))
        }
        System::Curve(eq) => Ok((
            format!("\\text{{every }}{vs}={xs}+i{ys}\\text{{ with }}{eq}"),
            None,
        )),
        System::Every => Ok((format!("\\text{{every complex }}{vs}"), None)),
    }
}

enum System {
    Points(Vec<(Sym, Sym)>),
    /// The answers make a curve, shown as its equation.
    Curve(String),
    Every,
}

fn identically_zero(s: &Sym, x: &str, y: &str) -> bool {
    if s.is_zero() {
        return true;
    }
    for (a, b) in [(0.37, 1.21), (-1.3, 0.77), (2.2, -0.45), (0.1, 0.2)] {
        let c = ceval(s, &|nm| {
            if nm == x {
                Some(C::real(a))
            } else if nm == y {
                Some(C::real(b))
            } else {
                None
            }
        });
        if !(c.abs() < 1e-9) {
            return false;
        }
    }
    true
}

/// Real solutions of one equation in one letter.
fn real_roots(e: &Sym, v: &str, st: &mut Steps) -> Option<Vec<Sym>> {
    match super::solve::solve(e.clone(), n(0), v, st, 0) {
        super::solve::Outcome::Roots(r) => Some(
            r.into_iter()
                .filter(|s| !s.has("i") && !s.has("k"))
                .collect(),
        ),
        _ => None,
    }
}

/// The factors of a product that hold letters, or the whole thing.
fn cases(e: &Sym) -> Vec<Sym> {
    let common = super::solve::common_factor(e);
    let mut out = Vec::new();
    if !common.is_one() && !common.is_constant() {
        out.push(common.clone());
        out.push(nice(&div(e.clone(), common)));
        return out;
    }
    match e {
        Sym::Mul(xs) => xs.iter().filter(|f| !f.is_constant()).cloned().collect(),
        _ => vec![e.clone()],
    }
}

/// Solves p = 0, q = 0 for real x, y.
fn real_system(p: &Sym, q: &Sym, x: &str, y: &str, st: &mut Steps) -> Result<System, String> {
    let (pz, qz) = (identically_zero(p, x, y), identically_zero(q, x, y));
    let never = |e: &Sym| !e.has(x) && !e.has(y) && !identically_zero(e, x, y);
    if never(p) || never(q) {
        st.push("One equation can never hold", String::new());
        return Ok(System::Points(Vec::new()));
    }
    if pz && qz {
        return Ok(System::Every);
    }
    if pz || qz {
        let e = if pz { q } else { p };
        return Ok(System::Curve(format!("{}=0", latex(e))));
    }
    let mut quiet = Steps::quiet();
    // Factor by factor of one equation, each giving one letter.
    for (a, b) in [(p, q), (q, p)] {
        let mut points = Vec::new();
        let mut ok = true;
        for g in cases(a) {
            let has = (g.has(x), g.has(y));
            let (one, other) = match has {
                (true, false) => (x, y),
                (false, true) => (y, x),
                _ => {
                    ok = false;
                    break;
                }
            };
            let Some(values) = real_roots(&g, one, &mut quiet) else {
                ok = false;
                break;
            };
            for val in values {
                let rest = nice(&b.subs_var(one, &val));
                if identically_zero(&rest, x, y) {
                    return Ok(System::Curve(format!("{}={}", name(one), latex(&val))));
                }
                let Some(others) = real_roots(&rest, other, &mut quiet) else {
                    ok = false;
                    break;
                };
                for o in others {
                    let (xv, yv) = if one == x {
                        (val.clone(), o)
                    } else {
                        (o, val.clone())
                    };
                    points.push((nice(&xv), nice(&yv)));
                }
            }
        }
        if ok {
            st.push(
                format!(
                    "Solve the two real equations for ${}$ and ${}$",
                    name(x),
                    name(y)
                ),
                points
                    .iter()
                    .map(|(a, b)| format!("({},{})", latex(a), latex(b)))
                    .collect::<Vec<_>>()
                    .join(",\\quad "),
            );
            return Ok(System::Points(points));
        }
    }
    // Both linear: Cramer's rule.
    let lin = |e: &Sym| -> Option<(Sym, Sym, Sym)> {
        let e = expand(e);
        let cx = poly::coeffs(&e, x)?;
        if cx.len() > 2 {
            return None;
        }
        let rest = cx[0].clone();
        let ax = cx.get(1).cloned().unwrap_or(n(0));
        let cy = poly::coeffs(&rest, y)?;
        if cy.len() > 2 || ax.has(y) {
            return None;
        }
        Some((ax, cy.get(1).cloned().unwrap_or(n(0)), cy[0].clone()))
    };
    if let (Some((a, b, c)), Some((d, e, f))) = (lin(p), lin(q)) {
        let det = nice(&sub(mul2(a.clone(), e.clone()), mul2(b.clone(), d.clone())));
        if !det.is_zero() {
            let xv = nice(&div(
                sub(mul2(b.clone(), f.clone()), mul2(e, c.clone())),
                det.clone(),
            ));
            let yv = nice(&div(sub(mul2(d, c), mul2(a, f)), det));
            st.push(
                "Both are linear: solve them together",
                format!(
                    "{}={},\\quad {}={}",
                    name(x),
                    latex(&xv),
                    name(y),
                    latex(&yv)
                ),
            );
            return Ok(System::Points(vec![(xv, yv)]));
        }
    }
    // One letter from one equation, put into the other.
    for (a, b) in [(p, q), (q, p)] {
        for (one, other) in [(y, x), (x, y)] {
            if super::solve::occurrences(a, one) != 1 {
                continue;
            }
            let Some(values) = real_roots(a, one, &mut quiet) else {
                continue;
            };
            let mut points = Vec::new();
            for val in values {
                let rest = nice(&b.subs_var(one, &val));
                let Some(others) = real_roots(&rest, other, &mut quiet) else {
                    continue;
                };
                for o in others {
                    let back = nice(&val.subs_var(other, &o));
                    let (xv, yv) = if one == x { (back, o) } else { (o, back) };
                    points.push((nice(&xv), nice(&yv)));
                }
            }
            if !points.is_empty() {
                st.push(
                    format!("Solve one for ${}$ and put it into the other", name(one)),
                    points
                        .iter()
                        .map(|(a, b)| format!("({},{})", latex(a), latex(b)))
                        .collect::<Vec<_>>()
                        .join(",\\quad "),
                );
                return Ok(System::Points(points));
            }
        }
    }
    Err("Solve couldn't solve the real and imaginary parts together".into())
}

// ---- Laurent series ------------------------------------------------------

/// Σ c[j] t^{lo + j}, known up to (not including) t^{lo + c.len()}.
#[derive(Clone, Debug)]
struct Ser {
    lo: i64,
    c: Vec<Sym>,
}

const T: &str = "t_{L}";

impl Ser {
    fn hi(&self) -> i64 {
        self.lo + self.c.len() as i64
    }
    fn at(&self, e: i64) -> Sym {
        if e < self.lo || e >= self.hi() {
            return n(0);
        }
        self.c[(e - self.lo) as usize].clone()
    }
    fn constant(s: Sym, hi: i64) -> Ser {
        let len = hi.max(0) as usize;
        let mut c = vec![n(0); len];
        if len > 0 {
            c[0] = s;
        }
        Ser { lo: 0, c }
    }
    /// Drops leading zero terms.
    fn normalize(mut self) -> Ser {
        while !self.c.is_empty() && is_zero_c(&self.c[0]) {
            self.c.remove(0);
            self.lo += 1;
        }
        self
    }
    fn truncate(mut self, hi: i64) -> Ser {
        if self.hi() > hi {
            let keep = (hi - self.lo).max(0) as usize;
            self.c.truncate(keep);
        }
        self
    }
}

fn is_zero_c(s: &Sym) -> bool {
    if s.is_zero() {
        return true;
    }
    if !s.names().iter().all(|n| is_constant_name(n)) {
        return false;
    }
    let c = value_of(s);
    c.finite() && c.abs() < 1e-13
}

fn ser_add(a: &Ser, b: &Ser) -> Ser {
    let lo = a.lo.min(b.lo);
    let hi = a.hi().min(b.hi());
    let c = (lo..hi).map(|e| nice(&add2(a.at(e), b.at(e)))).collect();
    Ser { lo, c }
}

fn ser_mul(a: &Ser, b: &Ser, hi: i64) -> Ser {
    let lo = a.lo + b.lo;
    let hi = hi.min(a.hi() + b.lo).min(b.hi() + a.lo);
    let mut c = Vec::new();
    for e in lo..hi {
        let mut terms = Vec::new();
        for i in a.lo..a.hi() {
            let j = e - i;
            if j < b.lo || j >= b.hi() {
                continue;
            }
            let (x, y) = (a.at(i), b.at(j));
            if x.is_zero() || y.is_zero() {
                continue;
            }
            terms.push(mul2(x, y));
        }
        c.push(nice(&add(terms)));
    }
    Ser { lo, c }
}

/// 1/a, with a normalized.
fn ser_inv(a: &Ser, hi: i64) -> Option<Ser> {
    let a = a.clone().normalize();
    let c0 = a.c.first()?.clone();
    let lo = -a.lo;
    let count = (hi - lo).max(0).min(a.c.len() as i64) as usize;
    let mut d: Vec<Sym> = Vec::with_capacity(count);
    for k in 0..count {
        if k == 0 {
            d.push(nice(&div(n(1), c0.clone())));
            continue;
        }
        let mut terms = Vec::new();
        for j in 1..=k {
            terms.push(mul2(a.c[j].clone(), d[k - j].clone()));
        }
        d.push(nice(&neg(div(add(terms), c0.clone()))));
    }
    Some(Ser { lo, c: d })
}

/// Σ coef(n) wⁿ for a series w with no constant term.
fn compose(w: &Ser, hi: i64, coef: &dyn Fn(usize) -> Sym) -> Ser {
    let mut total = Ser::constant(coef(0), hi);
    let mut power = Ser::constant(n(1), hi);
    let mut k = 1usize;
    while (k as i64) < hi && k < 40 {
        power = ser_mul(&power, w, hi);
        let a = coef(k);
        if !a.is_zero() {
            let term = Ser {
                lo: power.lo,
                c: power
                    .c
                    .iter()
                    .map(|x| nice(&mul2(a.clone(), x.clone())))
                    .collect(),
            };
            total = ser_add(&total, &term);
        }
        k += 1;
    }
    total.truncate(hi)
}

fn factorial(k: usize) -> Sym {
    let mut f: i128 = 1;
    for j in 2..=k as i128 {
        f = f.saturating_mul(j);
    }
    n(f)
}

/// Splits a series with lo ≥ 0 into its constant term and the rest.
fn split_constant(u: &Ser) -> Option<(Sym, Ser)> {
    if u.lo < 0 {
        return None;
    }
    let u0 = u.at(0);
    let mut rest = u.clone();
    if rest.lo == 0 && !rest.c.is_empty() {
        rest.c[0] = n(0);
    }
    Some((u0, rest.normalize()))
}

/// The series of `s` in T, up to (not including) T^hi.
fn ser(s: &Sym, hi: i64, depth: usize) -> Option<Ser> {
    if depth > 30 || super::out_of_time() {
        return None;
    }
    if !s.has(T) {
        return Some(Ser::constant(s.clone(), hi));
    }
    match s {
        Sym::Var(_) => {
            let len = (hi - 1).max(0) as usize;
            let mut c = vec![n(0); len];
            if len > 0 {
                c[0] = n(1);
            }
            Some(Ser { lo: 1, c })
        }
        Sym::Add(xs) => {
            let mut total: Option<Ser> = None;
            for x in xs {
                let s = ser(x, hi, depth + 1)?;
                total = Some(match total {
                    None => s,
                    Some(t) => ser_add(&t, &s),
                });
            }
            total.map(Ser::normalize)
        }
        Sym::Mul(xs) => {
            // Each factor's leading power, so the others are worked out far
            // enough.
            let first: Vec<Ser> = xs
                .iter()
                .map(|x| ser(x, hi, depth + 1).map(Ser::normalize))
                .collect::<Option<_>>()?;
            let total_lo: i64 = first.iter().map(|s| s.lo).sum();
            let mut acc = Ser::constant(n(1), hi - total_lo + 1);
            for (x, s) in xs.iter().zip(first) {
                let need = hi - (total_lo - s.lo);
                let s = if s.hi() < need {
                    ser(x, need, depth + 1)?.normalize()
                } else {
                    s
                };
                acc = ser_mul(&acc, &s, hi.max(acc.lo + s.lo + 1));
            }
            Some(acc.truncate(hi).normalize())
        }
        Sym::Pow(b, e) if **b == var("e") => {
            let u = ser(e, hi.max(1), depth + 1)?.normalize();
            let (u0, w) = split_constant(&u)?;
            let series = compose(&w, hi, &|k| div(n(1), factorial(k)));
            let scale = nice(&exp(u0));
            Some(
                Ser {
                    lo: series.lo,
                    c: series
                        .c
                        .iter()
                        .map(|x| nice(&mul2(scale.clone(), x.clone())))
                        .collect(),
                }
                .normalize(),
            )
        }
        Sym::Pow(b, e) if !e.has(T) => {
            let q = e.as_q();
            let base = ser(b, hi, depth + 1)?.normalize();
            if let Some(q) = q.filter(|q| q.is_int() && q.n.abs() <= 30) {
                let k = q.n;
                if k == 0 {
                    return Some(Ser::constant(n(1), hi));
                }
                let m = k.unsigned_abs() as i64;
                // Each factor's lowest power is ±base.lo.
                let unit_lo = if k > 0 { base.lo } else { -base.lo };
                let need = hi - (m - 1) * unit_lo;
                let base_need = if k > 0 {
                    need
                } else {
                    // 1/b to T^need needs b to relative order need + b.lo.
                    base.lo + (need + base.lo)
                };
                let base = if base.hi() < base_need {
                    ser(b, base_need, depth + 1)?.normalize()
                } else {
                    base
                };
                let unit = if k > 0 { base } else { ser_inv(&base, need)? };
                let mut acc = unit.clone();
                for _ in 1..m {
                    acc = ser_mul(&acc, &unit, hi);
                }
                return Some(acc.truncate(hi).normalize());
            }
            // A non-whole power: only where the base isn't 0.
            if base.lo != 0 {
                return None;
            }
            let c0 = base.at(0);
            let (_, w) = split_constant(&base)?;
            let w = Ser {
                lo: w.lo,
                c: w.c
                    .iter()
                    .map(|x| nice(&div(x.clone(), c0.clone())))
                    .collect(),
            };
            let a = (**e).clone();
            let series = compose(&w, hi, &|k| {
                // binom(a, k)
                let mut top = vec![];
                for j in 0..k {
                    top.push(sub(a.clone(), n(j as i128)));
                }
                div(mul(top), factorial(k))
            });
            let scale = nice(&pow(c0, a.clone()));
            Some(
                Ser {
                    lo: series.lo,
                    c: series
                        .c
                        .iter()
                        .map(|x| nice(&mul2(scale.clone(), x.clone())))
                        .collect(),
                }
                .normalize(),
            )
        }
        Sym::Pow(b, e) => {
            // b^e = e^{e ln b}.
            ser(
                &exp(mul2((**e).clone(), func(Func::Ln, (**b).clone()))),
                hi,
                depth + 1,
            )
        }
        Sym::Fn(f, a) => {
            let u = ser(a, hi.max(1), depth + 1)?.normalize();
            match f {
                Func::Sin | Func::Cos | Func::Sinh | Func::Cosh => {
                    let (u0, w) = split_constant(&u)?;
                    let hyper = matches!(f, Func::Sinh | Func::Cosh);
                    let sign = |k: usize| {
                        if hyper || (k / 2).is_multiple_of(2) {
                            1
                        } else {
                            -1
                        }
                    };
                    let even = compose(&w, hi, &|k| {
                        if k % 2 == 0 {
                            div(n(sign(k)), factorial(k))
                        } else {
                            n(0)
                        }
                    });
                    let odd = compose(&w, hi, &|k| {
                        if k % 2 == 1 {
                            div(n(sign(k - 1)), factorial(k))
                        } else {
                            n(0)
                        }
                    });
                    // sin(u0 + w) = sin u0 cos w + cos u0 sin w, and so on.
                    let (p, q) = match f {
                        Func::Sin => (func(Func::Sin, u0.clone()), func(Func::Cos, u0)),
                        Func::Cos => (func(Func::Cos, u0.clone()), neg(func(Func::Sin, u0))),
                        Func::Sinh => (func(Func::Sinh, u0.clone()), func(Func::Cosh, u0)),
                        _ => (func(Func::Cosh, u0.clone()), func(Func::Sinh, u0)),
                    };
                    let scale = |s: &Ser, k: Sym| Ser {
                        lo: s.lo,
                        c: s.c
                            .iter()
                            .map(|x| nice(&mul2(k.clone(), x.clone())))
                            .collect(),
                    };
                    Some(ser_add(&scale(&even, nice(&p)), &scale(&odd, nice(&q))).normalize())
                }
                Func::Tan | Func::Tanh | Func::Cot | Func::Sec | Func::Csc => {
                    let (s_, c_) = if *f == Func::Tanh {
                        (Func::Sinh, Func::Cosh)
                    } else {
                        (Func::Sin, Func::Cos)
                    };
                    let a = (**a).clone();
                    let sin_s = ser(&func(s_, a.clone()), hi + 4, depth + 1)?.normalize();
                    let cos_s = ser(&func(c_, a), hi + 4, depth + 1)?.normalize();
                    let (top, bottom) = match f {
                        Func::Tan | Func::Tanh => (sin_s, cos_s),
                        Func::Cot => (cos_s, sin_s),
                        Func::Sec => (Ser::constant(n(1), hi + 4), cos_s),
                        _ => (Ser::constant(n(1), hi + 4), sin_s),
                    };
                    let inv = ser_inv(&bottom, hi - top.lo)?;
                    Some(ser_mul(&top, &inv, hi).normalize())
                }
                Func::Ln => {
                    if u.lo != 0 {
                        return None;
                    }
                    let c0 = u.at(0);
                    let (_, w) = split_constant(&u)?;
                    let w = Ser {
                        lo: w.lo,
                        c: w.c
                            .iter()
                            .map(|x| nice(&div(x.clone(), c0.clone())))
                            .collect(),
                    };
                    let series = compose(&w, hi, &|k| {
                        if k == 0 {
                            n(0)
                        } else {
                            frac(if k % 2 == 1 { 1 } else { -1 }, k as i128)
                        }
                    });
                    Some(ser_add(&series, &Ser::constant(func(Func::Ln, c0), hi)).normalize())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A Laurent series about a point.
struct Laurent {
    /// Terms by power of (v − a), lowest first, and whether more follow.
    terms: Vec<(i64, Sym)>,
    /// The expansion was found in powers of 1/(v − a): infinitely many
    /// negative powers.
    essential: bool,
    residue: Sym,
    /// The lowest power, when there are finitely many negative ones.
    lowest: Option<i64>,
}

/// f's Laurent series in v about a, through (v − a)^{upto}.
fn laurent(f: &Sym, v: &str, a: &Sym, upto: i64, alone: bool) -> Option<Laurent> {
    let shifted = f.subs_var(v, &add2(a.clone(), var(T)));
    if let Some(s) = ser(&shifted, upto + 1, 0) {
        let s = s.normalize();
        let terms: Vec<(i64, Sym)> = (s.lo..s.hi())
            .map(|e| (e, s.at(e)))
            .filter(|(_, c)| !is_zero_c(c))
            .collect();
        return Some(Laurent {
            residue: s.at(-1),
            lowest: Some(s.lo),
            terms,
            essential: false,
        });
    }
    // e^{1/z} and the like: in powers of s = 1/(v − a), valid on the
    // whole punctured plane when a is the only singular point.
    if !alone {
        return None;
    }
    let inverted = f.subs_var(v, &add2(a.clone(), div(n(1), var(T))));
    let s = ser(&inverted, 7, 0)?.normalize();
    let terms: Vec<(i64, Sym)> = (s.lo..s.hi())
        .map(|e| (-e, s.at(e)))
        .filter(|(_, c)| !is_zero_c(c))
        .collect();
    Some(Laurent {
        residue: s.at(1),
        lowest: None,
        terms,
        essential: true,
    })
}

/// The series as LaTeX in powers of (v − a).
fn laurent_latex(l: &Laurent, v: &str, a: &Sym) -> String {
    let base = nice(&sub(var(v), a.clone()));
    let mut terms = l.terms.clone();
    // Principal part first, most negative power first, unless essential
    // (then the positive powers come first, as there are finitely many).
    if l.essential {
        terms.sort_by_key(|(e, _)| -e);
    } else {
        terms.sort_by_key(|(e, _)| *e);
    }
    let mut out = String::new();
    for (e, c) in &terms {
        let t = term_latex(c, &base, *e);
        if out.is_empty() {
            out = t;
        } else if t.starts_with('-') {
            out.push_str(&t);
        } else {
            out.push('+');
            out.push_str(&t);
        }
    }
    if out.is_empty() {
        out = "0".into();
    }
    format!("{out}+\\cdots")
}

/// c·base^e without multiplying the power out.
fn term_latex(c: &Sym, base: &Sym, e: i64) -> String {
    if e == 0 {
        return latex(c);
    }
    let (c, sign) = if c.is_negative() {
        (nice(&neg(c.clone())), "-")
    } else {
        (c.clone(), "")
    };
    let b = wrap(base);
    let power = match e.abs() {
        1 => latex(base),
        k => format!("{b}^{{{k}}}"),
    };
    let (top, bottom) = num_den(&c);
    let top_l = if matches!(top, Sym::Add(_)) {
        format!("\\left({}\\right)", latex(&top))
    } else {
        latex(&top)
    };
    if e > 0 {
        let p = if e == 1 { b.clone() } else { power };
        return if bottom.is_one() {
            if top.is_one() {
                format!("{sign}{p}")
            } else {
                format!("{sign}{top_l}{p}")
            }
        } else if top.is_one() {
            format!("{sign}\\frac{{{p}}}{{{}}}", latex(&bottom))
        } else {
            format!("{sign}\\frac{{{top_l}{p}}}{{{}}}", latex(&bottom))
        };
    }
    let below = if bottom.is_one() {
        power
    } else {
        format!("{}{}", latex(&bottom), if e == -1 { b } else { power })
    };
    format!("{sign}\\frac{{{}}}{{{below}}}", latex(&top))
}

// ---- Singular points ---------------------------------------------------------

enum Singular {
    Points(Vec<Sym>),
    /// Infinitely many: the general solutions in k.
    Infinite(Vec<Sym>),
}

/// Where f(v) isn't defined: the zeros of what it divides by.
fn singular_points(f: &Sym, v: &str) -> Result<Singular, String> {
    let mut bases: Vec<Sym> = Vec::new();
    let mut branch = false;
    walk(f, &mut |s| match s {
        Sym::Pow(b, e) if b.has(v) && **b != var("e") => match e.as_q() {
            Some(q) if q.is_int() && q.n < 0 => {
                if !bases.contains(b) {
                    bases.push((**b).clone());
                }
            }
            Some(q) if q.is_int() => {}
            _ => branch = true,
        },
        Sym::Fn(Func::Ln | Func::Log, a) if a.has(v) => branch = true,
        Sym::Fn(Func::Tan | Func::Sec, a) if a.has(v) => {
            bases.push(func(Func::Cos, (**a).clone()));
        }
        Sym::Fn(Func::Cot | Func::Csc, a) if a.has(v) => {
            bases.push(func(Func::Sin, (**a).clone()));
        }
        Sym::Fn(Func::Tanh, a) if a.has(v) => {
            bases.push(func(Func::Cosh, (**a).clone()));
        }
        _ => {}
    });
    if branch {
        return Err("This has a logarithm or a fractional power of the variable: it has a branch cut, not isolated singular points".into());
    }
    let mut points: Vec<Sym> = Vec::new();
    let mut general: Vec<Sym> = Vec::new();
    let mut quiet = Steps::quiet();
    for b in bases {
        match solve_for(&b, v, &mut quiet)? {
            Roots::Exact(list) => {
                for p in list {
                    let target = if p.has("k") {
                        &mut general
                    } else {
                        &mut points
                    };
                    if !target.iter().any(|q| tidy_same(q, &p)) {
                        target.push(p);
                    }
                }
            }
            Roots::Numeric(list) => {
                for c in list {
                    let p = rect(&num_f64(round(c.re)), &num_f64(round(c.im)));
                    if !points.iter().any(|q| tidy_same(q, &p)) {
                        points.push(p);
                    }
                }
            }
            Roots::Every => return Err("This is undefined everywhere".into()),
        }
    }
    points.sort_by(|a, b| {
        let (x, y) = (value_of(a), value_of(b));
        x.abs()
            .total_cmp(&y.abs())
            .then(x.arg().total_cmp(&y.arg()))
    });
    if !general.is_empty() {
        return Ok(Singular::Infinite(general));
    }
    Ok(Singular::Points(points))
}

fn walk(s: &Sym, f: &mut dyn FnMut(&Sym)) {
    f(s);
    match s {
        Sym::Add(xs) | Sym::Mul(xs) => xs.iter().for_each(|x| walk(x, f)),
        Sym::Pow(a, b) => {
            walk(a, f);
            walk(b, f);
        }
        Sym::Fn(_, a) => walk(a, f),
        _ => {}
    }
}

/// The singular points of a general family (in k) within distance `reach`
/// of the origin.
fn enumerate(general: &[Sym], reach: f64) -> Vec<Sym> {
    let mut out: Vec<Sym> = Vec::new();
    for g in general {
        for k in -60..=60 {
            let p = nice(&g.subs_var("k", &n(k)));
            if value_of(&p).abs() <= reach && !out.iter().any(|q| tidy_same(q, &p)) {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| {
        let (x, y) = (value_of(a), value_of(b));
        x.abs()
            .total_cmp(&y.abs())
            .then(x.arg().total_cmp(&y.arg()))
    });
    out
}

/// The residue of f at a, with the working.
fn residue_at(f: &Sym, v: &str, a: &Sym, alone: bool, st: &mut Steps) -> Result<Sym, String> {
    let x = name(v);
    let at = latex(a);
    let gap = latex(&nice(&sub(var(v), a.clone())));
    let gap_p = if a.is_zero() {
        gap.clone()
    } else {
        format!("({gap})")
    };
    let l = laurent(f, v, a, 0, alone).ok_or_else(|| {
        format!("Solve can't expand this about ${x}={at}$, so it can't find the residue there")
    })?;
    let res = match number_parts(&l.residue) {
        Some((p, q)) => rect(&p, &q),
        None => nice(&l.residue),
    };
    let shown = latex(&res);
    match (l.essential, l.lowest) {
        (true, _) => st.push(
            format!("${x}={at}$ is an essential singularity: the residue is the coefficient of $\\frac{{1}}{{{}}}$ in the Laurent series", latex(&nice(&sub(var(v), a.clone())))),
            format!("\\operatorname{{Res}}_{{{x}={at}}}={shown}"),
        ),
        (false, Some(lo)) if lo >= 0 => st.push(
            format!("${x}={at}$ is a removable singularity, so the residue is $0$"),
            format!("\\operatorname{{Res}}_{{{x}={at}}}=0"),
        ),
        (false, Some(-1)) => {
            // A simple pole: lim (z − a) f(z), or P(a)/Q'(a).
            let (top, bottom) = num_den(f);
            let formula = if bottom.has(v) && !top.is_zero() {
                let dq = super::diff::derivative(&bottom, v);
                let pa = nice(&top.subs_var(v, a));
                let dqa = nice(&dq.subs_var(v, a));
                if is_zero_c(&dqa) {
                    String::new()
                } else {
                    format!(
                        "=\\frac{{P({at})}}{{Q'({at})}}=\\frac{{{}}}{{{}}}",
                        latex(&pa),
                        latex(&dqa)
                    )
                }
            } else {
                String::new()
            };
            st.push(
                format!("${x}={at}$ is a simple pole: $\\operatorname{{Res}}=\\lim_{{{x}\\to {at}}}{gap_p}f({x})$, which for $f=\\frac{{P}}{{Q}}$ is $\\frac{{P(a)}}{{Q'(a)}}$"),
                format!("\\operatorname{{Res}}_{{{x}={at}}}{formula}={shown}"),
            );
        }
        (false, Some(lo)) => {
            let m = -lo;
            st.push(
                format!(
                    "${x}={at}$ is a pole of order ${m}$: $\\operatorname{{Res}}=\\frac{{1}}{{({m}-1)!}}\\lim_{{{x}\\to {at}}}\\frac{{d^{{{}}}}}{{d{x}^{{{}}}}}\\left[{gap_p}^{{{m}}}f({x})\\right]$, the coefficient of $\\frac{{1}}{{{gap}}}$",
                    m - 1,
                    m - 1
                ),
                format!("\\operatorname{{Res}}_{{{x}={at}}}={shown}"),
            );
        }
        _ => {}
    }
    Ok(res)
}

// ---- Functions of z ------------------------------------------------------------

fn function_ops(e: &Expr, v: &str, source: &str, defs: &Defs, op: Option<&str>) -> Option<Report> {
    let x = name(v);
    let parts_only = takes_parts(source);
    let body = if parts_only {
        None
    } else {
        to_sym(e, defs).ok()
    };
    let singular = body.as_ref().map(|b| singular_points(b, v));
    let mut ops = Vec::new();
    let mut points: Vec<Sym> = Vec::new();
    if let Some(Ok(sing)) = &singular {
        points = match sing {
            Singular::Points(p) => p.clone(),
            Singular::Infinite(g) => enumerate(g, 7.0),
        };
        if !points.is_empty() {
            ops.push(choice("residues", "Residues"));
        }
        for (k, p) in points.iter().enumerate().take(6) {
            ops.push(choice(
                &format!("laurent:{k}"),
                &format!("Laurent series at ${x}={}$", latex(p)),
            ));
        }
        if points.is_empty() {
            ops.push(choice("laurent:0", &format!("Taylor series at ${x}=0$")));
        }
    }
    if !parts_only {
        // Roots first when there's nothing singular to look at.
        let at = if points.is_empty() { 0 } else { ops.len() };
        ops.insert(at, choice("croots", "Roots in ℂ"));
    }
    ops.push(choice("cr", "Cauchy–Riemann"));
    let default = ops[0].op.clone();
    let chosen = match op {
        None => default,
        Some(o) if ops.iter().any(|c| c.op == o) => o.to_owned(),
        // Simplify, differentiate and the rest are Solve's usual work.
        Some(_) => return None,
    };
    // The usual choices after these, without real roots.
    if let Ok(form) = super::read(source, defs) {
        for c in super::choices(&form) {
            if !c.op.starts_with("roots") && !ops.iter().any(|o| o.op == c.op) {
                ops.push(c);
            }
        }
    }
    let mut st = Steps::new();
    let done = match chosen.as_str() {
        "cr" => cauchy_riemann(e, v, defs, &mut st),
        "croots" => {
            let f = body.clone()?;
            st.push(
                format!("Find where it is zero, with ${x}$ complex"),
                format!("{}=0", latex(&f)),
            );
            solve_for(&f, v, &mut st).and_then(|r| finish_roots(&f, v, r, &mut st))
        }
        "residues" => {
            let f = body.clone()?;
            residues(&f, v, singular?.ok()?, &mut st)
        }
        o => {
            let f = body.clone()?;
            let k: usize = o.strip_prefix("laurent:")?.parse().ok()?;
            let a = points.get(k).cloned().unwrap_or(n(0));
            laurent_op(&f, v, &a, &points, &mut st)
        }
    };
    Some(report(done, &chosen, ops, st))
}

/// Res_{z=a} f(z), typed.
fn residue_row(rest: &str, defs: &Defs, st: &mut Steps) -> Done {
    let (sub_text, body) = group(rest).ok_or("Put the point under Res, like Res_{z=i}")?;
    let (v, a) = sub_text
        .split_once('=')
        .ok_or("Put the point under Res, like Res_{z=i}")?;
    let v = v.trim().trim_start_matches('\\').to_owned();
    let a = match crate::parse(a.trim()) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs)?,
        _ => return Err("Solve can't read the point under Res".into()),
    };
    let f = match crate::parse(body.trim()) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs)?,
        _ => return Err("Solve can't read the function after Res".into()),
    };
    let alone = matches!(singular_points(&f, &v), Ok(Singular::Points(ref p)) if p.len() <= 1);
    let r = residue_at(&f, &v, &nice(&a), alone, st)?;
    Ok((
        match number_parts(&r) {
            Some((p, q)) => show_number(&p, &q),
            None => latex(&r),
        },
        None,
    ))
}

fn residues(f: &Sym, v: &str, sing: Singular, st: &mut Steps) -> Done {
    let x = name(v);
    let (points, infinite) = match sing {
        Singular::Points(p) => (p, None),
        Singular::Infinite(g) => (enumerate(&g, 7.0), Some(g)),
    };
    st.push(
        format!(
            "Find the singular points: where ${}$ is undefined",
            latex(f)
        ),
        match &infinite {
            Some(g) => format!(
                "{x}={},\\ k\\in\\mathbb{{Z}}",
                g.iter().map(latex).collect::<Vec<_>>().join(",\\ ")
            ),
            None => points
                .iter()
                .map(|p| format!("{x}={}", latex(p)))
                .collect::<Vec<_>>()
                .join(",\\quad "),
        },
    );
    if points.is_empty() {
        return Ok((
            "\\text{no singular points, so no residues}".to_string(),
            None,
        ));
    }
    let alone = points.len() == 1 && infinite.is_none();
    let mut shown = Vec::new();
    for p in points.iter().take(8) {
        let r = residue_at(f, v, p, alone, st)?;
        shown.push(format!(
            "\\operatorname{{Res}}_{{{x}={}}}={}",
            latex(p),
            match number_parts(&r) {
                Some((a, b)) => show_number(&a, &b),
                None => latex(&r),
            }
        ));
    }
    let mut result = shown.join(",\\quad ");
    if infinite.is_some() {
        result.push_str("\\quad\\text{(the singular points nearest }0\\text{)}");
    }
    Ok((result, None))
}

fn laurent_op(f: &Sym, v: &str, a: &Sym, points: &[Sym], st: &mut Steps) -> Done {
    let x = name(v);
    let at = latex(a);
    let alone = points.len() <= 1;
    let l = laurent(f, v, a, 3, alone)
        .ok_or_else(|| format!("Solve can't expand this about ${x}={at}$"))?;
    if a.is_zero() {
        st.push(
            format!("Expand each part in powers of ${x}$, using the series of $e^{{u}}$, $\\sin u$, $\\cos u$, $\\ln(1+u)$ and $\\frac{{1}}{{1-u}}$"),
            String::new(),
        );
    } else {
        st.push(
            format!(
                "Put ${x}={at}+t$ and expand each part in powers of $t={}$",
                latex(&nice(&sub(var(v), a.clone())))
            ),
            String::new(),
        );
    }
    let regular = !points.iter().any(|p| tidy_same(p, a));
    let mut series = laurent_latex(&l, v, a);
    // A polynomial's series ends.
    if poly::coeffs(f, v).is_some() {
        series = series.trim_end_matches("+\\cdots").to_owned();
    }
    // Where the series holds: out to the nearest other singular point.
    let others: Vec<f64> = points
        .iter()
        .filter(|p| !tidy_same(p, a))
        .map(|p| value_of(&sub(p.clone(), a.clone())).abs())
        .collect();
    let gap = latex(&nice(&sub(var(v), a.clone())));
    let region = match others
        .iter()
        .cloned()
        .fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.min(d))))
    {
        Some(r) => {
            let exact = points
                .iter()
                .filter(|p| !tidy_same(p, a))
                .map(|p| modulus_of(&sub(p.clone(), a.clone())))
                .find(|m| (m.value() - r).abs() < 1e-9)
                .map(|m| latex(&m))
                .unwrap_or_else(|| crate::format::value_latex(r));
            if regular {
                format!("\\left|{gap}\\right|<{exact}")
            } else {
                format!("0<\\left|{gap}\\right|<{exact}")
            }
        }
        None if regular => "\\text{every }".to_owned() + &x,
        None => format!("0<\\left|{gap}\\right|"),
    };
    let kind = match (l.essential, l.lowest) {
        (true, _) => "an essential singularity (infinitely many negative powers)".to_owned(),
        (false, Some(lo)) if lo >= 0 => {
            if points.iter().any(|p| tidy_same(p, a)) {
                "a removable singularity (no negative powers)".to_owned()
            } else {
                "a regular point: this is the Taylor series".to_owned()
            }
        }
        (false, Some(-1)) => "a simple pole".to_owned(),
        (false, Some(lo)) => format!("a pole of order {}", -lo),
        _ => String::new(),
    };
    st.push(
        format!("Valid for ${region}$; ${x}={at}$ is {kind}"),
        format!("f({x})={series}"),
    );
    let res = match number_parts(&l.residue) {
        Some((p, q)) => rect(&p, &q),
        None => nice(&l.residue),
    };
    st.push(
        format!("The residue is the coefficient of $\\frac{{1}}{{{gap}}}$"),
        format!("\\operatorname{{Res}}_{{{x}={at}}}={}", latex(&res)),
    );
    Ok((
        format!("f({x})={series}\\quad\\left({region}\\right)"),
        None,
    ))
}

fn modulus_of(s: &Sym) -> Sym {
    match number_parts(s) {
        Some((a, b)) => modulus(&a, &b),
        None => nice(&func(Func::Abs, s.clone())),
    }
}

// ---- Cauchy–Riemann --------------------------------------------------------

fn cauchy_riemann(e: &Expr, v: &str, defs: &Defs, st: &mut Steps) -> Done {
    let used = expr_names(e);
    let (xn, yn) = part_names(v, &used);
    let (un, wn) = if xn == "u" { ("P", "Q") } else { ("u", "v") };
    let (xs, ys, vs) = (name(&xn), name(&yn), name(v));
    super::convert::take_notes();
    let s = to_sym(&replace_var(e, v, &split_expr(&xn, &yn)), defs)?;
    super::convert::take_notes();
    let (u, w) =
        cparts(&s, false).ok_or("Solve can't split this function into real and imaginary parts")?;
    st.push(
        format!("Write ${vs}={xs}+i{ys}$ and split $f$ into ${un}+i{wn}$"),
        format!("{un}={},\\quad {wn}={}", latex(&u), latex(&w)),
    );
    let d = |s: &Sym, x: &str| nice(&super::diff::derivative(s, x));
    let (ux, uy, wx, wy) = (d(&u, &xn), d(&u, &yn), d(&w, &xn), d(&w, &yn));
    st.push(
        "The partial derivatives",
        format!(
            "{un}_{{{xs}}}={},\\ {un}_{{{ys}}}={},\\ {wn}_{{{xs}}}={},\\ {wn}_{{{ys}}}={}",
            latex(&ux),
            latex(&uy),
            latex(&wx),
            latex(&wy)
        ),
    );
    let e1 = nice(&sub(ux.clone(), wy.clone()));
    let e2 = nice(&add2(uy.clone(), wx.clone()));
    st.push(
        format!("The Cauchy–Riemann equations ${un}_{{{xs}}}={wn}_{{{ys}}}$ and ${un}_{{{ys}}}=-{wn}_{{{xs}}}$"),
        format!(
            "{}={},\\quad {}={}",
            latex(&ux),
            latex(&wy),
            latex(&uy),
            latex(&nice(&neg(wx.clone())))
        ),
    );
    if identically_zero(&e1, &xn, &yn) && identically_zero(&e2, &xn, &yn) {
        let fd = to_sym(e, defs)
            .ok()
            .map(|b| nice(&super::diff::derivative(&b, v)));
        let via_parts = rect(&ux, &wx);
        st.push(
            format!("They hold everywhere the partials are continuous, so $f$ is analytic there, with $f'={un}_{{{xs}}}+i{wn}_{{{xs}}}$"),
            format!("f'={}", latex(&via_parts)),
        );
        let result = match fd {
            Some(fd) if !takes_parts_sym(&fd) => format!(
                "\\text{{analytic: the Cauchy–Riemann equations hold, }}f'({vs})={}",
                latex(&fd)
            ),
            _ => format!(
                "\\text{{analytic: the Cauchy–Riemann equations hold, }}f'={}",
                latex(&via_parts)
            ),
        };
        return Ok((result, None));
    }
    let mut quiet = Steps::new();
    let solved = real_system(&e1, &e2, &xn, &yn, &mut quiet);
    for s in quiet.into_steps() {
        st.push(s.note, s.latex);
    }
    let result = match solved {
        Ok(System::Points(p)) if p.is_empty() => {
            "\\text{the equations never both hold: complex-differentiable nowhere, so analytic nowhere}".to_owned()
        }
        Ok(System::Points(p)) => {
            let pts: Vec<String> = p
                .iter()
                .map(|(a, b)| format!("{vs}={}", rect_latex(a, b)))
                .collect();
            format!(
                "\\text{{complex-differentiable only at }}{}\\text{{, so analytic nowhere (no open set)}}",
                pts.join(",\\ ")
            )
        }
        Ok(System::Curve(eq)) => format!(
            "\\text{{complex-differentiable only where }}{eq}\\text{{, so analytic nowhere (a curve holds no open set)}}"
        ),
        Ok(System::Every) => "\\text{analytic}".to_owned(),
        Err(_) => format!(
            "\\text{{complex-differentiable only where }}{}=0\\text{{ and }}{}=0",
            latex(&e1),
            latex(&e2)
        ),
    };
    Ok((result, None))
}

fn takes_parts_sym(s: &Sym) -> bool {
    let mut found = false;
    walk(s, &mut |t| found |= matches!(t, Sym::Fn(Func::Abs, _)));
    found
}

// ---- Contour integrals ---------------------------------------------------------

/// A path z(t) for t from t0 to t1.
struct Path {
    z: Sym,
    t0: Sym,
    t1: Sym,
    /// Centre and radius, for a circle.
    circle: Option<(Sym, Sym)>,
    shown: String,
}

const TP: &str = "t";

/// `\int_{C}` with C a curve on another row.
fn contour_named<'a>(source: &str, others: &'a [String]) -> Option<&'a String> {
    let rest = source.trim().strip_prefix("\\int_")?;
    let (sub, _) = group(rest)?;
    let name = sub.trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    others.iter().find(|o| curve_row(o, name).is_some())
}

/// The body of a `C(t) = …` row and its restriction, if `row` is one.
fn curve_row<'a>(row: &'a str, name: &str) -> Option<(&'a str, Option<&'a str>)> {
    let t = row.trim();
    let rest = t
        .strip_prefix(&format!("{name}\\left(t\\right)="))
        .or_else(|| t.strip_prefix(&format!("{name}(t)=")))?;
    for (open, close) in [("\\left\\{", "\\right\\}"), ("\\{", "\\}")] {
        if let Some(body) = rest.strip_suffix(close) {
            if let Some(at) = body.rfind(open) {
                return Some((&body[..at], Some(&body[at + open.len()..])));
            }
        }
    }
    Some((rest, None))
}

/// A braced group or single character at the start: (inside, rest).
fn group(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if let Some(body) = s.strip_prefix('{') {
        let mut depth = 1;
        for (i, ch) in body.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((body[..i].to_owned(), &body[i + 1..]));
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    let ch = s.chars().next()?;
    Some((ch.to_string(), &s[ch.len_utf8()..]))
}

/// `a\le t\le b`.
fn t_range(text: &str, defs: &Defs) -> Option<(Sym, Sym)> {
    let t = text
        .replace("\\leq", "\\le")
        .replace("\\lt", "<")
        .replace('<', "\\le");
    let parts: Vec<&str> = t.split("\\le").collect();
    let [a, mid, b] = parts.as_slice() else {
        return None;
    };
    if mid.trim() != "t" {
        return None;
    }
    let read = |s: &str| match crate::parse(s.trim()) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs).ok(),
        _ => None,
    };
    Some((read(a)?, read(b)?))
}

fn contour(source: &str, others: &[String], defs: &Defs) -> (Done, Steps) {
    let mut st = Steps::new();
    let done = contour_inner(source, others, defs, &mut st);
    (done, st)
}

fn contour_inner(source: &str, others: &[String], defs: &Defs, st: &mut Steps) -> Done {
    let t = source.trim();
    let (closed_sign, rest) = if let Some(r) = t.strip_prefix("\\oint") {
        (true, r)
    } else if let Some(r) = t.strip_prefix("\\int") {
        (false, r)
    } else {
        return Err("Write a contour integral as \\oint_{|z|=2} f(z)\\,dz".into());
    };
    let rest = rest
        .trim_start()
        .strip_prefix('_')
        .ok_or("Put the contour under the integral sign, like ∮ with |z|=2 below it")?;
    let (sub_text, mut rest) =
        group(rest).ok_or("The contour under the integral sign isn't finished")?;
    if let Some(r) = rest.trim_start().strip_prefix('^') {
        rest = group(r).ok_or("Unfinished limit")?.1;
    }
    // The body and its d-variable at the end.
    let body_text = rest.trim();
    let (body_text, v) =
        strip_differential(body_text).ok_or("End the integral with dz (or d and the variable)")?;
    let body = match crate::parse(&body_text) {
        Ok(Statement::Expr(e)) => e,
        Ok(_) => return Err("The integral's body should be an expression".into()),
        Err(e) => return Err(e),
    };
    let x = name(&v);
    let path = read_path(&sub_text, &v, others, defs)?;
    let parts_only = takes_parts(&body_text);
    let f = if parts_only {
        None
    } else {
        Some(to_sym(&body, defs)?)
    };
    let z0 = nice(&path.z.subs_var(TP, &path.t0));
    let z1 = nice(&path.z.subs_var(TP, &path.t1));
    let closed = path.circle.is_some() || tidy_same(&z0, &z1);
    if closed_sign && !closed {
        return Err("∮ needs a closed curve: this one doesn't end where it starts".into());
    }
    st.push(format!("The path: {}", path.shown), String::new());
    let numeric = numeric_contour(&body, &v, &path, defs);
    let exact = match (&f, closed) {
        (Some(f), true) => residue_theorem(f, &v, &path, st)?,
        (Some(f), false) => match endpoints(f, &v, &z0, &z1, st) {
            Some(s) => s,
            None => parametrized(&body, &v, &path, defs, st)?,
        },
        (None, _) => parametrized(&body, &v, &path, defs, st)?,
    };
    let (re, im) = number_parts(&exact).ok_or("Solve couldn't simplify the answer to a number")?;
    if let Some(num) = numeric {
        let c = C::new(re.value(), im.value());
        if c.finite() && num.sub(c).abs() > 1e-5 * (1.0 + c.abs()) {
            return Err(format!(
                "Solve's working gave ${}$ but adding up the integral numerically gives about ${}$, so it isn't shown",
                rect_latex(&re, &im),
                approx_latex(&Sym::Real(num.re), &Sym::Real(num.im)).unwrap_or_default()
            ));
        }
        st.push(
            "Checked numerically by adding up $f(z(t))\\,z'(t)$ along the path",
            String::new(),
        );
    }
    let _ = x;
    Ok((show_number(&re, &im), Some(rect_latex(&re, &im))))
}

fn strip_differential(s: &str) -> Option<(String, String)> {
    let s = s.trim_end();
    for prefix in ["\\,d", "\\ d", "\\mathrm{d}", "\\operatorname{d}", "d"] {
        // A single letter or a Greek name after d.
        if let Some(at) = s.rfind(prefix) {
            let tail = s[at + prefix.len()..].trim();
            let letter = if tail.len() == 1 && tail.chars().all(|c| c.is_ascii_alphabetic()) {
                Some(tail.to_owned())
            } else if let Some(g) = tail.strip_prefix('\\') {
                g.chars()
                    .all(|c| c.is_ascii_alphabetic())
                    .then(|| g.to_owned())
            } else {
                None
            };
            if let Some(v) = letter {
                let body = s[..at].trim_end().trim_end_matches("\\cdot").trim_end();
                return Some((body.to_owned(), v));
            }
        }
    }
    None
}

fn read_path(text: &str, v: &str, others: &[String], defs: &Defs) -> Result<Path, String> {
    let x = name(v);
    let t = text.trim();
    // A curve on another row.
    if !t.is_empty() && t.chars().all(|c| c.is_ascii_alphabetic()) && t != v {
        let (body, range) = others
            .iter()
            .find_map(|o| curve_row(o, t))
            .ok_or_else(|| format!("Define the path on another row, like ${t}(t)=2e^{{it}}$"))?;
        let z = match crate::parse(body) {
            Ok(Statement::Expr(e)) => to_sym(&e, defs)?,
            _ => return Err(format!("Solve can't read the path ${t}(t)$")),
        };
        let (t0, t1) = match range.and_then(|r| t_range(r, defs)) {
            Some(r) => r,
            None => (n(0), mul2(n(2), pi())),
        };
        let shown = format!(
            "${t}(t)={}$ for ${}\\le t\\le {}$",
            latex(&z),
            latex(&t0),
            latex(&t1)
        );
        return Ok(Path {
            z,
            t0,
            t1,
            circle: None,
            shown,
        });
    }
    // |z − a| = r.
    let stmt = crate::parse(t).map_err(|_| format!("Solve can't read the contour ${t}$"))?;
    let Statement::Relation(Expr::Call(Builtin::Abs, args), Relation::Eq, r) = stmt else {
        return Err(format!(
            "Write the contour as a circle like $|{x}-1|=2$ or name a curve defined on another row"
        ));
    };
    let inside = to_sym(&args[0], defs)?;
    let centre = nice(&sub(var(v), inside));
    if centre.has(v) {
        return Err("The circle should be |z − a| = r".into());
    }
    let radius = to_sym(&r, defs)?;
    if !radius.is_constant() || radius.value() <= 0.0 {
        return Err("The circle's radius must be a positive number".into());
    }
    let z = nice(&add2(
        centre.clone(),
        mul2(radius.clone(), exp(mul2(var("i"), var(TP)))),
    ));
    let shown = format!(
        "the circle $|{x}-{}|={}$ once anticlockwise: ${x}={}$, $0\\le t\\le 2\\pi$",
        wrap(&centre),
        latex(&radius),
        latex(&z)
    );
    let shown = shown.replace("-0|", "|");
    Ok(Path {
        z,
        t0: n(0),
        t1: mul2(n(2), pi()),
        circle: Some((centre, radius)),
        shown,
    })
}

/// ∮ f by residues: 2πi times the sum of the residues inside.
fn residue_theorem(f: &Sym, v: &str, path: &Path, st: &mut Steps) -> Result<Sym, String> {
    let x = name(v);
    let sing = singular_points(f, v)?;
    let reach = 1.0 + path_reach(path);
    let (points, general) = match sing {
        Singular::Points(p) => (p, false),
        Singular::Infinite(g) => (enumerate(&g, reach), true),
    };
    let mut inside = Vec::new();
    for p in &points {
        let c = value_of(p);
        match winding(path, c) {
            None => {
                return Err(format!(
                    "The path passes through the singular point ${x}={}$, so the integral isn't defined",
                    latex(p)
                ))
            }
            Some(0) => {}
            Some(w) => inside.push((p.clone(), w)),
        }
    }
    let listed = |ps: &[Sym]| {
        ps.iter()
            .map(|p| format!("{x}={}", latex(p)))
            .collect::<Vec<_>>()
            .join(",\\ ")
    };
    st.push(
        if general {
            "Singular points (the ones near the path)"
        } else {
            "Singular points"
        },
        if points.is_empty() {
            "\\text{none}".into()
        } else {
            listed(&points)
        },
    );
    if inside.is_empty() {
        st.push(
            "None is inside the path, so by Cauchy's theorem the integral is $0$",
            "\\oint f\\,dz=0".to_owned(),
        );
        return Ok(n(0));
    }
    let ins: Vec<Sym> = inside.iter().map(|(p, _)| p.clone()).collect();
    st.push("Inside the path", listed(&ins));
    let alone = points.len() == 1 && !general;
    let mut total = Vec::new();
    for (p, w) in &inside {
        let r = residue_at(f, v, p, alone, st)?;
        total.push(mul2(n(*w as i128), r));
    }
    let sum = nice(&add(total));
    let (a, b) = number_parts(&sum).ok_or("Solve couldn't add up the residues")?;
    let sum = rect(&a, &b);
    let value = nice(&mul(vec![n(2), pi(), var("i"), sum.clone()]));
    let (p, q) = number_parts(&value).ok_or("Solve couldn't simplify the answer")?;
    let value = rect(&p, &q);
    st.push(
        "By the residue theorem, $\\oint f\\,dz=2\\pi i\\sum\\operatorname{Res}$ over the singular points inside",
        format!("2\\pi i\\left({}\\right)={}", latex(&sum), latex(&value)),
    );
    Ok(value)
}

fn path_reach(path: &Path) -> f64 {
    let mut m: f64 = 0.0;
    let (t0, t1) = (path.t0.value(), path.t1.value());
    for k in 0..=200 {
        let t = t0 + (t1 - t0) * k as f64 / 200.0;
        let z = ceval(&path.z, &|nm| (nm == TP).then_some(C::real(t)));
        if z.finite() {
            m = m.max(z.abs());
        }
    }
    m
}

/// How many times the path winds round c, or None when it passes through.
fn winding(path: &Path, c: C) -> Option<i64> {
    if let Some((centre, radius)) = &path.circle {
        let d = value_of(centre).sub(c).abs();
        let r = radius.value();
        if (d - r).abs() < 1e-9 * (1.0 + r) {
            return None;
        }
        return Some(if d < r { 1 } else { 0 });
    }
    let (t0, t1) = (path.t0.value(), path.t1.value());
    let steps = 4000;
    let mut total = 0.0;
    let mut prev: Option<f64> = None;
    for k in 0..=steps {
        let t = t0 + (t1 - t0) * k as f64 / steps as f64;
        let z = ceval(&path.z, &|nm| (nm == TP).then_some(C::real(t)));
        let d = z.sub(c);
        if d.abs() < 1e-7 {
            return None;
        }
        let a = d.arg();
        if let Some(p) = prev {
            let mut da = a - p;
            while da > std::f64::consts::PI {
                da -= 2.0 * std::f64::consts::PI;
            }
            while da < -std::f64::consts::PI {
                da += 2.0 * std::f64::consts::PI;
            }
            total += da;
        }
        prev = Some(a);
    }
    Some((total / (2.0 * std::f64::consts::PI)).round() as i64)
}

/// F(z₁) − F(z₀) when f has an antiderivative and no singular points.
fn endpoints(f: &Sym, v: &str, z0: &Sym, z1: &Sym, st: &mut Steps) -> Option<Sym> {
    match singular_points(f, v) {
        Ok(Singular::Points(p)) if p.is_empty() => {}
        _ => return None,
    }
    let mut quiet = Steps::quiet();
    let big_f = super::integrate::antiderivative(f, v, &mut quiet)?;
    let x = name(v);
    let value = nice(&sub(big_f.subs_var(v, z1), big_f.subs_var(v, z0)));
    let (a, b) = number_parts(&value)?;
    st.push(
        format!("$f$ is analytic everywhere, so the integral only depends on the ends: $\\int_C f\\,d{x}=F(\\text{{end}})-F(\\text{{start}})$"),
        format!("F({x})={}", latex(&big_f)),
    );
    st.push(
        "Put in the ends",
        format!(
            "F\\left({}\\right)-F\\left({}\\right)={}",
            latex(z1),
            latex(z0),
            rect_latex(&a, &b)
        ),
    );
    Some(rect(&a, &b))
}

/// ∫ f(z(t)) z'(t) dt, real and imaginary parts integrated in t.
fn parametrized(
    body: &Expr,
    v: &str,
    path: &Path,
    defs: &Defs,
    st: &mut Steps,
) -> Result<Sym, String> {
    let x = name(v);
    let used = expr_names(body);
    let (xn, yn) = part_names(v, &used);
    super::convert::take_notes();
    let split = to_sym(&replace_var(body, v, &split_expr(&xn, &yn)), defs)?;
    super::convert::take_notes();
    let (zr, zi) =
        cparts(&path.z, false).ok_or("Solve can't split the path into real and imaginary parts")?;
    let on_path = split.subs_var(&xn, &zr).subs_var(&yn, &zi);
    let dz = nice(&super::diff::derivative(&path.z, TP));
    let g = nice(&mul2(on_path, dz.clone()));
    let (gr, gi) =
        cparts(&g, false).ok_or("Solve can't split the integrand into real and imaginary parts")?;
    st.push(
        format!(
            "Put ${x}=z(t)$ and $d{x}=z'(t)\\,dt$ with $z'(t)={}$",
            latex(&dz)
        ),
        format!(
            "\\int_{{{}}}^{{{}}}\\left({}\\right)dt",
            latex(&path.t0),
            latex(&path.t1),
            rect_latex(&gr, &gi)
        ),
    );
    let mut quiet = Steps::quiet();
    let mut part = |p: &Sym| -> Option<Sym> {
        if p.is_zero() {
            return Some(n(0));
        }
        let big = super::integrate::antiderivative(p, TP, &mut quiet)?;
        Some(nice(&sub(
            big.subs_var(TP, &path.t1),
            big.subs_var(TP, &path.t0),
        )))
    };
    let (ar, ai) = match (part(&gr), part(&gi)) {
        (Some(a), Some(b)) => (a, b),
        _ => return Err("Solve couldn't integrate this along the path exactly".into()),
    };
    let value = rect(&ar, &ai);
    st.push(
        "Integrate the real and imaginary parts in $t$",
        format!("={}", latex(&value)),
    );
    Ok(value)
}

/// ∫ f(z(t)) z'(t) dt by Simpson's rule, as a check.
fn numeric_contour(body: &Expr, v: &str, path: &Path, defs: &Defs) -> Option<C> {
    let used = expr_names(body);
    let (xn, yn) = part_names(v, &used);
    let split = to_sym(&replace_var(body, v, &split_expr(&xn, &yn)), defs).ok()?;
    super::convert::take_notes();
    let dz = super::diff::derivative(&path.z, TP);
    let (t0, t1) = (path.t0.value(), path.t1.value());
    let steps = 6000;
    let h = (t1 - t0) / steps as f64;
    let mut total = C::real(0.0);
    for k in 0..=steps {
        let t = t0 + h * k as f64;
        let env_t = |nm: &str| (nm == TP).then_some(C::real(t));
        let z = ceval(&path.z, &env_t);
        let d = ceval(&dz, &env_t);
        let fz = ceval(&split, &|nm| {
            if nm == xn {
                Some(C::real(z.re))
            } else if nm == yn {
                Some(C::real(z.im))
            } else {
                None
            }
        });
        let w = if k == 0 || k == steps {
            1.0
        } else if k % 2 == 1 {
            4.0
        } else {
            2.0
        };
        total = total.add(fz.mul(d).scale(w));
    }
    let out = total.scale(h / 3.0);
    out.finite().then_some(out)
}
