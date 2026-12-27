//! Differential equations solved exactly, by the methods they are taught
//! with: direct integration, separating the variables, integrating
//! factors, Bernoulli and homogeneous substitutions, exact equations,
//! characteristic equations with undetermined coefficients or variation of
//! parameters, Cauchy–Euler equations, reduction of order, and linear
//! systems by eigenvalues. Every answer is checked by putting it back into
//! the equation before it is shown.

use super::diff::{derivative, paren};
use super::integrate::{antiderivative, ii};
use super::latex::{latex, name};
use super::poly;
use super::solve::{self, Outcome};
use super::sym::*;
use super::{nice, out_of_time, Steps};
mod char_roots;
mod conditions;
mod exact_homogeneous;
mod first_order;
mod particular;
mod special;
mod systems;
use char_roots::*;
use conditions::*;
pub(crate) use conditions::{all_roots, apply_conditions, simplest_sol, verify_near};
use exact_homogeneous::*;
use first_order::bernoulli;
use first_order::*;
pub(crate) use particular::uc_shape;
use particular::*;
pub(crate) use special::polynomial_solutions;
use special::*;
pub use systems::solve_system;
use systems::*;

/// y(x₀) = values[0], y'(x₀) = values[1], …
#[derive(Clone, Debug)]
pub struct Conditions {
    pub x0: Sym,
    pub values: Vec<Sym>,
    /// Which derivative each value gives, and where, when they aren't all
    /// at x₀ in order (y(0) = 0, y(π) = 1). Empty: values[k] = y⁽ᵏ⁾(x₀).
    pub points: Vec<(usize, Sym)>,
}

impl Conditions {
    /// Which derivative values[k] gives, and at which x.
    pub fn at(&self, k: usize) -> (usize, Sym) {
        self.points
            .get(k)
            .cloned()
            .unwrap_or_else(|| (k, self.x0.clone()))
    }

    /// Whether the values are y, y', … all at x₀: an initial point.
    pub fn at_one_point(&self) -> bool {
        (0..self.values.len()).all(|k| self.at(k) == (k, self.x0.clone()))
    }
}

/// A solution: y = f (one or more branches), or an equation in x and y.
#[derive(Clone, Debug)]
pub enum Sol {
    Explicit(Vec<Sym>),
    Implicit(Sym, Sym),
}

