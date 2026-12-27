//! Fourier transforms worked by rules, each step naming its rule:
//!
//!   F(ω) = 𝓕{f(x)} = ∫ f(x) e^{−iωx} dx over the whole line,
//!   f(x) = 𝓕⁻¹{F(ω)} = (1/2π) ∫ F(ω) e^{iωx} dω,
//!
//! and the cosine and sine transforms on x ≥ 0. Linearity, the table
//! (δ, 1, xⁿ, Gaussians, sech, 1/√|x|), shifts in x and ω, modulation by
//! cos, sin and e^{iax}, multiplying by x, duality, partial fractions in
//! iω for ratios of polynomials, and integration over pieces for
//! polynomial-times-exponential functions (including |x|, sgn x, steps and
//! boxes typed as {…}). Answers keep δ(ω − a) and the unit step u apart
//! from the rest, and are checked numerically when they are ordinary
//! functions.

use super::convert::{to_sym, Defs};
use super::cplx;
use super::diff::derivative;
use super::latex::{latex, name};
use super::poly;
use super::sym::*;
use super::tidy;
use super::{choice, Choice, Report, Steps};
use crate::ast::{Condition, Expr, Relation, Statement};
use crate::builtins::Builtin;
mod checking;
mod hilbert;
mod rational;
mod transform;
use checking::*;
use hilbert::*;
use rational::*;
use transform::*;

/// Which transform an op asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Forward,
    Inverse,
    Cosine,
    Sine,
    InverseCosine,
    InverseSine,
    Hilbert,
}

impl Which {
    fn from_op(op: &str) -> Option<(Which, String)> {
        let (k, v) = op.split_once(':')?;
        let w = match k {
            "fourier" => Which::Forward,
            "ifourier" => Which::Inverse,
            "fcos" => Which::Cosine,
            "fsin" => Which::Sine,
            "ifcos" => Which::InverseCosine,
            "ifsin" => Which::InverseSine,
            "hilbert" => Which::Hilbert,
            _ => return None,
        };
        Some((w, v.to_owned()))
    }
}

pub fn is_fourier_op(op: &str) -> bool {
    Which::from_op(op).is_some()
}

const OMEGA: &str = "omega";

/// The transforms Solve offers for an expression in `v`.
pub fn choices(v: &str) -> Vec<Choice> {
    if v == OMEGA {
        vec![
            choice(&format!("ifourier:{v}"), "Inverse Fourier transform"),
            choice(&format!("ifcos:{v}"), "Inverse Fourier cosine transform"),
            choice(&format!("ifsin:{v}"), "Inverse Fourier sine transform"),
        ]
    } else {
        vec![
            choice(&format!("fourier:{v}"), "Fourier transform"),
            choice(&format!("fcos:{v}"), "Fourier cosine transform"),
            choice(&format!("fsin:{v}"), "Fourier sine transform"),
            choice(&format!("hilbert:{v}"), "Hilbert transform"),
            choice(&format!("mellin:{v}"), "Mellin transform"),
        ]
    }
}

/// Whether Solve's own reading fails on `source` but it has a transform:
/// steps, boxes and δ typed with braces or as u(x), δ(x).
pub fn accepts(source: &str, defs: &Defs) -> Option<String> {
    let e = body_of(source)?;
    let v = transform_var(&e)?;
    lower(&e, &v, defs).ok()?;
    Some(v)
}

/// Runs a Fourier op on the row: None when `op` isn't one.
pub fn run(source: &str, defs: &Defs, op: Option<&str>) -> Option<Report> {
    let (which, v) = Which::from_op(op?)?;
    let mut report = Report {
        op: op.unwrap_or_default().to_owned(),
        ..Default::default()
    };
    let Some(e) = body_of(source) else {
        report.error = Some(
            "Solve can take the Fourier transform of an expression or a function f(x) = …".into(),
        );
        return Some(report);
    };
    let v = if v.is_empty() {
        let inverse = matches!(
            which,
            Which::Inverse | Which::InverseCosine | Which::InverseSine
        );
        let mut has_omega = false;
        e.visit_names(&mut |n, _| has_omega |= n == OMEGA);
        if inverse && has_omega {
            OMEGA.to_owned()
        } else {
            transform_var(&e).unwrap_or_else(|| "x".into())
        }
    } else {
        v
    };
    report.choices = choices(&v);
    let mut st = Steps::new();
    let outcome = super::with_budget(|| work(&e, &v, which, defs, &mut st));
    report.steps = st.into_steps();
    match outcome {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(e) => report.error = Some(e),
    }
    Some(report)
}

/// The letter a transform of `latex` works in: x, then t, ω, k, s, y.
pub fn main_letter(latex: &str) -> Option<String> {
    transform_var(&body_of(latex)?)
}

/// The expression to transform: the row, or the right of `f(x) = …` or
/// `y = …`.
fn body_of(source: &str) -> Option<Expr> {
    match crate::parse(source).ok()? {
        Statement::Expr(e) => Some(e),
        Statement::Relation(Expr::Apply(_, params), Relation::Eq, body)
            if params.len() == 1 && matches!(params[0], Expr::Var(_)) =>
        {
            Some(body)
        }
        Statement::Relation(Expr::Var(y), Relation::Eq, body) if y == "y" => Some(body),
        _ => None,
    }
}

