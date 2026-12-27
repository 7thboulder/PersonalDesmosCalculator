//! Definite integrals of arccos(cos x), arcsin(sin x) and arctan(tan x):
//! each is a straight line between its corners (multiples of π, or of π
//! shifted by π/2), so the integral splits into pieces with no inverse trig.

use super::convert::{to_sym, Defs};
use super::integrate::antiderivative;
use super::latex::{latex, name};
use super::sym::*;
use super::{nice, with_approx, Done, Steps};
use crate::ast::{Expr, Statement};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Acos,
    Asin,
    Atan,
}

/// The one composite in `s` with x itself inside, if there is exactly one kind.
fn find(s: &Sym, v: &str, out: &mut Vec<(Kind, Sym)>) {
    match s {
        Sym::Fn(outer, inner) => {
            if let Sym::Fn(f, u) = &**inner {
                let kind = match (outer, f) {
                    (Func::Acos, Func::Cos) => Some(Kind::Acos),
                    (Func::Asin, Func::Sin) => Some(Kind::Asin),
                    (Func::Atan, Func::Tan) => Some(Kind::Atan),
                    _ => None,
                };
                if let Some(k) = kind {
                    if **u == var(v) {
                        if !out.iter().any(|(kk, _)| *kk == k) {
                            out.push((k, s.clone()));
                        }
                        return;
                    }
                }
            }
            find(inner, v, out);
        }
        Sym::Add(ts) | Sym::Mul(ts) => ts.iter().for_each(|t| find(t, v, out)),
        Sym::Pow(a, b) => {
            find(a, v, out);
            find(b, v, out);
        }
        _ => {}
    }
}

pub(crate) fn integral(source: &str, defs: &Defs, st: &mut Steps) -> Option<Done> {
    let Ok(Statement::Expr(Expr::Integral(v, lo, hi, body))) = crate::parse(source) else {
        return None;
    };
    let body = to_sym(&body, defs).ok()?;
    let mut found = Vec::new();
    find(&body, &v, &mut found);
    let [(kind, composite)] = found.as_slice() else {
        return None;
    };
    let (a, b) = (to_sym(&lo, defs).ok()?, to_sym(&hi, defs).ok()?);
    if !a.is_constant() || !b.is_constant() {
        return None;
    }
    let (af, bf) = (a.value(), b.value());
    if !af.is_finite() || !bf.is_finite() || af >= bf {
        return None;
    }
    let x = var(&v);
    let xs = name(&v);
    let p = std::f64::consts::PI;
    // Corners at shift + kπ; on the piece starting at corner k the
    // composite is a line in x.
    let (shift, shift_f) = match kind {
        Kind::Acos => (n(0), 0.0),
        Kind::Asin | Kind::Atan => (mul2(frac(-1, 2), pi()), -p / 2.0),
    };
    let first = ((af - shift_f) / p).floor() as i128;
    let last = ((bf - shift_f) / p).ceil() as i128 - 1;
    if last - first > 40 {
        return None;
    }
    let corner = |k: i128| nice(&add2(shift.clone(), mul2(n(k), pi())));
    let line = |k: i128| -> Sym {
        let kpi = mul2(n(k), pi());
        match kind {
            // arccos(cos x) = x − kπ on even pieces, (k + 1)π − x on odd.
            Kind::Acos if k % 2 == 0 => nice(&sub(x.clone(), kpi)),
            Kind::Acos => nice(&sub(mul2(n(k + 1), pi()), x.clone())),
            // Pieces centred on kπ (from kπ − π/2): arcsin(sin x) = (−1)ᵏ(x − kπ).
            Kind::Asin => {
                let s = if k % 2 == 0 { n(1) } else { n(-1) };
                nice(&mul2(s, sub(x.clone(), kpi)))
            }
            Kind::Atan => nice(&sub(x.clone(), kpi)),
        }
    };
    let what = match kind {
        Kind::Acos => "$\\arccos(\\cos x)$ is a zigzag: it equals $x-k\\pi$ or $(k+1)\\pi-x$ between the multiples $k\\pi$ of $\\pi$",
        Kind::Asin => "$\\arcsin(\\sin x)$ is a zigzag: it equals $\\pm(x-k\\pi)$ between the odd multiples of $\\frac{\\pi}{2}$",
        Kind::Atan => "$\\arctan(\\tan x)$ is a sawtooth: it equals $x-k\\pi$ between the odd multiples of $\\frac{\\pi}{2}$",
    };
    st.push(
        format!(
            "{}, so split the integral at those corners",
            what.replace('x', &xs)
        ),
        String::new(),
    );
    let mut total = n(0);
    let mut shown = Vec::new();
    for k in first..=last {
        let lo_k = if k == first { a.clone() } else { corner(k) };
        let hi_k = if k == last { b.clone() } else { corner(k + 1) };
        if hi_k.value() - lo_k.value() <= 0.0 {
            continue;
        }
        let g = nice(&body.subs(composite, &line(k)));
        let f = antiderivative(&g, &v, &mut Steps::quiet())?;
        let piece = nice(&sub(f.subs_var(&v, &hi_k), f.subs_var(&v, &lo_k)));
        shown.push(format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{xs}={}",
            latex(&lo_k),
            latex(&hi_k),
            if matches!(g, Sym::Add(_)) {
                format!("\\left({}\\right)", latex(&g))
            } else {
                latex(&g)
            },
            latex(&piece)
        ));
        total = add2(total, piece);
    }
    st.push("Integrate each piece", shown.join(",\\quad "));
    let total = nice(&total);
    // The pieces must add up to the integral itself.
    let check = super::settled_integral(&body, &v, af, bf);
    if check.is_finite() && (check - total.value()).abs() > 1e-6 * (1.0 + check.abs()) {
        return None;
    }
    st.push("Add the pieces", with_approx(&total));
    Some(Ok((with_approx(&total), Some(latex(&total)))))
}
