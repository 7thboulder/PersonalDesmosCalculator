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

/// An explicit solution with each y = f in its simplest form, the working
/// shown, kept only if it still solves the equation.
pub(crate) fn simplest_sol(
    sol: Sol,
    eq: &Sym,
    dep: &str,
    x: &str,
    order: usize,
    st: &mut Steps,
) -> Sol {
    let Sol::Explicit(fs) = &sol else { return sol };
    let mark = st.mark();
    let yv = var(dep);
    let mut out = Vec::new();
    for f in fs {
        let mut quiet = Steps::new();
        let g = super::tidy::final_form(f, &mut quiet);
        for step in quiet.into_steps() {
            st.push(step.note, format!("{}={}", latex(&yv), step.latex));
        }
        out.push(g);
    }
    let tidied = Sol::Explicit(out);
    if valid(&tidied, eq, dep, x, order) {
        tidied
    } else {
        st.undo(mark);
        sol
    }
}

/// Whether a tidied solution still solves the equation.
fn valid(sol: &Sol, eq: &Sym, dep: &str, x: &str, order: usize) -> bool {
    match sol {
        Sol::Explicit(fs) => fs.iter().all(|f| verify(eq, dep, x, order, f)),
        Sol::Implicit(..) => true,
    }
}

/// Finds the constants that make the solution pass through the initial
/// point with the given initial derivatives.
pub(crate) fn apply_conditions(
    sol: &Sol,
    consts: &[String],
    cond: &Conditions,
    eq: Option<(&Sym, usize)>,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sol> {
    let mark = st.mark();
    let n = consts.len();
    // Fewer conditions than constants fix only some of them (a linear
    // equation's): the rest stay free.
    let m = cond.values.len().min(n);
    if m == 0 || (m < n && cond.points.is_empty()) {
        return None;
    }
    let x0 = &cond.x0;
    // One constant is fixed by the value of y itself.
    if n == 1 && cond.at(0).0 != 0 {
        return None;
    }
    let shown: Vec<String> = (0..m)
        .map(|k| {
            let (order, at) = cond.at(k);
            format!(
                "{}\\left({}\\right)={}",
                name(&dname(dep, order)),
                latex(&at),
                latex(&cond.values[k])
            )
        })
        .collect();
    st.push(
        match (n == 1, cond.at_one_point()) {
            (true, _) => "Use the initial condition to find the constant",
            (false, true) => "Use the initial conditions to find the constants",
            (false, false) => "Use the conditions to find the constants",
        },
        shown.join(",\\ "),
    );
    let values: Vec<Sym> = match sol {
        Sol::Implicit(l, r) => {
            if n != 1 {
                st.undo(mark);
                return None;
            }
            let at = |s: &Sym| s.subs_var(x, x0).subs_var(dep, &cond.values[0]);
            let (l0, r0) = (nice(&at(l)), nice(&at(r)));
            st.push("Put the point in", eq_latex(&l0, &r0));
            let c = pick_root(solve::solve(l0, r0, &consts[0], &mut Steps::quiet(), 0))?;
            vec![c]
        }
        Sol::Explicit(fs) => {
            // The branch that can pass through the point: one with a
            // constant that really puts it through the point (squaring can
            // bring in constants that don't), else the first that might.
            let meets = |f: &Sym, c: &Sym| {
                let back = f.subs_var(&consts[0], c).subs_var(x, x0);
                let (a, b) = (back.value(), cond.values[0].value());
                a.is_finite() && b.is_finite() && (a - b).abs() < 1e-7 * b.abs().max(1.0)
            };
            let roots_of = |f: &Sym| {
                all_roots(solve::solve(
                    nice(&f.subs_var(x, x0)),
                    cond.values[0].clone(),
                    &consts[0],
                    &mut Steps::quiet(),
                    0,
                ))
            };
            let sure = if n == 1 {
                fs.iter()
                    .find(|f| roots_of(f).iter().any(|c| meets(f, c)))
                    .cloned()
            } else {
                None
            };
            let f = sure
                .or_else(|| {
                    fs.iter()
                        .find(|f| {
                            let at = nice(&f.subs_var(x, x0));
                            n > 1 || {
                                let c = pick_root(solve::solve(
                                    at,
                                    cond.values[0].clone(),
                                    &consts[0],
                                    &mut Steps::quiet(),
                                    0,
                                ));
                                c.is_some_and(|c| {
                                    let back = f.subs_var(&consts[0], &c).subs_var(x, x0);
                                    let (a, b) = (back.value(), cond.values[0].value());
                                    !(a.is_finite() && b.is_finite())
                                        || (a - b).abs() < 1e-7 * b.abs().max(1.0)
                                })
                            }
                        })
                        .cloned()
                })
                .or_else(|| fs.first().cloned())?;
            let mut eqs: Vec<(Sym, Sym)> = Vec::new();
            let mut ds = vec![f.clone()];
            for k in 0..m {
                let (order, at) = cond.at(k);
                while ds.len() <= order {
                    let next = expand(&derivative(ds.last()?, x));
                    ds.push(next);
                }
                eqs.push((nice(&ds[order].subs_var(x, &at)), cond.values[k].clone()));
            }
            st.push(
                if cond.at_one_point() {
                    "Put the point in"
                } else {
                    "Put each condition in"
                },
                eqs.iter()
                    .map(|(l, r)| eq_latex(l, r))
                    .collect::<Vec<_>>()
                    .join(",\\ "),
            );
            let values = if n == 1 {
                // Squaring can bring in a constant whose solution passes
                // through the point but solves the equation only on the
                // other branch (√y = x² − 31 < 0 at x = 4): keep the one
                // that solves it near the point.
                let roots = all_roots(solve::solve(
                    eqs[0].0.clone(),
                    eqs[0].1.clone(),
                    &consts[0],
                    &mut Steps::quiet(),
                    0,
                ));
                let first = roots.first().cloned()?;
                let solves = |c: &Sym| {
                    eq.is_none_or(|(eq, order)| {
                        verify_near(eq, dep, x, order, &f.subs_var(&consts[0], c), x0)
                    })
                };
                let good = roots
                    .iter()
                    .find(|c| meets(&f, c) && solves(c))
                    .or_else(|| roots.iter().find(|c| solves(c)));
                if let (Some(good), true) = (good, roots.len() > 1) {
                    if *good != first {
                        let bad: Vec<String> = roots
                            .iter()
                            .filter(|c| *c != good)
                            .map(|c| format!("${}={}$", name(&consts[0]), latex(c)))
                            .collect();
                        st.push(
                            format!(
                                "Drop {}: that solution passes through the point but doesn't solve the equation there",
                                bad.join(" and ")
                            ),
                            format!("{}={}", name(&consts[0]), latex(good)),
                        );
                    }
                }
                vec![good.cloned().unwrap_or(first)]
            } else if m == n && cond.points.is_empty() {
                // The constants appear linearly in a linear equation's solution.
                let rows: Vec<Vec<Sym>> = eqs
                    .iter()
                    .map(|(l, r)| {
                        let mut row: Vec<Sym> =
                            consts.iter().map(|c| nice(&derivative(l, c))).collect();
                        let rest = consts.iter().fold(l.clone(), |s, c| s.subs_var(c, &n0()));
                        row.push(nice(&sub(r.clone(), rest)));
                        row
                    })
                    .collect();
                solve_linear_sym(rows, n)?
            } else {
                // Conditions typed as rows: some constants may stay free,
                // and conditions that are all 0 may only allow nonzero
                // solutions for some values of a letter (eigenvalues).
                let Some((fixed, f)) = fit_linear(&f, &eqs, consts, x, st) else {
                    st.undo(mark);
                    return None;
                };
                let names: Vec<String> = fixed.iter().map(|(c, _)| c.clone()).collect();
                let values: Vec<Sym> = fixed.into_iter().map(|(_, v)| v).collect();
                let sol = Sol::Explicit(vec![f]);
                return finish_conditions(sol, &names, values, cond, dep, x, st, mark);
            };
            let sol = Sol::Explicit(vec![f]);
            return finish_conditions(sol, consts, values, cond, dep, x, st, mark);
        }
    };
    finish_conditions(sol.clone(), consts, values, cond, dep, x, st, mark)
}

/// Fits the constants of y = f, in which they appear linearly, to the
/// equations `eqs` (each yᵏ at a point = value): the constants fixed, as
/// (name, value) with any free constant left in the value, and f (with a
/// letter put in when only some of its values allow a nonzero solution).
fn fit_linear(
    f: &Sym,
    eqs: &[(Sym, Sym)],
    consts: &[String],
    x: &str,
    st: &mut Steps,
) -> Option<(Vec<(String, Sym)>, Sym)> {
    // The constants must appear linearly.
    let linear = eqs.iter().all(|(l, _)| {
        consts.iter().all(|c| {
            let d = nice(&derivative(l, c));
            consts.iter().all(|c2| !d.has(c2))
        })
    });
    if !linear {
        return None;
    }
    let rows: Vec<Vec<Sym>> = eqs
        .iter()
        .map(|(l, r)| {
            let mut row: Vec<Sym> = consts.iter().map(|c| nice(&derivative(l, c))).collect();
            let rest = consts.iter().fold(l.clone(), |s, c| s.subs_var(c, &n0()));
            row.push(nice(&sub(r.clone(), rest)));
            row
        })
        .collect();
    let homogeneous = rows.iter().all(|r| zero_everywhere(&r[consts.len()]));
    let (fixed, pivots) = solve_linear_free(rows.clone(), consts)?;
    let trivial = homogeneous && fixed.len() == consts.len();
    // Conditions that are all 0 and fix every constant give y = 0, unless
    // a letter makes a pivot 0: then those values give nonzero solutions.
    if trivial {
        for pv in &pivots {
            // The letter of the equation (λ, k), not one only in the
            // conditions (L).
            let letters: Vec<String> = pv
                .names()
                .into_iter()
                .filter(|n| n != x && !consts.contains(n) && !is_constant_name(n) && f.has(n))
                .collect();
            let [p] = letters.as_slice() else { continue };
            let int = if f.has("n") || pv.has("n") { "k" } else { "n" };
            // c·sin g = 0 when g = nπ; c·cos g = 0 when g = π/2 + nπ.
            let mut zero_at = None;
            super::trigint::walk(pv, &mut |t| {
                if zero_at.is_some() {
                    return;
                }
                if let Sym::Fn(func @ (Func::Sin | Func::Cos), g) = t {
                    let rest = nice(&div(pv.clone(), t.clone()));
                    if !rest.has(p) && g.has(p) {
                        let k = mul2(var(int), pi());
                        let at = if matches!(func, Func::Sin) {
                            k
                        } else {
                            add(vec![div(pi(), n(2)), k])
                        };
                        zero_at = Some(((**g).clone(), nice(&at)));
                    }
                }
            });
            let Some((g, at)) = zero_at else { continue };
            let Outcome::Roots(roots) =
                solve::solve(g.clone(), at.clone(), p, &mut Steps::quiet(), 0)
            else {
                continue;
            };
            let Some(root) = roots.into_iter().find(|r| r.has(int)) else {
                continue;
            };
            // With g = nπ (or π/2 + nπ) put in, sin g (or cos g) is 0.
            // The factor of g with the letter in it (√λ in L√λ) is
            // replaced whole, so √λ = nπ/L rather than √(n²π²/L²).
            let core = match &g {
                Sym::Mul(fs) => {
                    let with: Vec<&Sym> = fs.iter().filter(|f| f.has(p)).collect();
                    match with.as_slice() {
                        [one] => (*one).clone(),
                        _ => g.clone(),
                    }
                }
                _ => g.clone(),
            };
            let core_value = nice(&mul2(at.clone(), div(core.clone(), g.clone())));
            let put = |s: &Sym| {
                let s = super::tidy::map(s, &|t| (*t == core).then(|| core_value.clone()));
                let s = nice(&s.subs_var(p, &root));
                nice(&super::tidy::map(&s, &|t| match t {
                    Sym::Fn(Func::Sin | Func::Cos, h)
                        if zero_everywhere(&sub((**h).clone(), at.clone())) =>
                    {
                        Some(n(0))
                    }
                    _ => None,
                }))
            };
            let rows2: Vec<Vec<Sym>> = rows.iter().map(|r| r.iter().map(put).collect()).collect();
            let Some((fixed2, _)) = solve_linear_free(rows2, consts) else {
                continue;
            };
            if fixed2.len() == consts.len() {
                continue;
            }
            st.push(
                format!(
                    "The conditions are all 0, so every constant is 0 and $y=0$, unless ${}=0$, which leaves a constant free",
                    latex(pv)
                ),
                format!("{}=0", latex(pv)),
            );
            st.push(
                format!("Nonzero solutions need, for whole numbers ${int}$"),
                format!("{}={}", name(p), latex(&root)),
            );
            return Some((fixed2, put(f)));
        }
    }
    // Dividing by a pivot with a letter in it (sin L) assumes it isn't 0.
    let assumed: Vec<String> = pivots
        .iter()
        .filter(|pv| {
            pv.names()
                .iter()
                .any(|n| n != x && !consts.contains(n) && !is_constant_name(n))
        })
        .map(|pv| format!("{}\\ne0", latex(pv)))
        .collect();
    if !assumed.is_empty() {
        st.push(
            "Finding the constants divided by a letter's expression, so this holds when",
            assumed.join(",\\ "),
        );
    }
    Some((fixed, f.clone()))
}

/// Solves linear equations in the constants (rows of coefficients, then
/// the right side), leaving a constant free when no equation fixes it.
/// Gives the fixed constants with their values (in the free ones) and the
/// pivots divided by.
fn solve_linear_free(
    mut rows: Vec<Vec<Sym>>,
    consts: &[String],
) -> Option<(Vec<(String, Sym)>, Vec<Sym>)> {
    let n = consts.len();
    let zero = |s: &Sym| zero_everywhere(s);
    let mut r = 0;
    let mut pivot_cols: Vec<(usize, usize)> = Vec::new();
    let mut pivots = Vec::new();
    for col in 0..n {
        if r == rows.len() {
            break;
        }
        let Some(p) = (r..rows.len()).find(|&i| !zero(&rows[i][col])) else {
            continue;
        };
        rows.swap(r, p);
        let pv = rows[r][col].clone();
        pivots.push(pv.clone());
        for k in col..=n {
            rows[r][k] = nice(&div(rows[r][k].clone(), pv.clone()));
        }
        for i in 0..rows.len() {
            if i != r && !zero(&rows[i][col]) {
                let f = rows[i][col].clone();
                for k in col..=n {
                    let v = sub(rows[i][k].clone(), mul2(f.clone(), rows[r][k].clone()));
                    rows[i][k] = nice(&expand(&v));
                }
            }
        }
        pivot_cols.push((r, col));
        r += 1;
        if out_of_time() {
            return None;
        }
    }
    // Leftover rows must say 0 = 0.
    if rows[r..].iter().any(|row| !zero(&row[n])) {
        return None;
    }
    let is_pivot = |c: usize| pivot_cols.iter().any(|&(_, pc)| pc == c);
    let fixed = pivot_cols
        .iter()
        .map(|&(i, col)| {
            let mut v = rows[i][n].clone();
            for c in 0..n {
                if !is_pivot(c) && !zero(&rows[i][c]) {
                    v = sub(v, mul2(rows[i][c].clone(), var(&consts[c])));
                }
            }
            (consts[col].clone(), nice(&expand(&v)))
        })
        .collect();
    Some((fixed, pivots))
}

fn n0() -> Sym {
    n(0)
}

#[allow(clippy::too_many_arguments)]
fn finish_conditions(
    sol: Sol,
    consts: &[String],
    values: Vec<Sym>,
    cond: &Conditions,
    dep: &str,
    x: &str,
    st: &mut Steps,
    mark: usize,
) -> Option<Sol> {
    let values: Vec<Sym> = values.iter().map(nice).collect();
    if values
        .iter()
        .any(|v| v.has("i") || matches!(v, Sym::Real(r) if !r.is_finite()))
    {
        st.undo(mark);
        return None;
    }
    st.push(
        "So",
        consts
            .iter()
            .zip(&values)
            .map(|(c, v)| format!("{}={}", name(c), latex(v)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let put = |s: &Sym| {
        let mut out = s.clone();
        for (c, v) in consts.iter().zip(&values) {
            out = out.subs_var(c, v);
        }
        nice(&out)
    };
    let out = match sol {
        Sol::Explicit(fs) => Sol::Explicit(fs.iter().map(put).collect()),
        Sol::Implicit(l, r) => Sol::Implicit(put(&l), put(&r)),
    };
    // |g(x)| with g of one sign at x₀: on the interval through the
    // starting point the bars come off.
    let x0v = cond.x0.value();
    let unbar = |s: &Sym| -> Sym {
        let mut signs: Vec<(Sym, f64)> = Vec::new();
        super::trigint::walk(s, &mut |t| {
            if let Sym::Fn(Func::Abs, g) = t {
                let at = g.at(x, x0v);
                if g.has(x) && at.is_finite() && at != 0.0 {
                    signs.push(((**g).clone(), at.signum()));
                }
            }
        });
        if signs.is_empty() {
            return s.clone();
        }
        super::tidy::map(s, &|t| match t {
            Sym::Fn(Func::Abs, g) => signs.iter().find(|(h, _)| *h == **g).map(|(h, sg)| {
                if *sg > 0.0 {
                    h.clone()
                } else {
                    neg(h.clone())
                }
            }),
            _ => None,
        })
    };
    let before = out.clone();
    let out = match out {
        Sol::Explicit(fs) => Sol::Explicit(fs.iter().map(|f| nice(&unbar(f))).collect()),
        Sol::Implicit(l, r) => Sol::Implicit(nice(&unbar(&l)), nice(&unbar(&r))),
    };
    let unbarred = match (&before, &out) {
        (Sol::Explicit(a), Sol::Explicit(b)) => a != b,
        (Sol::Implicit(a, b), Sol::Implicit(c, d)) => a != c || b != d,
        _ => false,
    };
    let shown = match &out {
        Sol::Explicit(fs) => eq_latex(&var(dep), &fs[0]),
        Sol::Implicit(l, r) => eq_latex(l, r),
    };
    st.push(
        if cond.at_one_point() {
            format!(
                "Put the constants back: the solution through $\\left({},{}\\right)$ is",
                latex(&cond.x0),
                latex(&cond.values[0])
            )
        } else {
            "Put the constants back: the solution that meets the conditions is".to_owned()
        },
        shown,
    );
    if unbarred {
        st.push(
            format!(
                "The solution lives on the interval through ${}={}$, where what is inside each $|\\ |$ keeps the sign it has there, so the bars come off",
                name(x),
                latex(&cond.x0)
            ),
            "",
        );
    }
    Some(out)
}

pub(crate) fn all_roots(o: Outcome) -> Vec<Sym> {
    match o {
        Outcome::Roots(rs) => {
            // A constant only fixed up to a period (C = kπ in tan(x + C))
            // gives the same solution for every k: take k = 0.
            let mut out: Vec<Sym> = Vec::new();
            for r in rs {
                let r = if r.has("k") || r.has("n") {
                    nice(&r.subs_var("k", &n(0)).subs_var("n", &n(0)))
                } else {
                    r
                };
                if !out.contains(&r) {
                    out.push(r);
                }
            }
            // Plain values first.
            out.sort_by_key(|r| !r.is_constant());
            out
        }
        _ => Vec::new(),
    }
}

/// Whether y = f solves `eq` = 0 just beside x₀ (on both sides where it
/// is defined), for a particular solution.
pub(crate) fn verify_near(eq: &Sym, dep: &str, x: &str, order: usize, f: &Sym, x0: &Sym) -> bool {
    let x0 = x0.value();
    if !x0.is_finite() || f.has("i") {
        return false;
    }
    let mut ds = vec![f.clone()];
    for _ in 0..order {
        if out_of_time() {
            return true;
        }
        let d = derivative(ds.last().unwrap(), x);
        ds.push(d);
    }
    let h = 1e-3 * x0.abs().max(1.0);
    let mut passed = 0;
    for at in [x0 + h, x0 - h, x0 + 3.0 * h, x0 - 3.0 * h] {
        let dv: Vec<f64> = ds
            .iter()
            .map(|d| d.eval(&|n: &str| (n == x).then_some(at)))
            .collect();
        if dv.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let r = eq.eval(&|n: &str| {
            if is_dep(dep, n) {
                dv.get(n.len() - dep.len()).copied()
            } else if n == x {
                Some(at)
            } else {
                None
            }
        });
        if !r.is_finite() {
            continue;
        }
        let scale = dv.iter().fold(1.0f64, |m, v| m.max(v.abs()));
        if r.abs() > 1e-6 * scale {
            return false;
        }
        passed += 1;
    }
    passed >= 1
}

fn pick_root(o: Outcome) -> Option<Sym> {
    all_roots(o).into_iter().next()
}

/// Gaussian elimination over symbolic expressions; `rows` are augmented
/// with the right-hand side and may be more than `n`.
fn solve_linear_sym(mut rows: Vec<Vec<Sym>>, n: usize) -> Option<Vec<Sym>> {
    let zero = |s: &Sym| zero_everywhere(s);
    let mut r = 0;
    let mut pivots = Vec::new();
    for col in 0..n {
        let Some(p) = (r..rows.len()).find(|&i| !zero(&rows[i][col])) else {
            return None;
        };
        rows.swap(r, p);
        let pv = rows[r][col].clone();
        for k in col..=n {
            rows[r][k] = nice(&div(rows[r][k].clone(), pv.clone()));
        }
        for i in 0..rows.len() {
            if i != r && !zero(&rows[i][col]) {
                let f = rows[i][col].clone();
                for k in col..=n {
                    let v = sub(rows[i][k].clone(), mul2(f.clone(), rows[r][k].clone()));
                    rows[i][k] = nice(&expand(&v));
                }
            }
        }
        pivots.push(r);
        r += 1;
        if out_of_time() {
            return None;
        }
    }
    // Leftover rows must say 0 = 0.
    if rows[r..].iter().any(|row| !zero(&row[n])) {
        return None;
    }
    Some(pivots.iter().map(|&i| rows[i][n].clone()).collect())
}

// ---- First order -------------------------------------------------------------------

/// Tries one method, keeping its working only when it finds a solution.
fn attempt(st: &mut Steps, f: impl FnOnce(&mut Steps) -> Option<Sol>) -> Option<Sol> {
    let mark = st.mark();
    let r = f(st);
    if r.is_none() {
        st.undo(mark);
    }
    r
}

fn first_order(eq: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let yp = dname(dep, 1);
    let c = poly::coeffs(eq, &yp);
    let (f, mn) = match c.as_deref() {
        Some([c0, c1]) if !c1.has(&yp) && !c1.is_zero() => (
            nice(&div(neg(c0.clone()), c1.clone())),
            Some((c0.clone(), c1.clone())),
        ),
        _ => match solve::solve(eq.clone(), n(0), &yp, &mut Steps::quiet(), 0) {
            Outcome::Roots(rs) if rs.len() == 1 && !rs[0].has(&yp) => {
                // y − xy′ = √(y⁴ + x⁴y′²) has one root for y′ but is
                // Clairaut's equation in 1/x and 1/y, with a singular
                // solution too.
                if c.is_none() {
                    if let Some(sol) = attempt(st, |st| clairaut(eq, dep, x, ctx, st)) {
                        return Some(sol);
                    }
                }
                (nice(&rs[0]), None)
            }
            Outcome::Roots(rs)
                if rs.len() == 2 && rs.iter().all(|r| !r.has(&yp) && !r.has("i")) =>
            {
                if let Some(sol) = attempt(st, |st| clairaut(eq, dep, x, ctx, st)) {
                    return Some(sol);
                }
                return attempt(st, |st| branches(&rs, dep, x, ctx, st));
            }
            _ => return attempt(st, |st| clairaut(eq, dep, x, ctx, st)),
        },
    };
    let ypv = var(&yp);
    let shown = eq_latex(&ypv, &f);
    if !same(eq, &sub(ypv.clone(), f.clone())) {
        st.push(format!("Solve for ${}$", name(&yp)), shown.clone());
    }
    let check = |sol: &Sol| match sol {
        Sol::Explicit(fs) => fs.iter().all(|g| verify(eq, dep, x, 1, g)),
        Sol::Implicit(l, r) => verify_implicit(&sub(l.clone(), r.clone()), &f, dep, x),
    };
    let made = ctx.made.len();
    let mut tries: Vec<Box<dyn FnMut(&mut Steps, &mut Ctx) -> Option<Sol>>> = vec![
        Box::new(|st, ctx| direct(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| linear_first(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| separable(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| bernoulli(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| {
            let (m, nn) = mn.clone().unwrap_or((neg(f.clone()), n(1)));
            exact(&m, &nn, dep, x, ctx, st)
        }),
        Box::new(|st, ctx| homogeneous(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| shifted_homogeneous(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| linear_combination(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| substituted(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| {
            // y' = −P/Q as P dx + Q dy = 0, for an integrating factor of
            // the original pair.
            let (top, bottom) = num_den(&neg(f.clone()));
            if bottom.is_one() {
                return None;
            }
            exact(&top, &bottom, dep, x, ctx, st)
        }),
    ];
    for t in tries.iter_mut() {
        if out_of_time() {
            return None;
        }
        ctx.made.truncate(made);
        if let Some(sol) = attempt(st, |st| t(st, ctx).filter(check)) {
            return Some(sol);
        }
    }
    ctx.made.truncate(made);
    None
}

/// y' = f(x): integrate both sides.
fn direct(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    if !free_of_dep(f, dep) {
        return None;
    }
    let r = integrate(
        f,
        x,
        Some(format!(
            "The right side has no ${}$, so integrate both sides",
            name(dep)
        )),
        st,
    )?;
    let c = ctx.constant();
    let y = add2(r, var(&c));
    Some(Sol::Explicit(vec![y]))
}

/// The coefficients P, Q when f = P·y + Q with P, Q free of y.
fn linear_in(f: &Sym, dep: &str) -> Option<(Sym, Sym)> {
    let c = poly::coeffs(f, dep)?;
    if c.len() != 2 || c.iter().any(|k| !free_of_dep(k, dep)) {
        return None;
    }
    Some((c[1].clone(), c[0].clone()))
}

/// y' + P y = Q, by the integrating factor e^(∫P dx).
fn linear_first(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let (a, q) = linear_in(f, dep)?;
    let p = nice(&neg(a));
    let yv = var(dep);
    st.push(
        format!(
            "This is linear in ${}$: write it as ${}+P\\left({}\\right){}=Q\\left({}\\right)$",
            name(dep),
            name(&dname(dep, 1)),
            name(x),
            name(dep),
            name(x)
        ),
        format!(
            "{}{}={}",
            name(&dname(dep, 1)),
            signed(&mul2(p.clone(), yv.clone())),
            latex(&q)
        ),
    );
    let int_p = nice(&antiderivative(&p, x, &mut Steps::quiet())?);
    let mu = nice(&tidy_exp(&exp(log_abs_dropped(&int_p)), true));
    let shown_mu = if exp(int_p.clone()) == mu {
        latex(&mu)
    } else {
        format!("e^{{{}}}={}", latex(&int_p), latex(&mu))
    };
    st.push(
        format!(
            "The integrating factor is $\\mu=e^{{\\int P\\ d{}}}$ (any one will do, so absolute values can go)",
            name(x)
        ),
        format!("\\mu={shown_mu}"),
    );
    let rhs = nice(&mul2(mu.clone(), q.clone()));
    st.push(
        format!(
            "Multiply both sides by $\\mu$: the left side is then the derivative of $\\mu {}$",
            name(dep)
        ),
        format!(
            "\\frac{{d}}{{d{}}}\\left[{}\\right]={}",
            name(x),
            latex(&mul2(mu.clone(), yv.clone())),
            latex(&rhs)
        ),
    );
    let r = if rhs.is_zero() {
        n(0)
    } else {
        integrate(&rhs, x, Some("Integrate both sides".into()), st)?
    };
    let c = ctx.constant();
    let total = add2(r, var(&c));
    st.push(
        "With the constant of integration",
        eq_latex(&mul2(mu.clone(), yv.clone()), &total),
    );
    let y = nice(&expand(&div(total, mu.clone())));
    let y = nice(&y);
    st.push(format!("Divide by ${}$", latex(&mu)), eq_latex(&yv, &y));
    Some(Sol::Explicit(vec![y]))
}

/// A product's factors, with e^(a + b) as e^a and e^b so they can be told
/// apart.
fn split_exp(s: &Sym) -> Vec<Sym> {
    s.factors()
        .into_iter()
        .flat_map(|f| match &f {
            Sym::Pow(b, e) if **b == var("e") && matches!(**e, Sym::Add(_)) => {
                e.terms().into_iter().map(exp).collect()
            }
            _ => vec![f],
        })
        .collect()
}

/// f(x, y) as f(x)·g(y), when it splits.
fn separate(f: &Sym, dep: &str, x: &str) -> Option<(Sym, Sym)> {
    let try_factors = |s: &Sym| -> Option<(Sym, Sym)> {
        let (mut fx, mut gy) = (Vec::new(), Vec::new());
        for k in split_exp(s) {
            match (k.has(x), !free_of_dep(&k, dep)) {
                (true, true) => return None,
                (_, true) => gy.push(k),
                _ => fx.push(k),
            }
        }
        Some((mul(fx), mul(gy)))
    };
    for form in [
        f.clone(),
        solve::common_factor(&expand(f)),
        together(f),
        solve::common_factor(&together(f)),
    ] {
        if let Some(p) = try_factors(&form) {
            return Some(p);
        }
    }
    // f(x, y) f(x₀, y₀) = f(x, y₀) f(x₀, y) for every x and y when it splits.
    for (x0, y0) in [(1, 1), (0, 0), (1, 0), (0, 1), (2, 1), (1, 2), (2, 3)] {
        let at = f.subs_var(x, &n(x0)).subs_var(dep, &n(y0));
        if zero_everywhere(&at) || !at.eval(&|_| Some(0.7)).is_finite() {
            continue;
        }
        let g = nice(&f.subs_var(x, &n(x0)));
        let h = nice(&div(f.subs_var(dep, &n(y0)), at));
        if zero_everywhere(&sub(mul2(g.clone(), h.clone()), f.clone())) {
            return Some((h, g));
        }
        break;
    }
    None
}

/// y' = f(x) g(y): ∫ dy/g(y) = ∫ f(x) dx.
fn separable(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let (fx, gy) = separate(f, dep, x)?;
    if free_of_dep(&gy, dep) {
        return None;
    }
    let left = nice(&div(n(1), gy.clone()));
    let yv = var(dep);
    st.push(
        "Separate the variables: everything with $y$ on the left, everything with $x$ on the right"
            .replace("$y$", &format!("${}$", name(dep)))
            .replace("$x$", &format!("${}$", name(x))),
        format!(
            "{}\\ d{}={}\\ d{}",
            paren(&left),
            name(dep),
            paren(&fx),
            name(x)
        ),
    );
    let gl = integrate(&left, dep, Some("Integrate the left side".into()), st)?;
    let hr = integrate(&fx, x, Some("Integrate the right side".into()), st)?;
    let c = ctx.constant();
    let rhs = add2(hr, var(&c));
    st.push(
        "Put the sides together, with one constant for both",
        eq_latex(&gl, &rhs),
    );
    Some(explicit(gl, rhs, dep, &[c], st).unwrap_or_else(|(l, r)| Sol::Implicit(l, r))).inspect(
        |_s| {
            let _ = &yv;
        },
    )
}

/// Solves l = r for y when Solve can, folding constants together.
fn explicit(
    l: Sym,
    r: Sym,
    dep: &str,
    consts: &[String],
    st: &mut Steps,
) -> Result<Sol, (Sym, Sym)> {
    let (l, r) = unlog(l, r, consts, st);
    let roots = match solve::solve(l.clone(), r.clone(), dep, &mut Steps::quiet(), 0) {
        Outcome::Roots(rs) => rs,
        _ => return Err((l, r)),
    };
    if roots.is_empty()
        || roots.len() > 2
        || roots
            .iter()
            .any(|r| r.has("k") || r.has("n") || r.has(dep) || r.has("i"))
    {
        return Err((l, r));
    }
    let yv = var(dep);
    let raw: Vec<Sym> = roots.iter().map(nice).collect();
    st.push(
        format!("Solve for ${}$", name(dep)),
        raw.iter()
            .map(|f| eq_latex(&yv, f))
            .collect::<Vec<_>>()
            .join("\\quad\\text{or}\\quad "),
    );
    let mut out: Vec<Sym> = Vec::new();
    for f in &raw {
        let g = nice(&absorb_all(&tidy_exp(f, false), consts));
        if !out.iter().any(|h| same(h, &g)) {
            out.push(g);
        }
    }
    if out != raw {
        st.push(
            "A constant times, plus or raised to a number is just another constant, so rename it",
            out.iter()
                .map(|f| eq_latex(&yv, f))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
    }
    Ok(Sol::Explicit(out))
}

/// a ln|u| + b ln|v| = H + C becomes uᵃ vᵇ = C e^H: the logs combine, e
/// is raised to both sides, and ±e^C is just another constant.
fn unlog(l: Sym, r: Sym, consts: &[String], st: &mut Steps) -> (Sym, Sym) {
    let [c] = consts else { return (l, r) };
    let cv = var(c);
    if !r.terms().contains(&cv) || l.has(c) {
        return (l, r);
    }
    let mut parts = Vec::new();
    for t in l.terms() {
        let (k, rest) = split_coef(&t);
        let Sym::Fn(Func::Ln, u) = rest else {
            return (l, r);
        };
        if !k.is_num() {
            return (l, r);
        }
        let u = match *u {
            Sym::Fn(Func::Abs, inner) => *inner,
            u => u,
        };
        parts.push(pow(u, k));
    }
    let left = nice(&mul(parts));
    let right = nice(&mul2(cv.clone(), tidy_exp(&exp(sub(r, cv)), true)));
    st.push(
        format!(
            "Combine the logarithms and raise $e$ to both sides; $\\pm e^{{{0}}}$ is just another constant, so call it ${0}$ again",
            name(c)
        ),
        eq_latex(&left, &right),
    );
    (left, right)
}

/// The powers of y in f and their coefficients, when every term is a
/// coefficient free of y times a power of y.
fn powers_of(f: &Sym, dep: &str) -> Option<Vec<(Q, Sym)>> {
    let mut out: Vec<(Q, Sym)> = Vec::new();
    for t in expand(f).terms() {
        let mut k = Q::ZERO;
        let mut rest = Vec::new();
        for fac in t.factors() {
            match &fac {
                Sym::Var(v) if v == dep => k = k.add(Q::ONE)?,
                Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == dep) => {
                    k = k.add(e.as_q()?)?
                }
                other if !free_of_dep(other, dep) => return None,
                other => rest.push(other.clone()),
            }
        }
        match out.iter_mut().find(|(q, _)| *q == k) {
            Some(p) => p.1 = add2(p.1.clone(), mul(rest)),
            None => out.push((k, mul(rest))),
        }
    }
    Some(out)
}

/// y' = P y + Q yⁿ: v = y^(1-n) makes it linear.
fn bernoulli(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let ps = powers_of(f, dep)?;
    let a = ps
        .iter()
        .find(|(k, _)| *k == Q::ONE)
        .map(|(_, c)| c.clone())
        .unwrap_or(n(0));
    let others: Vec<&(Q, Sym)> = ps.iter().filter(|(k, _)| *k != Q::ONE).collect();
    let [(k, b)] = others.as_slice() else {
        return None;
    };
    if *k == Q::ZERO || b.is_zero() {
        return None;
    }
    let one_minus = Q::ONE.sub(*k)?;
    let v = if dep == "v" { "w" } else { "v" };
    let vv = var(v);
    let kk = Sym::Num(*k);
    st.push(
        format!(
            "This is a Bernoulli equation, ${}={}$: substitute ${}={}^{{{}}}$ to make it linear",
            name(&dname(dep, 1)),
            latex(&add2(
                mul2(a.clone(), var(dep)),
                mul2(b.clone(), pow(var(dep), kk))
            )),
            name(v),
            name(dep),
            latex(&Sym::Num(one_minus))
        ),
        eq_latex(
            &var(&dname(v, 1)),
            &mul(vec![
                Sym::Num(one_minus),
                pow(var(dep), Sym::Num(k.neg())),
                var(&dname(dep, 1)),
            ]),
        ),
    );
    let fv = nice(&mul2(
        Sym::Num(one_minus),
        add2(mul2(a.clone(), vv.clone()), b.clone()),
    ));
    st.push(
        format!(
            "Put in ${}'$ to get a linear equation in ${}$",
            name(dep),
            name(v)
        ),
        eq_latex(&var(&dname(v, 1)), &fv),
    );
    let Sol::Explicit(vs) = linear_first(&fv, v, x, ctx, st)? else {
        return None;
    };
    let back = nice(&pow(vs[0].clone(), Sym::Num(Q::ONE.div(one_minus)?)));
    st.push(
        format!(
            "Undo the substitution: ${}={}^{{{}}}$",
            name(dep),
            name(v),
            latex(&Sym::Num(Q::ONE.div(one_minus)?))
        ),
        eq_latex(&var(dep), &back),
    );
    Some(Sol::Explicit(vec![back]))
}

/// M + N y' = 0 with M_y = N_x, or made so by an integrating factor that
/// depends on x or y alone: the solution is ψ = C.
fn exact(m: &Sym, nn: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let (mut m, mut nn) = (nice(m), nice(nn));
    let gap = |m: &Sym, nn: &Sym| sub(derivative(m, dep), derivative(nn, x));
    let dyx = |m: &Sym, nn: &Sym| {
        format!(
            "\\frac{{\\partial M}}{{\\partial {}}}={},\\ \\frac{{\\partial N}}{{\\partial {}}}={}",
            name(dep),
            latex(&nice(&derivative(m, dep))),
            name(x),
            latex(&nice(&derivative(nn, x)))
        )
    };
    let form = |m: &Sym, nn: &Sym| {
        format!(
            "{}\\ d{}+{}\\ d{}=0",
            paren(m),
            name(x),
            paren(nn),
            name(dep)
        )
    };
    if !zero_everywhere(&gap(&m, &nn)) {
        // An integrating factor μ(x) or μ(y).
        let g = gap(&m, &nn);
        let px = nice(&div(g.clone(), nn.clone()));
        let py = nice(&div(neg(g), m.clone()));
        // The simplifier may not cancel y out of (M_y − N_x)/N; when its
        // values don't change with y, it is a function of x alone.
        let px = if !free_of_dep(&px, dep) && depends_only_on(&px, x, dep) {
            let one = nice(&px.subs_var(dep, &n(1)));
            simple_rate(&one, x).unwrap_or(one)
        } else {
            px
        };
        let mu = if !px.is_zero() && free_of_dep(&px, dep) {
            let i = antiderivative(&px, x, &mut Steps::quiet())?;
            (nice(&tidy_exp(&exp(log_abs_dropped(&i)), true)), x)
        } else if !py.is_zero() && !py.has(x) {
            let i = antiderivative(&py, dep, &mut Steps::quiet())?;
            (nice(&tidy_exp(&exp(log_abs_dropped(&i)), true)), dep)
        } else {
            return None;
        };
        st.push(
            format!(
                "Write it as $M\\ d{}+N\\ d{}=0$. It isn't exact, but multiplying by $\\mu\\left({}\\right)={}$ makes it so",
                name(x),
                name(dep),
                name(mu.1),
                latex(&mu.0)
            ),
            form(&m, &nn),
        );
        m = nice(&mul2(mu.0.clone(), m));
        nn = nice(&mul2(mu.0, nn));
        if !zero_everywhere(&gap(&m, &nn)) {
            return None;
        }
        st.push(
            "Multiplied through, the cross derivatives now match",
            format!("{},\\quad {}", form(&m, &nn), dyx(&m, &nn)),
        );
    } else {
        if free_of_dep(&m, dep) && nn.is_one() {
            return None;
        }
        st.push(
            format!(
                "Write it as $M\\ d{}+N\\ d{}=0$. The cross derivatives match, so it is exact",
                name(x),
                name(dep)
            ),
            format!("{},\\quad {}", form(&m, &nn), dyx(&m, &nn)),
        );
    }
    let psi_x = integrate(
        &m,
        x,
        Some(format!(
            "Find $\\psi$ with $\\psi_{{{}}}=M$: integrate $M$ with respect to ${}$",
            name(x),
            name(x)
        )),
        st,
    )?;
    let h_prime = nice(&expand(&sub(nn.clone(), derivative(&psi_x, dep))));
    if h_prime.has(x) && !zero_everywhere(&derivative(&h_prime, x)) {
        return None;
    }
    let h = if h_prime.is_zero() {
        n(0)
    } else {
        integrate(
            &h_prime,
            dep,
            Some(format!(
                "Add $h\\left({}\\right)$ so that $\\psi_{{{}}}=N$, which needs $h'={}$",
                name(dep),
                name(dep),
                latex(&h_prime)
            )),
            st,
        )?
    };
    let psi = nice(&add2(psi_x, h));
    let c = ctx.constant();
    st.push(
        "The solution is $\\psi = C$".replace('C', &name(&c)),
        eq_latex(&psi, &var(&c)),
    );
    Some(explicit(psi, var(&c), dep, &[c], st).unwrap_or_else(|(l, r)| Sol::Implicit(l, r)))
}

/// y' = F(y/x): y = vx makes it separable.
fn homogeneous(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    if !f.has(x) || free_of_dep(f, dep) {
        return None;
    }
    // F(tx, ty) = F(x, y).
    for t in [2, 3] {
        let scaled = f
            .subs_var(x, &mul2(n(t), var("\u{3}x")))
            .subs_var(dep, &mul2(n(t), var("\u{3}y")))
            .subs_var("\u{3}x", &var(x))
            .subs_var("\u{3}y", &var(dep));
        if !zero_everywhere(&sub(scaled, f.clone())) {
            return None;
        }
    }
    let v = if dep == "v" { "w" } else { "v" };
    let vv = var(v);
    let fv = nice(
        &f.subs_var(dep, &mul2(vv.clone(), var(x)))
            .subs_var(x, &n(1)),
    );
    let fv = if fv.has(x) { return None } else { fv };
    st.push(
        format!(
            "The right side only depends on ${}/{}$, so substitute ${}={}{}$, with ${}'={}+{}{}'$",
            name(dep),
            name(x),
            name(dep),
            name(v),
            name(x),
            name(dep),
            name(v),
            name(x),
            name(v)
        ),
        eq_latex(&add2(vv.clone(), mul2(var(x), var(&dname(v, 1)))), &fv),
    );
    let g = nice(&sub(fv, vv.clone()));
    if g.is_zero() {
        return None;
    }
    let left = nice(&div(n(1), g));
    st.push(
        "Separate the variables",
        format!(
            "{}\\ d{}=\\frac{{1}}{{{}}}\\ d{}",
            paren(&left),
            name(v),
            name(x),
            name(x)
        ),
    );
    let gl = integrate(&left, v, Some("Integrate the left side".into()), st)?;
    let hr = func(Func::Ln, func(Func::Abs, var(x)));
    let c = ctx.constant();
    let rhs = add2(hr, var(&c));
    st.push(
        "Integrate the right side and put them together",
        eq_latex(&gl, &rhs),
    );
    let ratio = div(var(dep), var(x));
    let l = nice(&gl.subs_var(v, &ratio));
    st.push(
        format!("Put ${}={}/{}$ back", name(v), name(dep), name(x)),
        eq_latex(&l, &rhs),
    );
    Some(explicit(l, rhs, dep, &[c], st).unwrap_or_else(|(l, r)| Sol::Implicit(l, r)))
}

/// y′ = F((a₁x + b₁y + c₁)/(a₂x + b₂y + c₂)) with the lines crossing at
/// (h, k): x = X + h, y = Y + k makes it homogeneous in X and Y.
fn shifted_homogeneous(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let (top, bottom) = num_den(f);
    let line = |s: &Sym| -> Option<(Sym, Sym, Sym)> {
        let cx = poly::coeffs(s, x)?;
        if cx.len() != 2 || !cx[1].is_constant() {
            return None;
        }
        let cy = poly::coeffs(&cx[0], dep)?;
        if cy.len() != 2 || !cy.iter().all(Sym::is_constant) {
            return None;
        }
        Some((cx[1].clone(), cy[1].clone(), cy[0].clone()))
    };
    let (a1, b1, c1) = line(&expand(&top))?;
    let (a2, b2, c2) = line(&expand(&bottom))?;
    if c1.is_zero() && c2.is_zero() {
        return None;
    }
    let det = nice(&sub(
        mul2(a1.clone(), b2.clone()),
        mul2(a2.clone(), b1.clone()),
    ));
    if det.is_zero() {
        return None;
    }
    // a₁h + b₁k + c₁ = 0 and a₂h + b₂k + c₂ = 0.
    let h = nice(&div(
        sub(mul2(b1.clone(), c2.clone()), mul2(b2.clone(), c1.clone())),
        det.clone(),
    ));
    let k = nice(&div(
        sub(mul2(a2.clone(), c1.clone()), mul2(a1.clone(), c2.clone())),
        det,
    ));
    let shifted = nice(
        &f.subs_var(x, &add2(var(x), h.clone()))
            .subs_var(dep, &add2(var(dep), k.clone())),
    );
    st.push(
        format!(
            "The lines on top and bottom cross at $\\left({},{}\\right)$: shift there with ${}={}+{}$, ${}={}+{}$, which leaves only $\\frac{{d{}}}{{d{}}}$ in the new letters",
            latex(&h),
            latex(&k),
            name(x),
            name(x),
            latex(&h),
            name(dep),
            name(dep),
            latex(&k),
            name(dep),
            name(x),
        ),
        eq_latex(&var(&dname(dep, 1)), &shifted),
    );
    let sol = homogeneous(&shifted, dep, x, ctx, st)?;
    let back_x = sub(var(x), h.clone());
    let back_y = sub(var(dep), k.clone());
    let sol = match sol {
        Sol::Explicit(fs) => Sol::Explicit(
            fs.iter()
                .map(|g| nice(&add2(g.subs_var(x, &back_x), k.clone())))
                .collect(),
        ),
        Sol::Implicit(l, r) => {
            let at = |s: &Sym| {
                nice(
                    &s.subs_var(dep, &var("\u{3}y"))
                        .subs_var(x, &back_x)
                        .subs_var("\u{3}y", &back_y),
                )
            };
            Sol::Implicit(at(&l), at(&r))
        }
    };
    st.push(
        format!("Shift back to ${}$ and ${}$", name(x), name(dep)),
        match &sol {
            Sol::Explicit(fs) => fs
                .iter()
                .map(|g| eq_latex(&var(dep), g))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
            Sol::Implicit(l, r) => eq_latex(l, r),
        },
    );
    Some(sol)
}

/// top/bottom with a factor of the bottom, polynomial in `t` with
/// constant coefficients, dividing the top exactly (coefficients of the top
/// may hold other letters): the quotient.
fn cancel_in(s: &Sym, t: &str) -> Option<Sym> {
    let (top, bottom) = num_den(s);
    let rest: Vec<Sym> = bottom.factors().into_iter().filter(|f| !f.has(t)).collect();
    let b = nice(&div(bottom.clone(), mul(rest.clone())));
    let cb = poly::coeffs(&expand(&b), t)?;
    if cb.len() < 2 || !cb.iter().all(Sym::is_constant) {
        return None;
    }
    let mut ct = poly::coeffs(&expand(&top), t)?;
    if ct.len() < cb.len() {
        return None;
    }
    let lead = cb.last()?.clone();
    let mut q = vec![n(0); ct.len() - cb.len() + 1];
    for i in (0..q.len()).rev() {
        let c = nice(&div(ct[i + cb.len() - 1].clone(), lead.clone()));
        for (j, bj) in cb.iter().enumerate() {
            ct[i + j] = nice(&sub(ct[i + j].clone(), mul2(c.clone(), bj.clone())));
        }
        q[i] = c;
    }
    if !ct.iter().all(|c| zero_everywhere(&expand(c))) {
        return None;
    }
    Some(nice(&div(poly::build(&q, t), mul(rest))))
}

/// y′ = F(x, y) where u = g(y) (tan y, arctan y, e^{−y}, e^{y}, sin y,
/// ln y) turns it into a linear or Bernoulli equation in u, as when
/// g′(y) multiplies dy.
fn substituted(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    if !f.has(x) || free_of_dep(f, dep) {
        return None;
    }
    let u = if dep == "u" { "w" } else { "u" };
    let yv = var(dep);
    let uv = var(u);
    let has_fn = |want: &dyn Fn(&Sym) -> bool| {
        let mut found = false;
        super::trigint::walk(f, &mut |t| found |= want(t));
        found
    };
    let reads_y = |a: &Sym| a.has(dep);
    let trig = has_fn(
        &|t| matches!(t, Sym::Fn(Func::Tan | Func::Sec | Func::Cos | Func::Sin | Func::Cot, a) if reads_y(a)),
    );
    let atan = has_fn(&|t| matches!(t, Sym::Fn(Func::Atan, a) if reads_y(a)));
    let expy = has_fn(&|t| matches!(t, Sym::Pow(b, e) if **b == var("e") && reads_y(e)));
    let logy = has_fn(&|t| matches!(t, Sym::Fn(Func::Ln, a) if reads_y(a)));
    // (g(y), y in terms of u)
    let mut candidates: Vec<(Sym, Sym)> = Vec::new();
    if trig {
        candidates.push((func(Func::Tan, yv.clone()), func(Func::Atan, uv.clone())));
        candidates.push((func(Func::Sin, yv.clone()), func(Func::Asin, uv.clone())));
    }
    if atan {
        candidates.push((func(Func::Atan, yv.clone()), func(Func::Tan, uv.clone())));
    }
    if expy {
        candidates.push((exp(neg(yv.clone())), neg(func(Func::Ln, uv.clone()))));
        candidates.push((exp(yv.clone()), func(Func::Ln, uv.clone())));
    }
    if logy {
        candidates.push((func(Func::Ln, yv.clone()), exp(uv.clone())));
    }
    for (g, inv) in candidates {
        let r = super::tidy::final_form(
            &nice(&mul2(derivative(&g, dep), f.clone())),
            &mut Steps::quiet(),
        );
        // g(y) itself becomes u before the rest of y is written in u, so
        // arctan(tan u) never appears.
        let direct = super::tidy::map(&r, &|t| (*t == g).then(|| uv.clone()));
        let undo = |t: &Sym| -> Option<Sym> {
            match t {
                Sym::Fn(Func::Atan, a) => match &**a {
                    Sym::Fn(Func::Tan, b) if **b == uv => Some(uv.clone()),
                    _ => None,
                },
                Sym::Fn(Func::Tan, a) => match &**a {
                    Sym::Fn(Func::Atan, b) if **b == uv => Some(uv.clone()),
                    _ => None,
                },
                Sym::Fn(Func::Sin, a) => match &**a {
                    Sym::Fn(Func::Asin, b) if **b == uv => Some(uv.clone()),
                    _ => None,
                },
                _ => None,
            }
        };
        let put = super::tidy::map(&nice(&direct.subs_var(dep, &inv)), &undo);
        // tan u (or e^u) as one letter while common factors cancel:
        // (1 + tan²u) on top and bottom.
        let hold = "\u{3}T";
        let frozen = super::tidy::map(&put, &|t| (*t == inv).then(|| var(hold)));
        let cancelled = cancel_in(&nice(&frozen), hold)
            .unwrap_or_else(|| super::tidy::final_form(&nice(&frozen), &mut Steps::quiet()));
        let in_u = nice(&super::tidy::final_form(
            &nice(&cancelled.subs_var(hold, &inv)),
            &mut Steps::quiet(),
        ));
        if in_u.has(dep) || !in_u.has(u) {
            continue;
        }
        let linear = linear_in(&in_u, u).is_some();
        let bern = !linear && {
            let ps = powers_of(&in_u, u);
            ps.is_some_and(|ps| {
                ps.len() <= 2 && ps.iter().any(|(k, _)| *k != Q::ONE && *k != Q::ZERO)
            })
        };
        if !linear && !bern {
            continue;
        }
        let mark = st.mark();
        st.push(
            format!(
                "Substitute ${}={}$, so ${}'={}{}'$",
                name(u),
                latex(&g),
                name(u),
                paren(&nice(&derivative(&g, dep))),
                name(dep)
            ),
            eq_latex(&var(&dname(u, 1)), &in_u),
        );
        let made = ctx.made.len();
        let solved = if linear {
            linear_first(&in_u, u, x, ctx, st)
        } else {
            bernoulli(&in_u, u, x, ctx, st)
        };
        let Some(Sol::Explicit(us)) = solved else {
            ctx.made.truncate(made);
            st.undo(mark);
            continue;
        };
        let ys: Vec<Sym> = us.iter().map(|w| nice(&inv.subs_var(u, w))).collect();
        st.push(
            format!(
                "Put ${}={}$ back and solve for ${}$",
                name(u),
                latex(&g),
                name(dep)
            ),
            ys.iter()
                .map(|y| eq_latex(&yv, y))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
        return Some(Sol::Explicit(ys));
    }
    None
}

/// y′ = F(ax + by + c): with v = ax + by + c, v′ = a + bF(v), which
/// separates.
fn linear_combination(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    if !f.has(x) || free_of_dep(f, dep) {
        return None;
    }
    // A sum inside f that is linear in both x and y.
    let mut found: Option<(Sym, Sym, Sym, Sym)> = None;
    super::trigint::walk(f, &mut |t| {
        if found.is_some() || !matches!(t, Sym::Add(_)) || !t.has(x) || !t.has(dep) {
            return;
        }
        let Some(cx) = poly::coeffs(t, x) else { return };
        let Some(cy) = poly::coeffs(&cx[0], dep) else {
            return;
        };
        if cx.len() != 2 || cy.len() != 2 || !cx[1].is_constant() || !cy[1].is_constant() {
            return;
        }
        if !cy[0].is_constant() {
            return;
        }
        found = Some((t.clone(), nice(&cx[1]), nice(&cy[1]), nice(&cy[0])));
    });
    let v = if dep == "v" { "w" } else { "v" };
    let vv = var(v);
    // f in terms of v = ax + by + c, when x drops out.
    let in_v = |a: &Sym, b: &Sym, c: &Sym| -> Option<Sym> {
        let y_of = nice(&div(
            sub(sub(vv.clone(), mul2(a.clone(), var(x))), c.clone()),
            b.clone(),
        ));
        let fv = nice(&f.subs_var(dep, &y_of));
        (!fv.has(x) && !fv.has(dep)).then_some(fv)
    };
    // Multiplied out, (x + y)² hides its sum: try x + ky for small k.
    let found = found
        .filter(|(_, a, b, c)| in_v(a, b, c).is_some())
        .or_else(|| {
            [1, -1, 2, -2, 3, -3]
                .iter()
                .map(|k| (n(1), n(*k), n(0)))
                .chain([(n(1), frac(1, 2), n(0)), (n(1), frac(-1, 2), n(0))])
                .find(|(a, b, c)| in_v(a, b, c).is_some())
                .map(|(a, b, c)| {
                    (
                        nice(&add2(mul2(a.clone(), var(x)), mul2(b.clone(), var(dep)))),
                        a,
                        b,
                        c,
                    )
                })
        });
    let (l, a, b, c) = found?;
    let fv = in_v(&a, &b, &c)?;
    let vprime = nice(&add2(a.clone(), mul2(b.clone(), fv)));
    if vprime.is_zero() || !vprime.has(v) {
        return None;
    }
    st.push(
        format!(
            "The right side only depends on ${}$, so substitute ${}={}$: then ${}'={}+{}{}'$",
            latex(&l),
            name(v),
            latex(&l),
            name(v),
            latex(&a),
            paren(&b),
            name(dep)
        ),
        eq_latex(&var(&dname(v, 1)), &vprime),
    );
    let left = nice(&div(n(1), vprime));
    st.push(
        "Separate the variables",
        format!("{}\\ d{}=d{}", paren(&left), name(v), name(x)),
    );
    let gl = integrate(&left, v, Some("Integrate the left side".into()), st)?;
    let k = ctx.constant();
    let rhs = add2(var(x), var(&k));
    st.push(
        "Integrate the right side and put them together",
        eq_latex(&gl, &rhs),
    );
    let back = |s: &Sym| nice(&s.subs_var(v, &l));
    match explicit(
        gl.clone(),
        rhs.clone(),
        v,
        std::slice::from_ref(&k),
        &mut Steps::quiet(),
    ) {
        Ok(Sol::Explicit(vs)) => {
            let ys: Vec<Sym> = vs
                .iter()
                .map(|w| {
                    nice(&div(
                        sub(sub(w.clone(), mul2(a.clone(), var(x))), c.clone()),
                        b.clone(),
                    ))
                })
                .collect();
            st.push(
                format!(
                    "Solve for ${}$, then ${}$ from ${}={}$",
                    name(v),
                    name(dep),
                    name(v),
                    latex(&l)
                ),
                ys.iter()
                    .map(|y| eq_latex(&var(dep), y))
                    .collect::<Vec<_>>()
                    .join("\\quad\\text{or}\\quad "),
            );
            Some(Sol::Explicit(ys))
        }
        _ => {
            let lhs = back(&gl);
            st.push(
                format!("Put ${}={}$ back", name(v), latex(&l)),
                eq_latex(&lhs, &rhs),
            );
            Some(Sol::Implicit(lhs, rhs))
        }
    }
}

// ---- Higher order ------------------------------------------------------------------

/// The coefficients a₀ … aₙ and right side g of a linear equation
/// aₙ y⁽ⁿ⁾ + … + a₀ y = g.
fn linear_coeffs(eq: &Sym, dep: &str, order: usize) -> Option<(Vec<Sym>, Sym)> {
    let mut rest = expand(eq);
    let mut a = vec![n(0); order + 1];
    for k in (0..=order).rev() {
        let c = poly::coeffs(&rest, &dname(dep, k))?;
        if c.len() > 2 {
            return None;
        }
        if c.len() == 2 {
            if !free_of_dep(&c[1], dep) {
                return None;
            }
            a[k] = nice(&c[1]);
        }
        rest = c[0].clone();
    }
    if !free_of_dep(&rest, dep) || a[order].is_zero() {
        return None;
    }
    Some((a, nice(&neg(rest))))
}

fn operator_latex(a: &[Sym], dep: &str) -> String {
    let terms: Vec<Sym> = a
        .iter()
        .enumerate()
        .rev()
        .map(|(k, c)| mul2(c.clone(), var(&dname(dep, k))))
        .collect();
    latex(&Sym::Add(terms.into_iter().filter(|t| !t.is_zero()).collect()).flat())
}

impl Sym {
    fn flat(self) -> Sym {
        match self {
            Sym::Add(mut xs) if xs.len() == 1 => xs.pop().unwrap(),
            Sym::Add(xs) if xs.is_empty() => n(0),
            other => other,
        }
    }
}

fn higher_order(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let check = |sol: &Sol| match sol {
        Sol::Explicit(fs) => fs.iter().all(|g| verify(eq, dep, x, order, g)),
        Sol::Implicit(..) => true,
    };
    let made = ctx.made.len();
    let linear = linear_coeffs(eq, dep, order);
    let mut tries: Vec<Box<dyn FnMut(&mut Steps, &mut Ctx) -> Option<Sol>>> = Vec::new();
    tries.push(Box::new(|st, ctx| {
        repeated_integration(eq, order, dep, x, ctx, st)
    }));
    if let Some((a, g)) = linear.clone() {
        let (a2, g2) = (a.clone(), g.clone());
        let (a3, g3) = (a.clone(), g.clone());
        tries.push(Box::new(move |st, ctx| {
            constant_coefficients(&a, &g, dep, x, ctx, st)
        }));
        tries.push(Box::new(move |st, ctx| {
            cauchy_euler(&a2, &g2, dep, x, ctx, st)
        }));
        tries.push(Box::new(move |st, ctx| {
            hypergeometric(&a3, &g3, dep, x, ctx, st)
        }));
    }
    tries.push(Box::new(|st, ctx| missing_dep(eq, order, dep, x, ctx, st)));
    tries.push(Box::new(|st, ctx| missing_x(eq, order, dep, x, ctx, st)));
    for t in tries.iter_mut() {
        if out_of_time() {
            return None;
        }
        ctx.made.truncate(made);
        if let Some(sol) = attempt(st, |st| t(st, ctx).filter(check)) {
            return Some(sol);
        }
    }
    ctx.made.truncate(made);
    None
}

/// y⁽ⁿ⁾ = f(x): integrate n times.
fn repeated_integration(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let top = dname(dep, order);
    let c = poly::coeffs(eq, &top)?;
    if c.len() != 2 || !free_of_dep(&c[0], dep) || !free_of_dep(&c[1], dep) {
        return None;
    }
    let mut cur = nice(&div(neg(c[0].clone()), c[1].clone()));
    st.push(
        format!(
            "Only ${}$ appears, so integrate {} times, adding a constant each time",
            name(&top),
            order
        ),
        eq_latex(&var(&top), &cur),
    );
    for k in (0..order).rev() {
        let r = if cur.is_zero() {
            n(0)
        } else {
            integrate(&cur, x, None, st)?
        };
        let c = ctx.constant();
        cur = nice(&add2(r, var(&c)));
        st.push("Integrate", eq_latex(&var(&dname(dep, k)), &cur));
    }
    Some(Sol::Explicit(vec![cur]))
}

#[derive(Clone, Debug)]
enum Root {
    Real(Sym, usize),
    /// α ± βi.
    Complex(Sym, Sym, usize),
}

fn strip_abs(s: &Sym) -> Sym {
    match s {
        Sym::Fn(Func::Abs, a) => strip_abs(a),
        Sym::Add(xs) => add(xs.iter().map(strip_abs).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(strip_abs).collect()),
        Sym::Pow(a, b) => pow(strip_abs(a), strip_abs(b)),
        Sym::Fn(f, a) => func(*f, strip_abs(a)),
        other => other.clone(),
    }
}

/// The roots of Σ cₖ rᵏ with their multiplicities.
fn char_roots(c: &[Sym]) -> Option<Vec<Root>> {
    let mut c: Vec<Sym> = c.iter().map(nice).collect();
    while c.len() > 1 && c.last().is_some_and(Sym::is_zero) {
        c.pop();
    }
    let mut out = Vec::new();
    let zeros = c.iter().take_while(|k| k.is_zero()).count();
    if zeros > 0 {
        out.push(Root::Real(n(0), zeros));
        c.drain(..zeros);
    }
    if c.len() == 1 {
        return Some(out);
    }
    if let Some(p) = poly::rational(&c) {
        let f = poly::factor(&p)?;
        for (g, m) in &f.factors {
            let m = *m as usize;
            match g.len() {
                2 => out.push(Root::Real(frac(-g[0], g[1]), m)),
                3 => out.extend(quadratic_roots(&n(g[2]), &n(g[1]), &n(g[0]), m)),
                5 if g[1] == 0 && g[3] == 0 => {
                    out.extend(even_quartic_roots(&n(g[4]), &n(g[2]), &n(g[0]), m)?)
                }
                _ => {
                    // No exact roots: find them numerically.
                    let pf: Vec<f64> = g.iter().map(|&k| k as f64).collect();
                    for (re, im) in poly::numeric_roots(&pf) {
                        if im.abs() < 1e-12 {
                            out.push(Root::Real(Sym::Real(re), m));
                        } else if im > 0.0 {
                            out.push(Root::Complex(Sym::Real(re), Sym::Real(im), m));
                        }
                    }
                }
            }
        }
        return Some(out);
    }
    match c.len() {
        2 => out.push(Root::Real(nice(&div(neg(c[0].clone()), c[1].clone())), 1)),
        3 => out.extend(quadratic_roots(&c[2], &c[1], &c[0], 1)),
        5 if c[1].is_zero() && c[3].is_zero() => {
            out.extend(even_quartic_roots(&c[4], &c[2], &c[0], 1)?)
        }
        _ => return None,
    }
    Some(out)
}

/// a r⁴ + b r² + c, a quadratic in r².
fn even_quartic_roots(a: &Sym, b: &Sym, c: &Sym, m: usize) -> Option<Vec<Root>> {
    let mut out = Vec::new();
    for r in quadratic_roots(a, b, c, m) {
        match r {
            // r² = s.
            Root::Real(s, k) => {
                if s.is_negative() || (s.is_constant() && s.value() < 0.0) {
                    out.push(Root::Complex(n(0), nice(&strip_abs(&sqrt(neg(s)))), k));
                } else if s.is_zero() {
                    out.push(Root::Real(n(0), 2 * k));
                } else {
                    let q = nice(&strip_abs(&sqrt(s)));
                    out.push(Root::Real(q.clone(), k));
                    out.push(Root::Real(nice(&neg(q)), k));
                }
            }
            // No real r²: r⁴ + B r² + Q² = (r² + pr + Q)(r² - pr + Q) with
            // p = √(2Q - B).
            Root::Complex(..) => {
                let bb = div(b.clone(), a.clone());
                let q = nice(&sqrt(div(c.clone(), a.clone())));
                let p = nice(&sqrt(sub(mul2(n(2), q.clone()), bb)));
                out.extend(quadratic_roots(&n(1), &p, &q, m));
                out.extend(quadratic_roots(&n(1), &neg(p), &q, m));
                return Some(out);
            }
        }
    }
    Some(out)
}

fn quadratic_roots(a: &Sym, b: &Sym, c: &Sym, m: usize) -> Vec<Root> {
    let d = nice(&expand(&sub(
        powi(b.clone(), 2),
        mul(vec![n(4), a.clone(), c.clone()]),
    )));
    let two_a = mul2(n(2), a.clone());
    let alpha = nice(&div(neg(b.clone()), two_a.clone()));
    if d.is_zero() {
        return vec![Root::Real(alpha, 2 * m)];
    }
    let negative = if d.is_constant() {
        d.value() < 0.0
    } else {
        d.is_negative()
    };
    if negative {
        let beta = nice(&strip_abs(&div(sqrt(neg(d)), two_a)));
        vec![Root::Complex(alpha, beta, m)]
    } else {
        let s = sqrt(d);
        vec![
            Root::Real(nice(&div(sub(neg(b.clone()), s.clone()), two_a.clone())), m),
            Root::Real(nice(&div(add2(neg(b.clone()), s), two_a)), m),
        ]
    }
}

fn roots_latex(r: &str, roots: &[Root]) -> String {
    roots
        .iter()
        .map(|root| match root {
            Root::Real(s, m) => {
                let t = if *m > 1 {
                    format!("\\ \\left(\\text{{{} times}}\\right)", m)
                } else {
                    String::new()
                };
                format!("{r}={}{t}", latex(s))
            }
            Root::Complex(a, b, m) => {
                let bi = if b.is_one() {
                    "i".to_owned()
                } else {
                    format!("{}i", paren(b))
                };
                let t = if *m > 1 {
                    format!("\\ \\left(\\text{{{} times}}\\right)", m)
                } else {
                    String::new()
                };
                if a.is_zero() {
                    format!("{r}=\\pm {bi}{t}")
                } else {
                    format!("{r}={}\\pm {bi}{t}", latex(a))
                }
            }
        })
        .collect::<Vec<_>>()
        .join(",\\quad ")
}

/// The solutions a set of roots gives: `power(r)` is e^(rx) for constant
/// coefficients or x^r for Cauchy–Euler, `angle` is x or ln x, and
/// `extra` multiplies repeated roots (x or ln x).
fn basis(roots: &[Root], euler: bool, x: &str) -> (Vec<Sym>, Vec<String>) {
    let xv = var(x);
    let t = if euler {
        func(Func::Ln, xv.clone())
    } else {
        xv.clone()
    };
    let grow = |r: &Sym| -> Sym {
        if euler {
            pow(xv.clone(), r.clone())
        } else {
            exp(mul2(r.clone(), xv.clone()))
        }
    };
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let tl = if euler {
        "\\ln x".replace('x', &name(x))
    } else {
        name(x)
    };
    for root in roots {
        match root {
            Root::Real(r, m) => {
                for j in 0..*m {
                    out.push(nice(&mul2(powi(t.clone(), j as i128), grow(r))));
                }
                let g = latex(&grow(r));
                notes.push(if *m == 1 {
                    format!("${}$ gives ${g}$", latex(r))
                } else {
                    format!(
                        "${}$, repeated {m} times, gives ${g}$ times $1,\\ {tl},\\ \\ldots,\\ \\left({tl}\\right)^{{{}}}$",
                        latex(r),
                        m - 1
                    )
                });
            }
            Root::Complex(a, b, m) => {
                let arg = mul2(b.clone(), t.clone());
                for j in 0..*m {
                    let k = powi(t.clone(), j as i128);
                    out.push(nice(&mul(vec![
                        k.clone(),
                        grow(a),
                        func(Func::Cos, arg.clone()),
                    ])));
                    out.push(nice(&mul(vec![k, grow(a), func(Func::Sin, arg.clone())])));
                }
                let pair = roots_latex("", &[Root::Complex(a.clone(), b.clone(), 1)]);
                notes.push(format!(
                    "the pair ${}$ gives ${}$ and ${}$",
                    pair.trim_start_matches('='),
                    latex(&nice(&mul2(grow(a), func(Func::Cos, arg.clone())))),
                    latex(&nice(&mul2(grow(a), func(Func::Sin, arg.clone()))))
                ));
            }
        }
    }
    (out, notes)
}

fn homogeneous_part(ys: &[Sym], ctx: &mut Ctx) -> Sym {
    add(ys
        .iter()
        .map(|y| mul2(var(&ctx.constant()), y.clone()))
        .collect())
}

/// Constant coefficients: the characteristic equation for the homogeneous
/// part, then undetermined coefficients or variation of parameters.
fn constant_coefficients(
    a: &[Sym],
    g: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if a.iter().any(|c| c.has(x)) {
        return None;
    }
    let order = a.len() - 1;
    let r = if ctx.avoid.iter().any(|n| n == "r") {
        "m"
    } else {
        "r"
    };
    st.push(
        "This is linear with constant coefficients. First solve it with the right side set to zero",
        format!("{}=0", operator_latex(a, dep)),
    );
    let char_poly = poly::build(a, r);
    st.push(
        format!(
            "Try ${}=e^{{{}{}}}$: each derivative brings down a factor ${}$, which gives the characteristic equation",
            name(dep),
            r,
            name(x),
            r
        ),
        format!("{}=0", latex(&char_poly)),
    );
    let roots = char_roots(a)?;
    st.push("Its roots are", roots_latex(r, &roots));
    let (ys, notes) = basis(&roots, false, x);
    if ys.len() != order {
        return None;
    }
    let yh = homogeneous_part(&ys, ctx);
    st.push(
        format!("Each root gives a solution: {}. So", notes.join("; ")),
        format!("{}_{{h}}={}", name(dep), latex(&yh)),
    );
    finish_linear(a, g, &roots, &ys, yh, false, dep, x, st)
}

#[allow(clippy::too_many_arguments)]
fn finish_linear(
    a: &[Sym],
    g: &Sym,
    roots: &[Root],
    ys: &[Sym],
    yh: Sym,
    euler: bool,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sol> {
    if g.is_zero() {
        return Some(Sol::Explicit(vec![yh]));
    }
    // Impulses δ(x − c) and switches H(x − c) on the right.
    if !euler && super::impulse::has_impulse(g, x) {
        let yp = attempt_sym(st, |st| impulse_particular(a, g, roots, ys, dep, x, st))?;
        let y = add2(yh.clone(), yp.clone());
        st.push(
            "The general solution is the homogeneous part plus the particular one",
            format!(
                "{}={}_{{h}}+{}_{{p}}={}",
                name(dep),
                name(dep),
                name(dep),
                latex(&y)
            ),
        );
        return Some(Sol::Explicit(vec![y]));
    }
    let yp = (!euler)
        .then(|| attempt_sym(st, |st| undetermined(a, g, roots, dep, x, st)))
        .flatten()
        .or_else(|| {
            if ys.len() == 2 {
                let std = nice(&div(g.clone(), a[2].clone()));
                attempt_sym(st, |st| variation(&ys[0], &ys[1], &std, dep, x, st))
            } else {
                None
            }
        })?;
    let y = add2(yh.clone(), yp.clone());
    st.push(
        "The general solution is the homogeneous part plus the particular one",
        format!(
            "{}={}_{{h}}+{}_{{p}}={}",
            name(dep),
            name(dep),
            name(dep),
            latex(&y)
        ),
    );
    Some(Sol::Explicit(vec![y]))
}

/// The combination of the homogeneous solutions `ys` whose value and
/// first n − 1 derivatives at x = c are `want`.
fn match_at(ys: &[Sym], x: &str, c: &Sym, want: &[Sym]) -> Option<Sym> {
    let n = ys.len();
    let mut rows = Vec::new();
    for (j, w) in want.iter().enumerate().take(n) {
        let mut row: Vec<Sym> = ys
            .iter()
            .map(|y| {
                let mut d = y.clone();
                for _ in 0..j {
                    d = derivative(&d, x);
                }
                nice(&d.subs_var(x, c))
            })
            .collect();
        row.push(w.clone());
        rows.push(row);
    }
    let k = solve_linear_sym(rows, n)?;
    Some(add(ys
        .iter()
        .zip(k)
        .map(|(y, k)| mul2(k, y.clone()))
        .collect()))
}

/// A particular solution for a right side with impulses and switches,
/// each term a constant times δ(x − c), or f(x)·H(x − c), or neither. An
/// impulse at c starts the solution with a kink of the right size there:
/// H(x − c)·K(x − c), K the homogeneous solution with K(0) = … = 0 and
/// K⁽ⁿ⁻¹⁾(0) = 1/aₙ. A switch at c starts the particular solution of f
/// there from rest.
fn impulse_particular(
    a: &[Sym],
    g: &Sym,
    roots: &[Root],
    ys: &[Sym],
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sym> {
    let order = a.len() - 1;
    let lead = a[order].clone();
    let line = |arg: &Sym| -> Option<(Sym, Sym)> {
        let c = poly::coeffs(arg, x)?;
        (c.len() == 2 && !c[1].has(x) && !c[1].is_zero())
            .then(|| (nice(&neg(div(c[0].clone(), c[1].clone()))), c[1].clone()))
    };
    let mut parts: Vec<Sym> = Vec::new();
    let mut plain: Vec<Sym> = Vec::new();
    for term in expand(g).terms() {
        let factors = term.factors();
        let found = factors
            .iter()
            .position(|f| matches!(f, Sym::Fn(Func::Dirac(_) | Func::Heaviside, u) if u.has(x)));
        let Some(i) = found else {
            plain.push(term);
            continue;
        };
        let rest = mul(factors
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, f)| f.clone())
            .collect());
        if super::impulse::has_impulse(&rest, x) {
            return None;
        }
        let Sym::Fn(f, u) = &factors[i] else {
            unreachable!()
        };
        let (c, slope) = line(u)?;
        let shifted = sub(var(x), c.clone());
        match f {
            Func::Dirac(0) => {
                // c·δ(k(x − c)) = c/|k| · δ(x − c), with the weight at c.
                let weight = nice(&div(rest.subs_var(x, &c), func(Func::Abs, slope.clone())));
                let mut want = vec![n(0); order];
                want[order - 1] = div(n(1), lead.clone());
                let k = match_at(ys, x, &n(0), &want)?;
                let k = nice(&k.subs_var(x, &shifted));
                let piece = nice(&mul(vec![
                    weight,
                    func(Func::Heaviside, shifted.clone()),
                    k,
                ]));
                st.push(
                    format!(
                        "An impulse at ${}={}$ starts the solution with a jump in ${}^{{({})}}$ of size $\\frac{{1}}{{a_{order}}}$ there: the homogeneous solution with zero start, switched on by $H$",
                        name(x),
                        latex(&c),
                        name(dep),
                        order - 1
                    ),
                    format!("{}_{{p}}\\supset {}", name(dep), latex(&piece)),
                );
                parts.push(piece);
            }
            Func::Heaviside => {
                // On after c (or before, when the line falls): the
                // particular solution of `rest` started from rest at c.
                let p = attempt_sym(&mut Steps::quiet(), |st| {
                    undetermined(a, &rest, roots, dep, x, st)
                })
                .or_else(|| {
                    (ys.len() == 2)
                        .then(|| {
                            let std = nice(&div(rest.clone(), lead.clone()));
                            variation(&ys[0], &ys[1], &std, dep, x, &mut Steps::quiet())
                        })
                        .flatten()
                })?;
                let mut want = Vec::new();
                let mut d = p.clone();
                for _ in 0..order {
                    want.push(nice(&d.subs_var(x, &c)));
                    d = derivative(&d, x);
                }
                let start = match_at(ys, x, &c, &want)?;
                let h = nice(&sub(p, start));
                let piece = nice(&mul2(func(Func::Heaviside, (**u).clone()), h));
                st.push(
                    format!(
                        "A switch at ${}={}$: solve with ${}$ on the right, starting from rest there (value and derivatives 0), and switch it on with $H$",
                        name(x),
                        latex(&c),
                        latex(&rest)
                    ),
                    format!("{}_{{p}}\\supset {}", name(dep), latex(&piece)),
                );
                parts.push(piece);
            }
            _ => return None,
        }
    }
    let plain = nice(&add(plain));
    if !plain.is_zero() {
        let p = attempt_sym(st, |st| undetermined(a, &plain, roots, dep, x, st)).or_else(|| {
            (ys.len() == 2)
                .then(|| {
                    let std = nice(&div(plain.clone(), lead.clone()));
                    variation(&ys[0], &ys[1], &std, dep, x, st)
                })
                .flatten()
        })?;
        parts.push(p);
    }
    let yp = nice(&add(parts));
    st.push(
        "Adding the pieces",
        format!("{}_{{p}}={}", name(dep), latex(&yp)),
    );
    Some(yp)
}

fn attempt_sym(st: &mut Steps, f: impl FnOnce(&mut Steps) -> Option<Sym>) -> Option<Sym> {
    let mark = st.mark();
    let r = f(st);
    if r.is_none() {
        st.undo(mark);
    }
    r
}

/// sinh and cosh as exponentials, so they can be matched by e^(ax).
fn hyperbolic_to_exp(s: &Sym) -> Sym {
    match s {
        Sym::Fn(f @ (Func::Sinh | Func::Cosh), u) => {
            let u = hyperbolic_to_exp(u);
            let (p, m) = (exp(u.clone()), exp(neg(u)));
            let sign = if *f == Func::Sinh { neg(m) } else { m };
            div(add2(p, sign), n(2))
        }
        Sym::Add(xs) => add(xs.iter().map(hyperbolic_to_exp).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(hyperbolic_to_exp).collect()),
        Sym::Pow(a, b) => pow(hyperbolic_to_exp(a), hyperbolic_to_exp(b)),
        Sym::Fn(f, a) => func(*f, hyperbolic_to_exp(a)),
        other => other.clone(),
    }
}

/// a term c·xᵐ·e^(αx)·[cos or sin](βx): (m, α, β).
pub(crate) fn uc_shape(t: &Sym, x: &str) -> Option<(usize, Sym, Sym)> {
    let mut m = 0usize;
    let mut alpha = n(0);
    let mut beta: Option<Sym> = None;
    for f in t.factors() {
        if !f.has(x) {
            continue;
        }
        match &f {
            Sym::Var(v) if v == x => m += 1,
            Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => {
                let q = e.as_q()?;
                if !q.is_int() || q.n < 0 || q.n > 12 {
                    return None;
                }
                m += q.n as usize;
            }
            Sym::Pow(b, e) if **b == var("e") => {
                let c = poly::coeffs(e, x)?;
                if c.len() != 2 || c[1].has(x) {
                    return None;
                }
                alpha = add2(alpha, c[1].clone());
            }
            Sym::Fn(Func::Sin | Func::Cos, u) if beta.is_none() => {
                let c = poly::coeffs(u, x)?;
                if c.len() != 2 || !c[0].is_zero() {
                    return None;
                }
                beta = Some(c[1].clone());
            }
            _ => return None,
        }
    }
    Some((m, nice(&alpha), beta.map(|b| nice(&b)).unwrap_or(n(0))))
}

const UNKNOWNS: [&str; 12] = ["A", "B", "D", "E", "F", "G", "H", "J", "K", "L", "M", "N"];

/// Undetermined coefficients: guess a particular solution shaped like the
/// right side, put it in, and match the coefficients.
fn undetermined(
    a: &[Sym],
    g: &Sym,
    roots: &[Root],
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sym> {
    let g = expand(&hyperbolic_to_exp(g));
    // (α, β) → highest power of x.
    let mut groups: Vec<(Sym, Sym, usize)> = Vec::new();
    for t in g.terms() {
        let (m, al, be) = uc_shape(&t, x)?;
        match groups
            .iter_mut()
            .find(|(a2, b2, _)| same(a2, &al) && same(b2, &be))
        {
            Some(gr) => gr.2 = gr.2.max(m),
            None => groups.push((al, be, m)),
        }
    }
    let xv = var(x);
    let mut used: Vec<String> = a.iter().chain([&g]).flat_map(|s| s.names()).collect();
    used.push(dep.into());
    let mut names = UNKNOWNS
        .iter()
        .filter(|u| !used.iter().any(|n| n == *u))
        .map(|s| s.to_string());
    let mut unknowns: Vec<String> = Vec::new();
    let mut guess = Vec::new();
    let mut bumped = Vec::new();
    for (al, be, m) in &groups {
        let mult: usize = roots
            .iter()
            .map(|r| match r {
                Root::Real(r, k) if be.is_zero() && same(r, al) => *k,
                Root::Complex(ra, rb, k)
                    if !be.is_zero()
                        && same(ra, al)
                        && (same(rb, be) || same(rb, &neg(be.clone()))) =>
                {
                    *k
                }
                _ => 0,
            })
            .sum();
        let e = exp(mul2(al.clone(), xv.clone()));
        let kinds: Vec<Sym> = if be.is_zero() {
            vec![n(1)]
        } else {
            let arg = mul2(be.clone(), xv.clone());
            vec![func(Func::Cos, arg.clone()), func(Func::Sin, arg)]
        };
        let mut part = Vec::new();
        for kind in &kinds {
            let mut poly_terms = Vec::new();
            for j in 0..=*m {
                let u = names.next()?;
                poly_terms.push(mul2(var(&u), powi(xv.clone(), j as i128)));
                unknowns.push(u);
            }
            part.push(mul(vec![add(poly_terms), e.clone(), kind.clone()]));
        }
        let piece = mul2(powi(xv.clone(), mult as i128), add(part));
        if mult > 0 {
            bumped.push((mult, latex(&mul2(e, kinds[0].clone()))));
        }
        guess.push(piece);
    }
    let guess = add(guess);
    let mut note =
        "Guess a particular solution shaped like the right side, with unknown coefficients"
            .to_owned();
    for (k, f) in &bumped {
        note.push_str(&format!(
            ". Because ${f}$ already solves the equation with zero on the right, multiply its part by ${}$",
            latex(&powi(xv.clone(), *k as i128))
        ));
    }
    st.push(note, format!("{}_{{p}}={}", name(dep), latex(&guess)));
    // L[guess] - g, collected by the kind of term.
    let mut lhs = Vec::new();
    let mut d = guess.clone();
    for (k, c) in a.iter().enumerate() {
        if k > 0 {
            d = derivative(&d, x);
        }
        if !c.is_zero() {
            lhs.push(mul2(c.clone(), d.clone()));
        }
    }
    let residual = expand(&sub(add(lhs), g.clone()));
    let mut keyed: Vec<(Sym, Sym)> = Vec::new();
    for t in residual.terms() {
        let (with_x, without): (Vec<Sym>, Vec<Sym>) =
            t.factors().into_iter().partition(|f| f.has(x));
        let key = mul(with_x);
        let coef = mul(without);
        match keyed.iter_mut().find(|(k, _)| *k == key) {
            Some(p) => p.1 = add2(p.1.clone(), coef),
            None => keyed.push((key, coef)),
        }
    }
    let zero_args: Vec<(String, Sym)> = unknowns.iter().map(|u| (u.clone(), n(0))).collect();
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    for (_, c) in &keyed {
        let c = nice(c);
        if c.is_zero() {
            continue;
        }
        let mut row: Vec<Sym> = unknowns.iter().map(|u| nice(&derivative(&c, u))).collect();
        let constant = zero_args
            .iter()
            .fold(c.clone(), |s, (u, z)| s.subs_var(u, z));
        let rest = nice(&sub(c.clone(), constant.clone()));
        shown.push(eq_latex(&rest, &nice(&neg(constant.clone()))));
        row.push(nice(&neg(constant)));
        rows.push(row);
    }
    st.push(
        "Put the guess into the equation and match the coefficients of each kind of term",
        shown.join(",\\quad "),
    );
    let values = solve_linear_sym(rows, unknowns.len())?;
    st.push(
        "Solve for the unknowns",
        unknowns
            .iter()
            .zip(&values)
            .map(|(u, v)| format!("{u}={}", latex(v)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let mut yp = guess;
    for (u, v) in unknowns.iter().zip(&values) {
        yp = yp.subs_var(u, v);
    }
    let yp = nice(&yp);
    st.push("So", format!("{}_{{p}}={}", name(dep), latex(&yp)));
    Some(yp)
}

/// Variation of parameters for y'' + p y' + q y = g with known y₁, y₂.
fn variation(y1: &Sym, y2: &Sym, g: &Sym, dep: &str, x: &str, st: &mut Steps) -> Option<Sym> {
    let w = nice(&expand(&sub(
        mul2(y1.clone(), derivative(y2, x)),
        mul2(derivative(y1, x), y2.clone()),
    )));
    if zero_everywhere(&w) {
        return None;
    }
    st.push(
        format!(
            "Find a particular solution by variation of parameters. Divide through by the coefficient of ${}''$ so the right side is $g={}$; the Wronskian of $y_1={}$ and $y_2={}$ is",
            name(dep),
            latex(g),
            latex(y1),
            latex(y2)
        )
        .replace("y_1", &format!("{}_1", name(dep)))
        .replace("y_2", &format!("{}_2", name(dep))),
        format!("W={}{}'-{}'{}={}", paren(y1), paren(y2), paren(y1), paren(y2), latex(&w)),
    );
    let i1 = nice(&div(mul2(y2.clone(), g.clone()), w.clone()));
    let i2 = nice(&div(mul2(y1.clone(), g.clone()), w.clone()));
    let u1 = integrate(
        &i1,
        x,
        Some("Integrate $y_2 g/W$".replace('y', &name(dep))),
        st,
    )?;
    let u2 = integrate(
        &i2,
        x,
        Some("Integrate $y_1 g/W$".replace('y', &name(dep))),
        st,
    )?;
    let yp = nice(&expand(&sub(mul2(u2, y2.clone()), mul2(u1, y1.clone()))));
    // sec x sin²x - sin x tan x is 0 once written with sin and cos.
    let plain = nice(&expand(&super::trigint::to_sin_cos(&yp)));
    let yp = if latex(&plain).len() < latex(&yp).len() {
        plain
    } else {
        yp
    };
    st.push(
        format!(
            "Then ${}_{{p}}=-{}_1\\int\\frac{{{}_2 g}}{{W}}+{}_2\\int\\frac{{{}_1 g}}{{W}}$",
            name(dep),
            name(dep),
            name(dep),
            name(dep),
            name(dep)
        ),
        format!("{}_{{p}}={}", name(dep), latex(&yp)),
    );
    Some(yp)
}

/// aₖ = cₖ xᵏ: try y = x^r.
fn cauchy_euler(
    a: &[Sym],
    g: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let xv = var(x);
    let c: Vec<Sym> = a
        .iter()
        .enumerate()
        .map(|(k, ak)| nice(&div(ak.clone(), powi(xv.clone(), k as i128))))
        .collect();
    if c.iter().any(|k| k.has(x)) || a.iter().all(|k| !k.has(x)) {
        return None;
    }
    let r = if ctx.avoid.iter().any(|n| n == "r") {
        "m"
    } else {
        "r"
    };
    let rv = var(r);
    // Σ cₖ r(r-1)…(r-k+1).
    let mut char_poly = Vec::new();
    for (k, ck) in c.iter().enumerate() {
        let falling = mul((0..k).map(|j| sub(rv.clone(), n(j as i128))).collect());
        char_poly.push(mul2(ck.clone(), falling));
    }
    let char_poly = expand(&add(char_poly));
    let cc = poly::coeffs(&char_poly, r)?;
    st.push(
        format!(
            "Each ${}^{{(k)}}$ is multiplied by ${}^k$, so this is a Cauchy–Euler equation. Try ${}={}^{{{}}}$, which gives",
            name(dep),
            name(x),
            name(dep),
            name(x),
            r
        ),
        format!("{}=0", latex(&char_poly)),
    );
    let roots = char_roots(&cc)?;
    st.push("Its roots are", roots_latex(r, &roots));
    let (ys, notes) = basis(&roots, true, x);
    if ys.len() != a.len() - 1 {
        return None;
    }
    let yh = homogeneous_part(&ys, ctx);
    st.push(
        format!("Each root gives a solution: {}. So", notes.join("; ")),
        format!("{}_{{h}}={}", name(dep), latex(&yh)),
    );
    if !g.is_zero() {
        // With x = eᵗ the equation has constant coefficients (the same
        // characteristic polynomial), so a right side made of xᵃ lnᵏx
        // terms becomes eᵃᵗtᵏ, ready for undetermined coefficients.
        let t = ["t", "s", "u"]
            .into_iter()
            .find(|v| !ctx.avoid.iter().any(|n| n == v) && *v != x)?;
        let tv = var(t);
        let gt = nice(&expand(&g.subs_var(x, &exp(tv.clone()))));
        let yp = attempt_sym(st, |st| {
            st.push(
                format!(
                    "For a particular solution put ${x}=e^{{{t}}}$: each ${x}^k{d}^{{(k)}}$ becomes ${t}$-derivatives with the same characteristic polynomial, so the equation in ${t}$ has constant coefficients and right side",
                    x = name(x),
                    t = t,
                    d = name(dep)
                ),
                latex(&gt),
            );
            let ypt = undetermined(&cc, &gt, &roots, dep, t, st)?;
            let yp = nice(&tidy_exp(&ypt.subs_var(t, &func(Func::Ln, var(x))), false));
            st.push(
                format!("Put ${t}=\\ln {}$ back", name(x)),
                format!("{}_{{p}}={}", name(dep), latex(&yp)),
            );
            Some(yp)
        });
        if let Some(yp) = yp {
            let y = add2(yh.clone(), yp);
            st.push(
                "The general solution is the homogeneous part plus the particular one",
                format!(
                    "{}={}_{{h}}+{}_{{p}}={}",
                    name(dep),
                    name(dep),
                    name(dep),
                    latex(&y)
                ),
            );
            return Some(Sol::Explicit(vec![y]));
        }
    }
    finish_linear(a, g, &roots, &ys, yh, true, dep, x, st)
}

/// Renames the derivatives of `dep` by `shift`: y'' → p' for shift 1.
fn rename_derivs(eq: &Sym, dep: &str, to: &str, shift: usize, order: usize) -> Sym {
    let mut out = eq.clone();
    for k in shift..=order {
        out = out.subs_var(&dname(dep, k), &var(&format!("\u{4}{}", k - shift)));
    }
    for k in 0..=order - shift {
        out = out.subs_var(&format!("\u{4}{k}"), &var(&dname(to, k)));
    }
    out
}

/// No y itself: p = y⁽ᵏ⁾ lowers the order.
fn missing_dep(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let lowest = (0..=order).find(|&k| eq.has(&dname(dep, k)))?;
    if lowest == 0 || lowest == order {
        return None;
    }
    let p = if dep == "p" { "q" } else { "p" };
    let reduced = rename_derivs(eq, dep, p, lowest, order);
    let new_order = order - lowest;
    st.push(
        format!(
            "There's no ${}$ itself, so let ${}={}$. That lowers the order to {}",
            name(dep),
            name(p),
            name(&dname(dep, lowest)),
            new_order
        ),
        format!("{}=0", latex(&reduced)),
    );
    let sol = if new_order == 1 {
        first_order(&reduced, p, x, ctx, st)?
    } else {
        higher_order(&reduced, new_order, p, x, ctx, st)?
    };
    let Sol::Explicit(ps) = sol else { return None };
    let mut cur = ps.into_iter().next()?;
    st.push(
        format!(
            "So ${}={}$; integrate {} times to get ${}$",
            name(&dname(dep, lowest)),
            latex(&cur),
            lowest,
            name(dep)
        ),
        "",
    );
    for k in (0..lowest).rev() {
        let r = integrate(&cur, x, None, st)?;
        let c = ctx.constant();
        cur = nice(&add2(r, var(&c)));
        st.push("Integrate", eq_latex(&var(&dname(dep, k)), &cur));
    }
    Some(Sol::Explicit(vec![cur]))
}

/// No x, second order: p(y) = y' turns y'' into p dp/dy.
fn missing_x(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if order != 2 || eq.has(x) || !eq.has(dep) {
        return None;
    }
    let p = if dep == "p" { "q" } else { "p" };
    let pv = var(p);
    let reduced = eq
        .subs_var(&dname(dep, 2), &mul2(pv.clone(), var(&dname(p, 1))))
        .subs_var(&dname(dep, 1), &pv);
    let reduced = nice(&reduced);
    st.push(
        format!(
            "There's no ${}$, so let ${}={}'$ as a function of ${}$: then ${}''={}\\frac{{d{}}}{{d{}}}$",
            name(x),
            name(p),
            name(dep),
            name(dep),
            name(dep),
            name(p),
            name(p),
            name(dep)
        ),
        format!("{}=0", latex(&reduced)),
    );
    let Sol::Explicit(ps) = first_order(&reduced, p, dep, ctx, st)? else {
        return None;
    };
    let pf = ps.into_iter().next()?;
    st.push(format!("Now solve ${}'={}$", name(dep), latex(&pf)), "");
    let next = sub(var(&dname(dep, 1)), pf);
    first_order(&next, dep, x, ctx, st)
}

// ---- Systems -----------------------------------------------------------------------

/// x' = ax + by, y' = cx + dy, by the eigenvalues of [[a, b], [c, d]].
/// x' = ax + by + p(t), y' = cx + dy + q(t) with constant a, b, c, d:
/// y = (x' − ax − p)/b turns it into
/// x'' − (a + d)x' + (ad − bc)x = p' − dp + bq, solved as a second order
/// equation, then y comes from x.
fn forced_system(
    f: &Sym,
    g: &Sym,
    start: Option<&(Sym, Sym)>,
    st: &mut Steps,
) -> Option<(String, Option<String>)> {
    // e = αx + βy + r(t).
    let split = |e: &Sym| -> Option<(Sym, Sym, Sym)> {
        let e = expand(e);
        let alpha = nice(&derivative(&e, "x"));
        let beta = nice(&derivative(&e, "y"));
        let r = nice(&e.subs_var("x", &n(0)).subs_var("y", &n(0)));
        let constant = |k: &Sym| !k.has("x") && !k.has("y") && !k.has("t");
        (constant(&alpha) && constant(&beta) && !r.has("x") && !r.has("y"))
            .then_some((alpha, beta, r))
    };
    let (a, b, p) = split(f)?;
    let (c, d, q) = split(g)?;
    if p.is_zero() && q.is_zero() {
        return None;
    }
    // Eliminate the unknown whose partner appears: x needs b ≠ 0.
    let swap = b.is_zero();
    let (a, b, c, d, p, q) = if swap {
        (d, c, b, a, q, p)
    } else {
        (a, b, c, d, p, q)
    };
    if b.is_zero() {
        return None;
    }
    let (u, w) = if swap { ("y", "x") } else { ("x", "y") };
    let tv = var("t");
    let rhs = nice(&add(vec![
        derivative(&p, "t"),
        neg(mul2(d.clone(), p.clone())),
        mul2(b.clone(), q.clone()),
    ]));
    let tr = nice(&add2(a.clone(), d.clone()));
    let det = nice(&sub(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())));
    let w_of_u = nice(&div(
        sub(
            sub(var(&format!("{u}'")), mul2(a.clone(), var(u))),
            p.clone(),
        ),
        b.clone(),
    ));
    st.push(
        format!(
            "There is a forcing term, so eliminate ${w}$: the first equation gives ${w}={}$; put that into the second",
            latex(&w_of_u)
        ),
        format!(
            "{}={}",
            latex(&add(vec![
                var(&format!("{u}''")),
                neg(mul2(tr.clone(), var(&format!("{u}'")))),
                mul2(det.clone(), var(u)),
            ])),
            latex(&rhs)
        ),
    );
    // Solved as y(x): y stands for u, x for t.
    let eq = add(vec![
        var("y''"),
        neg(mul2(tr, var("y'"))),
        mul2(det, var("y")),
        neg(rhs.subs_var("t", &var("x"))),
    ]);
    let cond = start.map(|(x0, y0)| {
        let (u0, w0) = if swap {
            (y0.clone(), x0.clone())
        } else {
            (x0.clone(), y0.clone())
        };
        let du0 = nice(&add(vec![
            mul2(a.clone(), u0.clone()),
            mul2(b.clone(), w0),
            p.subs_var("t", &n(0)),
        ]));
        Conditions {
            x0: n(0),
            values: vec![u0, du0],
            points: Vec::new(),
        }
    });
    if let Some(cond) = &cond {
        st.push(
            format!("At $t=0$: ${u}(0)$ is given, and the first equation gives ${u}'(0)$"),
            format!(
                "{u}(0)={},\\ {u}'(0)={}",
                latex(&cond.values[0]),
                latex(&cond.values[1])
            ),
        );
    }
    let mut inner = Steps::new();
    let (_, answer) = solve_ode(&eq, 2, cond.as_ref(), &mut inner).ok()?;
    let rename = |l: &str| {
        super::feed::map_letters(l, &|ch| match ch {
            'y' => Some(u.to_owned()),
            'x' => Some("t".to_owned()),
            _ => None,
        })
    };
    let rename_note = |s: &str| {
        s.split('$')
            .enumerate()
            .map(|(i, part)| {
                if i % 2 == 1 {
                    rename(part)
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("$")
    };
    for step in inner.into_steps() {
        st.push(rename_note(&step.note), rename(&step.latex));
    }
    let body = answer?;
    let body = body.strip_prefix("y=")?;
    let Ok(crate::ast::Statement::Expr(e)) = crate::parse(body) else {
        return None;
    };
    let us = to_sym_plain(&e)?.subs_var("x", &tv);
    let ws = nice(&div(
        sub(
            sub(derivative(&us, "t"), mul2(a.clone(), us.clone())),
            p.clone(),
        ),
        b.clone(),
    ));
    let ws = super::tidy::final_form(&ws, &mut Steps::quiet());
    st.push(
        format!("Then ${w}={}$", latex(&w_of_u)),
        format!("{w}={}", latex(&ws)),
    );
    let (xs, ys) = if swap { (ws, us) } else { (us, ws) };
    // Check both equations.
    for (lhs, rhs) in [(derivative(&xs, "t"), f), (derivative(&ys, "t"), g)] {
        let r = sub(
            lhs,
            rhs.subs_var("x", &var("\u{5}"))
                .subs_var("y", &ys)
                .subs_var("\u{5}", &xs),
        );
        if !zero_everywhere(&nice(&expand(&r))) {
            return None;
        }
    }
    let pair = format!("\\left({},{}\\right)", latex(&xs), latex(&ys));
    st.push("So", format!("\\left(x,y\\right)={pair}"));
    Some((format!("\\left(x,y\\right)={pair}"), Some(pair)))
}

fn to_sym_plain(e: &crate::ast::Expr) -> Option<Sym> {
    super::convert::to_sym(e, &super::convert::Defs::from_rows(&[])).ok()
}

pub fn solve_system(
    f: &Sym,
    g: &Sym,
    start: Option<(Sym, Sym)>,
    st: &mut Steps,
) -> Result<(String, Option<String>), String> {
    let fail = || {
        "Solve only solves systems that are linear with constant coefficients, like x' = x - y, y' = x + y".to_owned()
    };
    let lin = |e: &Sym| -> Option<(Sym, Sym)> {
        let cx = poly::coeffs(e, "x")?;
        if cx.len() > 2 {
            return None;
        }
        let rest = cx[0].clone();
        let cy = poly::coeffs(&rest, "y")?;
        if cy.len() > 2 || !cy[0].is_zero() {
            return None;
        }
        let a = cx.get(1).cloned().unwrap_or(n(0));
        let b = cy.get(1).cloned().unwrap_or(n(0));
        if a.has("x") || a.has("y") || a.has("t") || b.has("x") || b.has("y") || b.has("t") {
            return None;
        }
        Some((nice(&a), nice(&b)))
    };
    let (Some((a, b)), Some((c, d))) = (lin(f), lin(g)) else {
        // With a forcing term in t: eliminate y and solve one second
        // order equation for x.
        let mark = st.mark();
        if let Some(done) = forced_system(f, g, start.as_ref(), st) {
            return Ok(done);
        }
        st.undo(mark);
        return Err(fail());
    };
    let t = var("t");
    st.push(
        "This is a linear system with constant coefficients: find the eigenvalues of its matrix",
        format!(
            "\\left(x',y'\\right)=\\left({},{}\\right)",
            latex(&add2(mul2(a.clone(), var("x")), mul2(b.clone(), var("y")))),
            latex(&add2(mul2(c.clone(), var("x")), mul2(d.clone(), var("y"))))
        ),
    );
    let tr = nice(&add2(a.clone(), d.clone()));
    let det = nice(&sub(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())));
    let lv = var("lambda");
    let char_poly = add(vec![
        powi(lv.clone(), 2),
        neg(mul2(tr.clone(), lv)),
        det.clone(),
    ]);
    st.push(
        "The characteristic equation is $\\lambda^2-(a+d)\\lambda+(ad-bc)=0$",
        format!("{}=0", latex(&char_poly)),
    );
    let roots = quadratic_roots(&n(1), &neg(tr), &det, 1);
    st.push("Its roots are", roots_latex("\\lambda", &roots));
    let c1 = var("C_1");
    let c2 = var("C_2");
    // An eigenvector for λ: (b, λ - a), or (λ - d, c).
    let vector = |l: &Sym| -> (Sym, Sym) {
        if !b.is_zero() {
            (b.clone(), nice(&sub(l.clone(), a.clone())))
        } else if !c.is_zero() {
            (nice(&sub(l.clone(), d.clone())), c.clone())
        } else if same(l, &a) {
            (n(1), n(0))
        } else {
            (n(0), n(1))
        }
    };
    let vl = |v: &(Sym, Sym)| format!("\\left({},{}\\right)", latex(&v.0), latex(&v.1));
    let (xs, ys) = match roots.as_slice() {
        [Root::Real(l1, 1), Root::Real(l2, 1)] => {
            let (v1, v2) = (vector(l1), vector(l2));
            let (v1, v2) = if b.is_zero() && c.is_zero() {
                (
                    if same(l1, &a) {
                        (n(1), n(0))
                    } else {
                        (n(0), n(1))
                    },
                    if same(l2, &a) {
                        (n(1), n(0))
                    } else {
                        (n(0), n(1))
                    },
                )
            } else {
                (v1, v2)
            };
            st.push(
                "Each eigenvalue $\\lambda$ has an eigenvector $v$, and $e^{\\lambda t}v$ is a solution",
                format!("\\lambda={}:\\ v={},\\quad \\lambda={}:\\ v={}", latex(l1), vl(&v1), latex(l2), vl(&v2)),
            );
            let e1 = exp(mul2(l1.clone(), t.clone()));
            let e2 = exp(mul2(l2.clone(), t.clone()));
            (
                add2(
                    mul(vec![c1.clone(), v1.0, e1.clone()]),
                    mul(vec![c2.clone(), v2.0, e2.clone()]),
                ),
                add2(
                    mul(vec![c1.clone(), v1.1, e1]),
                    mul(vec![c2.clone(), v2.1, e2]),
                ),
            )
        }
        [Root::Real(l, 2)] => {
            let e = exp(mul2(l.clone(), t.clone()));
            if b.is_zero() && c.is_zero() {
                st.push(
                    "The matrix is a multiple of the identity, so each part grows on its own",
                    "",
                );
                (mul2(c1.clone(), e.clone()), mul2(c2.clone(), e))
            } else {
                let v = vector(l);
                // (A - λI) w = v.
                let w = if !b.is_zero() {
                    (n(0), n(1))
                } else {
                    (n(1), n(0))
                };
                let scale = if !b.is_zero() { b.clone() } else { c.clone() };
                let w = (div(w.0, scale.clone()), div(w.1, scale));
                let v = (v.0, v.1);
                let (w0, w1) = (nice(&w.0), nice(&w.1));
                st.push(
                    "The eigenvalue is repeated: with eigenvector $v$ and $w$ solving $(A-\\lambda I)w=v$, the solutions are $e^{\\lambda t}v$ and $e^{\\lambda t}(tv+w)$",
                    format!("v={},\\ w={}", vl(&v), vl(&(w0.clone(), w1.clone()))),
                );
                (
                    mul2(
                        e.clone(),
                        add2(
                            mul2(c1.clone(), v.0.clone()),
                            mul2(c2.clone(), add2(mul2(t.clone(), v.0), w0)),
                        ),
                    ),
                    mul2(
                        e,
                        add2(
                            mul2(c1.clone(), v.1.clone()),
                            mul2(c2.clone(), add2(mul2(t.clone(), v.1), w1)),
                        ),
                    ),
                )
            }
        }
        [Root::Complex(al, be, 1)] => {
            // v = (b, α - a + βi) = p + qi.
            let (p, q) = if !b.is_zero() {
                (
                    (b.clone(), nice(&sub(al.clone(), a.clone()))),
                    (n(0), be.clone()),
                )
            } else {
                (
                    (nice(&sub(al.clone(), d.clone())), c.clone()),
                    (be.clone(), n(0)),
                )
            };
            st.push(
                "The eigenvalues are complex, $\\alpha\\pm\\beta i$, with eigenvector $p+qi$; the real solutions are $e^{\\alpha t}(p\\cos\\beta t-q\\sin\\beta t)$ and $e^{\\alpha t}(p\\sin\\beta t+q\\cos\\beta t)$",
                format!("p={},\\ q={}", vl(&p), vl(&q)),
            );
            let e = exp(mul2(al.clone(), t.clone()));
            let co = func(Func::Cos, mul2(be.clone(), t.clone()));
            let si = func(Func::Sin, mul2(be.clone(), t.clone()));
            let part = |pk: &Sym, qk: &Sym| {
                mul2(
                    e.clone(),
                    add2(
                        mul2(
                            c1.clone(),
                            sub(mul2(pk.clone(), co.clone()), mul2(qk.clone(), si.clone())),
                        ),
                        mul2(
                            c2.clone(),
                            add2(mul2(pk.clone(), si.clone()), mul2(qk.clone(), co.clone())),
                        ),
                    ),
                )
            };
            (part(&p.0, &q.0), part(&p.1, &q.1))
        }
        _ => return Err(fail()),
    };
    let (mut xs, mut ys) = (nice(&expand(&xs)), nice(&expand(&ys)));
    // Check: x' = f(x, y), y' = g(x, y).
    for (lhs, rhs) in [(derivative(&xs, "t"), f), (derivative(&ys, "t"), g)] {
        let r = sub(
            lhs,
            rhs.subs_var("x", &var("\u{5}"))
                .subs_var("y", &ys)
                .subs_var("\u{5}", &xs),
        );
        if !zero_everywhere(&r) {
            return Err(fail());
        }
    }
    let pair = |xs: &Sym, ys: &Sym| format!("\\left({},{}\\right)", latex(xs), latex(ys));
    st.push(
        "So the general solution is, for any constants $C_1$, $C_2$",
        format!("\\left(x,y\\right)={}", pair(&xs, &ys)),
    );
    if let Some((x0, y0)) = start {
        let at0 = |s: &Sym| nice(&s.subs_var("t", &n(0)));
        let (ex, ey) = (at0(&xs), at0(&ys));
        st.push(
            "Start at the initial point when $t=0$",
            format!(
                "{}={},\\ {}={}",
                latex(&ex),
                latex(&x0),
                latex(&ey),
                latex(&y0)
            ),
        );
        let row = |e: &Sym, v: &Sym| {
            vec![
                nice(&derivative(e, "C_1")),
                nice(&derivative(e, "C_2")),
                nice(v),
            ]
        };
        if let Some(vals) = solve_linear_sym(vec![row(&ex, &x0), row(&ey, &y0)], 2) {
            st.push(
                "So",
                format!("C_{{1}}={},\\ C_{{2}}={}", latex(&vals[0]), latex(&vals[1])),
            );
            let put = |s: &Sym| {
                nice(&expand(
                    &s.subs_var("C_1", &vals[0]).subs_var("C_2", &vals[1]),
                ))
            };
            xs = put(&xs);
            ys = put(&ys);
            st.push(
                format!(
                    "The trajectory from $\\left({},{}\\right)$ is",
                    latex(&x0),
                    latex(&y0)
                ),
                pair(&xs, &ys),
            );
        }
    }
    let shown = pair(&xs, &ys);
    Ok((format!("\\left(x,y\\right)={shown}"), Some(shown)))
}

/// An equation quadratic in y′ with two roots y′ = f₁ and y′ = f₂: each is
/// a first-order equation of its own, and the solutions of both together
/// solve the original.
fn branches(roots: &[Sym], dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let yp = dname(dep, 1);
    let ypv = var(&yp);
    st.push(
        format!(
            "The equation is quadratic in ${}$: solve for it, which gives two first-order equations",
            name(&yp)
        ),
        roots
            .iter()
            .map(|r| eq_latex(&ypv, &nice(r)))
            .collect::<Vec<_>>()
            .join("\\quad\\text{or}\\quad "),
    );
    let mut all = Vec::new();
    for r in roots {
        let one = sub(ypv.clone(), nice(r));
        match first_order(&one, dep, x, ctx, st)? {
            Sol::Explicit(fs) => all.extend(fs),
            Sol::Implicit(..) => return None,
        }
    }
    Some(Sol::Explicit(all))
}

/// Clairaut's equation v = u·P + g(P) with P = dv/du, after a change of
/// letters u = xᵃ, v = yᵇ (a, b = 1 or 2): the general solution is the
/// family of lines v = Cu + g(C), and the singular solution is their
/// envelope, from u + g′(C) = 0.
fn clairaut(eq: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    // A change of letter s → w: s, s², 1/s or ln s.
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Same,
        Square,
        Reciprocal,
        Log,
    }
    let fwd = |k: Kind, s: Sym| match k {
        Kind::Same => s,
        Kind::Square => powi(s, 2),
        Kind::Reciprocal => div(n(1), s),
        Kind::Log => func(Func::Ln, s),
    };
    let inv = |k: Kind, w: Sym| match k {
        Kind::Same => w,
        Kind::Square => pow(w, frac(1, 2)),
        Kind::Reciprocal => div(n(1), w),
        Kind::Log => exp(w),
    };
    let slope_of = |k: Kind, s: Sym| match k {
        Kind::Same => n(1),
        Kind::Square => mul2(n(2), s),
        Kind::Reciprocal => neg(div(n(1), powi(s, 2))),
        Kind::Log => div(n(1), s),
    };
    let fwd_f = |k: Kind, s: f64| match k {
        Kind::Same => Some(s),
        Kind::Square => Some(s * s),
        Kind::Reciprocal => (s != 0.0).then(|| 1.0 / s),
        Kind::Log => (s > 0.0).then(|| s.ln()),
    };
    let inv_f = |k: Kind, w: f64| match k {
        Kind::Same => Some(w),
        Kind::Square => (w > 0.0).then(|| w.sqrt()),
        Kind::Reciprocal => (w != 0.0).then(|| 1.0 / w),
        Kind::Log => Some(w.exp()),
    };
    let slope_f = |k: Kind, s: f64| match k {
        Kind::Same => 1.0,
        Kind::Square => 2.0 * s,
        Kind::Reciprocal => -1.0 / (s * s),
        Kind::Log => 1.0 / s,
    };
    let yp = dname(dep, 1);
    let (u, v, pp) = ("\u{4}u", "\u{4}v", "\u{4}P");
    use Kind::*;
    for (ka, kb) in [
        (Same, Same),
        (Square, Square),
        (Same, Square),
        (Square, Same),
        (Reciprocal, Reciprocal),
        (Log, Log),
    ] {
        // x = X⁻¹(u), y = Y⁻¹(v), y' = P·X'(x)/Y'(y).
        let xs = inv(ka, var(u));
        let ys = inv(kb, var(v));
        let slope = div(
            mul2(var(pp), slope_of(ka, xs.clone())),
            slope_of(kb, ys.clone()),
        );
        let t = eq.subs_var(&yp, &slope).subs_var(x, &xs).subs_var(dep, &ys);
        let t = nice(&expand(&t));
        let out = solve::solve(t.clone(), n(0), v, &mut Steps::quiet(), 0);
        let Outcome::Roots(rs) = out else {
            continue;
        };
        // Squaring a root can give a second, false root: each is checked.
        if rs.is_empty() || rs.len() > 2 {
            continue;
        }
        for r in &rs {
            if r.has(v) {
                continue;
            }
            // v − uP must not depend on u (checked at sample points; the
            // simplifier may not cancel every root of u by itself).
            let rest = sub(r.clone(), mul2(var(u), var(pp)));
            let free = [(0.7, 1.9), (2.3, 3.1), (1.4, 0.4)].iter().all(|(p0, _)| {
                let at = |u0: f64| {
                    rest.eval(&|nm| {
                        if nm == u {
                            Some(u0)
                        } else if nm == pp {
                            Some(*p0)
                        } else {
                            None
                        }
                    })
                };
                let (g1, g2) = (at(0.8), at(2.6));
                g1.is_finite() && (g1 - g2).abs() < 1e-9 * (1.0 + g1.abs())
            });
            if !free {
                continue;
            }
            let g = clairaut_tidy(&nice(&expand(&rest.subs_var(u, &n(1)))));
            if !g.has(pp) {
                continue;
            }
            // Checked numerically on the original equation: lines of the
            // family, put back in.
            let check = |cv: f64| -> bool {
                let gv = g.at(pp, cv);
                let mut good = 0;
                for x0 in [0.7, 1.3, 2.2] {
                    let Some(uv) = fwd_f(ka, x0) else { continue };
                    let vv = cv * uv + gv;
                    let Some(y0) = inv_f(kb, vv) else { continue };
                    let p0 = cv * slope_f(ka, x0) / slope_f(kb, y0);
                    let val = eq.eval(&|nm| {
                        if nm == x {
                            Some(x0)
                        } else if nm == dep {
                            Some(y0)
                        } else if nm == yp {
                            Some(p0)
                        } else {
                            None
                        }
                    });
                    if !val.is_finite() || val.abs() > 1e-7 * (1.0 + y0.abs()) {
                        return false;
                    }
                    good += 1;
                }
                good >= 2
            };
            if !(check(2.5) && check(3.7)) && !(check(0.4) && check(0.8)) {
                continue;
            }
            let un = nice(&fwd(ka, var(x)));
            let vn = nice(&fwd(kb, var(dep)));
            let (ul, vl) = (latex(&un), latex(&vn));
            // Solved for y when v = 1/y or ln y; y² = … stays as it is.
            let explicit = matches!(kb, Same | Reciprocal | Log);
            let solved = |rhs: &Sym| -> (Sym, Sym) {
                match kb {
                    Same | Square => (vn.clone(), rhs.clone()),
                    _ => (var(dep), clairaut_tidy(&nice(&inv(kb, rhs.clone())))),
                }
            };
            let plain = |s: &Sym| {
                s.subs_var(pp, &var("p"))
                    .subs_var(u, &var("u"))
                    .subs_var(v, &var("v"))
            };
            if (ka, kb) != (Same, Same) {
                st.push(
                format!(
                    "Change letters to $u={ul}$ and $v={vl}$, with $p=\\frac{{dv}}{{du}}$, so ${}=\\frac{{{}}}{{{}}}p$",
                    name(&yp),
                    latex(&nice(&slope_of(ka, var(x)))),
                    latex(&nice(&slope_of(kb, var(dep))))
                ),
                format!("{}=0", latex(&plain(&t))),
            );
            }
            st.push(
                "Solve for $v$: this is Clairaut's equation $v=up+g(p)$",
                format!("v=up{}", signed(&plain(&g))),
            );
            st.push(
            "Differentiating gives $p'(u+g'(p))=0$. Either $p'=0$: $p$ is a constant $C$ and the solutions are the lines",
            format!("v=Cu{}", signed(&g.subs_var(pp, &var("C")))),
        );
            // The envelope: u + g'(C) = 0.
            let gp = nice(&derivative(&g, pp));
            if let Outcome::Roots(cs) =
                solve::solve(add2(var(u), gp.clone()), n(0), pp, &mut Steps::quiet(), 0)
            {
                if !cs.is_empty() && cs.len() <= 2 {
                    let lines: Vec<String> = cs
                        .iter()
                        .map(|cc| {
                            let vs = nice(&add2(mul2(cc.clone(), var(u)), g.subs_var(pp, cc)));
                            let vs = clairaut_tidy(&clairaut_tidy(&vs).subs_var(u, &un));
                            let (l, r) = solved(&vs);
                            SINGULAR.with(|s| s.borrow_mut().push((l.clone(), r.clone())));
                            format!("{}={}", latex(&l), latex(&r))
                        })
                        .collect();
                    st.push(
                    format!(
                        "Or $u+g'(p)=0$, here $u{}=0$: the singular solution, the curve all those lines touch (a solution too, with no constant)",
                        signed(&plain(&gp))
                    ),
                    lines.join("\\quad\\text{or}\\quad "),
                );
                }
            }
            let c = ctx.constant();
            let rhs = nice(&add2(mul2(var(&c), un.clone()), g.subs_var(pp, &var(&c))));
            let (l, r) = solved(&rhs);
            st.push(
                format!(
                    "Back in ${}$ and ${}$, the family of solutions",
                    name(x),
                    name(dep)
                ),
                eq_latex(&l, &r),
            );
            if explicit {
                return Some(Sol::Explicit(vec![r]));
            }
            return Some(Sol::Implicit(l, r));
        }
    }
    None
}

fn clairaut_tidy(s: &Sym) -> Sym {
    if s.size() < 120 {
        super::tidy::final_form(s, &mut Steps::quiet())
    } else {
        s.clone()
    }
}

/// ₂F₁(a, b; c; z) in closed form for the parameters where it is a known
/// function (a polynomial when a or b is 0, −1, −2, …), with the identity
/// used.
fn hyp2f1_closed(a: Q, b: Q, c: Q, z: &Sym) -> Option<(Sym, String)> {
    let half = Q::new(1, 2)?;
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    let q = |x: Q| Sym::Num(x);
    // A terminating series: a polynomial.
    for (m, other) in [(a, b), (b, a)] {
        if m.is_int() && m.n <= 0 && m.n >= -12 {
            let mut terms = Vec::new();
            let mut coef = Q::ONE;
            for k in 0..=(-m.n) {
                terms.push(mul2(Sym::Num(coef), powi(z.clone(), k)));
                // (m+k)(other+k)/((c+k)(k+1))
                let top = m.add(Q::int(k))?.mul(other.add(Q::int(k))?)?;
                let bottom = c.add(Q::int(k))?.mul(Q::int(k + 1))?;
                if bottom.is_zero() {
                    break;
                }
                coef = coef.mul(top.div(bottom)?)?;
            }
            return Some((
                nice(&add(terms)),
                "The series stops: a parameter is a whole number ≤ 0, so it is a polynomial".into(),
            ));
        }
    }
    if c == b {
        return Some((
            pow(sub(n(1), z.clone()), q(a.neg())),
            "$_2F_1(a,b;b;z)=(1-z)^{-a}$".into(),
        ));
    }
    if c == a {
        return Some((
            pow(sub(n(1), z.clone()), q(b.neg())),
            "$_2F_1(a,b;a;z)=(1-z)^{-b}$".into(),
        ));
    }
    let two_over_pi = div(n(2), pi());
    if a == half && b == half && c == Q::ONE {
        return Some((
            mul2(two_over_pi, func(Func::EllipticK, sqrt(z.clone()))),
            "$_2F_1\\left(\\frac{1}{2},\\frac{1}{2};1;k^{2}\\right)=\\frac{2}{\\pi}K(k)$, the complete elliptic integral of the first kind".into(),
        ));
    }
    if a == half.neg() && b == half && c == Q::ONE {
        return Some((
            mul2(two_over_pi, func(Func::EllipticE, sqrt(z.clone()))),
            "$_2F_1\\left(-\\frac{1}{2},\\frac{1}{2};1;k^{2}\\right)=\\frac{2}{\\pi}E(k)$, the complete elliptic integral of the second kind".into(),
        ));
    }
    if a == Q::ONE && b == Q::ONE && c == Q::int(2) {
        return Some((
            div(neg(func(Func::Ln, sub(n(1), z.clone()))), z.clone()),
            "$_2F_1(1,1;2;z)=-\\frac{\\ln(1-z)}{z}$".into(),
        ));
    }
    let three_halves = Q::new(3, 2)?;
    if a == half && b == half && c == three_halves {
        return Some((
            div(func(Func::Asin, sqrt(z.clone())), sqrt(z.clone())),
            "$_2F_1\\left(\\frac{1}{2},\\frac{1}{2};\\frac{3}{2};z\\right)=\\frac{\\arcsin\\sqrt{z}}{\\sqrt{z}}$".into(),
        ));
    }
    if a == half && b == Q::ONE && c == three_halves {
        return Some((
            div(func(Func::Atanh, sqrt(z.clone())), sqrt(z.clone())),
            "$_2F_1\\left(\\frac{1}{2},1;\\frac{3}{2};z\\right)=\\frac{\\operatorname{artanh}\\sqrt{z}}{\\sqrt{z}}$".into(),
        ));
    }
    None
}

/// Gauss's hypergeometric equation z(1 − z)y″ + [c − (a + b + 1)z]y′ − ab·y = 0,
/// with z = kx: the solution that is a power series at 0 is ₂F₁(a, b; c; z).
/// When the other solutions blow up at 0 (c ≥ 1: a ln x or x^{1−c} term)
/// that is every solution finite at x = 0.
fn hypergeometric(
    a: &[Sym],
    g: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if a.len() != 3 || !g.is_zero() {
        return None;
    }
    let p2 = poly::rational(&poly::coeffs(&a[2], x)?)?;
    let p1 = poly::rational(&poly::coeffs(&a[1], x)?)?;
    let p0 = poly::rational(&poly::coeffs(&a[0], x)?)?;
    // a₂ = s·(x − kx²), a₁ = s·(c + d x), a₀ = s·e.
    if p2.len() != 3 || !p2[0].is_zero() || p1.len() > 2 || p0.len() > 1 {
        return None;
    }
    let s = p2[1];
    if s.is_zero() {
        return None;
    }
    let k = p2[2].neg().div(s)?;
    if k.is_zero() {
        return None;
    }
    let c = p1.first().copied().unwrap_or(Q::ZERO).div(s)?;
    let d = p1.get(1).copied().unwrap_or(Q::ZERO).div(s)?;
    let e = p0.first().copied().unwrap_or(Q::ZERO).div(s)?;
    // a + b = −d/k − 1, ab = −e/k.
    let sum = d.neg().div(k)?.sub(Q::ONE)?;
    let prod = e.neg().div(k)?;
    let disc = sum.mul(sum)?.sub(prod.mul(Q::int(4))?)?;
    let root = poly::rational_sqrt(disc)?;
    let half = Q::new(1, 2)?;
    let pa = sum.sub(root)?.mul(half)?;
    let pb = sum.add(root)?.mul(half)?;
    // The other solutions must blow up at 0 for this one to be all of them
    // that stay finite there.
    if c < Q::ONE {
        return None;
    }
    let z = nice(&mul2(Sym::Num(k), var(x)));
    let (closed, why) = hyp2f1_closed(pa, pb, c, &z)?;
    let ql = |q: Q| latex(&Sym::Num(q));
    let xl = name(x);
    st.push(
        format!(
            "This is Gauss's hypergeometric equation $z(1-z){y}''+[c-(a+b+1)z]{y}'-ab\\,{y}=0$ in $z={}$, with $c={}$, $a+b+1={}$ and $ab={}$, so $a={}$ and $b={}$",
            latex(&z),
            ql(c),
            ql(sum.add(Q::ONE)?),
            ql(prod),
            ql(pa),
            ql(pb),
            y = name(dep)
        ),
        format!(
            "z\\left(1-z\\right)\\frac{{d^{{2}}{y}}}{{dz^{{2}}}}+\\left({}{}\\right)\\frac{{d{y}}}{{dz}}{}=0",
            ql(c),
            signed(&mul2(Sym::Num(sum.add(Q::ONE)?.neg()), var("z"))),
            signed(&mul2(Sym::Num(prod.neg()), var(dep))),
            y = name(dep)
        ),
    );
    st.push(
        format!(
            "Its solution that is a power series at ${xl}=0$ is the hypergeometric series $_2F_1(a,b;c;z)=\\sum_{{n\\ge 0}}\\frac{{(a)_n(b)_n}}{{(c)_n\\,n!}}z^{{n}}$. The other solutions have {} at ${xl}=0$, so they are not finite there",
            if c == Q::ONE {
                "a $\\ln x$ term".to_owned()
            } else {
                format!("an ${xl}^{{{}}}$ factor", ql(Q::ONE.sub(c)?))
            }
        ),
        format!(
            "{}={}\\,{{}}_2F_1\\left({},{};{};{}\\right)",
            name(dep),
            "C",
            ql(pa),
            ql(pb),
            ql(c),
            latex(&z)
        ),
    );
    st.push(why, latex(&closed));
    let cn = ctx.constant();
    let f = nice(&mul2(var(&cn), closed));
    st.push(
        format!("So the solutions finite at ${xl}=0$ are"),
        eq_latex(&var(dep), &f),
    );
    Some(Sol::Explicit(vec![f]))
}

/// Whether y = f meets every condition (checked numerically).
fn meets(f: &Sym, x: &str, c: &Conditions) -> bool {
    (0..c.values.len()).all(|k| {
        let (order, at) = c.at(k);
        let mut d = f.clone();
        for _ in 0..order {
            d = derivative(&d, x);
        }
        let got = nice(&d.subs_var(x, &at)).value();
        let want = c.values[k].value();
        got.is_finite() && want.is_finite() && (got - want).abs() <= 1e-9 * (1.0 + want.abs())
    })
}

/// Polynomial solutions y = aₙxⁿ + … + a₀ of an equation that is a
/// polynomial in x, y and its derivatives: put the polynomial in and match
/// the coefficients of each power of x, from the top down (each new
/// equation brings in one new coefficient).
pub(crate) fn polynomial_solutions(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Vec<Sym>> {
    // Only x and y, y', … (other functions make the coefficient match fail).
    if eq.names().iter().any(|nm| nm != x && !is_dep(dep, nm)) {
        return None;
    }
    let names: Vec<String> = (0..=6).map(|i| format!("\u{5}a{i}")).collect();
    for d in 0..=6usize {
        let p: Sym = add((0..=d)
            .map(|i| mul2(var(&names[i]), powi(var(x), i as i128)))
            .collect());
        let mut e = eq.clone();
        let mut dk = p.clone();
        for k in 0..=order {
            e = e.subs_var(&dname(dep, k), &dk);
            dk = derivative(&dk, x);
        }
        let Some(eqs) = poly::coeffs(&expand(&e), x) else {
            continue;
        };
        let mut found: Vec<Vec<(usize, Sym)>> = Vec::new();
        let mut known: Vec<(usize, Sym)> = Vec::new();
        settle(&eqs, &names[..=d], &mut known, &mut found, 0);
        let sols: Vec<Sym> = found
            .iter()
            .filter(|vals| vals.iter().any(|(i, v)| *i == d && !v.is_zero()) || d == 0)
            .map(|vals| {
                let mut q = p.clone();
                for (i, v) in vals {
                    q = q.subs_var(&names[*i], v);
                }
                nice(&expand(&q))
            })
            .filter(|q| !q.names().iter().any(|nm| names.contains(nm)))
            .filter(|q| verify(eq, dep, x, order, q))
            .collect();
        if sols.is_empty() {
            continue;
        }
        let shown_p: Sym = add((0..=d)
            .map(|i| mul2(var(&format!("a_{i}")), powi(var(x), i as i128)))
            .collect());
        st.push(
            format!(
                "Look for a polynomial solution, trying degrees 0, 1, 2, … in turn: degree {d} works, so try",
            ),
            format!("{}={}", name(dep), latex(&shown_p)),
        );
        st.push(
            "Put it in and match the coefficient of each power of x, from the highest down: each equation gives the next coefficient",
            eqs.iter()
                .rev()
                .filter(|q| !q.is_zero())
                .take(4)
                .map(|q| format!("{}=0", latex(&rename_coeffs(q, &names))))
                .collect::<Vec<_>>()
                .join(",\\quad "),
        );
        st.push(
            "So the polynomial solutions are (non-polynomial solutions, if any, are not found this way)",
            sols.iter()
                .map(|f| eq_latex(&var(dep), f))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
        return Some(sols);
    }
    None
}

fn rename_coeffs(s: &Sym, names: &[String]) -> Sym {
    let mut out = s.clone();
    for (i, nm) in names.iter().enumerate() {
        out = out.subs_var(nm, &var(&format!("a_{i}")));
    }
    out
}

/// Works through the coefficient equations: one with a single unknown left
/// is solved (each root a branch); one with none left must hold.
fn settle(
    eqs: &[Sym],
    names: &[String],
    known: &mut Vec<(usize, Sym)>,
    found: &mut Vec<Vec<(usize, Sym)>>,
    depth: usize,
) {
    if depth > 12 || found.len() > 6 {
        return;
    }
    let put = |q: &Sym, known: &[(usize, Sym)]| {
        let mut q = q.clone();
        for (i, v) in known {
            q = q.subs_var(&names[*i], v);
        }
        nice(&expand(&q))
    };
    let mut open_eq = None;
    for q in eqs.iter().rev() {
        let q = put(q, known);
        let left: Vec<usize> = (0..names.len()).filter(|i| q.has(&names[*i])).collect();
        match left.len() {
            0 => {
                if q.value().abs() > 1e-9 {
                    return;
                }
            }
            1 if open_eq.is_none() => open_eq = Some((q, left[0])),
            _ => {}
        }
    }
    let Some((q, i)) = open_eq else {
        if known.len() == names.len() {
            found.push(known.clone());
        }
        return;
    };
    let Outcome::Roots(roots) = solve::solve(q, n(0), &names[i], &mut Steps::quiet(), 0) else {
        return;
    };
    for r in roots.into_iter().take(4) {
        if r.has("i") || r.has("k") || r.has("n") || !r.is_constant() {
            continue;
        }
        known.push((i, nice(&r)));
        settle(eqs, names, known, found, depth + 1);
        known.pop();
    }
}

/// Whether `s` (a function of x and y) takes the same values for different
/// y at a few x: then it depends on x only.
fn depends_only_on(s: &Sym, x: &str, dep: &str) -> bool {
    let mut seen = 0;
    for x0 in [0.37, 1.21, 2.9] {
        let at = |y0: f64| {
            s.eval(&|nm| {
                if nm == x {
                    Some(x0)
                } else if nm == dep {
                    Some(y0)
                } else {
                    None
                }
            })
        };
        let (a, b, c) = (at(0.43), at(1.7), at(-0.9));
        if !a.is_finite() || !b.is_finite() {
            continue;
        }
        if (a - b).abs() > 1e-9 * (1.0 + a.abs())
            || (c.is_finite() && (a - c).abs() > 1e-9 * (1.0 + a.abs()))
        {
            return false;
        }
        seen += 1;
    }
    seen >= 2 && s.names().iter().all(|nm| nm == x || nm == dep)
}

/// μ′/μ in a plain form when it is one, found from its values: a constant
/// k (μ = e^{kx}) or k/(x − a) (μ = (x − a)^k) for a point a where a factor
/// of it is zero.
fn simple_rate(p: &Sym, x: &str) -> Option<Sym> {
    let mut points = vec![Q::ZERO];
    super::trigint::walk(p, &mut |t| {
        if let Some(c) = poly::coeffs(t, x).and_then(|c| poly::rational(&c)) {
            if c.len() == 2 && !c[1].is_zero() {
                if let Some(a) = c[0].neg().div(c[1]) {
                    if !points.contains(&a) {
                        points.push(a);
                    }
                }
            }
        }
    });
    let shapes: Vec<Sym> = std::iter::once(n(1))
        .chain(points.iter().map(|a| div(n(1), sub(var(x), Sym::Num(*a)))))
        .collect();
    for h in shapes {
        let at = |v: f64| p.at(x, v) / h.at(x, v);
        let k = at(1.37);
        if !k.is_finite() {
            continue;
        }
        if [2.61, 0.53, 5.2]
            .iter()
            .all(|v| (at(*v) - k).abs() < 1e-9 * (1.0 + k.abs()))
        {
            let kq = super::recognize(k)?;
            if kq.as_q().is_some() {
                return Some(nice(&mul2(kq, h)));
            }
        }
    }
    None
}