fn transform_var(e: &Expr) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    e.visit_names(&mut |n, _| {
        if !names.iter().any(|m| m == n) {
            names.push(n.to_owned());
        }
    });
    for v in ["x", "t", OMEGA, "k", "s", "y"] {
        if names.iter().any(|n| n == v) {
            return Some(v.into());
        }
    }
    names
        .into_iter()
        .find(|n| !matches!(n.as_str(), "delta" | "u" | "pi" | "e" | "i"))
}

// ---- Reading the input ---------------------------------------------------------

/// Where a piece lives: lo ≤ x < hi, None for ±∞.
#[derive(Clone, Debug, PartialEq)]
struct Window {
    lo: Option<Sym>,
    hi: Option<Sym>,
}

trait Named {
    fn has_any_name(&self) -> bool;
}

impl Named for Sym {
    fn has_any_name(&self) -> bool {
        !self.names().is_empty() || self.has("i")
    }
}

impl Window {
    const ALL: Window = Window { lo: None, hi: None };

    fn is_all(&self) -> bool {
        self.lo.is_none() && self.hi.is_none()
    }

    /// Both windows at once; Err when the ends can't be compared.
    fn meet(&self, o: &Window) -> Result<Option<Window>, String> {
        let pick =
            |a: &Option<Sym>, b: &Option<Sym>, larger: bool| -> Result<Option<Sym>, String> {
                Ok(match (a, b) {
                    (None, x) | (x, None) => x.clone(),
                    (Some(p), Some(q)) => {
                        let d = sign_of(&sub(p.clone(), q.clone()))
                            .ok_or("Solve can't tell which end of the pieces comes first")?;
                        Some(if (d >= 0.0) == larger {
                            p.clone()
                        } else {
                            q.clone()
                        })
                    }
                })
            };
        let w = Window {
            lo: pick(&self.lo, &o.lo, true)?,
            hi: pick(&self.hi, &o.hi, false)?,
        };
        if let (Some(a), Some(b)) = (&w.lo, &w.hi) {
            if sign_of(&sub(b.clone(), a.clone())).is_some_and(|d| d <= 0.0) {
                return Ok(None);
            }
        }
        Ok(Some(w))
    }
}

/// One term of the function: g(x) on a window, or g(x)·δ(x − a).
#[derive(Clone, Debug)]
struct Piece {
    g: Sym,
    win: Window,
    delta: Option<Sym>,
}

/// Whether e has pieces, steps or δ in it, which Solve's own reading can't take.
fn has_pieces(e: &Expr, x: &str, defs: &Defs) -> bool {
    let mut found = false;
    fn walk(e: &Expr, x: &str, defs: &Defs, found: &mut bool) {
        if *found {
            return;
        }
        match e {
            Expr::Piecewise(..) => *found = true,
            Expr::Apply(f, args)
                if args.len() == 1
                    && matches!(f.as_str(), "delta" | "u" | "H")
                    && !defs.has_function(f) =>
            {
                *found = true
            }
            Expr::Call(Builtin::Sign, args) if args.len() == 1 => {
                // sgn(x − a) with a ≠ 0 becomes two steps.
                if !matches!(&args[0], Expr::Var(v) if v == x) {
                    *found = true;
                }
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b) => {
                walk(a, x, defs, found);
                walk(b, x, defs, found);
            }
            Expr::Neg(a) => walk(a, x, defs, found),
            Expr::Call(_, args) | Expr::Apply(_, args) => {
                args.iter().for_each(|a| walk(a, x, defs, found))
            }
            _ => {}
        }
    }
    walk(e, x, defs, &mut found);
    found
}

