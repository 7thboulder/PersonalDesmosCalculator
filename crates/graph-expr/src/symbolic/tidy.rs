//! The last pass over a final answer: forms the everyday simplifier leaves
//! alone because they make working longer, but that make an answer shorter.
//! Each change is a step of its own.

use super::latex::latex;
use super::sym::*;
use super::{nice, Steps};

/// Rebuilds `s` bottom up, with `f` given the chance to replace each node.
pub fn map(s: &Sym, f: &dyn Fn(&Sym) -> Option<Sym>) -> Sym {
    let inner = match s {
        Sym::Add(xs) => add(xs.iter().map(|x| map(x, f)).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(|x| map(x, f)).collect()),
        Sym::Pow(a, b) => pow(map(a, f), map(b, f)),
        Sym::Fn(g, a) => func(*g, map(a, f)),
        other => other.clone(),
    };
    f(&inner).unwrap_or(inner)
}

/// sin, cos and tan of odd twelfths of π as radicals: sin(π/12) = (√6 − √2)/4.
fn twelfths(s: &Sym) -> Option<Sym> {
    let Sym::Fn(g, a) = s else { return None };
    let c = pi_multiple(a)?;
    let t = c.mul(Q::int(12)).filter(|t| t.is_int())?.n.rem_euclid(24);
    if t % 2 == 0 || t % 3 == 0 {
        return None;
    }
    let r6 = sqrt(n(6));
    let r2 = sqrt(n(2));
    let low = div(sub(r6.clone(), r2.clone()), n(4)); // sin 15°
    let high = div(add2(r6, r2), n(4)); // sin 75°
                                        // sin of t twelfths of π, t odd and not a multiple of 3.
    let sin_t = |t: i128| -> Sym {
        let (sign, t) = if t >= 12 { (-1, t - 12) } else { (1, t) };
        let t = if t > 6 { 12 - t } else { t };
        mul2(n(sign), if t == 1 { low.clone() } else { high.clone() })
    };
    let sin = sin_t(t);
    let cos = sin_t((t + 6).rem_euclid(24));
    Some(match g {
        Func::Sin => sin,
        Func::Cos => cos,
        Func::Tan => div(sin, cos),
        Func::Cot => div(cos, sin),
        Func::Sec => div(n(1), cos),
        Func::Csc => div(n(1), sin),
        _ => return None,
    })
}

fn len(s: &Sym) -> usize {
    latex(s).len()
}

/// The final answer in its simplest exact form, with each change shown.
pub fn final_form(value: &Sym, st: &mut Steps) -> Sym {
    let mut best = value.clone();
    if !best.is_constant() {
        return best;
    }
    let mut has_twelfth = false;
    super::trigint::walk(&best, &mut |t| has_twelfth |= twelfths(t).is_some());
    if has_twelfth {
        let exact = nice(&map(&best, &twelfths));
        if len(&exact) < len(&best)
            && (exact.value() - best.value()).abs() < 1e-9 * best.value().abs().max(1.0)
        {
            st.push(
                "Use the exact values $\\sin\\frac{\\pi}{12}=\\frac{\\sqrt{6}-\\sqrt{2}}{4}$ and $\\cos\\frac{\\pi}{12}=\\frac{\\sqrt{6}+\\sqrt{2}}{4}$ and simplify",
                latex(&exact),
            );
            best = exact;
        }
    }
    let mut logs = false;
    super::trigint::walk(&best, &mut |t| logs |= log_root(t).is_some());
    if logs {
        let tidier = nice(&map(&best, &log_root));
        if len(&tidier) < len(&best)
            && (tidier.value() - best.value()).abs() < 1e-9 * best.value().abs().max(1.0)
        {
            st.push(
                "Clear the root from the bottom of the log and write what is inside as a square: $\\frac{\\sqrt{2}+1}{\\sqrt{2}-1}=(\\sqrt{2}+1)^2$, so its log is $2\\ln(\\sqrt{2}+1)$",
                latex(&tidier),
            );
            best = tidier;
        }
    }
    if let Some(paired) = arctan_pairs(&best) {
        let paired = nice(&paired);
        st.push(
            "Pair the arctangents whose arguments multiply to 1: $\\arctan a+\\arctan\\frac{1}{a}=\\frac{\\pi}{2}$ for $a>0$",
            latex(&paired),
        );
        best = paired;
    }
    let again = nice(&best);
    if len(&again) < len(&best) {
        st.push("Simplify", latex(&again));
        best = again;
    }
    best
}

