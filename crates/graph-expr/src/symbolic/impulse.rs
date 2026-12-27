//! The Dirac delta and the Heaviside step in integrals. Under an integral
//! δ(x − a) sifts out the value of what multiplies it at a, and H(x − a)
//! cuts the interval at a, so each piece is an ordinary integral.

use super::convert::{to_sym, Defs};
use super::diff;
use super::latex::{latex, name};
use super::solve::{self, Outcome};
use super::sym::*;
use super::{integral_op, nice, poly, with_approx, Bound, Done, Steps};
use crate::ast::Statement;

/// Whether `s` has δ or H of something in `v`.
pub(super) fn has_impulse(s: &Sym, v: &str) -> bool {
    let mut found = false;
    super::trigint::walk(s, &mut |t| {
        if let Sym::Fn(Func::Dirac(_) | Func::Heaviside, a) = t {
            found |= a.has(v);
        }
    });
    found
}

/// One term of the integrand: what multiplies a delta, the delta's order
/// and its argument.
struct Delta {
    coef: Sym,
    order: u8,
    arg: Sym,
}

/// A term `c·δ⁽ⁿ⁾(g)` split into its parts, or None when it has no delta
/// of `v`.
fn delta_of(term: &Sym, v: &str) -> Option<Result<Delta, String>> {
    let factors = term.factors();
    let deltas: Vec<usize> = factors
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f, Sym::Fn(Func::Dirac(_), a) if a.has(v)))
        .map(|(i, _)| i)
        .collect();
    match deltas.as_slice() {
        [] => None,
        [i] => {
            let Sym::Fn(Func::Dirac(order), arg) = &factors[*i] else {
                unreachable!()
            };
            let coef = mul(factors
                .iter()
                .enumerate()
                .filter(|(j, _)| j != i)
                .map(|(_, f)| f.clone())
                .collect());
            if has_impulse(&coef, v) && coef.has(v) {
                let mut inner = false;
                super::trigint::walk(&coef, &mut |t| {
                    inner |= matches!(t, Sym::Fn(Func::Dirac(_), a) if a.has(v));
                });
                if inner {
                    return Some(Err(
                        "A product of deltas in the same variable has no meaning".into(),
                    ));
                }
            }
            Some(Ok(Delta {
                coef,
                order: *order,
                arg: (**arg).clone(),
            }))
        }
        _ => Some(Err(
            "A product of deltas in the same variable has no meaning".into(),
        )),
    }
}

/// The value of a numeric bound, ±∞ included.
fn bound_value(b: &Bound) -> Option<f64> {
    match b {
        Bound::At(x) if x.is_constant() => Some(x.value()),
        Bound::Infinite(i) => Some(*i),
        _ => None,
    }
}

fn bound_latex(b: &Bound) -> String {
    match b {
        Bound::At(x) => latex(x),
        Bound::Infinite(i) if *i > 0.0 => "\\infty".into(),
        Bound::Infinite(_) => "-\\infty".into(),
    }
}

/// The zeros of g in v, with every whole-number k of a periodic answer
/// that lands between `lo` and `hi`.
fn zeros(g: &Sym, v: &str, lo: Option<f64>, hi: Option<f64>) -> Result<Vec<Sym>, String> {
    let roots = match solve::solve(g.clone(), n(0), v, &mut Steps::quiet(), 0) {
        Outcome::Roots(r) => r,
        Outcome::All => return Err(format!("δ({}) is δ(0) everywhere", latex(g))),
        Outcome::Fail => {
            return Err(format!(
                "Solve couldn't find where {} = 0 to put the delta's impulses",
                latex(g)
            ))
        }
    };
    let k = solve::integer_name(v);
    let mut out = Vec::new();
    for r in roots {
        if !r.has(k) {
            out.push(r);
            continue;
        }
        // A periodic family: only between finite bounds.
        let (Some(a), Some(b)) = (lo, hi) else {
            return Err("A delta with infinitely many impulses needs finite bounds".into());
        };
        if !a.is_finite() || !b.is_finite() {
            return Err("A delta with infinitely many impulses needs finite bounds".into());
        }
        for j in -2000..=2000 {
            let at = nice(&r.subs_var(k, &n(j)));
            let x = at.value();
            if x >= a.min(b) && x <= a.max(b) && !out.contains(&at) {
                out.push(at);
            }
        }
    }
    Ok(out)
}