fn lower(e: &Expr, x: &str, defs: &Defs) -> Result<Vec<Piece>, String> {
    if !has_pieces(e, x, defs) {
        return Ok(vec![Piece {
            g: to_sym(e, defs)?,
            win: Window::ALL,
            delta: None,
        }]);
    }
    let plain = |g: Sym| {
        vec![Piece {
            g,
            win: Window::ALL,
            delta: None,
        }]
    };
    Ok(match e {
        Expr::Add(a, b) => {
            let mut v = lower(a, x, defs)?;
            v.extend(lower(b, x, defs)?);
            v
        }
        Expr::Sub(a, b) => {
            let mut v = lower(a, x, defs)?;
            v.extend(
                lower(b, x, defs)?
                    .into_iter()
                    .map(|p| Piece { g: neg(p.g), ..p }),
            );
            v
        }
        Expr::Neg(a) => lower(a, x, defs)?
            .into_iter()
            .map(|p| Piece { g: neg(p.g), ..p })
            .collect(),
        Expr::Mul(a, b) => {
            let (pa, pb) = (lower(a, x, defs)?, lower(b, x, defs)?);
            let mut out = Vec::new();
            for p in &pa {
                for q in &pb {
                    if p.delta.is_some() && q.delta.is_some() {
                        return Err("A product of two δs has no transform".into());
                    }
                    if let Some(win) = p.win.meet(&q.win)? {
                        out.push(Piece {
                            g: mul2(p.g.clone(), q.g.clone()),
                            win,
                            delta: p.delta.clone().or(q.delta.clone()),
                        });
                    }
                }
            }
            out
        }
        Expr::Div(a, b) => {
            let pb = lower(b, x, defs)?;
            let [Piece {
                g: d,
                win,
                delta: None,
            }] = pb.as_slice()
            else {
                return Err("Solve can't divide by a function given in pieces".into());
            };
            if !win.is_all() {
                return Err("Solve can't divide by a function given in pieces".into());
            }
            lower(a, x, defs)?
                .into_iter()
                .map(|p| Piece {
                    g: div(p.g, d.clone()),
                    ..p
                })
                .collect()
        }
        Expr::Apply(f, args) if args.len() == 1 && !defs.has_function(f) => {
            let arg = to_sym(&args[0], defs)?;
            let (a0, a1) = linear(&arg, x).ok_or_else(|| {
                format!(
                    "Solve needs ${}$ of a linear expression in ${}$",
                    name(f),
                    name(x)
                )
            })?;
            match f.as_str() {
                // δ(c(x − a)) = δ(x − a)/|c|.
                "delta" => vec![Piece {
                    g: div(n(1), func(Func::Abs, a1.clone())),
                    win: Window::ALL,
                    delta: Some(neg(div(a0, a1))),
                }],
                "u" | "H" => {
                    let at = neg(div(a0, a1.clone()));
                    let up = sign_of(&a1).ok_or("Solve can't tell which way the step goes")? > 0.0;
                    vec![Piece {
                        g: n(1),
                        win: if up {
                            Window {
                                lo: Some(at),
                                hi: None,
                            }
                        } else {
                            Window {
                                lo: None,
                                hi: Some(at),
                            }
                        },
                        delta: None,
                    }]
                }
                _ => plain(to_sym(e, defs)?),
            }
        }
        Expr::Call(Builtin::Sign, args) if args.len() == 1 => {
            let arg = to_sym(&args[0], defs)?;
            match linear(&arg, x) {
                // sgn(x − a) = u(x − a) − u(a − x), for a ≠ 0.
                Some((a0, a1)) if !a0.is_zero() => {
                    let at = neg(div(a0, a1.clone()));
                    let s = sign_of(&a1).ok_or("Solve can't tell which way the sign changes")?;
                    vec![
                        Piece {
                            g: n(if s > 0.0 { 1 } else { -1 }),
                            win: Window {
                                lo: Some(at.clone()),
                                hi: None,
                            },
                            delta: None,
                        },
                        Piece {
                            g: n(if s > 0.0 { -1 } else { 1 }),
                            win: Window {
                                lo: None,
                                hi: Some(at),
                            },
                            delta: None,
                        },
                    ]
                }
                _ => plain(to_sym(e, defs)?),
            }
        }
        Expr::Piecewise(branches, otherwise) => {
            let mut out = Vec::new();
            let mut taken: Vec<Window> = Vec::new();
            for (cond, value) in branches {
                let w = window_of(cond, x, defs)?;
                for t in &taken {
                    if t.meet(&w)?.is_some() {
                        return Err("Solve needs the pieces not to overlap".into());
                    }
                }
                for p in lower(value, x, defs)? {
                    if let Some(win) = p.win.meet(&w)? {
                        out.push(Piece { win, ..p });
                    }
                }
                taken.push(w);
            }
            if let Some(rest) = otherwise {
                // What the branches leave: only one window can be undone.
                let gaps = match taken.as_slice() {
                    [w] => {
                        let mut g = Vec::new();
                        if let Some(lo) = &w.lo {
                            g.push(Window { lo: None, hi: Some(lo.clone()) });
                        }
                        if let Some(hi) = &w.hi {
                            g.push(Window { lo: Some(hi.clone()), hi: None });
                        }
                        g
                    }
                    _ => {
                        return Err(
                            "Solve can take the transform of {…} with one condition and an otherwise value, or of several conditions without one"
                                .into(),
                        )
                    }
                };
                for p in lower(rest, x, defs)? {
                    for gap in &gaps {
                        if let Some(win) = p.win.meet(gap)? {
                            out.push(Piece { win, ..p.clone() });
                        }
                    }
                }
            }
            out
        }
        _ => plain(to_sym(e, defs)?),
    })
}

