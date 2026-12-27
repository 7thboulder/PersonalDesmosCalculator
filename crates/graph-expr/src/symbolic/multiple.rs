//! Double and triple integrals, typed as integrals inside integrals: the
//! innermost one first with the outer letters held constant, then outward.
//! When the inner integral has no antiderivative the order is swapped
//! (rectangles, and regions bounded by one curve), and as a last resort the
//! value is worked out numerically and recognized.

use super::convert::{infinity, to_sym, Defs};
use super::integrate::antiderivative;
use super::latex::{latex, name};
use super::solve::{self, Outcome};
use super::sym::*;
use super::{choice, finish_numeric, integral_op, nice, tidy, Bound, Done, Report, Steps};
use crate::ast::{Expr, Statement};

/// One integral sign: its letter and bounds (functions of the outer letters).
#[derive(Clone)]
struct Level {
    v: String,
    lo: Sym,
    hi: Sym,
}

/// The integral signs from the outside in, a constant in front, and the
/// innermost integrand.
fn read(e: &Expr, defs: &Defs) -> Option<(Sym, Vec<Level>, Sym)> {
    let (front, mut e) = match e {
        Expr::Mul(a, b) if matches!(**b, Expr::Integral(..)) => (to_sym(a, defs).ok()?, &**b),
        _ => (n(1), e),
    };
    if !front.is_constant() {
        return None;
    }
    let mut levels = Vec::new();
    while let Expr::Integral(v, lo, hi, body) = e {
        if infinity(lo).is_some() || infinity(hi).is_some() {
            return None;
        }
        levels.push(Level {
            v: v.clone(),
            lo: to_sym(lo, defs).ok()?,
            hi: to_sym(hi, defs).ok()?,
        });
        e = body;
    }
    if levels.len() < 2 || levels.len() > 3 {
        return None;
    }
    let f = to_sym(e, defs).ok()?;
    Some((front, levels, f))
}

pub(crate) fn run(source: &str, defs: &Defs) -> Option<Report> {
    let Ok(Statement::Expr(e)) = crate::parse(source) else {
        return None;
    };
    let (front, levels, f) = read(&e, defs)?;
    let mut st = Steps::new();
    let done = work(&front, levels, &f, &mut st);
    let mut report = Report {
        op: "calc".into(),
        choices: vec![choice("calc", "Integrate")],
        ..Default::default()
    };
    report.steps = st.list;
    match done {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(e) => report.error = Some(e),
    }
    Some(report)
}

fn shown(levels: &[Level], f: &Sym) -> String {
    let mut out = String::new();
    for l in levels {
        out.push_str(&format!("\\int_{{{}}}^{{{}}}", latex(&l.lo), latex(&l.hi)));
    }
    out.push_str(&super::diff::paren(f));
    for l in levels.iter().rev() {
        out.push_str(&format!("\\ d{}", name(&l.v)));
    }
    out
}

/// ∫_{lo}^{hi} f dv with the outer letters held constant, or None.
fn inner(f: &Sym, l: &Level, outer: &[String], st: &mut Steps) -> Option<Sym> {
    let mut quiet = Steps::quiet();
    let big_f = antiderivative(f, &l.v, &mut quiet)?;
    let value = nice(&sub(
        big_f.subs_var(&l.v, &l.hi),
        big_f.subs_var(&l.v, &l.lo),
    ));
    let value = if value.size() < 150 {
        tidy::final_form(&value, &mut Steps::quiet())
    } else {
        value
    };
    let held = if outer.is_empty() {
        String::new()
    } else {
        format!(
            ", holding ${}$ constant",
            outer.iter().map(|o| name(o)).collect::<Vec<_>>().join(", ")
        )
    };
    st.push(
        format!(
            "Work out the inside integral first, in ${}${held}: an antiderivative is ${}$, evaluated from ${}={}$ to ${}={}$",
            name(&l.v),
            latex(&big_f),
            name(&l.v),
            latex(&l.lo),
            name(&l.v),
            latex(&l.hi)
        ),
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}={}",
            latex(&l.lo),
            latex(&l.hi),
            super::diff::paren(f),
            name(&l.v),
            latex(&value)
        ),
    );
    Some(value)
}