/// What one impulse at r adds: (−1)ⁿ c⁽ⁿ⁾(r) / (|g'(r)| g'(r)ⁿ).
fn weight(d: &Delta, v: &str, r: &Sym) -> Result<Sym, String> {
    let slope = diff::derivative(&d.arg, v);
    let at = nice(&slope.subs_var(v, r));
    if at.is_zero() {
        return Err(format!(
            "δ({}) has no weight at {} = {}, where its inside only touches 0",
            latex(&d.arg),
            name(v),
            latex(r)
        ));
    }
    if d.order > 0 && slope.has(v) {
        return Err(
            "Solve works out derivatives of δ only of a straight line, as δ'(x − a)".into(),
        );
    }
    let mut c = d.coef.clone();
    for _ in 0..d.order {
        c = diff::derivative(&c, v);
    }
    let sign = if d.order % 2 == 1 { n(-1) } else { n(1) };
    let size = nice(&func(Func::Abs, at.clone()));
    Ok(nice(&div(
        mul2(sign, c.subs_var(v, r)),
        mul2(size, powi(at, d.order as i128)),
    )))
}

/// How much of an impulse at r the interval takes: 1 inside, ½ at an end,
/// 0 outside. A zero with letters in it is taken to be inside.
fn share(r: &Sym, lo: Option<f64>, hi: Option<f64>) -> Option<Sym> {
    let (Some(a), Some(b)) = (lo, hi) else {
        return Some(n(1));
    };
    if !r.is_constant() {
        return Some(n(1));
    }
    let (a, b) = (a.min(b), a.max(b));
    let x = r.value();
    let close = |p: f64| p.is_finite() && (x - p).abs() <= 1e-12 * (1.0 + p.abs());
    if close(a) || close(b) {
        Some(frac(1, 2))
    } else if x > a && x < b {
        Some(n(1))
    } else {
        None
    }
}

/// ∫ s dv with deltas and steps in it, between `bounds` or indefinite.
/// None leaves it to the other methods.
pub(super) fn integral(
    s: &Sym,
    v: &str,
    bounds: &Option<(Bound, Bound)>,
    st: &mut Steps,
) -> Option<Done> {
    if !has_impulse(s, v) {
        return None;
    }
    match bounds {
        Some((lo, hi)) => Some(definite(s, v, lo, hi, st)),
        None => indefinite(s, v, st),
    }
}

fn definite(s: &Sym, v: &str, lo: &Bound, hi: &Bound, st: &mut Steps) -> Done {
    let (a, b) = (bound_value(lo), bound_value(hi));
    let backwards = matches!((a, b), (Some(a), Some(b)) if a > b);
    let int = |body: &Sym| {
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}",
            bound_latex(lo),
            bound_latex(hi),
            super::diff::paren(body),
            name(v)
        )
    };
    let mut total: Vec<Sym> = Vec::new();
    let mut rest: Vec<Sym> = Vec::new();
    let mut assumed: Vec<Sym> = Vec::new();
    for term in expand(s).terms() {
        let Some(d) = delta_of(&term, v) else {
            rest.push(term);
            continue;
        };
        let d = d?;
        let mut sifted = Vec::new();
        for r in zeros(&d.arg, v, a, b)? {
            let Some(part) = share(&r, a, b) else {
                continue;
            };
            if !r.is_constant() && (a.is_some_and(f64::is_finite) || b.is_some_and(f64::is_finite))
            {
                assumed.push(r.clone());
            }
            sifted.push(nice(&mul2(part, weight(&d, v, &r)?)));
        }
        let mut value = nice(&add(sifted));
        if backwards {
            value = nice(&neg(value));
        }
        let note = match d.order {
            0 => format!(
                "Sifting property: $\\int f({x})\\,\\delta({x}-a)\\,d{x}=f(a)$ for each $a$ where the inside of $\\delta$ is 0 within the bounds (divided by the inside's slope there; an impulse at an end counts half)",
                x = name(v)
            ),
            k => format!(
                "Each derivative on $\\delta$ moves to the other factor with a minus sign: $\\int f({x})\\,\\delta^{{({k})}}({x}-a)\\,d{x}=(-1)^{{{k}}}f^{{({k})}}(a)$",
                x = name(v)
            ),
        };
        st.push(note, format!("{}={}", int(&term), latex(&value)));
        total.push(value);
    }
    for r in &assumed {
        st.push(
            format!(
                "This takes ${}$ to lie between the bounds; outside them that impulse adds nothing",
                latex(r)
            ),
            "",
        );
    }
    let rest = nice(&add(rest));
    if !rest.is_zero() {
        let value = if has_impulse(&rest, v) {
            stepped(&rest, v, lo, hi, a, b, st)?
        } else {
            let done = integral_op(&rest, v, Some((clone_bound(lo), clone_bound(hi))), st)?;
            answer_sym(&done)?
        };
        total.push(value);
    }
    let value = nice(&add(total));
    let result = with_approx(&value);
    st.push("So", result.clone());
    Ok((result, Some(latex(&value))))
}