/// The window a condition on x gives: x > a, a ≤ x < b, |x| < a.
fn window_of(c: &Condition, x: &str, defs: &Defs) -> Result<Window, String> {
    let bad = || {
        format!(
            "Solve reads conditions like ${0}\\ge a$, $a<{0}<b$ or $|{0}|<a$",
            name(x)
        )
    };
    let ops: Vec<Sym> = c
        .operands
        .iter()
        .map(|o| to_sym(o, defs))
        .collect::<Result<_, _>>()?;
    let is_x = |s: &Sym| *s == var(x);
    let abs_x = func(Func::Abs, var(x));
    let mut w = Window::ALL;
    for (k, rel) in c.relations.iter().enumerate() {
        let (l, r) = (&ops[k], &ops[k + 1]);
        let (lower_end, upper_end) = match rel {
            Relation::Lt | Relation::Le => (l, r),
            Relation::Gt | Relation::Ge => (r, l),
            Relation::Eq => return Err(bad()),
        };
        let part = if is_x(upper_end) && !lower_end.has(x) {
            Window {
                lo: Some(lower_end.clone()),
                hi: None,
            }
        } else if is_x(lower_end) && !upper_end.has(x) {
            Window {
                lo: None,
                hi: Some(upper_end.clone()),
            }
        } else if *lower_end == abs_x && !upper_end.has(x) {
            Window {
                lo: Some(neg(upper_end.clone())),
                hi: Some(upper_end.clone()),
            }
        } else {
            return Err(bad());
        };
        w = w.meet(&part)?.ok_or("Those conditions never hold")?;
    }
    Ok(w)
}

/// a + b·x as (a, b), when `s` is linear in x.
fn linear(s: &Sym, x: &str) -> Option<(Sym, Sym)> {
    let c = poly::coeffs(s, x)?;
    match c.len() {
        2 if !c[1].is_zero() => Some((c[0].clone(), c[1].clone())),
        _ => None,
    }
}

/// The sign of a constant, with letters taken as positive.
fn sign_of(s: &Sym) -> Option<f64> {
    let v = s.eval(&|name| match name {
        "pi" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        "i" => None,
        _ => Some(1.37),
    });
    if !v.is_finite() {
        return None;
    }
    Some(if v.abs() < 1e-12 { 0.0 } else { v.signum() })
}

fn has_letters(s: &Sym, skip: &[&str]) -> bool {
    s.names().iter().any(|n| !skip.contains(&n.as_str()))
}

// ---- Answers ---------------------------------------------------------------------

/// A term of a transform: an ordinary function, c·δ⁽ᵏ⁾(v − at), or the
/// unit step c·u(v − at) (`right`) or c·u(at − v).
#[derive(Clone, Debug, PartialEq)]
enum Out {
    Plain(Sym),
    Delta { coef: Sym, order: u32, at: Sym },
    Step { coef: Sym, at: Sym, right: bool },
}

fn scale(outs: Vec<Out>, c: &Sym) -> Vec<Out> {
    outs.into_iter()
        .map(|o| match o {
            Out::Plain(s) => Out::Plain(mul2(c.clone(), s)),
            Out::Delta { coef, order, at } => Out::Delta {
                coef: mul2(c.clone(), coef),
                order,
                at,
            },
            Out::Step { coef, at, right } => Out::Step {
                coef: mul2(c.clone(), coef),
                at,
                right,
            },
        })
        .collect()
}

/// v → v − a: every term moved a to the right.
fn shift(outs: Vec<Out>, v: &str, a: &Sym) -> Vec<Out> {
    let moved = sub(var(v), a.clone());
    outs.into_iter()
        .map(|o| match o {
            Out::Plain(s) => Out::Plain(s.subs_var(v, &moved)),
            Out::Delta { coef, order, at } => Out::Delta {
                coef: coef.subs_var(v, &moved),
                order,
                at: add2(at, a.clone()),
            },
            Out::Step { coef, at, right } => Out::Step {
                coef: coef.subs_var(v, &moved),
                at: add2(at, a.clone()),
                right,
            },
        })
        .collect()
}

/// Every term times m(v), with δ sifting: m(v)δ(v − a) = m(a)δ(v − a).
fn times(outs: Vec<Out>, v: &str, m: &Sym) -> Result<Vec<Out>, String> {
    outs.into_iter()
        .map(|o| {
            Ok(match o {
                Out::Plain(s) => Out::Plain(mul2(m.clone(), s)),
                Out::Delta { coef, order: 0, at } => Out::Delta {
                    coef: mul2(m.subs_var(v, &at), coef),
                    order: 0,
                    at,
                },
                Out::Delta { .. } if !m.has(v) => match o {
                    Out::Delta { coef, order, at } => Out::Delta {
                        coef: mul2(m.clone(), coef),
                        order,
                        at,
                    },
                    _ => unreachable!(),
                },
                Out::Delta { .. } => {
                    return Err("Solve can't multiply a derivative of δ by a function".into())
                }
                Out::Step { coef, at, right } => Out::Step {
                    coef: mul2(m.clone(), coef),
                    at,
                    right,
                },
            })
        })
        .collect()
}

/// d/dv of every term.
fn differentiate(outs: Vec<Out>, v: &str) -> Vec<Out> {
    let mut out = Vec::new();
    for o in outs {
        match o {
            Out::Plain(s) => out.push(Out::Plain(derivative(&s, v))),
            Out::Delta { coef, order, at } => {
                if coef.has(v) {
                    out.push(Out::Delta {
                        coef: derivative(&coef, v),
                        order,
                        at: at.clone(),
                    });
                }
                out.push(Out::Delta {
                    coef,
                    order: order + 1,
                    at,
                });
            }
            Out::Step { coef, at, right } => {
                let c_at = coef.subs_var(v, &at);
                if coef.has(v) {
                    out.push(Out::Step {
                        coef: derivative(&coef, v),
                        at: at.clone(),
                        right,
                    });
                }
                out.push(Out::Delta {
                    coef: if right { c_at } else { neg(c_at) },
                    order: 0,
                    at,
                });
            }
        }
    }
    out
}