thread_local! {
    /// Singular solutions found on the way (Clairaut envelopes), as
    /// left = right in x and y, so a starting point can be checked on them.
    static SINGULAR: std::cell::RefCell<Vec<(Sym, Sym)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The constants of integration handed out so far.
struct Ctx {
    numbered: bool,
    made: Vec<String>,
    avoid: Vec<String>,
}

impl Ctx {
    fn constant(&mut self) -> String {
        let mut k = self.made.len() + 1;
        loop {
            let c = if self.numbered {
                format!("C_{k}")
            } else if k == 1 {
                "C".to_owned()
            } else {
                format!("C_{k}")
            };
            if !self.avoid.contains(&c) && !self.made.contains(&c) {
                self.made.push(c.clone());
                return c;
            }
            k += 1;
        }
    }
}

pub fn dname(dep: &str, k: usize) -> String {
    format!("{dep}{}", "'".repeat(k))
}

fn is_dep(dep: &str, n: &str) -> bool {
    n.strip_prefix(dep)
        .is_some_and(|rest| rest.chars().all(|c| c == '\''))
}

fn free_of_dep(s: &Sym, dep: &str) -> bool {
    !s.names().iter().any(|n| is_dep(dep, n))
}

fn same(a: &Sym, b: &Sym) -> bool {
    a == b || nice(&expand(&sub(a.clone(), b.clone()))).is_zero()
}

/// `+ s` or `- s` to follow another term, or nothing for zero.
fn signed(s: &Sym) -> String {
    if s.is_zero() {
        String::new()
    } else if s.is_negative() {
        latex(s)
    } else {
        format!("+{}", latex(s))
    }
}

fn eq_latex(l: &Sym, r: &Sym) -> String {
    format!("{}={}", latex(l), latex(r))
}

/// Whether `s` is zero for every value of its letters, tested at points.
fn zero_everywhere(s: &Sym) -> bool {
    if nice(s).is_zero() {
        return true;
    }
    let names = s.names();
    let mut finite = 0;
    for trial in 0..6 {
        let env = |n: &str| {
            names
                .iter()
                .position(|m| m == n)
                .map(|i| 0.37 + 0.61 * ((i * 7 + trial * 3) % 11) as f64 / 3.0)
        };
        let v = s.eval(&env);
        if v.is_finite() {
            if v.abs() > 1e-8 {
                return false;
            }
            finite += 1;
        }
    }
    finite >= 3
}

// ---- Tidying ------------------------------------------------------------------------

/// e^(a + k ln u) = uᵏ e^a, so integrating factors and solutions read
/// simply. `drop_abs` writes e^(ln|x|) as x rather than |x|.
pub fn tidy_exp(s: &Sym, drop_abs: bool) -> Sym {
    match s {
        Sym::Pow(b, e) if **b == var("e") => {
            let e = tidy_exp(e, drop_abs);
            let mut keep = Vec::new();
            let mut out = Vec::new();
            for t in expand(&e).terms() {
                let (c, rest) = split_coef(&t);
                match &rest {
                    Sym::Fn(Func::Ln, u) if c.is_num() => {
                        let u = match &**u {
                            Sym::Fn(Func::Abs, inner) if drop_abs => (**inner).clone(),
                            u => u.clone(),
                        };
                        out.push(pow(u, c));
                    }
                    _ => keep.push(t),
                }
            }
            if out.is_empty() {
                return exp(e);
            }
            out.push(exp(add(keep)));
            mul(out)
        }
        Sym::Add(xs) => add(xs.iter().map(|x| tidy_exp(x, drop_abs)).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(|x| tidy_exp(x, drop_abs)).collect()),
        Sym::Pow(a, b) => pow(tidy_exp(a, drop_abs), tidy_exp(b, drop_abs)),
        Sym::Fn(f, a) => func(*f, tidy_exp(a, drop_abs)),
        other => other.clone(),
    }
}

/// ln|u| as ln u, where any one antiderivative will do.
fn log_abs_dropped(s: &Sym) -> Sym {
    match s {
        Sym::Fn(Func::Ln, u) => match &**u {
            Sym::Fn(Func::Abs, inner) => func(Func::Ln, log_abs_dropped(inner)),
            u => func(Func::Ln, log_abs_dropped(u)),
        },
        Sym::Add(xs) => add(xs.iter().map(log_abs_dropped).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(log_abs_dropped).collect()),
        Sym::Pow(a, b) => pow(log_abs_dropped(a), log_abs_dropped(b)),
        Sym::Fn(f, a) => func(*f, log_abs_dropped(a)),
        other => other.clone(),
    }
}

/// Folds what the constant `c` is multiplied by, shifted by or raised to
/// into `c` itself: ±e^(H + C) is C e^H, and 2C + 3 is C.
fn absorb(s: &Sym, c: &str, scale: bool) -> Sym {
    if solve::occurrences(s, c) != 1 {
        return s.clone();
    }
    let cv = var(c);
    let is_constant_multiple = |t: &Sym| {
        let k = div(t.clone(), cv.clone());
        !k.has(c) && k.is_constant() && !k.is_zero()
    };
    match s {
        Sym::Add(ts) => {
            let mut out = Vec::new();
            let mut plain = false;
            for t in ts {
                if !t.has(c) {
                    out.push(t.clone());
                } else if is_constant_multiple(t) {
                    plain = true;
                } else {
                    let a = absorb(t, c, scale);
                    if a == cv {
                        plain = true;
                    } else {
                        out.push(a);
                    }
                }
            }
            if plain {
                out.retain(|t| !t.is_constant());
                out.push(cv);
            }
            add(out)
        }
        Sym::Mul(fs) => {
            let mut out = Vec::new();
            for f in fs {
                if !f.has(c) {
                    out.push(f.clone());
                    continue;
                }
                match f {
                    Sym::Pow(b, e) if **b == var("e") => {
                        let e2 = absorb(e, c, scale);
                        if e2.terms().contains(&cv) {
                            out.push(cv.clone());
                            out.push(exp(sub(e2, cv.clone())));
                        } else {
                            out.push(exp(e2));
                        }
                    }
                    f => out.push(absorb(f, c, scale)),
                }
            }
            if out.contains(&cv) {
                out.retain(|f| !f.is_constant());
            }
            mul(out)
        }
        Sym::Pow(b, _) if **b == var("e") => absorb(&Sym::Mul(vec![s.clone()]), c, scale),
        // √(x²/2 + 2C) = √(1/2)·√(x² + 4C), so the C can take in the 4.
        Sym::Pow(b, e) if matches!(**b, Sym::Add(_)) && !e.has(c) => {
            let lead = b.terms().into_iter().find(|t| !t.has(c));
            match lead.map(|t| split_coef(&t).0) {
                Some(k) if scale && k.is_num() && !k.is_one() && !k.is_zero() => {
                    let inner = absorb(&expand(&div((**b).clone(), k.clone())), c, scale);
                    mul2(pow(k, (**e).clone()), pow(inner, (**e).clone()))
                }
                _ => pow(absorb(b, c, scale), (**e).clone()),
            }
        }
        Sym::Pow(b, e) => pow(absorb(b, c, scale), absorb(e, c, scale)),
        Sym::Fn(f, a) => func(*f, absorb(a, c, scale)),
        other => other.clone(),
    }
}

fn absorb_all(s: &Sym, consts: &[String]) -> Sym {
    let mut out = s.clone();
    for c in consts {
        let (a, b) = (absorb(&out, c, false), absorb(&out, c, true));
        for cand in [a, b] {
            if cand != out {
                let cand = flat_nice(&cand);
                if latex(&cand).len() < latex(&out).len() {
                    out = cand;
                }
            }
        }
        // -C is as good a constant as C.
        if out.has(c) && out.size() < 80 {
            let flipped = flat_nice(&out.subs_var(c, &neg(var(c))));
            let (f, o) = (latex(&flipped), latex(&out));
            let minuses = |t: &str| t.matches('-').count();
            if f.len() < o.len() || (f.len() == o.len() && minuses(&f) < minuses(&o)) {
                out = flipped;
            }
        }
    }
    out
}

/// The shorter of an expression and its multiplied-out form, without
/// putting it over one denominator: C₁eˣ + C₂e⁻ˣ reads better as it is.
fn flat_nice(s: &Sym) -> Sym {
    let x = expand(s);
    if latex(&x).len() < latex(s).len() {
        x
    } else {
        s.clone()
    }
}

// ---- Checking -----------------------------------------------------------------------

/// A made-up value for each letter other than x and the unknown function.
fn env_value(names: &[String], n: &str, trial: usize) -> Option<f64> {
    names
        .iter()
        .position(|m| m == n)
        .map(|i| 0.55 + 0.37 * ((i + 2 * trial) % 7) as f64)
}

/// Whether y = f solves `eq` = 0, tested at points with made-up values for
/// the constants.
fn verify(eq: &Sym, dep: &str, x: &str, order: usize, f: &Sym) -> bool {
    if f.has("i") || out_of_time() {
        return false;
    }
    // Multiplied out at each step, derivatives of e^(ax)cos(bx) stay small.
    let mut ds = vec![expand(f)];
    for _ in 0..order {
        if out_of_time() {
            return false;
        }
        let d = expand(&derivative(ds.last().unwrap(), x));
        ds.push(d);
    }
    let mut names: Vec<String> = eq.names();
    names.extend(f.names());
    names.retain(|n| n != x && !is_dep(dep, n));
    names.sort();
    names.dedup();
    // √y in the equation: a squared solution such as y = (x³ + C)² solves
    // it only where x³ + C ≥ 0, so points on the other branch (where the
    // equation holds with −√y) are skipped, not failures.
    let other_branch = super::tidy::map(eq, &|t| match t {
        Sym::Pow(b, e) if b.has(dep) && e.as_q().is_some_and(|q| q.d == 2) => Some(neg(t.clone())),
        _ => None,
    });
    let branchy = other_branch != *eq;
    let mut passed = 0;
    for (trial, x0) in [0.31, 0.87, 1.43, 2.11, -0.6, 3.3, -1.7, 0.013, 0.037, 0.052]
        .into_iter()
        .enumerate()
    {
        let base = |n: &str| {
            if n == x {
                Some(x0)
            } else {
                env_value(&names, n, trial % 2)
            }
        };
        let dv: Vec<f64> = ds.iter().map(|d| d.eval(&base)).collect();
        if dv.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let r = eq.eval(&|n: &str| {
            if is_dep(dep, n) {
                dv.get(n.len() - dep.len()).copied()
            } else {
                base(n)
            }
        });
        if !r.is_finite() {
            continue;
        }
        let scale = dv.iter().fold(1.0f64, |m, v| m.max(v.abs()));
        if r.abs() > 1e-6 * scale {
            if branchy {
                let r2 = other_branch.eval(&|n: &str| {
                    if is_dep(dep, n) {
                        dv.get(n.len() - dep.len()).copied()
                    } else {
                        base(n)
                    }
                });
                if r2.is_finite() && r2.abs() <= 1e-6 * scale {
                    continue;
                }
            }
            return false;
        }
        passed += 1;
    }
    passed >= 2
}

/// Whether ψ(x, y) = C solves y' = F: ψₓ + ψ_y F = 0 at points.
fn verify_implicit(psi: &Sym, f: &Sym, dep: &str, x: &str) -> bool {
    let check = add2(derivative(psi, x), mul2(derivative(psi, dep), f.clone()));
    let mut names = check.names();
    names.retain(|n| n != x && n != dep);
    let mut passed = 0;
    for (x0, y0) in [
        (0.31, 0.53),
        (0.87, 1.21),
        (1.43, -0.7),
        (2.11, 0.37),
        (-0.6, 0.8),
    ] {
        let v = check.eval(&|n: &str| {
            if n == x {
                Some(x0)
            } else if n == dep {
                Some(y0)
            } else {
                env_value(&names, n, 0)
            }
        });
        if v.is_finite() {
            if v.abs() > 1e-6 {
                return false;
            }
            passed += 1;
        }
    }
    passed >= 2
}

// ---- Integration with working ----------------------------------------------------

/// ∫ f d`v`, with the working written down under a heading.
fn integrate(f: &Sym, v: &str, heading: Option<String>, st: &mut Steps) -> Option<Sym> {
    let mark = st.mark();
    if let Some(h) = heading {
        st.push(h, ii(f, v));
    }
    match antiderivative(f, v, st) {
        Some(r) => Some(nice(&r)),
        None => {
            st.undo(mark);
            None
        }
    }
}

// ---- Entry -------------------------------------------------------------------------

/// Solves `eq` = 0, a differential equation of order `order` in `dep`(x).
/// Returns the solution, the constants in it, and the steps.
pub fn solve_ode(
    eq: &Sym,
    order: usize,
    conditions: Option<&Conditions>,
    st: &mut Steps,
) -> Result<(String, Option<String>), String> {
    let (dep, x) = ("y", "x");
    let mut avoid = eq.names();
    avoid.retain(|n| !is_dep(dep, n));
    let mut ctx = Ctx {
        numbered: order > 1,
        made: Vec::new(),
        avoid,
    };
    SINGULAR.with(|s| s.borrow_mut().clear());
    // Impulses and switches on the right of a first-order equation go
    // through the constant-coefficient method, which starts each at its
    // point.
    let impulses = order == 1
        && linear_coeffs(eq, dep, 1).is_some_and(|(_, g)| super::impulse::has_impulse(&g, x));
    let sol = match order {
        1 if impulses => higher_order(eq, order, dep, x, &mut ctx, st),
        1 => first_order(eq, dep, x, &mut ctx, st),
        _ => higher_order(eq, order, dep, x, &mut ctx, st),
    };
    let sol = sol.or_else(|| {
        let mark = st.mark();
        // Without conditions only a non-constant polynomial is worth
        // giving (constants are just the equilibria); with conditions the
        // polynomial must meet them.
        let found = polynomial_solutions(eq, order, dep, x, st)
            .map(|fs| {
                fs.into_iter()
                    .filter(|f| match conditions {
                        Some(c) => meets(f, x, c),
                        None => f.has(x),
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|fs| !fs.is_empty())
            .map(Sol::Explicit);
        if found.is_none() {
            st.undo(mark);
        }
        found
    });
    let Some(sol) = sol else {
        if out_of_time() {
            return Err("This took too long, so Solve stopped".into());
        }
        return Err(
            "Solve couldn't find an exact solution for this differential equation; the graph still draws it numerically"
                .into(),
        );
    };
    let yv = var(dep);
    let tidy = |s: &Sym| absorb_all(s, &ctx.made);
    let folded = match &sol {
        Sol::Explicit(fs) => Sol::Explicit(fs.iter().map(tidy).collect()),
        Sol::Implicit(l, r) => Sol::Implicit(tidy(l), tidy(r)),
    };
    let changed = match (&sol, &folded) {
        (Sol::Explicit(a), Sol::Explicit(b)) => a != b,
        (Sol::Implicit(a, b), Sol::Implicit(c, d)) => a != c || b != d,
        _ => false,
    };
    let sol = if changed && valid(&folded, eq, dep, x, order) {
        folded
    } else {
        sol
    };
    let sol = simplest_sol(sol, eq, dep, x, order, st);
    let general = match &sol {
        Sol::Explicit(fs) => fs
            .iter()
            .map(|f| eq_latex(&yv, f))
            .collect::<Vec<_>>()
            .join("\\quad\\text{or}\\quad "),
        Sol::Implicit(l, r) => eq_latex(l, r),
    };
    let consts: Vec<String> = ctx
        .made
        .iter()
        .filter(|c| match &sol {
            Sol::Explicit(fs) => fs.iter().any(|f| f.has(c)),
            Sol::Implicit(l, r) => l.has(c) || r.has(c),
        })
        .cloned()
        .collect();
    let list = consts
        .iter()
        .map(|c| format!("${}$", name(c)))
        .collect::<Vec<_>>()
        .join(", ");
    st.push(
        match consts.len() {
            0 => "So the solution is".to_owned(),
            1 => format!("So the general solution is, for any constant {list}"),
            _ => format!("So the general solution is, for any constants {list}"),
        },
        general.clone(),
    );
    let answer_of = |sol: &Sol| match sol {
        Sol::Explicit(fs) if fs.len() == 1 => Some(eq_latex(&yv, &fs[0])),
        // y = ±f graphs as y² = f².
        Sol::Explicit(fs) if fs.len() == 2 && same(&fs[0], &neg(fs[1].clone())) => Some(eq_latex(
            &powi(yv.clone(), 2),
            &nice(&expand(&powi(fs[0].clone(), 2))),
        )),
        Sol::Explicit(_) => None,
        Sol::Implicit(l, r) => Some(eq_latex(l, r)),
    };
    if let Some(cond) = conditions {
        if !consts.is_empty() {
            if let Some(p) = apply_conditions(&sol, &consts, cond, Some((eq, order)), dep, x, st) {
                let p = simplest_sol(p, eq, dep, x, order, st);
                let shown = match &p {
                    Sol::Explicit(fs) => fs
                        .iter()
                        .map(|f| eq_latex(&yv, f))
                        .collect::<Vec<_>>()
                        .join("\\quad\\text{or}\\quad "),
                    Sol::Implicit(l, r) => eq_latex(l, r),
                };
                // A singular solution through the same point is a second
                // solution there.
                let (x0, y0) = (cond.x0.clone(), cond.values.first().cloned());
                let through: Vec<(Sym, Sym)> = SINGULAR.with(|s| s.borrow().clone());
                let mut also = Vec::new();
                if let (Some(y0), true) = (y0, cond.at_one_point() && order == 1) {
                    for (l, r) in through {
                        let lv = l.subs_var(dep, &y0).value();
                        let rv = r.subs_var(x, &x0).value();
                        if lv.is_finite() && (lv - rv).abs() < 1e-9 * (1.0 + lv.abs()) {
                            also.push(eq_latex(&l, &r));
                        }
                    }
                }
                if !also.is_empty() {
                    st.push(
                        "The singular solution passes through the same point, so it is a second solution through it",
                        also.join("\\quad\\text{or}\\quad "),
                    );
                    let both = format!(
                        "{shown}\\quad\\text{{or}}\\quad {}",
                        also.join("\\quad\\text{or}\\quad ")
                    );
                    return Ok((both, answer_of(&p)));
                }
                return Ok((shown, answer_of(&p)));
            }
        }
    }
    Ok((general, answer_of(&sol)))
}
