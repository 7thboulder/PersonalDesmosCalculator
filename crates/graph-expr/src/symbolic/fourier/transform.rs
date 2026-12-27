//! The transform: working out each kind.

use super::*;

// ---- The transform ----------------------------------------------------------------

pub(super) fn fo(inner: &str) -> String {
    format!("\\mathcal{{F}}\\left\\{{{inner}\\right\\}}")
}

pub(super) fn piece_latex(p: &Piece, x: &str) -> String {
    let g = latex(&p.g);
    if let Some(a) = &p.delta {
        return coef_times(&p.g, &delta_latex(0, &arg_latex(x, a, true)));
    }
    let xn = name(x);
    match (&p.win.lo, &p.win.hi) {
        (None, None) => g,
        (Some(a), None) => format!("\\left\\{{{xn}\\ge {}:{g},0\\right\\}}", latex(a)),
        (None, Some(b)) => format!("\\left\\{{{xn}<{}:{g},0\\right\\}}", latex(b)),
        (Some(a), Some(b)) => format!("\\left\\{{{}<{xn}<{}:{g},0\\right\\}}", latex(a), latex(b)),
    }
}

/// ∫ g(x)e^{−iωx}dx over the whole line, as a list of terms in `w`.
/// Pushes one step per rule.
pub(super) fn forward(
    pieces: &[Piece],
    x: &str,
    w: &str,
    st: &mut Steps,
    depth: usize,
) -> Result<Vec<Out>, String> {
    if depth > 6 || crate::symbolic::out_of_time() {
        return Err("This transform needs more rules than Solve can chain".into());
    }
    // Linearity: each piece, and each term of a whole-line piece.
    let mut parts: Vec<Piece> = Vec::new();
    for p in pieces {
        if p.win.is_all() && p.delta.is_none() {
            let g = &p.g;
            let terms = if is_ratio_of_polys(g, x) {
                vec![g.clone()]
            } else {
                spread(g, x)
            };
            for t in terms {
                parts.push(Piece { g: t, ..p.clone() });
            }
        } else {
            parts.push(p.clone());
        }
    }
    parts.retain(|p| !p.g.is_zero());
    if parts.len() > 1 {
        let whole: Vec<String> = parts.iter().map(|p| piece_latex(p, x)).collect();
        let each: Vec<String> = whole.iter().map(|l| fo(l)).collect();
        st.push(
            "Linearity: transform each term on its own",
            format!("{}={}", fo(&join(whole)), join(each)),
        );
    }
    let mut out = Vec::new();
    for p in &parts {
        out.extend(forward_piece(p, x, w, st, depth)?);
    }
    Ok(out)
}

/// The terms of g, constants kept with them; ratios of polynomials whole.
pub(super) fn spread(g: &Sym, x: &str) -> Vec<Sym> {
    let e = expand(g);
    let terms = e.terms();
    // A ratio of polynomials over a common bottom stays one term.
    if terms.len() > 1 && terms.iter().all(|t| is_ratio_of_polys(t, x)) {
        let poly_terms: Vec<Sym> = terms
            .iter()
            .filter(|t| !num_den(t).1.has(x))
            .cloned()
            .collect();
        let fractions: Vec<Sym> = terms
            .iter()
            .filter(|t| num_den(t).1.has(x))
            .cloned()
            .collect();
        let mut out = poly_terms;
        if !fractions.is_empty() {
            out.push(together(&add(fractions)));
        }
        return out;
    }
    terms
}

pub(super) fn is_ratio_of_polys(g: &Sym, x: &str) -> bool {
    let (t, b) = num_den(g);
    b.has(x) && poly::coeffs(&t, x).is_some() && poly::coeffs(&b, x).is_some()
}