/// v → −v.
fn reflect(outs: Vec<Out>, v: &str) -> Vec<Out> {
    let m = neg(var(v));
    outs.into_iter()
        .map(|o| match o {
            Out::Plain(s) => Out::Plain(s.subs_var(v, &m)),
            Out::Delta { coef, order, at } => Out::Delta {
                coef: mul2(n(if order % 2 == 0 { 1 } else { -1 }), coef.subs_var(v, &m)),
                order,
                at: neg(at),
            },
            Out::Step { coef, at, right } => Out::Step {
                coef: coef.subs_var(v, &m),
                at: neg(at),
                right: !right,
            },
        })
        .collect()
}

/// Renames the variable.
fn rename(outs: Vec<Out>, from: &str, to: &str) -> Vec<Out> {
    let t = var(to);
    outs.into_iter()
        .map(|o| match o {
            Out::Plain(s) => Out::Plain(s.subs_var(from, &t)),
            Out::Delta { coef, order, at } => Out::Delta {
                coef: coef.subs_var(from, &t),
                order,
                at,
            },
            Out::Step { coef, at, right } => Out::Step {
                coef: coef.subs_var(from, &t),
                at,
                right,
            },
        })
        .collect()
}

/// Like terms together, steps on both sides of 0 as |v|, and the ordinary
/// part in its tidiest form.
fn collect(outs: Vec<Out>, v: &str) -> Vec<Out> {
    let mut plain = Vec::new();
    let mut deltas: Vec<(u32, Sym, Sym)> = Vec::new();
    let mut steps: Vec<(bool, Sym, Sym)> = Vec::new();
    for o in outs {
        match o {
            Out::Plain(s) => plain.push(s),
            Out::Delta { coef, order, at } => {
                let at = expand(&at);
                match deltas.iter_mut().find(|d| d.0 == order && d.1 == at) {
                    Some(d) => d.2 = add2(d.2.clone(), coef),
                    None => deltas.push((order, at, coef)),
                }
            }
            Out::Step { coef, at, right } => {
                let at = expand(&at);
                match steps.iter_mut().find(|d| d.0 == right && d.1 == at) {
                    Some(d) => d.2 = add2(d.2.clone(), coef),
                    None => steps.push((right, at, coef)),
                }
            }
        }
    }
    // K(v)u(v) + K(−v)u(−v) = K(|v|), and with a minus, sgn(v)K(|v|).
    let abs = func(Func::Abs, var(v));
    let mut k = 0;
    while k < steps.len() {
        let (right, at, coef) = steps[k].clone();
        let partner = steps
            .iter()
            .position(|s| s.0 != right && s.1 == at && at.is_zero());
        if let (true, Some(j)) = (right && at.is_zero(), partner) {
            let other = steps[j].2.clone();
            let mirrored = coef.subs_var(v, &neg(var(v)));
            let even = tidy::same(&expand(&sub(mirrored.clone(), other.clone())), &n(0));
            let odd = tidy::same(&expand(&add2(mirrored, other)), &n(0));
            if even || odd {
                let mut on_abs = coef.subs_var(v, &abs);
                if odd {
                    on_abs = mul2(func(Func::Sign, var(v)), on_abs);
                }
                plain.push(on_abs);
                let (a, b) = if j > k { (j, k) } else { (k, j) };
                steps.remove(a);
                steps.remove(b);
                k = 0;
                continue;
            }
        }
        k += 1;
    }
    let mut out = Vec::new();
    let p = tidy_complex(&add(plain));
    if !p.is_zero() {
        out.push(Out::Plain(p));
    }
    for (order, at, coef) in deltas {
        let c = tidy_complex(&coef);
        if !c.is_zero() {
            out.push(Out::Delta { coef: c, order, at });
        }
    }
    for (right, at, coef) in steps {
        let c = tidy_complex(&coef);
        if !c.is_zero() {
            out.push(Out::Step { coef: c, at, right });
        }
    }
    out
}

