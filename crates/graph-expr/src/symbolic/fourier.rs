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

// ---- The transform ----------------------------------------------------------------

fn fo(inner: &str) -> String {
    format!("\\mathcal{{F}}\\left\\{{{inner}\\right\\}}")
}

fn piece_latex(p: &Piece, x: &str) -> String {
    let g = latex(&p.g);
    if let Some(a) = &p.delta {
        return coef_times(&p.g, &delta_latex(0, &arg_latex(x, a, true)));
    }
    let xn = name(x);
    match (&p.win.lo, &p.win.hi) {
        (None, None) => g,
        (Some(a), None) => format!("\\left\\{{{xn}\\ge {}:{g},0\\right\\}}", latex(a)),
        (None, Some(b)) => format!("\\left\\{{{xn}<{}:{g},0\\right\\}}", latex(b)),
        (Some(a), Some(b)) => format!("\\left\\{{{}<{xn}<{}:{g},0\\right\\}}", latex(a), latex(b)),
    }
}

/// ∫ g(x)e^{−iωx}dx over the whole line, as a list of terms in `w`.
/// Pushes one step per rule.
fn forward(
    pieces: &[Piece],
    x: &str,
    w: &str,
    st: &mut Steps,
    depth: usize,
) -> Result<Vec<Out>, String> {
    if depth > 6 || super::out_of_time() {
        return Err("This transform needs more rules than Solve can chain".into());
    }
    // Linearity: each piece, and each term of a whole-line piece.
    let mut parts: Vec<Piece> = Vec::new();
    for p in pieces {
        if p.win.is_all() && p.delta.is_none() {
            let g = &p.g;
            let terms = if is_ratio_of_polys(g, x) {
                vec![g.clone()]
            } else {
                spread(g, x)
            };
            for t in terms {
                parts.push(Piece { g: t, ..p.clone() });
            }
        } else {
            parts.push(p.clone());
        }
    }
    parts.retain(|p| !p.g.is_zero());
    if parts.len() > 1 {
        let whole: Vec<String> = parts.iter().map(|p| piece_latex(p, x)).collect();
        let each: Vec<String> = whole.iter().map(|l| fo(l)).collect();
        st.push(
            "Linearity: transform each term on its own",
            format!("{}={}", fo(&join(whole)), join(each)),
        );
    }
    let mut out = Vec::new();
    for p in &parts {
        out.extend(forward_piece(p, x, w, st, depth)?);
    }
    Ok(out)
}

/// The terms of g, constants kept with them; ratios of polynomials whole.
fn spread(g: &Sym, x: &str) -> Vec<Sym> {
    let e = expand(g);
    let terms = e.terms();
    // A ratio of polynomials over a common bottom stays one term.
    if terms.len() > 1 && terms.iter().all(|t| is_ratio_of_polys(t, x)) {
        let poly_terms: Vec<Sym> = terms
            .iter()
            .filter(|t| !num_den(t).1.has(x))
            .cloned()
            .collect();
        let fractions: Vec<Sym> = terms
            .iter()
            .filter(|t| num_den(t).1.has(x))
            .cloned()
            .collect();
        let mut out = poly_terms;
        if !fractions.is_empty() {
            out.push(together(&add(fractions)));
        }
        return out;
    }
    terms
}

fn is_ratio_of_polys(g: &Sym, x: &str) -> bool {
    let (t, b) = num_den(g);
    b.has(x) && poly::coeffs(&t, x).is_some() && poly::coeffs(&b, x).is_some()
}

/// Splits a term into its constant factor and the part in x.
fn constant_part(t: &Sym, x: &str) -> (Sym, Sym) {
    let (mut c, mut h) = (Vec::new(), Vec::new());
    for f in t.factors() {
        if f.has(x) {
            h.push(f);
        } else {
            c.push(f);
        }
    }
    (mul(c), mul(h))
}