/// Splits a term into its constant factor and the part in x.
pub(super) fn constant_part(t: &Sym, x: &str) -> (Sym, Sym) {
    let (mut c, mut h) = (Vec::new(), Vec::new());
    for f in t.factors() {
        if f.has(x) {
            h.push(f);
        } else {
            c.push(f);
        }
    }
    (mul(c), mul(h))
}

pub(super) fn forward_piece(
    p: &Piece,
    x: &str,
    w: &str,
    st: &mut Steps,
    depth: usize,
) -> Result<Vec<Out>, String> {
    let shown = piece_latex(p, x);
    let wv = var(w);
    let i = var("i");
    // Sifting: g(x)δ(x − a) → g(a)e^{−iaω}.
    if let Some(a) = &p.delta {
        let ga = p.g.subs_var(x, a);
        let r = mul(vec![
            ga,
            exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()]))),
        ]);
        let outs = collect(vec![Out::Plain(r)], w);
        st.push(
            "The sifting property of δ: the integral picks out the value at the impulse",
            format!("{}={}", fo(&shown), outs_latex(&outs, w)),
        );
        return Ok(outs);
    }
    if !p.win.is_all() {
        return integrate_window(p, x, w, st);
    }
    let (c, h) = constant_part(&p.g, x);
    if !c.is_one() {
        let inner = forward_piece(
            &Piece {
                g: h.clone(),
                ..p.clone()
            },
            x,
            w,
            st,
            depth + 1,
        )?;
        let outs = collect(scale(inner, &c), w);
        st.push(
            "Constant multiple: take the constant out",
            format!("{}={}", fo(&shown), outs_latex(&outs, w)),
        );
        return Ok(outs);
    }
    let push = |st: &mut Steps, note: &str, outs: &[Out]| {
        st.push(
            note.to_owned(),
            format!("{}={}", fo(&shown), outs_latex(outs, w)),
        );
    };
    // 1 and xⁿ: δ and its derivatives.
    if h.is_one() {
        let outs = vec![Out::Delta {
            coef: mul2(n(2), pi()),
            order: 0,
            at: n(0),
        }];
        push(
            st,
            "Table: a constant transforms to an impulse at ω = 0",
            &outs,
        );
        return Ok(outs);
    }
    if let Some(c) = poly::coeffs(&h, x).filter(|c| c.len() > 1) {
        if c.iter().take(c.len() - 1).all(Sym::is_zero) && c[c.len() - 1].is_one() {
            let k = (c.len() - 1) as u32;
            let outs = vec![Out::Delta {
                coef: mul(vec![n(2), pi(), pow(i.clone(), n(k as i128))]),
                order: k,
                at: n(0),
            }];
            push(
                st,
                "Table: $x^n$ transforms to $2\\pi i^n\\delta^{(n)}(\\omega)$",
                &outs,
            );
            return Ok(outs);
        }
    }
    // Ratios of polynomials: centre the bottom first (x² + 2x + 5 is
    // (x + 1)² + 4), then partial fractions, by duality.
    if is_ratio_of_polys(&h, x) {
        let (_, bottom) = num_den(&h);
        if let Some(c) = poly::coeffs(&bottom, x).filter(|c| c.len() >= 3) {
            let d = c.len() - 1;
            if !c[d - 1].is_zero() && depth < 3 {
                let a = crate::symbolic::nice(&neg(div(
                    c[d - 1].clone(),
                    mul2(n(d as i128), c[d].clone()),
                )));
                let moved =
                    crate::symbolic::nice(&together(&h.subs_var(x, &add2(var(x), a.clone()))));
                if let Ok(inner) = forward_piece(
                    &Piece {
                        g: moved,
                        ..p.clone()
                    },
                    x,
                    w,
                    st,
                    depth + 1,
                ) {
                    let m = exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()])));
                    let outs = collect(times(inner, w, &m)?, w);
                    push(st, &format!("Complete the square, a shift in ${0}$: $\\mathcal{{F}}\\{{f({0}-a)\\}}=e^{{-ia\\omega}}F(\\omega)$, here $a={1}$", name(x), latex(&a)), &outs);
                    return Ok(outs);
                }
            }
        }
        if let Some(outs) = rational_forward(&h, x, w, st) {
            push(st, "So the transform of the ratio is", &outs);
            return Ok(outs);
        }
    }
    // Modulation: a factor cos(ax + b), sin(ax + b) or e^{iax}.
    if let Some(outs) = modulation(&h, x, w, st, depth)? {
        push(st, "Modulation shifts the transform in ω", &outs);
        return Ok(outs);
    }
    // |x| and sgn x: split at 0 and integrate each side.
    let abs_x = func(Func::Abs, var(x));
    let sgn_x = func(Func::Sign, var(x));
    if (h.contains(&abs_x) || h.contains(&sgn_x))
        && exp_poly(&h.subs(&abs_x, &var(x)).subs(&sgn_x, &n(1)), x).is_some()
    {
        let right = h.subs(&abs_x, &var(x)).subs(&sgn_x, &n(1));
        let left = h.subs(&abs_x, &neg(var(x))).subs(&sgn_x, &n(-1));
        st.push(
            format!("Split at ${0}=0$, where $|{0}|$ and $\\operatorname{{sgn}}{0}$ change form, and integrate each side", name(x)),
            format!(
                "{}={}+{}",
                fo(&shown),
                fo(&piece_latex(&Piece { g: left.clone(), win: Window { lo: None, hi: Some(n(0)) }, delta: None }, x)),
                fo(&piece_latex(&Piece { g: right.clone(), win: Window { lo: Some(n(0)), hi: None }, delta: None }, x)),
            ),
        );
        let mut outs = integrate_window(
            &Piece {
                g: left,
                win: Window {
                    lo: None,
                    hi: Some(n(0)),
                },
                delta: None,
            },
            x,
            w,
            st,
        )?;
        outs.extend(integrate_window(
            &Piece {
                g: right,
                win: Window {
                    lo: Some(n(0)),
                    hi: None,
                },
                delta: None,
            },
            x,
            w,
            st,
        )?);
        let outs = collect(outs, w);
        push(st, "Add the two sides", &outs);
        return Ok(outs);
    }
    // Gaussians: e^{−kx² + bx + c}.
    if let Some(outs) = gaussian(&h, x, w) {
        push(
            st,
            "Table: a Gaussian, completing the square: $\\int e^{-kx^2+bx}e^{-i\\omega x}dx=\\sqrt{\\frac{\\pi}{k}}e^{\\frac{(b-i\\omega)^2}{4k}}$",
            &outs,
        );
        return Ok(outs);
    }
    // sech(ax) = 1/cosh(ax).
    if let Sym::Pow(b, e) = &h {
        if e.is_int(-1) {
            if let Sym::Fn(Func::Cosh, arg) = &**b {
                if let Some((a0, a)) = linear(arg, x) {
                    if a0.is_zero() && sign_of(&a) == Some(1.0) {
                        let r = div(
                            div(pi(), a.clone()),
                            func(Func::Cosh, div(mul2(pi(), wv.clone()), mul2(n(2), a))),
                        );
                        let outs = vec![Out::Plain(r)];
                        push(st, "Table: $\\operatorname{sech}(ax)$ transforms to $\\frac{\\pi}{a}\\operatorname{sech}\\frac{\\pi\\omega}{2a}$", &outs);
                        return Ok(outs);
                    }
                }
            }
            if let Some(outs) = recip_sqrt_abs(&h, x, w) {
                push(st, "Table: $\\frac{1}{\\sqrt{|x|}}$ transforms to $\\sqrt{\\frac{2\\pi}{|\\omega|}}$", &outs);
                return Ok(outs);
            }
        }
        if e.as_q() == Some(Q::new(-1, 2).unwrap()) {
            if let Some(outs) = recip_sqrt_abs(&h, x, w) {
                push(st, "Table: $\\frac{1}{\\sqrt{|x|}}$ transforms to $\\sqrt{\\frac{2\\pi}{|\\omega|}}$", &outs);
                return Ok(outs);
            }
        }
    }
    // Multiplying by xⁿ differentiates in ω.
    if let Some((k, rest)) = power_of_x(&h, x) {
        let inner = forward_piece(
            &Piece {
                g: rest.clone(),
                ..p.clone()
            },
            x,
            w,
            st,
            depth + 1,
        )?;
        let mut outs = inner;
        for _ in 0..k {
            outs = scale(differentiate(outs, w), &i);
        }
        let outs = collect(outs, w);
        push(
            st,
            &format!("Multiplying by ${}$ differentiates: $\\mathcal{{F}}\\{{x^n f\\}}=i^n F^{{(n)}}(\\omega)$", latex(&powi(var(x), k as i128))),
            &outs,
        );
        return Ok(outs);
    }
    // A shift in x: f(x − a) → e^{−iaω}F(ω).
    if let Some(a) = shift_in(&h, x) {
        let moved = expand(&h.subs_var(x, &add2(var(x), a.clone())));
        let moved = crate::symbolic::nice(&moved);
        if !shift_in(&moved, x).is_some_and(|b| b == a) {
            let inner = forward_piece(
                &Piece {
                    g: moved.clone(),
                    ..p.clone()
                },
                x,
                w,
                st,
                depth + 1,
            )?;
            let m = exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()])));
            let outs = collect(times(inner, w, &m)?, w);
            push(st, &format!("Shift in ${0}$: $\\mathcal{{F}}\\{{f({0}-a)\\}}=e^{{-ia\\omega}}F(\\omega)$, here $a={1}$", name(x), latex(&a)), &outs);
            return Ok(outs);
        }
    }
    Err(format!(
        "Solve doesn't know the Fourier transform of ${}$ (it may not exist as an ordinary function)",
        latex(&h)
    ))
}

