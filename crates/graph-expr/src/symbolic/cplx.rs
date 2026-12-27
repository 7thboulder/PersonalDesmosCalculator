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
mod contour;
mod equations;
mod functions;
mod laurent;
mod parts;
mod re_im;
use contour::*;
use equations::*;
use functions::*;
use laurent::*;
pub use parts::cparts;
use parts::modulus;
use parts::*;
use re_im::*;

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