fn forward_piece(
    p: &Piece,
    x: &str,
    w: &str,
    st: &mut Steps,
    depth: usize,
) -> Result<Vec<Out>, String> {
    let shown = piece_latex(p, x);
    let wv = var(w);
    let i = var("i");
    // Sifting: g(x)δ(x − a) → g(a)e^{−iaω}.
    if let Some(a) = &p.delta {
        let ga = p.g.subs_var(x, a);
        let r = mul(vec![
            ga,
            exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()]))),
        ]);
        let outs = collect(vec![Out::Plain(r)], w);
        st.push(
            "The sifting property of δ: the integral picks out the value at the impulse",
            format!("{}={}", fo(&shown), outs_latex(&outs, w)),
        );
        return Ok(outs);
    }
    if !p.win.is_all() {
        return integrate_window(p, x, w, st);
    }
    let (c, h) = constant_part(&p.g, x);
    if !c.is_one() {
        let inner = forward_piece(
            &Piece {
                g: h.clone(),
                ..p.clone()
            },
            x,
            w,
            st,
            depth + 1,
        )?;
        let outs = collect(scale(inner, &c), w);
        st.push(
            "Constant multiple: take the constant out",
            format!("{}={}", fo(&shown), outs_latex(&outs, w)),
        );
        return Ok(outs);
    }
    let push = |st: &mut Steps, note: &str, outs: &[Out]| {
        st.push(
            note.to_owned(),
            format!("{}={}", fo(&shown), outs_latex(outs, w)),
        );
    };
    // 1 and xⁿ: δ and its derivatives.
    if h.is_one() {
        let outs = vec![Out::Delta {
            coef: mul2(n(2), pi()),
            order: 0,
            at: n(0),
        }];
        push(
            st,
            "Table: a constant transforms to an impulse at ω = 0",
            &outs,
        );
        return Ok(outs);
    }
    if let Some(c) = poly::coeffs(&h, x).filter(|c| c.len() > 1) {
        if c.iter().take(c.len() - 1).all(Sym::is_zero) && c[c.len() - 1].is_one() {
            let k = (c.len() - 1) as u32;
            let outs = vec![Out::Delta {
                coef: mul(vec![n(2), pi(), pow(i.clone(), n(k as i128))]),
                order: k,
                at: n(0),
            }];
            push(
                st,
                "Table: $x^n$ transforms to $2\\pi i^n\\delta^{(n)}(\\omega)$",
                &outs,
            );
            return Ok(outs);
        }
    }
    // Ratios of polynomials: centre the bottom first (x² + 2x + 5 is
    // (x + 1)² + 4), then partial fractions, by duality.
    if is_ratio_of_polys(&h, x) {
        let (_, bottom) = num_den(&h);
        if let Some(c) = poly::coeffs(&bottom, x).filter(|c| c.len() >= 3) {
            let d = c.len() - 1;
            if !c[d - 1].is_zero() && depth < 3 {
                let a = super::nice(&neg(div(
                    c[d - 1].clone(),
                    mul2(n(d as i128), c[d].clone()),
                )));
                let moved = super::nice(&together(&h.subs_var(x, &add2(var(x), a.clone()))));
                if let Ok(inner) = forward_piece(
                    &Piece {
                        g: moved,
                        ..p.clone()
                    },
                    x,
                    w,
                    st,
                    depth + 1,
                ) {
                    let m = exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()])));
                    let outs = collect(times(inner, w, &m)?, w);
                    push(st, &format!("Complete the square, a shift in ${0}$: $\\mathcal{{F}}\\{{f({0}-a)\\}}=e^{{-ia\\omega}}F(\\omega)$, here $a={1}$", name(x), latex(&a)), &outs);
                    return Ok(outs);
                }
            }
        }
        if let Some(outs) = rational_forward(&h, x, w, st) {
            push(st, "So the transform of the ratio is", &outs);
            return Ok(outs);
        }
    }
    // Modulation: a factor cos(ax + b), sin(ax + b) or e^{iax}.
    if let Some(outs) = modulation(&h, x, w, st, depth)? {
        push(st, "Modulation shifts the transform in ω", &outs);
        return Ok(outs);
    }
    // |x| and sgn x: split at 0 and integrate each side.
    let abs_x = func(Func::Abs, var(x));
    let sgn_x = func(Func::Sign, var(x));
    if (h.contains(&abs_x) || h.contains(&sgn_x))
        && exp_poly(&h.subs(&abs_x, &var(x)).subs(&sgn_x, &n(1)), x).is_some()
    {
        let right = h.subs(&abs_x, &var(x)).subs(&sgn_x, &n(1));
        let left = h.subs(&abs_x, &neg(var(x))).subs(&sgn_x, &n(-1));
        st.push(
            format!("Split at ${0}=0$, where $|{0}|$ and $\\operatorname{{sgn}}{0}$ change form, and integrate each side", name(x)),
            format!(
                "{}={}+{}",
                fo(&shown),
                fo(&piece_latex(&Piece { g: left.clone(), win: Window { lo: None, hi: Some(n(0)) }, delta: None }, x)),
                fo(&piece_latex(&Piece { g: right.clone(), win: Window { lo: Some(n(0)), hi: None }, delta: None }, x)),
            ),
        );
        let mut outs = integrate_window(
            &Piece {
                g: left,
                win: Window {
                    lo: None,
                    hi: Some(n(0)),
                },
                delta: None,
            },
            x,
            w,
            st,
        )?;
        outs.extend(integrate_window(
            &Piece {
                g: right,
                win: Window {
                    lo: Some(n(0)),
                    hi: None,
                },
                delta: None,
            },
            x,
            w,
            st,
        )?);
        let outs = collect(outs, w);
        push(st, "Add the two sides", &outs);
        return Ok(outs);
    }
    // Gaussians: e^{−kx² + bx + c}.
    if let Some(outs) = gaussian(&h, x, w) {
        push(
            st,
            "Table: a Gaussian, completing the square: $\\int e^{-kx^2+bx}e^{-i\\omega x}dx=\\sqrt{\\frac{\\pi}{k}}e^{\\frac{(b-i\\omega)^2}{4k}}$",
            &outs,
        );
        return Ok(outs);
    }
    // sech(ax) = 1/cosh(ax).
    if let Sym::Pow(b, e) = &h {
        if e.is_int(-1) {
            if let Sym::Fn(Func::Cosh, arg) = &**b {
                if let Some((a0, a)) = linear(arg, x) {
                    if a0.is_zero() && sign_of(&a) == Some(1.0) {
                        let r = div(
                            div(pi(), a.clone()),
                            func(Func::Cosh, div(mul2(pi(), wv.clone()), mul2(n(2), a))),
                        );
                        let outs = vec![Out::Plain(r)];
                        push(st, "Table: $\\operatorname{sech}(ax)$ transforms to $\\frac{\\pi}{a}\\operatorname{sech}\\frac{\\pi\\omega}{2a}$", &outs);
                        return Ok(outs);
                    }
                }
            }
            if let Some(outs) = recip_sqrt_abs(&h, x, w) {
                push(st, "Table: $\\frac{1}{\\sqrt{|x|}}$ transforms to $\\sqrt{\\frac{2\\pi}{|\\omega|}}$", &outs);
                return Ok(outs);
            }
        }
        if e.as_q() == Some(Q::new(-1, 2).unwrap()) {
            if let Some(outs) = recip_sqrt_abs(&h, x, w) {
                push(st, "Table: $\\frac{1}{\\sqrt{|x|}}$ transforms to $\\sqrt{\\frac{2\\pi}{|\\omega|}}$", &outs);
                return Ok(outs);
            }
        }
    }
    // Multiplying by xⁿ differentiates in ω.
    if let Some((k, rest)) = power_of_x(&h, x) {
        let inner = forward_piece(
            &Piece {
                g: rest.clone(),
                ..p.clone()
            },
            x,
            w,
            st,
            depth + 1,
        )?;
        let mut outs = inner;
        for _ in 0..k {
            outs = scale(differentiate(outs, w), &i);
        }
        let outs = collect(outs, w);
        push(
            st,
            &format!("Multiplying by ${}$ differentiates: $\\mathcal{{F}}\\{{x^n f\\}}=i^n F^{{(n)}}(\\omega)$", latex(&powi(var(x), k as i128))),
            &outs,
        );
        return Ok(outs);
    }
    // A shift in x: f(x − a) → e^{−iaω}F(ω).
    if let Some(a) = shift_in(&h, x) {
        let moved = expand(&h.subs_var(x, &add2(var(x), a.clone())));
        let moved = super::nice(&moved);
        if !shift_in(&moved, x).is_some_and(|b| b == a) {
            let inner = forward_piece(
                &Piece {
                    g: moved.clone(),
                    ..p.clone()
                },
                x,
                w,
                st,
                depth + 1,
            )?;
            let m = exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()])));
            let outs = collect(times(inner, w, &m)?, w);
            push(st, &format!("Shift in ${0}$: $\\mathcal{{F}}\\{{f({0}-a)\\}}=e^{{-ia\\omega}}F(\\omega)$, here $a={1}$", name(x), latex(&a)), &outs);
            return Ok(outs);
        }
    }
    Err(format!(
        "Solve doesn't know the Fourier transform of ${}$ (it may not exist as an ordinary function)",
        latex(&h)
    ))
}