/// h = xᵏ·rest with rest not a polynomial.
pub(super) fn power_of_x(h: &Sym, x: &str) -> Option<(u32, Sym)> {
    let mut k = 0u32;
    let mut rest = Vec::new();
    for f in h.factors() {
        match &f {
            Sym::Var(v) if v == x => k += 1,
            Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => {
                let q = e.as_q()?;
                if q.is_int() && q.n > 0 && q.n < 20 {
                    k += q.n as u32;
                } else {
                    rest.push(f.clone());
                }
            }
            _ => rest.push(f.clone()),
        }
    }
    (k > 0 && !rest.is_empty()).then(|| (k, mul(rest)))
}

/// The a of an x − a found inside a function or power of h.
pub(super) fn shift_in(h: &Sym, x: &str) -> Option<Sym> {
    let mut found = None;
    fn walk(s: &Sym, x: &str, found: &mut Option<Sym>) {
        if found.is_some() {
            return;
        }
        let check = |a: &Sym, found: &mut Option<Sym>| {
            if let Some((a0, a1)) = linear(a, x) {
                if a1.is_one() && !a0.is_zero() && a0.is_constant() {
                    *found = Some(neg(a0));
                }
            }
        };
        match s {
            Sym::Fn(_, a) => {
                check(a, found);
                walk(a, x, found);
            }
            Sym::Pow(b, e) => {
                check(b, found);
                walk(b, x, found);
                walk(e, x, found);
            }
            Sym::Add(xs) | Sym::Mul(xs) => xs.iter().for_each(|t| walk(t, x, found)),
            _ => {}
        }
    }
    walk(h, x, &mut found);
    found
}