fn clone_bound(b: &Bound) -> Bound {
    match b {
        Bound::At(x) => Bound::At(x.clone()),
        Bound::Infinite(i) => Bound::Infinite(*i),
    }
}

/// The exact value a finished integral gave.
fn answer_sym(done: &(String, Option<String>)) -> Result<Sym, String> {
    let exact = done
        .1
        .as_ref()
        .ok_or("Solve couldn't find this integral exactly")?;
    match crate::parse(exact) {
        Ok(Statement::Expr(e)) => to_sym(&e, &Defs::from_rows(&[])),
        _ => Err("Solve couldn't read back a piece of this integral".into()),
    }
}

/// A step H(g) with g a line in v: where it switches, and whether it
/// is on above that point (g rising) or below it.
fn switch(g: &Sym, v: &str) -> Option<(Sym, bool)> {
    let c = poly::coeffs(g, v)?;
    if c.len() != 2 || !c[1].is_constant() || c[1].value() == 0.0 {
        return None;
    }
    Some((
        nice(&neg(div(c[0].clone(), c[1].clone()))),
        c[1].value() > 0.0,
    ))
}

/// The steps in `s` (a sum with no deltas of v): each H(g) of v.
fn steps_of(s: &Sym, v: &str) -> Vec<Sym> {
    let mut out: Vec<Sym> = Vec::new();
    super::trigint::walk(s, &mut |t| {
        if let Sym::Fn(Func::Heaviside, g) = t {
            if g.has(v) && !out.contains(g) {
                out.push((**g).clone());
            }
        }
    });
    out
}

/// ∫ of steps H(g) times ordinary functions: split the interval where
/// each step switches, so on each piece every H is 0 or 1.
fn stepped(
    s: &Sym,
    v: &str,
    lo: &Bound,
    hi: &Bound,
    a: Option<f64>,
    b: Option<f64>,
    st: &mut Steps,
) -> Result<Sym, String> {
    let gs = steps_of(s, v);
    let mut cuts: Vec<(Sym, bool)> = Vec::new();
    for g in &gs {
        let Some(c) = switch(g, v) else {
            return Err(format!(
                "Solve splits an integral at a step H(g) only when g is a straight line in {}",
                name(v)
            ));
        };
        cuts.push(c);
    }
    // One step at a point with letters: it starts (or ends) the integral there.
    if cuts.iter().any(|(r, _)| !r.is_constant()) {
        let [(r, rising)] = cuts.as_slice() else {
            return Err(
                "Solve splits an integral at several steps only when they switch at numbers".into(),
            );
        };
        let on = set_steps(s, &gs, &|_| *rising);
        let (from, to) = if *rising {
            (Bound::At(r.clone()), clone_bound(hi))
        } else {
            (clone_bound(lo), Bound::At(r.clone()))
        };
        st.push(
            format!(
                "$H({})$ is 1 for ${}{}{}$ and 0 on the other side, so the integral runs from ${}$ to ${}$ (taking ${}$ between the bounds)",
                latex(&gs[0]),
                name(v),
                if *rising { ">" } else { "<" },
                latex(r),
                bound_latex(&from),
                bound_latex(&to),
                latex(r)
            ),
            format!(
                "\\int_{{{}}}^{{{}}}{}\\ d{}",
                bound_latex(&from),
                bound_latex(&to),
                diff::paren(&on),
                name(v)
            ),
        );
        let done = integral_op(&on, v, Some((from, to)), st)?;
        return answer_sym(&done);
    }
    let (Some(a), Some(b)) = (a, b) else {
        return Err("Solve splits an integral at steps only between numeric bounds".into());
    };
    if a > b {
        return Err("Write the bounds of an integral with steps from low to high".into());
    }
    // The pieces between the switching points inside the interval.
    let mut points: Vec<(f64, Bound)> = vec![(a, clone_bound(lo))];
    let mut inner: Vec<&Sym> = cuts
        .iter()
        .map(|(r, _)| r)
        .filter(|r| r.value() > a && r.value() < b)
        .collect();
    inner.sort_by(|p, q| p.value().total_cmp(&q.value()));
    inner.dedup_by(|p, q| p.value() == q.value());
    for r in inner {
        points.push((r.value(), Bound::At(r.clone())));
    }
    points.push((b, clone_bound(hi)));
    let mut pieces: Vec<Sym> = Vec::new();
    let mut shown: Vec<String> = Vec::new();
    for w in points.windows(2) {
        let ((p, from), (q, to)) = (&w[0], &w[1]);
        let mid = match (p.is_finite(), q.is_finite()) {
            (true, true) => 0.5 * (p + q),
            (true, false) => p + 1.0,
            (false, true) => q - 1.0,
            (false, false) => 0.0,
        };
        let on = nice(&set_steps(s, &gs, &|g| {
            g.eval(&|n: &str| (n == v).then_some(mid)) > 0.0
        }));
        if on.is_zero() {
            continue;
        }
        shown.push(format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}",
            bound_latex(from),
            bound_latex(to),
            diff::paren(&on),
            name(v)
        ));
        pieces.push(on.clone());
        let done = integral_op(
            &on,
            v,
            Some((clone_bound(from), clone_bound(to))),
            &mut Steps::quiet(),
        )?;
        let value = answer_sym(&done)?;
        pieces.pop();
        pieces.push(value);
    }
    let whole = format!(
        "\\int_{{{}}}^{{{}}}{}\\ d{}",
        bound_latex(lo),
        bound_latex(hi),
        diff::paren(s),
        name(v)
    );
    st.push(
        format!(
            "Each step $H(u)$ is 0 where $u<0$ and 1 where $u>0$, so split the interval where they switch; the pieces where the integrand is 0 drop out"
        ),
        if shown.is_empty() {
            format!("{whole}=0")
        } else {
            format!("{whole}={}", shown.join("+"))
        },
    );
    let value = nice(&add(pieces));
    st.push(
        "Integrate each piece and add",
        format!("{whole}={}", latex(&value)),
    );
    Ok(value)
}