/// h = xᵏ·rest with rest not a polynomial.
fn power_of_x(h: &Sym, x: &str) -> Option<(u32, Sym)> {
    let mut k = 0u32;
    let mut rest = Vec::new();
    for f in h.factors() {
        match &f {
            Sym::Var(v) if v == x => k += 1,
            Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => {
                let q = e.as_q()?;
                if q.is_int() && q.n > 0 && q.n < 20 {
                    k += q.n as u32;
                } else {
                    rest.push(f.clone());
                }
            }
            _ => rest.push(f.clone()),
        }
    }
    (k > 0 && !rest.is_empty()).then(|| (k, mul(rest)))
}

/// The a of an x − a found inside a function or power of h.
fn shift_in(h: &Sym, x: &str) -> Option<Sym> {
    let mut found = None;
    fn walk(s: &Sym, x: &str, found: &mut Option<Sym>) {
        if found.is_some() {
            return;
        }
        let check = |a: &Sym, found: &mut Option<Sym>| {
            if let Some((a0, a1)) = linear(a, x) {
                if a1.is_one() && !a0.is_zero() && a0.is_constant() {
                    *found = Some(neg(a0));
                }
            }
        };
        match s {
            Sym::Fn(_, a) => {
                check(a, found);
                walk(a, x, found);
            }
            Sym::Pow(b, e) => {
                check(b, found);
                walk(b, x, found);
                walk(e, x, found);
            }
            Sym::Add(xs) | Sym::Mul(xs) => xs.iter().for_each(|t| walk(t, x, found)),
            _ => {}
        }
    }
    walk(h, x, &mut found);
    found
}

/// 1/√|x|.
fn recip_sqrt_abs(h: &Sym, x: &str, w: &str) -> Option<Vec<Out>> {
    let want = pow(func(Func::Abs, var(x)), Sym::Num(Q::new(-1, 2)?));
    let alt = div(n(1), sqrt(func(Func::Abs, var(x))));
    (*h == want || *h == alt).then(|| {
        vec![Out::Plain(div(
            sqrt(mul2(n(2), pi())),
            sqrt(func(Func::Abs, var(w))),
        ))]
    })
}

/// e^{Q(x)} with Q quadratic and its x² coefficient negative.
fn gaussian(h: &Sym, x: &str, w: &str) -> Option<Vec<Out>> {
    let mut expo = Vec::new();
    for f in h.factors() {
        match &f {
            Sym::Pow(b, e) if **b == var("e") => expo.push((**e).clone()),
            _ => return None,
        }
    }
    let q = poly::coeffs(&add(expo), x)?;
    if q.len() != 3 || sign_of(&q[2])? >= 0.0 || q[2].has("i") {
        return None;
    }
    let k = neg(q[2].clone());
    let b = q[1].clone();
    let c = q[0].clone();
    let bw = sub(b, mul2(var("i"), var(w)));
    let r = mul(vec![
        sqrt(div(pi(), k.clone())),
        exp(add2(c, div(expand(&powi(bw, 2)), mul2(n(4), k)))),
    ]);
    Some(vec![Out::Plain(super::nice(&r))])
}

/// h = p(x)·cos(ax + b) and the like: ½[e^{ib}P(ω − a) + e^{−ib}P(ω + a)].
fn modulation(
    h: &Sym,
    x: &str,
    w: &str,
    st: &mut Steps,
    depth: usize,
) -> Result<Option<Vec<Out>>, String> {
    let fs = h.factors();
    for (k, f) in fs.iter().enumerate() {
        // (a, b, kind): kind 0 cos, 1 sin, 2 e^{i(ax + b)}.
        let found = match f {
            Sym::Fn(Func::Cos, arg) => linear(arg, x).map(|(b, a)| (a, b, 0)),
            Sym::Fn(Func::Sin, arg) => linear(arg, x).map(|(b, a)| (a, b, 1)),
            Sym::Pow(base, e) if **base == var("e") && e.has("i") => cplx::cparts(e, false)
                .and_then(|(re, im)| {
                    (re.is_zero())
                        .then(|| linear(&im, x).map(|(b, a)| (a, b, 2)))
                        .flatten()
                }),
            _ => None,
        };
        let Some((a, b, kind)) = found else { continue };
        if a.has("i") || !a.is_constant() && has_letters(&a, &[]) && sign_of(&a).is_none() {
            continue;
        }
        let rest: Vec<Sym> = fs
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .map(|(_, g)| g.clone())
            .collect();
        let rest = mul(rest);
        let inner = forward_piece(
            &Piece {
                g: rest.clone(),
                win: Window::ALL,
                delta: None,
            },
            x,
            w,
            st,
            depth + 1,
        )?;
        let i = var("i");
        let eib = exp(mul2(i.clone(), b.clone()));
        let emib = exp(neg(mul2(i.clone(), b.clone())));
        let up = shift(inner.clone(), w, &a);
        let down = shift(inner, w, &neg(a.clone()));
        let outs = match kind {
            0 => {
                let mut o = scale(up, &div(eib, n(2)));
                o.extend(scale(down, &div(emib, n(2))));
                o
            }
            1 => {
                let mut o = scale(up, &div(eib, mul2(n(2), i.clone())));
                o.extend(scale(down, &neg(div(emib, mul2(n(2), i)))));
                o
            }
            _ => scale(up, &eib),
        };
        return Ok(Some(collect(outs, w)));
    }
    Ok(None)
}

/// A sum of p(x)·e^{kx}: each term as (p, k). cos, sin, cosh and sinh of
/// linear arguments are split into exponentials.
fn exp_poly(h: &Sym, x: &str) -> Option<Vec<(Sym, Sym)>> {
    let mut out = Vec::new();
    for t in expand(h).terms() {
        let mut list: Vec<(Sym, Sym)> = vec![(n(1), n(0))];
        for f in t.factors() {
            let split: Vec<(Sym, Sym)> = match &f {
                _ if !f.has(x) => vec![(f.clone(), n(0))],
                Sym::Var(v) if v == x => vec![(f.clone(), n(0))],
                Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => {
                    let q = e.as_q()?;
                    if !q.is_int() || q.n < 0 {
                        return None;
                    }
                    vec![(f.clone(), n(0))]
                }
                Sym::Pow(b, e) if **b == var("e") => {
                    let (c0, c1) = match poly::coeffs(e, x)?.as_slice() {
                        [c0, c1] => (c0.clone(), c1.clone()),
                        _ => return None,
                    };
                    vec![(exp(c0), c1)]
                }
                Sym::Fn(g @ (Func::Cos | Func::Sin | Func::Cosh | Func::Sinh), arg) => {
                    let (b0, b1) = linear(arg, x)?;
                    let i = var("i");
                    let (k, phase) = match g {
                        Func::Cos | Func::Sin => (mul2(i.clone(), b1), mul2(i.clone(), b0)),
                        _ => (b1, b0),
                    };
                    let half = frac(1, 2);
                    let (cp, cm) = match g {
                        Func::Cos | Func::Cosh => (half.clone(), half),
                        Func::Sin => (div(half.clone(), i.clone()), neg(div(half, i))),
                        _ => (half.clone(), neg(half)),
                    };
                    vec![
                        (mul2(cp, exp(phase.clone())), k.clone()),
                        (mul2(cm, exp(neg(phase))), neg(k)),
                    ]
                }
                _ => return None,
            };
            let mut next = Vec::new();
            for (p, k) in &list {
                for (q, j) in &split {
                    next.push((mul2(p.clone(), q.clone()), add2(k.clone(), j.clone())));
                }
            }
            list = next;
        }
        out.extend(list);
    }
    Some(out)
}

