//! Numeric answers, recognising constants, and roots.

use super::*;

/// A numerical value of an integral, recognized as a simple exact number
/// when it is one, or reported as diverging when it runs away.
pub(crate) fn finish_numeric(num: f64, st: &mut Steps) -> Done {
    if num.is_nan() {
        return Err("The area doesn't settle when added up numerically".into());
    }
    if !num.is_finite() || num.abs() > 1e9 {
        st.push("The area grows without bound, so the integral diverges", "");
        return Ok(("\\text{diverges}".into(), None));
    }
    if let Some(exact) = recognize(num) {
        let result = with_approx(&exact);
        st.push("So", result.clone());
        return Ok((result, Some(latex(&exact))));
    }
    if let Some(exact) = identify(num) {
        let result = with_approx(&exact);
        let catalan = if exact.has(CATALAN) {
            " ($\\mathrm{G}=1-\\frac{1}{3^{2}}+\\frac{1}{5^{2}}-\\dots\\approx 0.9160$ is Catalan's constant)"
        } else {
            ""
        };
        st.push(
            format!(
                "The value matches ${}$ to 10 significant figures, so that is almost certainly its exact value (recognized from the number, not derived){catalan}",
                latex(&exact)
            ),
            result.clone(),
        );
        // G alone would read as the gravitational constant on the graph.
        let answer = if exact.has(CATALAN) {
            crate::format::value_latex(num)
        } else {
            latex(&exact)
        };
        return Ok((result, Some(answer)));
    }
    let shown = crate::format::value_latex(num);
    st.push("So", format!("\\approx {shown}"));
    Ok((format!("\\approx {shown}"), Some(shown)))
}

/// An exact form for a value worked out numerically: a + c·K for a known
/// constant K (π², √π, ζ(3), ln 2, π/√3, …), a whole or half number a, and
/// a simple fraction c, when they agree to about 10 significant figures.
pub(crate) fn identify(v: f64) -> Option<Sym> {
    if !v.is_finite() || v == 0.0 || v.abs() > 1e6 {
        return None;
    }
    let ln = |k: i128| func(Func::Ln, n(k));
    let basis: Vec<Sym> = vec![
        pi(),
        powi(pi(), 2),
        powi(pi(), 3),
        powi(pi(), 4),
        sqrt(pi()),
        sqrt(n(2)),
        sqrt(n(3)),
        sqrt(n(5)),
        mul2(pi(), sqrt(n(2))),
        mul2(pi(), sqrt(n(3))),
        sqrt(mul2(n(2), pi())),
        ln(2),
        ln(3),
        powi(ln(2), 2),
        mul2(pi(), ln(2)),
        func(Func::Zeta, n(3)),
        func(Func::Zeta, n(5)),
        var("e"),
        powi(var("e"), 2),
        pow(var("e"), n(-1)),
        var(EULER),
        powi(func(Func::Gamma, frac(1, 4)), 2),
        powi(func(Func::Gamma, frac(1, 3)), 3),
        var(CATALAN),
        func(Func::Ln, add2(n(1), var("e"))),
        mul2(pi(), func(Func::Ln, div(add2(n(1), sqrt(n(5))), n(2)))),
        mul2(pi(), func(Func::Ln, add2(n(1), sqrt(n(2))))),
        powi(func(Func::Ln, n(2)), 3),
        mul2(powi(pi(), 2), func(Func::Ln, n(2))),
    ];
    let tol = 2e-10 * v.abs().max(1.0);
    let mut best: Option<(i128, Sym)> = None;
    for k in &basis {
        let kv = k.value();
        for a2 in -6i128..=6 {
            let a = a2 as f64 / 2.0;
            for d in 1..=48i128 {
                let c = (v - a) * d as f64 / kv;
                let p = c.round();
                if p == 0.0 || p.abs() > 2000.0 || (c - p).abs() * kv / d as f64 > tol {
                    continue;
                }
                // The simplest: smallest denominator and numerator.
                let cost = d * 4 + p.abs() as i128 + a2.abs() * 8;
                if best.as_ref().is_none_or(|(b, _)| cost < *b) {
                    let s = add2(frac(a2, 2), mul2(frac(p as i128, d), k.clone()));
                    best = Some((cost, s));
                }
                break;
            }
        }
    }
    if best.is_some() {
        return best.map(|(_, s)| s);
    }
    // a + c·K with a fraction a (25/3 − 10 ln 2): small coefficients only,
    // so a match is very unlikely to be a coincidence.
    for k in &basis {
        let kv = k.value();
        for d in 1..=12i128 {
            for p in -40i128..=40 {
                if p == 0 || gcd(p.abs(), d) != 1 {
                    continue;
                }
                let a = v - p as f64 / d as f64 * kv;
                for q in 1..=12i128 {
                    let top = a * q as f64;
                    let r = top.round();
                    if (top - r).abs() / (q as f64) > tol || r.abs() > 5000.0 {
                        continue;
                    }
                    let cost = d * 4 + p.abs() + q * 6 + (r.abs() as i128) / 4;
                    if best.as_ref().is_none_or(|(b, _)| cost < *b) {
                        let s = add2(frac(r as i128, q), mul2(frac(p, d), k.clone()));
                        best = Some((cost, s));
                    }
                    break;
                }
            }
        }
    }
    best.map(|(_, s)| s)
}

pub(crate) fn has_decimal(s: &Sym) -> bool {
    let mut found = false;
    trigint::walk(s, &mut |t| found |= matches!(t, Sym::Real(_)));
    found
}

/// p/q or p/q·π for small q, when `v` is within rounding of one.
pub(crate) fn recognize(v: f64) -> Option<Sym> {
    for d in 1..=12i128 {
        for (unit, scale) in [(n(1), 1.0), (pi(), std::f64::consts::PI)] {
            let k = v * d as f64 / scale;
            if (k - k.round()).abs() < 1e-9 && k.abs() < 1e6 {
                return Some(mul2(frac(k.round() as i128, d), unit));
            }
        }
    }
    None
}

/// Where an integrand is undefined between a and b: a zero of its
/// denominator.
pub(super) fn singularity(s: &Sym, v: &str, a: f64, b: f64) -> Option<Sym> {
    let (_, bottom) = num_den(s);
    if !bottom.has(v) {
        return None;
    }
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    match solve::solve(expand(&bottom), n(0), v, &mut Steps::quiet(), 0) {
        Outcome::Roots(rs) => rs
            .into_iter()
            .find(|r| r.is_constant() && (lo - 1e-12..=hi + 1e-12).contains(&r.value())),
        _ => None,
    }
}

/// Solves f = 0 for the roots of a function or curve.
pub(super) fn roots(f: Sym, v: &str, st: &mut Steps) -> Done {
    let (result, answer) = equation(f, n(0), v, st)?;
    // Roots of a curve are points on the x-axis, which the graph can show.
    let answer = answer.and_then(|a| {
        let values = a.split_once('=')?.1.to_owned();
        let list: Vec<String> = match values
            .strip_prefix("\\left[")
            .and_then(|s| s.strip_suffix("\\right]"))
        {
            Some(inner) => split_top(inner),
            None => vec![values],
        };
        let points: Vec<String> = list
            .iter()
            .map(|x| format!("\\left({x},0\\right)"))
            .collect();
        Some(if points.len() == 1 {
            points[0].clone()
        } else {
            format!("\\left[{}\\right]", points.join(","))
        })
    });
    Ok((result, answer))
}

/// Splits on commas that are not inside braces or brackets.
pub(crate) fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let chars = s.chars().peekable();
    for c in chars {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}