/// c·arctan a + c·arctan b with ab = 1 and a, b > 0, as c·π/2, in a
/// constant sum (over one denominator or not).
fn arctan_pairs(s: &Sym) -> Option<Sym> {
    let (top, bottom) = num_den(s);
    let terms = expand(&top).terms();
    let split = |t: &Sym| -> Option<(Sym, f64)> {
        let (c, rest) = split_coef(t);
        let mut other = vec![c];
        let mut arg = None;
        for f in rest.factors() {
            match f {
                Sym::Fn(Func::Atan, a) if arg.is_none() && a.is_constant() => arg = Some(a.value()),
                f => other.push(f),
            }
        }
        Some((mul(other), arg?))
    };
    let mut used = vec![false; terms.len()];
    let mut out = Vec::new();
    let mut any = false;
    for i in 0..terms.len() {
        if used[i] {
            continue;
        }
        if let Some((c, a)) = split(&terms[i]) {
            let partner = (i + 1..terms.len()).find(|&j| {
                !used[j]
                    && split(&terms[j]).is_some_and(|(d, b)| {
                        d == c && a > 0.0 && b > 0.0 && (a * b - 1.0).abs() < 1e-12
                    })
            });
            if let Some(j) = partner {
                used[i] = true;
                used[j] = true;
                any = true;
                out.push(mul(vec![c, pi(), frac(1, 2)]));
                continue;
            }
        }
        used[i] = true;
        out.push(terms[i].clone());
    }
    any.then(|| div(add(out), bottom))
}

/// `p + q√d` as rationals p, q and whole d, when `s` is that.
fn surd(s: &Sym) -> Option<(Q, Q, i128)> {
    let mut p = Q::ZERO;
    let mut q = Q::ZERO;
    let mut d = 0;
    for t in expand(s).terms() {
        match &t {
            Sym::Num(x) => p = p.add(*x)?,
            _ => {
                let (c, rest) = split_coef(&t);
                let Sym::Pow(b, e) = &rest else { return None };
                let (Some(b), true) = (b.as_q(), e.as_q() == Some(Q::new(1, 2)?)) else {
                    return None;
                };
                if !b.is_int() || (d != 0 && d != b.n) {
                    return None;
                }
                d = b.n;
                q = q.add(c.as_q()?)?;
            }
        }
    }
    (d != 0).then_some((p, q, d))
}

/// ln of a number with a root in it, tidier: the bottom's root cleared
/// with its conjugate, and a perfect square inside taken out as a factor 2.
fn log_root(s: &Sym) -> Option<Sym> {
    let Sym::Fn(Func::Ln, a) = s else { return None };
    if !a.is_constant() || a.value() <= 0.0 {
        return None;
    }
    let (top, bottom) = num_den(a);
    let (p, q, d) = match (surd(&top), surd(&bottom)) {
        (Some((p, q, d)), None) if bottom.as_q().is_some() => {
            let b = bottom.as_q()?;
            (p.div(b)?, q.div(b)?, d)
        }
        (t, Some((bp, bq, d))) => {
            // (top)(bp − bq√d)/(bp² − d·bq²)
            let (tp, tq) = match t {
                Some((tp, tq, td)) if td == d => (tp, tq),
                None => (top.as_q()?, Q::ZERO),
                _ => return None,
            };
            let den = bp.mul(bp)?.sub(Q::int(d).mul(bq)?.mul(bq)?)?;
            let np = tp.mul(bp)?.sub(Q::int(d).mul(tq)?.mul(bq)?)?;
            let nq = tq.mul(bp)?.sub(tp.mul(bq)?)?;
            (np.div(den)?, nq.div(den)?, d)
        }
        _ => return None,
    };
    let rebuilt = |p: Q, q: Q| add2(Sym::Num(p), mul2(Sym::Num(q), sqrt(n(d))));
    // p + q√d = (a + b√d)² for small whole a, b.
    for a in -20i128..=20 {
        for b in 1i128..=20 {
            let (a2, b2) = (Q::int(a * a + d * b * b), Q::int(2 * a * b));
            if a2 == p && b2 == q {
                let base = rebuilt(Q::int(a), Q::int(b));
                if base.value() > 0.0 {
                    return Some(mul2(n(2), func(Func::Ln, base)));
                }
            }
        }
    }
    if q.is_zero() {
        return Some(func(Func::Ln, Sym::Num(p)));
    }
    // Otherwise only clearing the bottom helps.
    bottom
        .as_q()
        .is_none()
        .then(|| func(Func::Ln, rebuilt(p, q)))
}