/// ∫ over the piece's window of g(x)e^{−iωx}dx, with g a sum of
/// p(x)e^{kx}: ∫p e^{Kx}dx = e^{Kx}Σ(−1)ʲp⁽ʲ⁾/K^{j+1}.
fn integrate_window(p: &Piece, x: &str, w: &str, st: &mut Steps) -> Result<Vec<Out>, String> {
    let abs_x = func(Func::Abs, var(x));
    let sgn_x = func(Func::Sign, var(x));
    // |x| inside a window that crosses 0: split there.
    if p.g.contains(&abs_x) || p.g.contains(&sgn_x) {
        let mut outs = Vec::new();
        let sides = [
            (
                Window {
                    lo: None,
                    hi: Some(n(0)),
                },
                neg(var(x)),
                n(-1),
            ),
            (
                Window {
                    lo: Some(n(0)),
                    hi: None,
                },
                var(x),
                n(1),
            ),
        ];
        for (side, ax, sx) in sides {
            if let Some(win) = p.win.meet(&side)? {
                let g = p.g.subs(&abs_x, &ax).subs(&sgn_x, &sx);
                outs.extend(integrate_window(
                    &Piece {
                        g,
                        win,
                        delta: None,
                    },
                    x,
                    w,
                    st,
                )?);
            }
        }
        return Ok(collect(outs, w));
    }
    let terms = exp_poly(&p.g, x).ok_or_else(|| {
        format!(
            "Solve can integrate polynomials times exponentials, sines and cosines over a piece, not ${}$",
            latex(&p.g)
        )
    })?;
    let i = var("i");
    let wv = var(w);
    let mut outs = Vec::new();
    for (poly_part, k) in terms {
        let re = cplx::cparts(&k, false)
            .map(|c| c.0)
            .unwrap_or_else(|| k.clone());
        let re_sign = sign_of(&re).ok_or("Solve can't tell whether the function decays")?;
        let big_k = sub(k.clone(), mul2(i.clone(), wv.clone()));
        let at_end = |b: &Option<Sym>, upper: bool| -> Result<Option<Sym>, String> {
            match b {
                Some(b) => {
                    // e^{Kb} Σ (−1)ʲ p⁽ʲ⁾(b) / K^{j+1}.
                    let mut sum = Vec::new();
                    let mut d = poly_part.clone();
                    let mut j = 0i128;
                    while !d.is_zero() && j < 30 {
                        let sign = if j % 2 == 0 { n(1) } else { n(-1) };
                        sum.push(mul(vec![
                            sign,
                            d.subs_var(x, b),
                            powi(big_k.clone(), -(j + 1)),
                        ]));
                        d = derivative(&d, x);
                        j += 1;
                    }
                    Ok(Some(mul2(exp(mul2(big_k.clone(), b.clone())), add(sum))))
                }
                None => {
                    if (upper && re_sign < 0.0) || (!upper && re_sign > 0.0) {
                        Ok(None)
                    } else {
                        Err(String::new())
                    }
                }
            }
        };
        let hi = at_end(&p.win.hi, true);
        let lo = at_end(&p.win.lo, false);
        match (hi, lo) {
            (Ok(h), Ok(l)) => {
                let v = sub(h.unwrap_or(n(0)), l.unwrap_or(n(0)));
                outs.push(Out::Plain(v));
            }
            _ if re_sign == 0.0 && !poly_part.has(x) => {
                // c·e^{iβx} on a half line: u's transform, moved by β.
                let beta = div(k.clone(), i.clone());
                let c = poly_part.clone();
                let mut o = Vec::new();
                match (&p.win.lo, &p.win.hi) {
                    (Some(a), None) => o.extend(step_transform(a, true, w)),
                    (None, Some(b)) => o.extend(step_transform(b, false, w)),
                    _ => return Err("This integral doesn't settle".into()),
                }
                let o = shift(o, w, &beta);
                outs.extend(scale(o, &c));
            }
            _ => {
                return Err(format!(
                    "${}$ doesn't decay at the open end of its piece, so its Fourier transform doesn't exist",
                    latex(&p.g)
                ))
            }
        }
    }
    let outs = collect(outs, w);
    let (lo, hi) = (
        p.win.lo.as_ref().map_or("-\\infty".into(), latex),
        p.win.hi.as_ref().map_or("\\infty".into(), latex),
    );
    st.push(
        "Integrate over the piece: $\\int p(x)e^{Kx}dx=e^{Kx}\\sum_j(-1)^j\\frac{p^{(j)}(x)}{K^{j+1}}$, by parts",
        format!(
            "\\int_{{{lo}}}^{{{hi}}}{}e^{{-i\\omega {}}}d{}={}",
            diffparen(&p.g),
            name(x),
            name(x),
            outs_latex(&outs, w)
        ),
    );
    Ok(outs)
}

fn diffparen(s: &Sym) -> String {
    super::diff::paren(s)
}

/// 𝓕{u(x − a)} = e^{−iaω}(πδ(ω) + 1/(iω)); 𝓕{u(a − x)} = 2πδ − that.
fn step_transform(a: &Sym, right: bool, w: &str) -> Vec<Out> {
    let i = var("i");
    let wv = var(w);
    let e = exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()])));
    let frac_part = div(e, mul2(i, wv));
    if right {
        vec![
            Out::Delta {
                coef: pi(),
                order: 0,
                at: n(0),
            },
            Out::Plain(frac_part),
        ]
    } else {
        vec![
            Out::Delta {
                coef: pi(),
                order: 0,
                at: n(0),
            },
            Out::Plain(neg(frac_part)),
        ]
    }
}

// ---- Ratios of polynomials -------------------------------------------------------

