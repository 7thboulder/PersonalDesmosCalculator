//! Transforms of ratios of polynomials.

use super::*;

// ---- Ratios of polynomials -------------------------------------------------------

/// 𝓕{R(x)} = 2π f(−ω), where f is the function whose transform is R.
pub(super) fn rational_forward(h: &Sym, x: &str, w: &str, st: &mut Steps) -> Option<Vec<Out>> {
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
pub(super) fn rational_inverse(
    r: &Sym,
    v: &str,
    y: &str,
    st: &mut Steps,
    dual: bool,
) -> Option<Vec<Out>> {
    let s = "s";
    if r.has(s) && v != s {
        return None;
    }
    let i = var("i");
    // v = −is.
    let g = crate::symbolic::nice(&r.subs_var(v, &neg(mul2(i.clone(), var(s)))));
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
pub(super) fn apart(e: &Sym, s: &str) -> Option<(Sym, Vec<Sym>)> {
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
    let whole = crate::symbolic::integrate::product_of_factors(&fb);
    let mut basis: Vec<(Sym, poly::P)> = Vec::new();
    let sv = var(s);
    for (f, m) in &fb.factors {
        let fq: poly::P = f.iter().map(|&c| Q::int(c)).collect();
        let fs = poly::build(&poly::to_sym(&fq), s);
        let mut power = vec![Q::ONE];
        for j in 1..=*m {
            power = crate::symbolic::integrate::mul_poly(&power, &fq);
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
                        crate::symbolic::integrate::mul_poly(&rest, &[Q::ZERO, Q::ONE]),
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
    let coef = crate::symbolic::integrate::solve_linear(&mut rows)?;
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
pub(super) fn fraction_inverse(t: &Sym, s: &str, y: &str) -> Option<Vec<Out>> {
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