/// One fraction with i² = −1 used up, and e^{iθ} and e^{−iθ} back as
/// cos θ and sin θ.
fn tidy_complex(s: &Sym) -> Sym {
    // sgn(−u) = −sgn(u).
    let s = &tidy::map(s, &|t| match t {
        Sym::Fn(Func::Sign, a) if leads_negative(a) => {
            Some(neg(func(Func::Sign, expand(&neg((**a).clone())))))
        }
        _ => None,
    });
    let t = together(&euler_back(&expand(s)));
    let (top, bottom) = num_den(&t);
    let mut top = euler_back(&expand(&top));
    let mut bottom = euler_back(&expand(&bottom));
    // −2/(−ω² − 1) reads better as 2/(ω² + 1).
    let negatives = bottom.terms().iter().filter(|t| t.is_negative()).count();
    if bottom.has_any_name() && 2 * negatives > bottom.terms().len() {
        top = expand(&neg(top));
        bottom = expand(&neg(bottom));
    }
    let r = div(top, bottom);
    let x = expand(&r);
    let mut best = if latex(&x).len() < latex(&r).len() {
        x
    } else {
        r
    };
    // Both sides of a real answer, i taken out.
    if let Some((re, im)) = cplx::cparts(&best, false) {
        if im.is_zero() && latex(&re).len() <= latex(&best).len() {
            best = re;
        }
    }
    best
}

/// Whether the term with the variable in it has a minus: −x − 1, −x + 1.
fn leads_negative(a: &Sym) -> bool {
    match a {
        Sym::Add(xs) => xs
            .iter()
            .find(|x| x.has_any_name())
            .is_some_and(Sym::is_negative),
        other => other.is_negative() && other.has_any_name(),
    }
}

/// c·e^{iθ} + d·e^{−iθ} as (c + d)cos θ + i(c − d)sin θ.
fn euler_back(s: &Sym) -> Sym {
    let mut rest = Vec::new();
    let mut pairs: Vec<(Sym, Sym, Sym)> = Vec::new(); // θ, c (e^{iθ}), d (e^{−iθ})
    for t in s.terms() {
        let mut theta = None;
        let mut others = Vec::new();
        for f in t.factors() {
            match (&f, &theta) {
                (Sym::Pow(b, e), None) if **b == var("e") && e.has("i") => {
                    match cplx::cparts(e, false) {
                        Some((re, im)) if re.is_zero() => theta = Some(im),
                        _ => others.push(f.clone()),
                    }
                }
                _ => others.push(f.clone()),
            }
        }
        let Some(th) = theta else {
            rest.push(t);
            continue;
        };
        let c = mul(others);
        let (key, plus) = if th.is_negative() {
            (expand(&neg(th)), false)
        } else {
            (expand(&th), true)
        };
        match pairs.iter_mut().find(|p| p.0 == key) {
            Some(p) if plus => p.1 = add2(p.1.clone(), c),
            Some(p) => p.2 = add2(p.2.clone(), c),
            None if plus => pairs.push((key, c, n(0))),
            None => pairs.push((key, n(0), c)),
        }
    }
    for (th, c, d) in pairs {
        if c.is_zero() || d.is_zero() {
            rest.push(mul2(c, exp(mul2(var("i"), th.clone()))));
            rest.push(mul2(d, exp(neg(mul2(var("i"), th)))));
            continue;
        }
        rest.push(mul2(
            expand(&add2(c.clone(), d.clone())),
            func(Func::Cos, th.clone()),
        ));
        rest.push(mul(vec![var("i"), expand(&sub(c, d)), func(Func::Sin, th)]));
    }
    add(rest)
}

fn delta_latex(order: u32, arg: &str) -> String {
    let d = match order {
        0 => "\\delta".to_owned(),
        1 => "\\delta'".to_owned(),
        2 => "\\delta''".to_owned(),
        k => format!("\\delta^{{\\left({k}\\right)}}"),
    };
    format!("{d}\\left({arg}\\right)")
}

fn arg_latex(v: &str, at: &Sym, right: bool) -> String {
    let s = if right {
        sub(var(v), at.clone())
    } else {
        sub(at.clone(), var(v))
    };
    latex(&expand(&s))
}

/// coef·thing, with brackets on a sum and 1 or −1 left out.
fn coef_times(c: &Sym, thing: &str) -> String {
    if c.is_one() {
        thing.to_owned()
    } else if *c == n(-1) {
        format!("-{thing}")
    } else if matches!(c, Sym::Add(_)) {
        format!("\\left({}\\right){thing}", latex(c))
    } else {
        format!("{}{thing}", latex(c))
    }
}

fn join(parts: Vec<String>) -> String {
    let mut s = String::new();
    for p in parts {
        if s.is_empty() || p.starts_with('-') {
            s.push_str(&p);
        } else {
            s.push('+');
            s.push_str(&p);
        }
    }
    if s.is_empty() {
        "0".into()
    } else {
        s
    }
}

fn outs_latex(outs: &[Out], v: &str) -> String {
    join(
        outs.iter()
            .map(|o| match o {
                Out::Plain(s) => latex(s),
                Out::Delta { coef, order, at } => {
                    coef_times(coef, &delta_latex(*order, &arg_latex(v, at, true)))
                }
                Out::Step { coef, at, right } => coef_times(
                    coef,
                    &format!("u\\left({}\\right)", arg_latex(v, at, *right)),
                ),
            })
            .collect(),
    )
}