/// 1/√|x|.
pub(super) fn recip_sqrt_abs(h: &Sym, x: &str, w: &str) -> Option<Vec<Out>> {
    let want = pow(func(Func::Abs, var(x)), Sym::Num(Q::new(-1, 2)?));
    let alt = div(n(1), sqrt(func(Func::Abs, var(x))));
    (*h == want || *h == alt).then(|| {
        vec![Out::Plain(div(
            sqrt(mul2(n(2), pi())),
            sqrt(func(Func::Abs, var(w))),
        ))]
    })
}

/// e^{Q(x)} with Q quadratic and its x² coefficient negative.
pub(super) fn gaussian(h: &Sym, x: &str, w: &str) -> Option<Vec<Out>> {
    let mut expo = Vec::new();
    for f in h.factors() {
        match &f {
            Sym::Pow(b, e) if **b == var("e") => expo.push((**e).clone()),
            _ => return None,
        }
    }
    let q = poly::coeffs(&add(expo), x)?;
    if q.len() != 3 || sign_of(&q[2])? >= 0.0 || q[2].has("i") {
        return None;
    }
    let k = neg(q[2].clone());
    let b = q[1].clone();
    let c = q[0].clone();
    let bw = sub(b, mul2(var("i"), var(w)));
    let r = mul(vec![
        sqrt(div(pi(), k.clone())),
        exp(add2(c, div(expand(&powi(bw, 2)), mul2(n(4), k)))),
    ]);
    Some(vec![Out::Plain(crate::symbolic::nice(&r))])
}

