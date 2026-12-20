//! Definite integrals of step functions, ⌊x⌋ and ⌈x⌉: constant on each
//! piece between whole numbers, so the integral is a sum of integrals over
//! unit pieces, which closed-form power sums add up.

use super::convert::{to_sym, Defs};
use super::integrate::antiderivative;
use super::latex::{latex, name};
use super::sym::*;
use super::{finish_numeric, nice, poly, with_approx, Done, Steps};
use crate::ast::{Expr, Statement};
use crate::builtins::Builtin;

/// Whether `e` has ⌊v⌋ or ⌈v⌉ in it, and no other floor or ceiling.
fn steps_in(e: &Expr, v: &str) -> Option<bool> {
    let mut found = false;
    let mut other = false;
    e.walk(&mut |t| {
        if let Expr::Call(Builtin::Floor | Builtin::Ceil, args) = t {
            match args.as_slice() {
                [Expr::Var(w)] if w == v => found = true,
                _ => other = true,
            }
        }
    });
    (!other).then_some(found)
}

/// The integrand's LaTeX with ⌊v⌋ written k and ⌈v⌉ written (k + 1).
fn on_piece(body: &str, v: &str, k: &str) -> String {
    let floors = [
        format!("\\left\\lfloor {v}\\right\\rfloor"),
        format!("\\left\\lfloor{v}\\right\\rfloor"),
        format!("\\lfloor {v}\\rfloor"),
        format!("\\lfloor{v}\\rfloor"),
        format!("\\operatorname{{floor}}\\left({v}\\right)"),
        format!("\\operatorname{{floor}}({v})"),
        format!("\\mathrm{{floor}}\\left({v}\\right)"),
        format!("floor\\left({v}\\right)"),
        format!("floor({v})"),
    ];
    let mut out = body.to_owned();
    for f in &floors {
        out = out.replace(f.as_str(), &format!("{{{k}}}"));
        let c = f
            .replace("lfloor", "lceil")
            .replace("rfloor", "rceil")
            .replace("floor", "ceil");
        out = out.replace(c.as_str(), &format!("\\left({k}+1\\right)"));
    }
    out
}