/// The answer as a row the graph can draw: steps as {…}; None with δ in it.
fn outs_row(outs: &[Out], v: &str) -> Option<String> {
    let parts: Option<Vec<String>> = outs
        .iter()
        .map(|o| match o {
            Out::Plain(s) => Some(latex(s)),
            Out::Delta { .. } => None,
            Out::Step { coef, at, right } => {
                let rel = if *right { "\\ge" } else { "<" };
                Some(format!(
                    "\\left\\{{{}{rel}{}:{},0\\right\\}}",
                    name(v),
                    latex(at),
                    latex(coef)
                ))
            }
        })
        .collect();
    let s = join(parts?);
    (!s.contains('i')
        || !outs.iter().any(|o| match o {
            Out::Plain(s) | Out::Step { coef: s, .. } => s.has("i"),
            _ => false,
        }))
    .then_some(s)
}

// ---- Putting it together ------------------------------------------------------------

fn work(e: &Expr, v: &str, which: Which, defs: &Defs, st: &mut Steps) -> super::Done {
    let mut pieces = lower(e, v, defs)?;
    pieces.retain(|p| !p.g.is_zero());
    if pieces.is_empty() {
        return Err("The function is 0, so its transform is 0".into());
    }
    let original = pieces.iter().map(|p| piece_latex(p, v)).collect::<Vec<_>>();
    let original = join(original);
    let letters: Vec<String> = pieces
        .iter()
        .flat_map(|p| p.g.names())
        .filter(|n| n != v)
        .collect();
    if which == Which::Hilbert {
        return hilbert(&pieces, v, &original, st);
    }
    let (out_var, inverse) = match which {
        Which::Forward | Which::Cosine | Which::Sine => (OMEGA.to_owned(), false),
        _ => (if v == "x" { "t" } else { "x" }.to_owned(), true),
    };
    let (vl, ol) = (name(v), name(&out_var));
    if !letters.is_empty() {
        let mut uniq = letters.clone();
        uniq.sort();
        uniq.dedup();
        let shown: Vec<String> = uniq.iter().map(|l| format!("${}$", name(l))).collect();
        st.push(
            format!("{} taken as positive constants", shown.join(", ")),
            String::new(),
        );
    }
    let outs = match which {
        Which::Forward => {
            st.push(
                "The Fourier transform is this integral over the whole line",
                format!(
                    "F\\left({ol}\\right)=\\int_{{-\\infty}}^{{\\infty}}{}e^{{-i{ol} {vl}}}d{vl}",
                    paren_latex(&original)
                ),
            );
            forward(&pieces, v, &out_var, st, 0)?
        }
        Which::Inverse => {
            st.push(
                "The inverse Fourier transform is this integral",
                format!(
                    "f\\left({ol}\\right)=\\frac{{1}}{{2\\pi}}\\int_{{-\\infty}}^{{\\infty}}{}e^{{i{vl} {ol}}}d{vl}",
                    paren_latex(&original)
                ),
            );
            inverse_transform(&pieces, v, &out_var, st)?
        }
        Which::Hilbert => unreachable!(),
        Which::Cosine | Which::Sine | Which::InverseCosine | Which::InverseSine => {
            let cosine = matches!(which, Which::Cosine | Which::InverseCosine);
            let trig = if cosine { "\\cos" } else { "\\sin" };
            let scale_by = if inverse { "\\frac{2}{\\pi}" } else { "" };
            st.push(
                format!(
                    "The {}Fourier {} transform is this integral over ${vl}\\ge 0$",
                    if inverse { "inverse " } else { "" },
                    if cosine { "cosine" } else { "sine" }
                ),
                format!(
                    "{}\\left({ol}\\right)={scale_by}\\int_{{0}}^{{\\infty}}{}{trig}\\left({ol} {vl}\\right)d{vl}",
                    if inverse { "f" } else if cosine { "F_c" } else { "F_s" },
                    paren_latex(&original)
                ),
            );
            half_line(&pieces, v, &out_var, cosine, st).map(|o| {
                if inverse {
                    scale(o, &div(n(2), pi()))
                } else {
                    o
                }
            })?
        }
    };
    let outs = collect(outs, &out_var);
    let label = match which {
        Which::Forward => "F",
        Which::Cosine => "F_c",
        Which::Sine => "F_s",
        _ => "f",
    };
    // The ordinary part in its simplest form, each rule a step.
    let mut outs = outs;
    for o in outs.iter_mut() {
        if let Out::Plain(s) = o {
            let mut quiet = Steps::new();
            let best = tidy::final_form(s, &mut quiet);
            if !best.has("i") || s.has("i") {
                *s = best;
            }
        }
    }
    let shown = outs_latex(&outs, &out_var);
    let lhs = format!("{label}\\left({ol}\\right)");
    if outs.iter().any(|o| matches!(o, Out::Step { .. })) {
        st.push(
            format!("Here $u$ is the unit step: $u({ol})=1$ for ${ol}\\ge 0$ and $0$ for ${ol}<0$"),
            String::new(),
        );
    }
    st.push("So", format!("{lhs}={shown}"));
    // The numeric check.
    let check = check(&pieces, v, &outs, &out_var, which);
    st.push(
        match check {
            Some(true) => "Checked numerically".to_owned(),
            Some(false) => {
                "The numeric check doesn't agree with this answer, so treat it with care".to_owned()
            }
            None => "This answer couldn't be checked numerically".to_owned(),
        },
        String::new(),
    );
    let answer = outs_row(&outs, &out_var);
    Ok((format!("{lhs}={shown}"), answer))
}