/// Whether `g` only rises or only falls on [a, b] (sampled), and which.
fn monotone(g: &Sym, u: &str, a: f64, b: f64) -> Option<bool> {
    let pts: Vec<f64> = (0..=40)
        .map(|i| g.at(u, a + (b - a) * i as f64 / 40.0))
        .collect();
    if pts.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let up = pts.windows(2).all(|w| w[1] >= w[0] - 1e-12);
    let down = pts.windows(2).all(|w| w[1] <= w[0] + 1e-12);
    match (up, down) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// u in terms of w from w = g(u), the branch inside [a, b].
fn inverse(g: &Sym, u: &str, w: &str, a: f64, b: f64) -> Option<Sym> {
    let Outcome::Roots(roots) = solve::solve(g.clone(), var(w), u, &mut Steps::quiet(), 0) else {
        return None;
    };
    let mid = g.at(u, (a + b) / 2.0);
    let quarter = g.at(u, a + (b - a) / 4.0);
    roots.into_iter().find(|r| {
        [(mid, (a + b) / 2.0), (quarter, a + (b - a) / 4.0)]
            .iter()
            .all(|(wv, uv)| (r.at(w, *wv) - uv).abs() < 1e-8 * (1.0 + uv.abs()))
    })
}

/// The same region with the order of the two integrals swapped, when the
/// outer bounds are numbers and one inner bound is a curve that meets the
/// other at an end (or both inner bounds are numbers).
fn swap(outer: &Level, inner: &Level) -> Option<(Level, Level, String)> {
    let (u, w) = (&outer.v, &inner.v);
    if !outer.lo.is_constant() || !outer.hi.is_constant() {
        return None;
    }
    let (a, b) = (outer.lo.value(), outer.hi.value());
    let (g1, g2) = (&inner.lo, &inner.hi);
    let (x, y) = (name(u), name(w));
    if g1.is_constant() && g2.is_constant() {
        return Some((
            Level {
                v: w.clone(),
                lo: g1.clone(),
                hi: g2.clone(),
            },
            Level {
                v: u.clone(),
                lo: outer.lo.clone(),
                hi: outer.hi.clone(),
            },
            "The region is a rectangle, so the order can be swapped as it is".into(),
        ));
    }
    let close = |p: f64, q: f64| (p - q).abs() < 1e-9 * (1.0 + p.abs());
    // One bound is a curve w = g(u) and the other a number c that the curve
    // reaches at one end, so the region is u between an end and g⁻¹(w).
    let (curve, c, curve_is_lower) = if g2.is_constant() && g1.has(u) {
        (g1, g2, true)
    } else if g1.is_constant() && g2.has(u) {
        (g2, g1, false)
    } else {
        return None;
    };
    let rising = monotone(curve, u, a, b)?;
    let h = inverse(curve, u, w, a, b)?;
    let (ga, gb, cv) = (curve.at(u, a), curve.at(u, b), c.value());
    // Which end of [a, b] the curve meets c at, and where the w-range starts.
    let (new_lo_u, new_hi_u, far) = match (curve_is_lower, rising) {
        // c above an increasing curve: u from a to h(w), w from g(a) to c.
        (true, true) if close(gb, cv) => {
            (outer.lo.clone(), h.clone(), curve.subs_var(u, &outer.lo))
        }
        (true, false) if close(ga, cv) => {
            (h.clone(), outer.hi.clone(), curve.subs_var(u, &outer.hi))
        }
        (false, true) if close(ga, cv) => {
            (h.clone(), outer.hi.clone(), curve.subs_var(u, &outer.hi))
        }
        (false, false) if close(gb, cv) => {
            (outer.lo.clone(), h.clone(), curve.subs_var(u, &outer.lo))
        }
        _ => return None,
    };
    let far = nice(&far);
    let (w_lo, w_hi) = if curve_is_lower {
        (far, c.clone())
    } else {
        (c.clone(), far)
    };
    let why = format!(
        "The region is ${}\\le {x}\\le {}$, ${}\\le {y}\\le {}$. Seen the other way it is ${}\\le {y}\\le {}$ and ${}\\le {x}\\le {}$ (solving ${y}={}$ for ${x}$ gives ${x}={}$), so swap the order",
        latex(&outer.lo),
        latex(&outer.hi),
        latex(g1),
        latex(g2),
        latex(&w_lo),
        latex(&w_hi),
        latex(&nice(&new_lo_u)),
        latex(&nice(&new_hi_u)),
        latex(curve),
        latex(&h)
    );
    Some((
        Level {
            v: w.clone(),
            lo: w_lo,
            hi: w_hi,
        },
        Level {
            v: u.clone(),
            lo: nice(&new_lo_u),
            hi: nice(&new_hi_u),
        },
        why,
    ))
}

fn work(front: &Sym, mut levels: Vec<Level>, f: &Sym, st: &mut Steps) -> Done {
    st.push(
        "Start with",
        shown(&levels, &mul2(front.clone(), f.clone())),
    );
    let mut f = f.clone();
    // ln of e^{iφ}·R: the principal value, ln|R| + i·Arg, written out
    // before integrating so the antiderivative doesn't jump a branch cut.
    if let Some(innermost) = levels.last().cloned() {
        if let Some((g, note)) = principal_logs(&f, &innermost, &levels) {
            st.push(note, shown(&levels, &mul2(front.clone(), g.clone())));
            f = g;
        }
    }
    let mut original = (levels.clone(), f.clone());
    while levels.len() > 1 {
        let last = levels.len() - 1;
        let outer: Vec<String> = levels[..last].iter().map(|l| l.v.clone()).collect();
        // An inside antiderivative that needs erf, Si and the like (as
        // ∫e^{x²}dx does) usually means the other order is the easy one.
        let special = |s: &Sym| {
            let mut found = false;
            super::trigint::walk(s, &mut |t| {
                found |= matches!(
                    t,
                    Sym::Fn(
                        Func::Erf | Func::Erfc | Func::Erfi | Func::Si | Func::Ci | Func::Ei,
                        _
                    )
                )
            });
            found
        };
        let mut quiet = Steps::quiet();
        let prefer_swap = levels.len() == 2
            && !special(&f)
            && inner(&f, &levels[last], &outer, &mut quiet).is_some_and(|g| special(&g))
            && swap(&levels[0], &levels[1]).is_some_and(|(o, i, _)| {
                inner(&f, &i, std::slice::from_ref(&o.v), &mut Steps::quiet())
                    .is_some_and(|g| !special(&g))
            });
        if !prefer_swap {
            if let Some(g) = inner(&f, &levels[last], &outer, st) {
                f = g;
                levels.pop();
                // A triple integral down to a double one: the numbers, if
                // it comes to that, start from here.
                if levels.len() == 2 {
                    original = (levels.clone(), f.clone());
                }
                continue;
            }
        }
        // No antiderivative inside: try the other order for the last two.
        let swapped = (levels.len() == 2)
            .then(|| swap(&levels[0], &levels[1]))
            .flatten();
        let Some((new_outer, new_inner, why)) = swapped else {
            break;
        };
        let trial = vec![new_outer.clone(), new_inner.clone()];
        let mut quiet = Steps::quiet();
        if inner(
            &f,
            &new_inner,
            std::slice::from_ref(&new_outer.v),
            &mut quiet,
        )
        .is_none()
        {
            break;
        }
        st.push(why, shown(&trial, &f));
        levels = trial;
    }
    if levels.len() == 1 {
        let l = levels.pop().unwrap();
        let body = nice(&mul2(front.clone(), f));
        st.push(
            "That leaves an integral in one letter",
            format!(
                "\\int_{{{}}}^{{{}}}{}\\ d{}",
                latex(&l.lo),
                latex(&l.hi),
                super::diff::paren(&body),
                name(&l.v)
            ),
        );
        let bounds = Some((Bound::At(l.lo.clone()), Bound::At(l.hi.clone())));
        if let Ok(done) = integral_op(&body, &l.v, bounds, st) {
            return Ok(done);
        }
    }
    // Numerically, as nested one-letter integrals.
    let (levels, f) = original;
    if levels.len() > 2 {
        return Err("Solve couldn't find antiderivatives for this triple integral".into());
    }
    let value = front.value() * nested(&levels, &f, &mut Vec::new());
    st.push(
        "There's no antiderivative to use, so work it out numerically, one integral inside the other",
        format!(
            "{}\\approx {}",
            shown(&levels, &mul2(front.clone(), f.clone())),
            crate::format::value_latex(value)
        ),
    );
    if super::recognize(value).is_some() {
        st.push(
            "It matches a simple exact value to 10 significant figures (recognized from the number, not derived)",
            "",
        );
    }
    finish_numeric(value, st)
}

/// The integral over `levels` (outside in) with the outer letters set as
/// in `env`, numerically.
fn nested(levels: &[Level], f: &Sym, env: &mut Vec<(String, f64)>) -> f64 {
    let Some((l, rest)) = levels.split_first() else {
        let env = env.clone();
        return f.eval(&|nm| env.iter().find(|(k, _)| k == nm).map(|(_, v)| *v));
    };
    let at = |s: &Sym, env: &[(String, f64)]| {
        s.eval(&|nm| env.iter().find(|(k, _)| k == nm).map(|(_, v)| *v))
    };
    let (a, b) = (at(&l.lo, env), at(&l.hi, env));
    let mut g = |t: f64| {
        env.push((l.v.clone(), t));
        let r = nested(rest, f, env);
        env.pop();
        r
    };
    crate::calculus::integrate(&mut g, a, b)
}

/// The principal logarithm of e^{iφ(v)}·R for the innermost letter v, with
/// R real and of one sign over the region: ln|R| + i(φ + π[R<0] − 2πm),
/// when the angle stays inside one turn (−π, π] across [lo, hi].
fn principal_logs(f: &Sym, inner: &Level, levels: &[Level]) -> Option<(Sym, String)> {
    let v = inner.v.as_str();
    // A sample point inside the region, outside in.
    let mut env: Vec<(String, f64)> = Vec::new();
    for l in levels {
        let at = |s: &Sym, env: &[(String, f64)]| {
            s.eval(&|nm| env.iter().find(|(k, _)| k == nm).map(|(_, x)| *x))
        };
        let (a, b) = (at(&l.lo, &env), at(&l.hi, &env));
        env.push((l.v.clone(), a + 0.437 * (b - a)));
    }
    let changed = std::cell::Cell::new(false);
    let note = std::cell::RefCell::new(String::new());
    let fail = std::cell::Cell::new(false);
    let out = super::tidy::map(f, &|t: &Sym| {
        let Sym::Fn(Func::Ln, a) = t else { return None };
        if !a.has("i") || !a.has(v) {
            return None;
        }
        let mut phase = None;
        let mut rest = Vec::new();
        for g in a.factors() {
            match &g {
                Sym::Pow(b, e) if **b == var("e") && e.has("i") && phase.is_none() => {
                    phase = Some(nice(&expand(&div((**e).clone(), var("i")))))
                }
                _ => rest.push(g),
            }
        }
        let phi = phase?;
        let r = mul(rest);
        if phi.has("i") || r.has("i") || !phi.names().iter().all(|nm| nm == v || nm == "pi") {
            return None;
        }
        // R keeps one sign: checked on a grid of the region.
        let ev = |s: &Sym, env: &[(String, f64)]| {
            s.eval(&|nm| env.iter().find(|(k, _)| k == nm).map(|(_, x)| *x))
        };
        let mut sign = 0.0f64;
        for k in 1..10 {
            let mut e2 = env.clone();
            for (j, l) in levels.iter().enumerate() {
                let (lo, hi) = (ev(&l.lo, &e2), ev(&l.hi, &e2));
                e2[j].1 = lo + (k as f64 / 10.0) * (hi - lo);
            }
            let y = ev(&r, &e2);
            if !y.is_finite() || y == 0.0 || (sign != 0.0 && y.signum() != sign) {
                fail.set(true);
                return None;
            }
            sign = y.signum();
        }
        let negative = sign < 0.0;
        let shift = if negative { pi() } else { n(0) };
        let turn = |x: f64| {
            let p = phi.at(v, x) + if negative { std::f64::consts::PI } else { 0.0 };
            ((p + std::f64::consts::PI) / (2.0 * std::f64::consts::PI)).floor()
        };
        let (lo, hi) = (ev(&inner.lo, &env), ev(&inner.hi, &env));
        let eps = 1e-9 * (1.0 + (hi - lo).abs());
        let m = turn(lo + eps);
        if turn(hi - eps) != m || turn(0.5 * (lo + hi)) != m {
            fail.set(true);
            return None;
        }
        let arg = nice(&expand(&add(vec![
            phi.clone(),
            shift,
            mul(vec![n(-2 * m as i128), pi()]),
        ])));
        let size = if negative {
            nice(&neg(r.clone()))
        } else {
            r.clone()
        };
        changed.set(true);
        if note.borrow().is_empty() {
            *note.borrow_mut() = format!(
                "Use the principal logarithm, $\\ln z=\\ln|z|+i\\arg z$ with $-\\pi<\\arg z\\le\\pi$: for ${}$ between ${}$ and ${}$ the angle is ${}$",
                name(v),
                latex(&inner.lo),
                latex(&inner.hi),
                latex(&arg)
            );
        }
        Some(add2(func(Func::Ln, size), mul2(var("i"), arg)))
    });
    if fail.get() || !changed.get() {
        return None;
    }
    Some((nice(&expand(&out)), note.into_inner()))
}