/// 𝓕{R(x)} = 2π f(−ω), where f is the function whose transform is R.
fn rational_forward(h: &Sym, x: &str, w: &str, st: &mut Steps) -> Option<Vec<Out>> {
    let mark = st.mark();
    // f with 𝓕{f}(x) = R(x): work it out in a spare variable.
    let tmp = "Q_{dual}";
    let inv = rational_inverse(h, x, tmp, st, true);
    let Some(f) = inv else {
        st.undo(mark);
        return None;
    };
    let outs = collect(scale(rename(reflect(f, tmp), tmp, w), &mul2(n(2), pi())), w);
    st.push(
        "Duality: when $\\mathcal{F}\\{f\\}=R$, $\\mathcal{F}\\{R(x)\\}=2\\pi f(-\\omega)$",
        String::new(),
    );
    Some(outs)
}

/// f(y) with 𝓕{f} = R(v): put s = iv, split into partial fractions in s,
/// read each off the table. `quiet_names` writes the table in v and x.
fn rational_inverse(r: &Sym, v: &str, y: &str, st: &mut Steps, dual: bool) -> Option<Vec<Out>> {
    let s = "s";
    if r.has(s) && v != s {
        return None;
    }
    let i = var("i");
    // v = −is.
    let g = super::nice(&r.subs_var(v, &neg(mul2(i.clone(), var(s)))));
    let (re, im) = cplx::cparts(&together(&g), false)?;
    let mut outs = Vec::new();
    let mut shown = Vec::new();
    for (part, unit) in [(re, n(1)), (im, i.clone())] {
        if part.is_zero() {
            continue;
        }
        let (q, terms) = apart(&part, s)?;
        // Polynomial part: sᵏ = (iv)ᵏ ↔ δ⁽ᵏ⁾(y).
        if let Some(c) = poly::coeffs(&q, s) {
            for (k, ck) in c.iter().enumerate() {
                if !ck.is_zero() {
                    outs.push(Out::Delta {
                        coef: mul2(unit.clone(), ck.clone()),
                        order: k as u32,
                        at: n(0),
                    });
                }
            }
        }
        for t in terms {
            shown.push(mul2(unit.clone(), t.clone()));
            outs.extend(scale(fraction_inverse(&t, s, y)?, &unit));
        }
    }
    let label = if dual { "R" } else { "F" };
    st.push(
        format!(
            "Put $s=i{0}$ and split into partial fractions in $s$; each piece is in the table: $\\frac{{1}}{{(a+s)^n}}$ comes from $\\frac{{y^{{n-1}}}}{{(n-1)!}}e^{{-ay}}u(y)$",
            name(v),
        ),
        format!("{label}={}", latex(&add(shown))),
    );
    Some(collect(outs, y))
}

/// Long division and partial fractions of a ratio of rational polynomials
/// in s: the polynomial part and the fractions.
fn apart(e: &Sym, s: &str) -> Option<(Sym, Vec<Sym>)> {
    let (top, bottom) = num_den(&together(e));
    if !bottom.has(s) {
        return poly::coeffs(&top, s).map(|_| (div(top, bottom), Vec::new()));
    }
    let nt = poly::rational(&poly::coeffs(&top, s)?)?;
    let nb = poly::rational(&poly::coeffs(&bottom, s)?)?;
    let (quot, rem) = poly::divmod(&nt, &nb)?;
    let q = poly::build(&poly::to_sym(&quot), s);
    if rem.iter().all(|c| c.is_zero()) {
        return Some((q, Vec::new()));
    }
    let fb = poly::factor(&nb)?;
    let whole = super::integrate::product_of_factors(&fb);
    let mut basis: Vec<(Sym, poly::P)> = Vec::new();
    let sv = var(s);
    for (f, m) in &fb.factors {
        let fq: poly::P = f.iter().map(|&c| Q::int(c)).collect();
        let fs = poly::build(&poly::to_sym(&fq), s);
        let mut power = vec![Q::ONE];
        for j in 1..=*m {
            power = super::integrate::mul_poly(&power, &fq);
            let (rest, rr) = poly::divmod(&whole, &power)?;
            if !rr.iter().all(|c| c.is_zero()) {
                return None;
            }
            match f.len() {
                2 => basis.push((div(n(1), powi(fs.clone(), j as i128)), rest)),
                3 => {
                    let fj = powi(fs.clone(), j as i128);
                    basis.push((
                        div(sv.clone(), fj.clone()),
                        super::integrate::mul_poly(&rest, &[Q::ZERO, Q::ONE]),
                    ));
                    basis.push((div(n(1), fj), rest));
                }
                _ => return None,
            }
        }
    }
    let target: poly::P = rem.iter().map(|c| c.div(fb.unit)).collect::<Option<_>>()?;
    let size = basis.len();
    let mut rows: Vec<Vec<Q>> = (0..size)
        .map(|k| {
            let mut row: Vec<Q> = basis
                .iter()
                .map(|(_, p)| *p.get(k).unwrap_or(&Q::ZERO))
                .collect();
            row.push(*target.get(k).unwrap_or(&Q::ZERO));
            row
        })
        .collect();
    let coef = super::integrate::solve_linear(&mut rows)?;
    // x/q and 1/q over the same q go together.
    let mut terms: Vec<Sym> = Vec::new();
    let mut quads: Vec<(Sym, Sym)> = Vec::new();
    for ((b, _), c) in basis.iter().zip(&coef) {
        if c.is_zero() {
            continue;
        }
        let t = mul2(Sym::Num(*c), b.clone());
        let (tt, bb) = num_den(&t);
        let is_quad = match &bb {
            Sym::Pow(base, _) => poly::coeffs(base, s).is_some_and(|c| c.len() == 3),
            other => poly::coeffs(other, s).is_some_and(|c| c.len() == 3),
        };
        if is_quad {
            match quads.iter_mut().find(|(d, _)| *d == bb) {
                Some(qd) => qd.1 = add2(qd.1.clone(), tt),
                None => quads.push((bb, tt)),
            }
        } else {
            terms.push(t);
        }
    }
    for (d, t) in quads {
        terms.push(div(t, d));
    }
    Some((q, terms))
}