fn paren_latex(l: &str) -> String {
    if l == "1" {
        String::new()
    } else if l.contains('+') || l[1..].contains('-') {
        format!("\\left({l}\\right)")
    } else {
        l.to_owned()
    }
}

/// 𝓕⁻¹{F}(y): partial fractions for ratios of polynomials, otherwise
/// duality: 𝓕⁻¹{F}(y) = (1/2π)·𝓕{F}(−y), with v as the variable of F.
fn inverse_transform(
    pieces: &[Piece],
    v: &str,
    y: &str,
    st: &mut Steps,
) -> Result<Vec<Out>, String> {
    let mut outs = Vec::new();
    let mut rest = Vec::new();
    for p in pieces {
        if p.win.is_all() && p.delta.is_none() {
            for t in spread(&p.g, v) {
                let (c, h) = constant_part(&t, v);
                if is_ratio_of_polys(&h, v) {
                    if let Some(o) = rational_inverse(&h, v, y, st, false) {
                        outs.extend(scale(o, &c));
                        continue;
                    }
                }
                rest.push(Piece {
                    g: t,
                    win: Window::ALL,
                    delta: None,
                });
            }
        } else {
            rest.push(p.clone());
        }
    }
    if !rest.is_empty() {
        let shown: Vec<String> = rest.iter().map(|p| piece_latex(p, v)).collect();
        st.push(
            format!(
                "Duality: $\\mathcal{{F}}^{{-1}}\\{{F\\}}({0})=\\frac{{1}}{{2\\pi}}\\mathcal{{F}}\\{{F\\}}(-{0})$, so transform in ${1}$",
                name(y),
                name(v)
            ),
            fo(&join(shown)),
        );
        let f = forward(&rest, v, y, st, 0)?;
        let f = reflect(f, y);
        outs.extend(scale(f, &div(n(1), mul2(n(2), pi()))));
    }
    Ok(outs)
}

/// The cosine or sine transform as half the transform of the even or odd
/// extension: F_c = ½𝓕{f(|x|)}, F_s = (i/2)𝓕{sgn(x) f(|x|)}.
fn half_line(
    pieces: &[Piece],
    v: &str,
    w: &str,
    cosine: bool,
    st: &mut Steps,
) -> Result<Vec<Out>, String> {
    let mut ext = Vec::new();
    let right = Window {
        lo: Some(n(0)),
        hi: None,
    };
    let left = Window {
        lo: None,
        hi: Some(n(0)),
    };
    let mirror = neg(var(v));
    for p in pieces {
        if p.delta.is_some() {
            return Err("Solve can't take the cosine or sine transform of δ".into());
        }
        // The function on x ≥ 0, and its mirror image on x < 0.
        let parity_same = |g: &Sym| {
            let m = g.subs_var(v, &mirror);
            tidy::same(&expand(&sub(m.clone(), g.clone())), &n(0))
                || tidy::same(&expand(&add2(m, g.clone())), &n(0))
        };
        if p.win.is_all() && parity_same(&p.g) {
            let m = p.g.subs_var(v, &mirror);
            let even = tidy::same(&expand(&sub(m, p.g.clone())), &n(0));
            if even == cosine {
                ext.push(p.clone());
                continue;
            }
            if !even && cosine || even && !cosine {
                // Odd f for a cosine transform (or even for sine): sgn(x)f.
                ext.push(Piece {
                    g: mul2(func(Func::Sign, var(v)), p.g.clone()),
                    ..p.clone()
                });
                continue;
            }
        }
        if let Some(win) = p.win.meet(&right)? {
            ext.push(Piece {
                g: p.g.clone(),
                win: win.clone(),
                delta: None,
            });
            let mirrored_win = Window {
                lo: win.hi.as_ref().map(|h| neg(h.clone())),
                hi: win.lo.as_ref().map(|l| neg(l.clone())),
            };
            let g = p.g.subs_var(v, &mirror);
            let g = if cosine { g } else { neg(g) };
            if let Some(win) = mirrored_win.meet(&left)? {
                ext.push(Piece {
                    g,
                    win,
                    delta: None,
                });
            }
        }
    }
    st.push(
        if cosine {
            format!("Extend the function evenly to ${}<0$: then the cosine transform is $\\frac{{1}}{{2}}\\mathcal{{F}}\\{{f_{{even}}\\}}$", name(v))
        } else {
            format!("Extend the function oddly to ${}<0$: then the sine transform is $\\frac{{i}}{{2}}\\mathcal{{F}}\\{{f_{{odd}}\\}}$", name(v))
        },
        fo(&join(ext.iter().map(|p| piece_latex(p, v)).collect())),
    );
    let f = forward(&ext, v, w, st, 0)?;
    let c = if cosine {
        frac(1, 2)
    } else {
        div(var("i"), n(2))
    };
    Ok(scale(f, &c))
}
