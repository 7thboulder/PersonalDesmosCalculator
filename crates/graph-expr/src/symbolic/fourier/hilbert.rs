//! The Hilbert transform.

use super::*;

// ---- The Hilbert transform ----------------------------------------------------------

/// ℋ{f}(x) = (1/π) p.v.∫ f(τ)/(x − τ) dτ: cos → sin, sin → −cos, a
/// constant → 0, and a ratio of polynomials by partial fractions in s = ix,
/// each piece times i or −i by the half plane its pole is in.
pub(super) fn hilbert(
    pieces: &[Piece],
    v: &str,
    original: &str,
    st: &mut Steps,
) -> crate::symbolic::Done {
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
                    crate::symbolic::nice(&neg(div(
                        c[d - 1].clone(),
                        mul2(n(d as i128), c[d].clone()),
                    )))
                })
            });
        let h = match &centre {
            Some(a) => crate::symbolic::nice(&together(&h.subs_var(v, &add2(var(v), a.clone())))),
            None => h.clone(),
        };
        // s = ix, so x = −is.
        let sname = "s";
        let i = var("i");
        let g = crate::symbolic::nice(&h.subs_var(v, &neg(mul2(i.clone(), var(sname)))));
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
        let mut back = crate::symbolic::nice(&add(done).subs_var(sname, &mul2(i.clone(), var(v))));
        if let Some(a) = &centre {
            back = crate::symbolic::nice(&back.subs_var(v, &sub(var(v), a.clone())));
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
pub(super) fn hilbert_factor(t: &Sym, s: &str) -> Option<Sym> {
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
pub(super) fn hilbert_check(pieces: &[Piece], answer: &Sym, v: &str) -> Option<bool> {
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