/// h = p(x)·cos(ax + b) and the like: ½[e^{ib}P(ω − a) + e^{−ib}P(ω + a)].
pub(super) fn modulation(
    h: &Sym,
    x: &str,
    w: &str,
    st: &mut Steps,
    depth: usize,
) -> Result<Option<Vec<Out>>, String> {
    let fs = h.factors();
    for (k, f) in fs.iter().enumerate() {
        // (a, b, kind): kind 0 cos, 1 sin, 2 e^{i(ax + b)}.
        let found = match f {
            Sym::Fn(Func::Cos, arg) => linear(arg, x).map(|(b, a)| (a, b, 0)),
            Sym::Fn(Func::Sin, arg) => linear(arg, x).map(|(b, a)| (a, b, 1)),
            Sym::Pow(base, e) if **base == var("e") && e.has("i") => cplx::cparts(e, false)
                .and_then(|(re, im)| {
                    (re.is_zero())
                        .then(|| linear(&im, x).map(|(b, a)| (a, b, 2)))
                        .flatten()
                }),
            _ => None,
        };
        let Some((a, b, kind)) = found else { continue };
        if a.has("i") || !a.is_constant() && has_letters(&a, &[]) && sign_of(&a).is_none() {
            continue;
        }
        let rest: Vec<Sym> = fs
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .map(|(_, g)| g.clone())
            .collect();
        let rest = mul(rest);
        let inner = forward_piece(
            &Piece {
                g: rest.clone(),
                win: Window::ALL,
                delta: None,
            },
            x,
            w,
            st,
            depth + 1,
        )?;
        let i = var("i");
        let eib = exp(mul2(i.clone(), b.clone()));
        let emib = exp(neg(mul2(i.clone(), b.clone())));
        let up = shift(inner.clone(), w, &a);
        let down = shift(inner, w, &neg(a.clone()));
        let outs = match kind {
            0 => {
                let mut o = scale(up, &div(eib, n(2)));
                o.extend(scale(down, &div(emib, n(2))));
                o
            }
            1 => {
                let mut o = scale(up, &div(eib, mul2(n(2), i.clone())));
                o.extend(scale(down, &neg(div(emib, mul2(n(2), i)))));
                o
            }
            _ => scale(up, &eib),
        };
        return Ok(Some(collect(outs, w)));
    }
    Ok(None)
}