/// `s` with each step H(g) of `gs` set to 1 where `on(g)` and 0 elsewhere.
fn set_steps(s: &Sym, gs: &[Sym], on: &dyn Fn(&Sym) -> bool) -> Sym {
    super::tidy::map(s, &|t| match t {
        Sym::Fn(Func::Heaviside, g) if gs.contains(g) => Some(n(i128::from(on(g)))),
        _ => None,
    })
}

/// ∫ c(v)·δ(a(v − r)) dv = c(r)/|a|·H(v − r), and ∫ c(v)·H(g) dv =
/// H(g)·(F(v) − F(r)), F an antiderivative of c and r where g switches.
fn indefinite(s: &Sym, v: &str, st: &mut Steps) -> Option<Done> {
    let mut out: Vec<Sym> = Vec::new();
    let mut rest: Vec<Sym> = Vec::new();
    for term in expand(s).terms() {
        match delta_of(&term, v) {
            Some(Ok(d)) if d.order == 0 => {
                let (r, rising) = switch(&d.arg, v)?;
                let w = weight(&d, v, &r).ok()?;
                let step = if rising {
                    func(Func::Heaviside, sub(var(v), r.clone()))
                } else {
                    func(Func::Heaviside, sub(r.clone(), var(v)))
                };
                let piece = nice(&mul2(w, step));
                st.push(
                    "The antiderivative of an impulse is a step: $\\int f(x)\\,\\delta(x-a)\\,dx=f(a)\\,H(x-a)$",
                    format!("{}={}", super::integrate::ii(&term, v), latex(&piece)),
                );
                out.push(piece);
            }
            Some(Err(e)) => return Some(Err(e)),
            Some(Ok(_)) => return None,
            None => rest.push(term),
        }
    }
    // c(v)·H(g): one step per term.
    let mut plain: Vec<Sym> = Vec::new();
    for term in rest {
        let gs = steps_of(&term, v);
        match gs.as_slice() {
            [] => plain.push(term),
            [g] => {
                let (r, _) = switch(g, v)?;
                let h = func(Func::Heaviside, g.clone());
                let c = nice(&div(term.clone(), h.clone()));
                if has_impulse(&c, v) {
                    return None;
                }
                let f = super::integrate::antiderivative(&c, v, &mut Steps::quiet())?;
                let piece = nice(&mul2(h, sub(f.clone(), f.subs_var(v, &r))));
                st.push(
                    format!(
                        "A step switches the integrand on at ${}={}$, so the antiderivative is $H\\cdot\\left(F({x})-F({})\\right)$ with $F$ an antiderivative of the rest: it is 0 before the switch and joins up there",
                        name(v),
                        latex(&r),
                        latex(&r),
                        x = name(v)
                    ),
                    format!("{}={}", super::integrate::ii(&term, v), latex(&piece)),
                );
                out.push(piece);
            }
            _ => return None,
        }
    }
    let plain = nice(&add(plain));
    if !plain.is_zero() {
        out.push(super::integrate::antiderivative(&plain, v, st)?);
    }
    let f = nice(&add(out));
    st.push(
        "So, adding the constant of integration",
        format!("{}={}+C", super::integrate::ii(s, v), latex(&f)),
    );
    Some(Ok((format!("{}+C", latex(&f)), Some(latex(&f)))))
}