/// f(y) for one partial fraction in s = iv: c/(s − r)ʲ or (bs + c)/(s² + ps + q).
fn fraction_inverse(t: &Sym, s: &str, y: &str) -> Option<Vec<Out>> {
    // The factor with a negative power is the bottom, as apart writes it.
    let mut found = None;
    let mut tops = Vec::new();
    for f in t.factors() {
        match (&f, &found) {
            (Sym::Pow(b, e), None)
                if b.has(s) && e.as_q().is_some_and(|q| q.is_int() && q.n < 0) =>
            {
                found = Some(((**b).clone(), -e.as_q()?.n));
            }
            _ => tops.push(f.clone()),
        }
    }
    let (top, (base, j)) = match found {
        Some(b) => (mul(tops), b),
        None => {
            let (top, bottom) = num_den(t);
            (top, (bottom, 1))
        }
    };
    let bc = poly::coeffs(&base, s)?;
    let tc = poly::coeffs(&top, s)?;
    let yv = var(y);
    // Factorials for the repeated factor: yʲ⁻¹/(j − 1)!.
    let mut fact = 1i128;
    for k in 1..j {
        fact *= k;
    }
    let power = div(powi(yv.clone(), j - 1), n(fact));
    match bc.len() {
        2 if tc.len() == 1 => {
            // c/(b1 s + b0)ʲ = (c/b1ʲ)/(s − r)ʲ, r = −b0/b1.
            let c = div(tc[0].clone(), powi(bc[1].clone(), j));
            let r = neg(div(bc[0].clone(), bc[1].clone()));
            let sr = sign_of(&r)?;
            let e = exp(mul2(r.clone(), yv.clone()));
            Some(if sr < 0.0 {
                vec![Out::Step {
                    coef: mul(vec![c, power, e]),
                    at: n(0),
                    right: true,
                }]
            } else if sr > 0.0 {
                vec![Out::Step {
                    coef: neg(mul(vec![c, power, e])),
                    at: n(0),
                    right: false,
                }]
            } else {
                // 1/sʲ = 1/(iv)ʲ ↔ yʲ⁻¹ sgn(y)/(2(j − 1)!).
                vec![Out::Plain(mul(vec![
                    c,
                    frac(1, 2),
                    power,
                    func(Func::Sign, yv),
                ]))]
            })
        }
        3 if j == 1 && tc.len() <= 2 => {
            let a2 = bc[2].clone();
            let p = div(bc[1].clone(), a2.clone());
            let q = div(bc[0].clone(), a2.clone());
            let b = div(tc.get(1).cloned().unwrap_or(n(0)), a2.clone());
            let c = div(tc[0].clone(), a2);
            let beta = div(p.clone(), n(2));
            let disc = sub(q.clone(), powi(beta.clone(), 2));
            let ds = sign_of(&disc)?;
            if ds > 0.0 {
                // (b(s+β) + (c − bβ))/((s+β)² + γ²).
                let gamma = sqrt(disc);
                let bs = sign_of(&beta)?;
                if bs == 0.0 {
                    return None;
                }
                let k2 = div(sub(c, mul2(b.clone(), beta.clone())), gamma.clone());
                let gy = mul2(gamma, yv.clone());
                let decay = exp(neg(mul2(beta, yv.clone())));
                Some(if bs > 0.0 {
                    vec![Out::Step {
                        coef: mul2(
                            decay,
                            add2(
                                mul2(b, func(Func::Cos, gy.clone())),
                                mul2(k2, func(Func::Sin, gy)),
                            ),
                        ),
                        at: n(0),
                        right: true,
                    }]
                } else {
                    vec![Out::Step {
                        coef: mul2(
                            decay,
                            neg(add2(
                                mul2(b, func(Func::Cos, gy.clone())),
                                mul2(k2, func(Func::Sin, gy)),
                            )),
                        ),
                        at: n(0),
                        right: false,
                    }]
                })
            } else if ds < 0.0 {
                // Two real roots r1, r2 = −β ± √(β² − q).
                let d = sqrt(neg(disc));
                let r1 = add2(neg(beta.clone()), d.clone());
                let r2 = sub(neg(beta), d);
                let a1 = div(
                    add2(mul2(b.clone(), r1.clone()), c.clone()),
                    sub(r1.clone(), r2.clone()),
                );
                let a2 = div(add2(mul2(b, r2.clone()), c), sub(r2.clone(), r1.clone()));
                let mut out = Vec::new();
                for (a, r) in [(a1, r1), (a2, r2)] {
                    let lin = sub(var(s), r);
                    out.extend(fraction_inverse(&div(a, lin), s, y)?);
                }
                Some(out)
            } else {
                None
            }
        }
        _ => None,
    }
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

// ---- Checking ---------------------------------------------------------------------

/// Σ ∫ g(x)·kernel(x) dx over the pieces, numerically; None when a piece
/// hasn't died away where the integral is cut off, or has δ in it… δ is
/// done exactly.
fn integral_num(ps: &[Piece], x: &str, kernel: &dyn Fn(f64) -> cplx::C) -> Option<cplx::C> {
    let at = |g: &Sym, t: f64| cplx::ceval(g, &|n| (n == x).then_some(cplx::C::new(t, 0.0)));
    let mut total = cplx::C::new(0.0, 0.0);
    let add = |a: cplx::C, b: cplx::C| cplx::C::new(a.re + b.re, a.im + b.im);
    for p in ps {
        if let Some(a) = &p.delta {
            let a = a.value();
            let (g, k) = (at(&p.g, a), kernel(a));
            total = add(
                total,
                cplx::C::new(g.re * k.re - g.im * k.im, g.re * k.im + g.im * k.re),
            );
            continue;
        }
        const CUT: f64 = 60.0;
        let lo = p.win.lo.as_ref().map_or(-CUT, |s| s.value().max(-CUT));
        let hi = p.win.hi.as_ref().map_or(CUT, |s| s.value().min(CUT));
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        if hi <= lo {
            continue;
        }
        let open = [
            p.win.lo.is_none().then_some(lo),
            p.win.hi.is_none().then_some(hi),
        ];
        for end in open.into_iter().flatten() {
            let g = at(&p.g, end);
            if !(g.re.abs() + g.im.abs() < 1e-11) {
                return None;
            }
        }
        // In unit chunks, so a narrow bump in a long range isn't missed.
        let part = |re: bool| {
            let chunks = ((hi - lo).ceil() as usize).max(1);
            let width = (hi - lo) / chunks as f64;
            (0..chunks)
                .map(|c| {
                    crate::calculus::integrate(
                        &mut |t| {
                            let (g, k) = (at(&p.g, t), kernel(t));
                            if re {
                                g.re * k.re - g.im * k.im
                            } else {
                                g.re * k.im + g.im * k.re
                            }
                        },
                        lo + c as f64 * width,
                        lo + (c + 1) as f64 * width,
                    )
                })
                .sum::<f64>()
        };
        total = add(total, cplx::C::new(part(true), part(false)));
    }
    Some(total)
}

/// The value of the pieces at a point; None with δ in them.
fn pieces_value(ps: &[Piece], x: &str, t: f64) -> Option<cplx::C> {
    let mut total = cplx::C::new(0.0, 0.0);
    for p in ps {
        if p.delta.is_some() {
            return None;
        }
        let inside = p.win.lo.as_ref().is_none_or(|a| t >= a.value())
            && p.win.hi.as_ref().is_none_or(|b| t < b.value());
        if inside {
            let c = cplx::ceval(&p.g, &|n| (n == x).then_some(cplx::C::new(t, 0.0)));
            total = cplx::C::new(total.re + c.re, total.im + c.im);
        }
    }
    Some(total)
}

/// An answer as pieces; None with δ in it.
fn outs_pieces(outs: &[Out]) -> Option<Vec<Piece>> {
    outs.iter()
        .map(|o| match o {
            Out::Plain(s) => Some(Piece {
                g: s.clone(),
                win: Window::ALL,
                delta: None,
            }),
            Out::Step { coef, at, right } => Some(Piece {
                g: coef.clone(),
                win: if *right {
                    Window {
                        lo: Some(at.clone()),
                        hi: None,
                    }
                } else {
                    Window {
                        lo: None,
                        hi: Some(at.clone()),
                    }
                },
                delta: None,
            }),
            Out::Delta { .. } => None,
        })
        .collect()
}

/// The transform worked out numerically at a few points against the
/// answer, one way or (when that integral doesn't settle) the other.
fn check(pieces: &[Piece], v: &str, outs: &[Out], w: &str, which: Which) -> Option<bool> {
    let answer = outs_pieces(outs);
    let half = |ps: &[Piece]| -> Vec<Piece> {
        ps.iter()
            .filter_map(|q| {
                q.win
                    .meet(&Window {
                        lo: Some(n(0)),
                        hi: None,
                    })
                    .ok()
                    .flatten()
                    .map(|win| Piece { win, ..q.clone() })
            })
            .collect()
    };
    let expi = |sign: f64, p: f64| move |t: f64| cplx::C::new((p * t).cos(), sign * (p * t).sin());
    let tau = 2.0 * std::f64::consts::PI;
    let scaled = |c: cplx::C, k: f64| cplx::C::new(c.re * k, c.im * k);
    // (the integral, the value it should have) at p, each way round.
    let way = |p: f64, first: bool| -> Option<(cplx::C, cplx::C)> {
        let ans = answer.as_deref()?;
        match (which, first) {
            (Which::Forward, true) => Some((
                integral_num(pieces, v, &expi(-1.0, p))?,
                pieces_value(ans, w, p)?,
            )),
            (Which::Forward, false) => Some((
                scaled(integral_num(ans, w, &expi(1.0, p))?, 1.0 / tau),
                pieces_value(pieces, v, p)?,
            )),
            (Which::Inverse, true) => Some((
                integral_num(ans, w, &expi(-1.0, p))?,
                pieces_value(pieces, v, p)?,
            )),
            (Which::Inverse, false) => Some((
                scaled(integral_num(pieces, v, &expi(1.0, p))?, 1.0 / tau),
                pieces_value(ans, w, p)?,
            )),
            (Which::Hilbert, _) => None,
            (_, _) if p <= 0.0 => None,
            (Which::Cosine | Which::Sine | Which::InverseCosine | Which::InverseSine, _) => {
                let cos = matches!(which, Which::Cosine | Which::InverseCosine);
                let forward_kind = matches!(which, Which::Cosine | Which::Sine);
                let k = move |t: f64| {
                    cplx::C::new(if cos { (p * t).cos() } else { (p * t).sin() }, 0.0)
                };
                // F = ∫₀^∞ f·trig and f = (2/π)∫₀^∞ F·trig.
                let (from, from_var, to, to_var, factor) = match (forward_kind, first) {
                    (true, true) => (half(pieces), v, ans.to_vec(), w, 1.0),
                    (true, false) => (half(ans), w, pieces.to_vec(), v, 2.0 / std::f64::consts::PI),
                    (false, true) => (half(pieces), v, ans.to_vec(), w, 2.0 / std::f64::consts::PI),
                    (false, false) => (half(ans), w, pieces.to_vec(), v, 1.0),
                };
                Some((
                    scaled(integral_num(&from, from_var, &k)?, factor),
                    pieces_value(&to, to_var, p)?,
                ))
            }
        }
    };
    let close = |a: cplx::C, b: cplx::C| {
        let size = 1.0 + b.re.abs() + b.im.abs();
        ((a.re - b.re).abs() + (a.im - b.im).abs()) / size < 1e-5
    };
    for first in [true, false] {
        let mut passed = 0;
        let mut failed = false;
        for p in [0.7, 1.9, -1.3, 2.6] {
            let Some((num, ans)) = way(p, first) else {
                continue;
            };
            if !(num.re.is_finite()
                && num.im.is_finite()
                && ans.re.is_finite()
                && ans.im.is_finite())
            {
                continue;
            }
            if close(num, ans) {
                passed += 1;
            } else {
                failed = true;
            }
        }
        if failed {
            return Some(false);
        }
        if passed >= 2 {
            return Some(true);
        }
    }
    None
}

// ---- The Hilbert transform ----------------------------------------------------------

/// ℋ{f}(x) = (1/π) p.v.∫ f(τ)/(x − τ) dτ: cos → sin, sin → −cos, a
/// constant → 0, and a ratio of polynomials by partial fractions in s = ix,
/// each piece times i or −i by the half plane its pole is in.
fn hilbert(pieces: &[Piece], v: &str, original: &str, st: &mut Steps) -> super::Done {
    let vl = name(v);
    st.push(
        "The Hilbert transform is this principal-value integral",
        format!(
            "\\mathcal{{H}}\\left\\{{f\\right\\}}\\left({vl}\\right)=\\frac{{1}}{{\\pi}}\\operatorname{{p.v.}}\\int_{{-\\infty}}^{{\\infty}}\\frac{{f\\left(\\tau\\right)}}{{{vl}-\\tau}}d\\tau,\\quad f={}",
            original
        ),
    );
    let mut terms = Vec::new();
    for p in pieces {
        if !p.win.is_all() || p.delta.is_some() {
            return Err(
                "Solve can take the Hilbert transform of ratios of polynomials, sines and cosines"
                    .into(),
            );
        }
        terms.extend(spread(&p.g, v));
    }
    let hv = |inner: &str| format!("\\mathcal{{H}}\\left\\{{{inner}\\right\\}}");
    let mut out = Vec::new();
    let mut only_rational = true;
    for t in &terms {
        let (c, h) = constant_part(t, v);
        let shown = latex(t);
        if !h.has(v) {
            st.push(
                "The Hilbert transform of a constant is 0",
                format!("{}=0", hv(&shown)),
            );
            continue;
        }
        let trig = match &h {
            Sym::Fn(f @ (Func::Cos | Func::Sin), arg) => linear(arg, v).map(|(b, a)| (*f, a, b)),
            _ => None,
        };
        if let Some((f, a, _)) = trig {
            only_rational = false;
            let sa = sign_of(&a).ok_or("Solve can't tell the sign of the frequency")?;
            let Sym::Fn(_, arg) = &h else { unreachable!() };
            let r = match f {
                Func::Cos => mul(vec![
                    n(sa as i128),
                    c.clone(),
                    func(Func::Sin, (**arg).clone()),
                ]),
                _ => mul(vec![
                    n(-(sa as i128)),
                    c.clone(),
                    func(Func::Cos, (**arg).clone()),
                ]),
            };
            st.push(
                "Table: $\\mathcal{H}\\{\\cos ax\\}=\\sin ax$ and $\\mathcal{H}\\{\\sin ax\\}=-\\cos ax$, for $a>0$",
                format!("{}={}", hv(&shown), latex(&r)),
            );
            out.push(r);
            continue;
        }
        if !is_ratio_of_polys(&h, v) {
            return Err(format!(
                "Solve can take the Hilbert transform of ratios of polynomials, sines and cosines, not ${}$",
                latex(&h)
            ));
        }
        // Centre the bottom first: ℋ{f(x − a)} = ℋ{f}(x − a).
        let (_, bottom) = num_den(&h);
        let centre = poly::coeffs(&bottom, v)
            .filter(|c| c.len() >= 3)
            .and_then(|c| {
                let d = c.len() - 1;
                (!c[d - 1].is_zero()).then(|| {
                    super::nice(&neg(div(
                        c[d - 1].clone(),
                        mul2(n(d as i128), c[d].clone()),
                    )))
                })
            });
        let h = match &centre {
            Some(a) => super::nice(&together(&h.subs_var(v, &add2(var(v), a.clone())))),
            None => h.clone(),
        };
        // s = ix, so x = −is.
        let sname = "s";
        let i = var("i");
        let g = super::nice(&h.subs_var(v, &neg(mul2(i.clone(), var(sname)))));
        let (re, im) =
            cplx::cparts(&together(&g), false).ok_or("Solve couldn't split this fraction")?;
        let mut done = Vec::new();
        for (part, unit) in [(re, n(1)), (im, i.clone())] {
            if part.is_zero() {
                continue;
            }
            let (q, fr) = apart(&part, sname)
                .ok_or("Solve couldn't split this fraction into partial fractions")?;
            if q.has(sname) {
                return Err("A polynomial part has no Hilbert transform".into());
            }
            for f in fr {
                let factor = hilbert_factor(&f, sname).ok_or("A pole on the real line: this Hilbert transform needs more than partial fractions")?;
                done.push(mul(vec![unit.clone(), factor, f]));
            }
        }
        let mut back = super::nice(&add(done).subs_var(sname, &mul2(i.clone(), var(v))));
        if let Some(a) = &centre {
            back = super::nice(&back.subs_var(v, &sub(var(v), a.clone())));
        }
        let r = tidy_complex(&mul2(c.clone(), back));
        st.push(
            format!(
                "{}Put $s=i{vl}$ and split into partial fractions: a piece whose pole is in the upper half plane is multiplied by $i$, one in the lower half plane by $-i$",
                match &centre {
                    Some(a) => format!("Shift by ${}$ to centre the bottom ($\\mathcal{{H}}$ commutes with shifts). ", latex(a)),
                    None => String::new(),
                }
            ),
            format!("{}={}", hv(&shown), latex(&r)),
        );
        out.push(r);
    }
    let mut total = tidy_complex(&add(out));
    let mut quiet = Steps::new();
    let best = tidy::final_form(&total, &mut quiet);
    if !best.has("i") {
        total = best;
    }
    if total.has("i") {
        return Err("The Hilbert transform came out complex, which means a step went wrong; Solve won't show it".into());
    }
    let shown = latex(&total);
    st.push(
        "So",
        format!("\\mathcal{{H}}\\left\\{{f\\right\\}}\\left({vl}\\right)={shown}"),
    );
    let check = only_rational
        .then(|| hilbert_check(pieces, &total, v))
        .flatten();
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
    Ok((
        format!("\\mathcal{{H}}\\left\\{{f\\right\\}}\\left({vl}\\right)={shown}"),
        Some(shown),
    ))
}

/// i or −i for one partial fraction in s = ix: the pole s = r is at x = −ir.
fn hilbert_factor(t: &Sym, s: &str) -> Option<Sym> {
    let mut base = None;
    for f in t.factors() {
        if let Sym::Pow(b, e) = &f {
            if b.has(s) && e.as_q().is_some_and(|q| q.n < 0) {
                base = Some((**b).clone());
            }
        }
    }
    let base = base.or_else(|| Some(num_den(t).1))?;
    let c = poly::coeffs(&base, s)?;
    let im_x = match c.len() {
        // b1 s + b0 = 0 at s = r = −b0/b1, x = −ir: Im x = −r.
        2 => div(c[0].clone(), c[1].clone()),
        // s² + ps + q: s = −p/2 ± i…, Im x = p/2.
        3 => div(c[1].clone(), mul2(n(2), c[2].clone())),
        _ => return None,
    };
    let sg = sign_of(&im_x)?;
    if sg == 0.0 {
        return None;
    }
    // Pole above: the piece is analytic below, ℋ = i·piece.
    Some(if sg > 0.0 { var("i") } else { neg(var("i")) })
}

/// ℋ{f}(y) = (1/π)∫₀^∞ (f(y − t) − f(y + t))/t dt, with t = u/(1 − u).
fn hilbert_check(pieces: &[Piece], answer: &Sym, v: &str) -> Option<bool> {
    let f = add(pieces.iter().map(|p| p.g.clone()).collect());
    let mut passed = 0;
    for y in [0.7, -1.3, 2.4] {
        let num = (0..400)
            .map(|k| {
                let (a, b) = (k as f64 / 400.0 * 0.9999, (k + 1) as f64 / 400.0 * 0.9999);
                crate::calculus::integrate(
                    &mut |u| {
                        let t = (u / (1.0 - u)).max(1e-9);
                        let d = (f.at(v, y - t) - f.at(v, y + t)) / t;
                        d / ((1.0 - u) * (1.0 - u))
                    },
                    a,
                    b,
                )
            })
            .sum::<f64>()
            / std::f64::consts::PI;
        let want = answer.at(v, y);
        if !num.is_finite() || !want.is_finite() {
            continue;
        }
        if (num - want).abs() > 1e-4 * (1.0 + want.abs()) {
            return Some(false);
        }
        passed += 1;
    }
    (passed >= 2).then_some(true)
}