/// A sum of p(x)·e^{kx}: each term as (p, k). cos, sin, cosh and sinh of
/// linear arguments are split into exponentials.
pub(super) fn exp_poly(h: &Sym, x: &str) -> Option<Vec<(Sym, Sym)>> {
    let mut out = Vec::new();
    for t in expand(h).terms() {
        let mut list: Vec<(Sym, Sym)> = vec![(n(1), n(0))];
        for f in t.factors() {
            let split: Vec<(Sym, Sym)> = match &f {
                _ if !f.has(x) => vec![(f.clone(), n(0))],
                Sym::Var(v) if v == x => vec![(f.clone(), n(0))],
                Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => {
                    let q = e.as_q()?;
                    if !q.is_int() || q.n < 0 {
                        return None;
                    }
                    vec![(f.clone(), n(0))]
                }
                Sym::Pow(b, e) if **b == var("e") => {
                    let (c0, c1) = match poly::coeffs(e, x)?.as_slice() {
                        [c0, c1] => (c0.clone(), c1.clone()),
                        _ => return None,
                    };
                    vec![(exp(c0), c1)]
                }
                Sym::Fn(g @ (Func::Cos | Func::Sin | Func::Cosh | Func::Sinh), arg) => {
                    let (b0, b1) = linear(arg, x)?;
                    let i = var("i");
                    let (k, phase) = match g {
                        Func::Cos | Func::Sin => (mul2(i.clone(), b1), mul2(i.clone(), b0)),
                        _ => (b1, b0),
                    };
                    let half = frac(1, 2);
                    let (cp, cm) = match g {
                        Func::Cos | Func::Cosh => (half.clone(), half),
                        Func::Sin => (div(half.clone(), i.clone()), neg(div(half, i))),
                        _ => (half.clone(), neg(half)),
                    };
                    vec![
                        (mul2(cp, exp(phase.clone())), k.clone()),
                        (mul2(cm, exp(neg(phase))), neg(k)),
                    ]
                }
                _ => return None,
            };
            let mut next = Vec::new();
            for (p, k) in &list {
                for (q, j) in &split {
                    next.push((mul2(p.clone(), q.clone()), add2(k.clone(), j.clone())));
                }
            }
            list = next;
        }
        out.extend(list);
    }
    Some(out)
}