/// `\int_{a}^{b}` at the start of `source`, and what follows it.
fn after_bounds(source: &str) -> Option<&str> {
    let mut rest = source.trim().strip_prefix("\\int")?;
    for mark in ['_', '^'] {
        rest = rest.trim_start().strip_prefix(mark)?.trim_start();
        if rest.starts_with('{') {
            let mut depth = 0;
            let mut end = None;
            for (i, c) in rest.char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            rest = &rest[end? + 1..];
        } else {
            let c = rest.chars().next()?;
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(rest)
}

/// Σ_{k=a}^{b} kᵖ, exactly.
fn power_sum(p: usize, a: i128, b: i128) -> Option<Q> {
    let mut total = Q::int(0);
    for k in a..=b {
        let mut t = Q::int(1);
        for _ in 0..p {
            t = t.mul(Q::int(k))?;
        }
        total = total.add(t)?;
    }
    Some(total)
}

/// The usual closed form for Σ_{k=1}^{N} kᵖ, to show.
fn formula(p: usize) -> Option<&'static str> {
    Some(match p {
        0 => "\\sum_{k=1}^{N}1=N",
        1 => "\\sum_{k=1}^{N}k=\\frac{N(N+1)}{2}",
        2 => "\\sum_{k=1}^{N}k^{2}=\\frac{N(N+1)(2N+1)}{6}",
        3 => "\\sum_{k=1}^{N}k^{3}=\\left(\\frac{N(N+1)}{2}\\right)^{2}",
        _ => return None,
    })
}

/// ∫ₐᵇ g(x, ⌊x⌋, ⌈x⌉) dx for numbers a < b, split at the whole numbers.
pub(crate) fn integral(source: &str, defs: &Defs, st: &mut Steps) -> Option<Done> {
    let Ok(Statement::Expr(Expr::Integral(v, lo, hi, body))) = crate::parse(source) else {
        return None;
    };
    if !steps_in(&body, &v)? {
        return None;
    }
    let (a, b) = (to_sym(&lo, defs).ok()?, to_sym(&hi, defs).ok()?);
    if !a.is_constant() || !b.is_constant() {
        return None;
    }
    let (af, bf) = (a.value(), b.value());
    if !af.is_finite() || !bf.is_finite() || af >= bf {
        return None;
    }
    let (first, last) = (af.floor() as i128, bf.ceil() as i128 - 1);
    if last - first > 100_000 {
        return None;
    }
    let k = ["n", "k", "m", "j"].into_iter().find(|c| {
        let mut used = false;
        body.visit_names(&mut |nm, _| used |= nm == *c);
        !used && *c != v
    })?;
    // The integrand on one piece, k ≤ x < k + 1.
    let integrand = after_bounds(source)?.trim();
    let integrand = integrand.strip_suffix(&format!("d{v}"))?.trim_end();
    let piece = on_piece(integrand, &v, k);
    let Ok(Statement::Expr(pe)) = crate::parse(&piece) else {
        return None;
    };
    if steps_in(&pe, &v) != Some(false) {
        return None;
    }
    let g = to_sym(&pe, defs).ok()?;
    let (x, kk) = (name(&v), name(k));
    st.push(
        format!(
            "Between whole numbers the floor and ceiling are constant: for ${kk}<{x}<{kk}+1$, $\\lfloor {x}\\rfloor={kk}$ and $\\lceil {x}\\rceil={kk}+1$ (the single points where they jump add no area). So split the integral into unit pieces"
        ),
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{x}=\\sum_{{{kk}={first}}}^{{{last}}}\\int_{{{kk}}}^{{{kk}+1}}{}\\ d{x}",
            latex(&a),
            latex(&b),
            integrand,
            latex(&g)
        ),
    );
    let whole = a.as_q().is_some_and(|q| q.is_int()) && b.as_q().is_some_and(|q| q.is_int());
    if whole {
        let mut inner = Steps::new();
        if let Some(big_g) = antiderivative(&g, &v, &mut inner) {
            for s in inner.into_steps() {
                st.push(s.note, s.latex);
            }
            let kv = var(k);
            let h = nice(&expand(&sub(
                big_g.subs_var(&v, &add2(kv.clone(), n(1))),
                big_g.subs_var(&v, &kv),
            )));
            // Pieces where the general formula for a piece is wrong, as when
            // k(k+1)/x² has k cancelled at k = 0 (that piece is 0, not 1),
            // or where the antiderivative has a pole: done on their own.
            let mut special: Vec<(i128, Sym)> = Vec::new();
            for j in first..=last {
                let gj = nice(&big_g.subs_var(k, &n(j)));
                let ends = [gj.at(&v, j as f64), gj.at(&v, (j + 1) as f64)];
                let general = h.subs_var(k, &n(j)).value();
                if ends.iter().all(|e| e.is_finite()) {
                    let actual = ends[1] - ends[0];
                    if (actual - general).abs() > 1e-9 * (1.0 + actual.abs()) {
                        let exact = nice(&sub(
                            gj.subs_var(&v, &n(j + 1)),
                            gj.subs_var(&v, &n(j)),
                        ));
                        special.push((j, exact));
                    }
                    continue;
                }
                if nice(&expand(&g.subs_var(k, &n(j)))).is_zero() {
                    special.push((j, n(0)));
                } else {
                    return Some(Err(format!(
                        "The piece from ${j}$ to ${}$ has a pole in it, so the integral doesn't converge",
                        j + 1
                    )));
                }
            }
            for (j, value) in &special {
                st.push(
                    format!("The piece from ${j}$ to ${}$ is worked out on its own (the general formula doesn't hold there)", j + 1),
                    format!(
                        "\\int_{{{j}}}^{{{}}}{}\\ d{x}={}",
                        j + 1,
                        latex(&nice(&g.subs_var(k, &n(*j)))),
                        latex(value)
                    ),
                );
            }
            st.push(
                "Evaluate each piece from the antiderivative",
                format!(
                    "\\int_{{{kk}}}^{{{kk}+1}}{}\\ d{x}={}",
                    latex(&g),
                    latex(&h)
                ),
            );
            // A polynomial in k: add with the power-sum formulas.
            if let Some(c) = poly::coeffs(&h, k) {
                let qs: Option<Vec<Q>> = c.iter().map(Sym::as_q).collect();
                if let Some(qs) = qs.filter(|qs| qs.len() <= 7) {
                    let mut total = Q::int(0);
                    let mut shown = Vec::new();
                    for (p, q) in qs.iter().enumerate() {
                        if q.is_zero() {
                            continue;
                        }
                        let s = power_sum(p, first, last)?;
                        if let Some(f) = formula(p) {
                            shown.push(format!(
                                "\\sum_{{{kk}={first}}}^{{{last}}}{}={}\\quad\\left({f}\\right)",
                                if p == 0 {
                                    "1".to_owned()
                                } else {
                                    latex(&powi(kv.clone(), p as i128))
                                },
                                latex(&Sym::Num(s))
                            ));
                        }
                        total = total.add(q.mul(s)?)?;
                    }
                    // Take back what the formula gave the zero pieces.
                    for (j, value) in &special {
                        let wrong = nice(&h.subs_var(k, &n(*j))).as_q()?;
                        total = total.sub(wrong)?.add(value.as_q()?)?;
                    }
                    st.push(
                        "Add the pieces term by term with the power-sum formulas",
                        shown.join(",\\ "),
                    );
                    if !special.is_empty() {
                        st.push(
                            "Swap in the pieces worked out on their own",
                            special
                                .iter()
                                .map(|(j, value)| {
                                    format!(
                                        "{kk}={j}:\\ {}\\to {}",
                                        latex(&nice(&h.subs_var(k, &n(*j)))),
                                        latex(value)
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join(",\\ "),
                        );
                    }
                    let result = Sym::Num(total);
                    let shown = with_approx(&result);
                    st.push("So", shown.clone());
                    return Some(Ok((shown, Some(latex(&result)))));
                }
            }
            // Otherwise add the pieces one by one.
            if last - first <= 60 {
                let terms: Vec<Sym> = (first..=last)
                    .map(|j| match special.iter().find(|(i, _)| *i == j) {
                        Some((_, value)) => value.clone(),
                        None => nice(&h.subs_var(k, &n(j))),
                    })
                    .collect();
                let total = super::tidy::final_form(&nice(&add(terms)), &mut Steps::quiet());
                let shown = with_approx(&total);
                st.push("Add the pieces", shown.clone());
                return Some(Ok((shown, Some(latex(&total)))));
            }
        }
    }
    // Bounds between whole numbers: the end pieces stop at the bounds.
    if !whole && last - first <= 60 {
        let mut inner = Steps::new();
        if let Some(big_g) = antiderivative(&g, &v, &mut inner) {
            for s in inner.into_steps() {
                st.push(s.note, s.latex);
            }
            let mut terms = Vec::new();
            for j in first..=last {
                let p = if (j as f64) < af { a.clone() } else { n(j) };
                let q = if ((j + 1) as f64) > bf {
                    b.clone()
                } else {
                    n(j + 1)
                };
                let gj = big_g.subs_var(k, &n(j));
                terms.push(sub(gj.subs_var(&v, &q), gj.subs_var(&v, &p)));
            }
            let total = super::tidy::final_form(&nice(&add(terms)), &mut Steps::quiet());
            if total.value().is_finite() {
                let shown = with_approx(&total);
                st.push(
                    "Evaluate each piece from the antiderivative (the first and last pieces stop at the bounds) and add them",
                    shown.clone(),
                );
                return Some(Ok((shown, Some(latex(&total)))));
            }
        }
    }
    // Numerically, piece by piece, so no jump is smeared.
    let mut sum = 0.0;
    for j in first..=last {
        let (p, q) = ((j as f64).max(af), ((j + 1) as f64).min(bf));
        if q <= p {
            continue;
        }
        let gj = g.subs_var(k, &n(j));
        sum += crate::calculus::integrate(&mut |t| gj.at(&v, t), p, q);
    }
    st.push(
        "Work out each piece numerically and add them",
        format!("\\approx {}", crate::format::value_latex(sum)),
    );
    Some(finish_numeric(sum, st))
}