/// ∫ over the piece's window of g(x)e^{−iωx}dx, with g a sum of
/// p(x)e^{kx}: ∫p e^{Kx}dx = e^{Kx}Σ(−1)ʲp⁽ʲ⁾/K^{j+1}.
pub(super) fn integrate_window(
    p: &Piece,
    x: &str,
    w: &str,
    st: &mut Steps,
) -> Result<Vec<Out>, String> {
    let abs_x = func(Func::Abs, var(x));
    let sgn_x = func(Func::Sign, var(x));
    // |x| inside a window that crosses 0: split there.
    if p.g.contains(&abs_x) || p.g.contains(&sgn_x) {
        let mut outs = Vec::new();
        let sides = [
            (
                Window {
                    lo: None,
                    hi: Some(n(0)),
                },
                neg(var(x)),
                n(-1),
            ),
            (
                Window {
                    lo: Some(n(0)),
                    hi: None,
                },
                var(x),
                n(1),
            ),
        ];
        for (side, ax, sx) in sides {
            if let Some(win) = p.win.meet(&side)? {
                let g = p.g.subs(&abs_x, &ax).subs(&sgn_x, &sx);
                outs.extend(integrate_window(
                    &Piece {
                        g,
                        win,
                        delta: None,
                    },
                    x,
                    w,
                    st,
                )?);
            }
        }
        return Ok(collect(outs, w));
    }
    let terms = exp_poly(&p.g, x).ok_or_else(|| {
        format!(
            "Solve can integrate polynomials times exponentials, sines and cosines over a piece, not ${}$",
            latex(&p.g)
        )
    })?;
    let i = var("i");
    let wv = var(w);
    let mut outs = Vec::new();
    for (poly_part, k) in terms {
        let re = cplx::cparts(&k, false)
            .map(|c| c.0)
            .unwrap_or_else(|| k.clone());
        let re_sign = sign_of(&re).ok_or("Solve can't tell whether the function decays")?;
        let big_k = sub(k.clone(), mul2(i.clone(), wv.clone()));
        let at_end = |b: &Option<Sym>, upper: bool| -> Result<Option<Sym>, String> {
            match b {
                Some(b) => {
                    // e^{Kb} Σ (−1)ʲ p⁽ʲ⁾(b) / K^{j+1}.
                    let mut sum = Vec::new();
                    let mut d = poly_part.clone();
                    let mut j = 0i128;
                    while !d.is_zero() && j < 30 {
                        let sign = if j % 2 == 0 { n(1) } else { n(-1) };
                        sum.push(mul(vec![
                            sign,
                            d.subs_var(x, b),
                            powi(big_k.clone(), -(j + 1)),
                        ]));
                        d = derivative(&d, x);
                        j += 1;
                    }
                    Ok(Some(mul2(exp(mul2(big_k.clone(), b.clone())), add(sum))))
                }
                None => {
                    if (upper && re_sign < 0.0) || (!upper && re_sign > 0.0) {
                        Ok(None)
                    } else {
                        Err(String::new())
                    }
                }
            }
        };
        let hi = at_end(&p.win.hi, true);
        let lo = at_end(&p.win.lo, false);
        match (hi, lo) {
            (Ok(h), Ok(l)) => {
                let v = sub(h.unwrap_or(n(0)), l.unwrap_or(n(0)));
                outs.push(Out::Plain(v));
            }
            _ if re_sign == 0.0 && !poly_part.has(x) => {
                // c·e^{iβx} on a half line: u's transform, moved by β.
                let beta = div(k.clone(), i.clone());
                let c = poly_part.clone();
                let mut o = Vec::new();
                match (&p.win.lo, &p.win.hi) {
                    (Some(a), None) => o.extend(step_transform(a, true, w)),
                    (None, Some(b)) => o.extend(step_transform(b, false, w)),
                    _ => return Err("This integral doesn't settle".into()),
                }
                let o = shift(o, w, &beta);
                outs.extend(scale(o, &c));
            }
            _ => {
                return Err(format!(
                    "${}$ doesn't decay at the open end of its piece, so its Fourier transform doesn't exist",
                    latex(&p.g)
                ))
            }
        }
    }
    let outs = collect(outs, w);
    let (lo, hi) = (
        p.win.lo.as_ref().map_or("-\\infty".into(), latex),
        p.win.hi.as_ref().map_or("\\infty".into(), latex),
    );
    st.push(
        "Integrate over the piece: $\\int p(x)e^{Kx}dx=e^{Kx}\\sum_j(-1)^j\\frac{p^{(j)}(x)}{K^{j+1}}$, by parts",
        format!(
            "\\int_{{{lo}}}^{{{hi}}}{}e^{{-i\\omega {}}}d{}={}",
            diffparen(&p.g),
            name(x),
            name(x),
            outs_latex(&outs, w)
        ),
    );
    Ok(outs)
}

pub(super) fn diffparen(s: &Sym) -> String {
    crate::symbolic::diff::paren(s)
}

/// 𝓕{u(x − a)} = e^{−iaω}(πδ(ω) + 1/(iω)); 𝓕{u(a − x)} = 2πδ − that.
pub(super) fn step_transform(a: &Sym, right: bool, w: &str) -> Vec<Out> {
    let i = var("i");
    let wv = var(w);
    let e = exp(neg(mul(vec![i.clone(), a.clone(), wv.clone()])));
    let frac_part = div(e, mul2(i, wv));
    if right {
        vec![
            Out::Delta {
                coef: pi(),
                order: 0,
                at: n(0),
            },
            Out::Plain(frac_part),
        ]
    } else {
        vec![
            Out::Delta {
                coef: pi(),
                order: 0,
                at: n(0),
            },
            Out::Plain(neg(frac_part)),
        ]
    }
}
