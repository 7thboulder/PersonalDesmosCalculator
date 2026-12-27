//! Complex numbers and equations in a complex unknown: polynomials, roots,
//! exponentials and numeric roots.

use super::*;

// ---- Numbers ---------------------------------------------------------------

pub(super) fn number(s: &Sym, st: &mut Steps) -> Done {
    let (re, im) =
        cparts(s, false).ok_or("Solve can't split this into real and imaginary parts")?;
    if !re.is_constant() || !im.is_constant() {
        return Err("Solve can't work this out as a number".into());
    }
    let c = value_of(s);
    let shown = rect(&re, &im);
    st.push(
        "Multiply out with $i^2=-1$, using $e^{a+bi}=e^{a}(\\cos b+i\\sin b)$ and $z^{w}=e^{w\\operatorname{Log}z}$ (the principal value)",
        format!("={}", latex(&shown)),
    );
    if let Some(theta) = arg_of(&re, &im).filter(|t| !t.is_zero()) {
        let r = modulus(&re, &im);
        st.push(
            "The modulus is the distance from 0 and the argument the angle from the positive real axis",
            format!(
                "r=\\sqrt{{\\left({}\\right)^2+\\left({}\\right)^2}}={},\\quad \\theta={}",
                latex(&re),
                latex(&im),
                latex(&r),
                latex(&theta)
            ),
        );
        st.push(
            "In polar form, $re^{i\\theta}$",
            format!("={}", polar_latex(&r, &theta)),
        );
    }
    let mut result = show_number(&re, &im);
    // Many-valued: powers with complex or fractional exponents and logs.
    if let Some((gre, gim)) = cparts(s, true) {
        if gre.has("k") || gim.has("k") {
            let values = distinct_values(&gre, &gim);
            match values {
                Some(list) if list.len() > 1 => {
                    let shown: Vec<String> = list.iter().map(|(a, b)| rect_latex(a, b)).collect();
                    st.push(
                        "Every branch: the logarithm's angle can have any multiple of $2\\pi$ added, which gives these values",
                        shown.join(",\\quad "),
                    );
                    result = format!(
                        "{result}\\quad\\text{{(principal value); all values: }}{}",
                        shown.join(",\\ ")
                    );
                }
                Some(_) => {}
                None => {
                    let general = rect_latex(&gre, &gim);
                    st.push(
                        "Every branch: the logarithm's angle can have any multiple of $2\\pi$ added",
                        format!("{general},\\quad k\\in\\mathbb{{Z}}"),
                    );
                    result = format!(
                        "{result}\\quad\\text{{(principal value, }}k=0\\text{{); in general }}{general},\\ k\\in\\mathbb{{Z}}"
                    );
                }
            }
        }
    }
    if !c.finite() {
        return Err("This number is undefined".into());
    }
    let answer = rect_latex(&re, &im);
    Ok((result, Some(answer)))
}

/// The distinct values a general (in k) number takes, when there are few
/// of them (a fractional power), or None when there are infinitely many.
pub(super) fn distinct_values(re: &Sym, im: &Sym) -> Option<Vec<(Sym, Sym)>> {
    let mut seen: Vec<C> = Vec::new();
    let mut out = Vec::new();
    for k in 0..12 {
        let at = |s: &Sym| s.subs_var("k", &n(k));
        let (a, b) = (nice(&at(re)), nice(&at(im)));
        let c = C::new(a.value(), b.value());
        if !c.finite() {
            return None;
        }
        if seen
            .iter()
            .any(|s| s.sub(c).abs() < 1e-9 * s.abs().max(c.abs()).max(1e-300))
        {
            // The values repeat: that's all of them.
            return Some(out);
        }
        seen.push(c);
        out.push((a, b));
    }
    None
}

// ---- Equations ------------------------------------------------------------

/// Solves l = r for the complex letter v.
pub(super) fn equation(
    l: &Expr,
    r: &Expr,
    v: &str,
    source: &str,
    defs: &Defs,
    st: &mut Steps,
) -> Done {
    if takes_parts(source) {
        return by_parts(l, r, v, defs, st);
    }
    let ls = to_sym(l, defs)?;
    let rs = to_sym(r, defs)?;
    let f = nice(&sub(ls, rs));
    let roots = solve_for(&f, v, st)?;
    finish_roots(&f, v, roots, st)
}

/// The answers, checked by putting each back in, shown as a + bi then
/// re^{iθ}.
pub(super) fn finish_roots(f: &Sym, v: &str, roots: Roots, st: &mut Steps) -> Done {
    let x = name(v);
    match roots {
        Roots::Every => Ok((format!("\\text{{every complex }}{x}"), None)),
        Roots::Exact(list) => {
            let list = checked(f, v, list, st);
            if list.is_empty() {
                return Ok((format!("\\text{{no complex }}{x}\\text{{ works}}"), None));
            }
            let general = list.iter().any(|s| s.has("k"));
            if !general {
                let shown: Vec<String> = list
                    .iter()
                    .map(|s| match number_parts(s) {
                        Some((a, b)) => format!("{x}={}", show_number(&a, &b)),
                        None => format!("{x}={}", latex(s)),
                    })
                    .collect();
                if list.len() > 1 {
                    st.push(
                        "Each answer as $a+bi$, then in polar form $re^{i\\theta}$",
                        shown.join(",\\quad "),
                    );
                }
                let answer = (list.len() == 1).then(|| format!("{x}={}", latex(&list[0])));
                return Ok((shown.join("\\quad\\text{or}\\quad "), answer));
            }
            let mut gen = Vec::new();
            let mut principal = Vec::new();
            for s in &list {
                let shown = match cparts(s, false) {
                    Some((a, b)) => rect_latex(&a, &b),
                    None => latex(s),
                };
                gen.push(format!("{x}={shown}"));
                let p = nice(&s.subs_var("k", &n(0)));
                let p = match number_parts(&p) {
                    Some((a, b)) => show_number(&a, &b),
                    None => latex(&p),
                };
                if !principal.contains(&p) {
                    principal.push(p);
                }
            }
            let principal: Vec<String> =
                principal.into_iter().map(|p| format!("{x}={p}")).collect();
            st.push(
                "The principal value takes $k=0$",
                principal.join(",\\quad "),
            );
            Ok((
                format!(
                    "{},\\ k\\in\\mathbb{{Z}}\\quad\\text{{principal: }}{}",
                    gen.join("\\quad\\text{or}\\quad "),
                    principal.join(",\\ ")
                ),
                None,
            ))
        }
        Roots::Numeric(list) => {
            if list.is_empty() {
                return Err(format!("Solve couldn't find a complex {x} that works"));
            }
            let shown: Vec<String> = list
                .iter()
                .map(|c| {
                    let (a, b) = (num_f64(round(c.re)), num_f64(round(c.im)));
                    let text = approx_latex(&Sym::Real(c.re), &Sym::Real(c.im))
                        .unwrap_or_else(|| rect_latex(&a, &b));
                    format!("{x}\\approx {text}")
                })
                .collect();
            Ok((shown.join("\\quad\\text{or}\\quad "), None))
        }
    }
}

pub(super) fn round(v: f64) -> f64 {
    let r = (v * 1e10).round() / 1e10;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Keeps the answers that make f zero (for k = 0, 1 and −1).
pub(super) fn checked(f: &Sym, v: &str, list: Vec<Sym>, st: &mut Steps) -> Vec<Sym> {
    let mut kept: Vec<Sym> = Vec::new();
    let mut dropped = Vec::new();
    for s in list {
        let mut ok = true;
        for k in [0, 1, -1] {
            let at = value_of(&s.subs_var("k", &n(k)));
            let r = ceval(f, &|name| (name == v).then_some(at));
            let scale = 1.0 + at.abs();
            if !(r.finite() && r.abs() < 1e-7 * scale.max(1.0)) {
                ok = false;
            }
            if !s.has("k") {
                break;
            }
        }
        if ok {
            if !kept.iter().any(|k| tidy_same(k, &s)) {
                kept.push(s);
            }
        } else {
            dropped.push(s);
        }
    }
    if !dropped.is_empty() {
        let shown: Vec<String> = dropped.iter().map(latex).collect();
        st.push(
            "Put each back in: these don't satisfy the equation (a branch of a root or logarithm that doesn't fit), so they go",
            shown.join(",\\quad "),
        );
    }
    kept
}

pub(super) fn tidy_same(a: &Sym, b: &Sym) -> bool {
    if a == b {
        return true;
    }
    for k in [0, 1, 2] {
        let (x, y) = (
            value_of(&a.subs_var("k", &n(k))),
            value_of(&b.subs_var("k", &n(k))),
        );
        if !(x.sub(y).abs() < 1e-9 * (1.0 + x.abs())) {
            return false;
        }
    }
    true
}

pub(super) enum Roots {
    Every,
    /// Exact answers, which may contain k for any whole number.
    Exact(Vec<Sym>),
    Numeric(Vec<C>),
}

/// Solves f = 0 for v.
pub(super) fn solve_for(f: &Sym, v: &str, st: &mut Steps) -> Result<Roots, String> {
    if !f.has(v) {
        return Ok(if value_of(f).abs() < 1e-12 {
            Roots::Every
        } else {
            Roots::Exact(Vec::new())
        });
    }
    // A polynomial in v.
    if let Some(c) = poly::coeffs(f, v) {
        if c.iter().all(|x| x.names().is_empty()) && c.len() > 1 {
            return polynomial(&c, v, st);
        }
    }
    // v once: undo each operation in turn.
    let mut out = Vec::new();
    if crate::symbolic::solve::occurrences(f, v) == 1
        && peel(f.clone(), n(0), v, st, &mut out, 0).is_ok()
    {
        return Ok(Roots::Exact(out));
    }
    // A polynomial in e^v.
    if let Some(r) = in_exponential(f, v, st) {
        return r;
    }
    numeric(f, v, st)
}

/// Solves Σ cₖ vᵏ = 0.
pub(super) fn polynomial(c: &[Sym], v: &str, st: &mut Steps) -> Result<Roots, String> {
    let x = name(v);
    let d = c.len() - 1;
    let lead = c[d].clone();
    if d == 1 {
        let s = nice(&div(neg(c[0].clone()), lead.clone()));
        let (a, b) = number_parts(&s).ok_or("Solve can't divide these complex numbers")?;
        st.push(
            "Divide by the coefficient (multiply top and bottom by the conjugate to clear $i$ from the bottom)",
            format!("{x}={}", rect_latex(&a, &b)),
        );
        return Ok(Roots::Exact(vec![rect(&a, &b)]));
    }
    // vⁿ = w: n-th roots by De Moivre.
    if c[1..d].iter().all(Sym::is_zero) {
        let w = nice(&div(neg(c[0].clone()), lead));
        return Ok(Roots::Exact(nth_roots(&w, d, v, st)?));
    }
    if d == 2 {
        let (a, b, cc) = (c[2].clone(), c[1].clone(), c[0].clone());
        let disc = nice(&sub(powi(b.clone(), 2), mul(vec![n(4), a.clone(), cc])));
        let (p, q) = number_parts(&disc).ok_or("Solve can't work out the discriminant")?;
        st.push(
            "Use the quadratic formula; first the discriminant $b^2-4ac$",
            format!("\\Delta={}", rect_latex(&p, &q)),
        );
        let root = complex_sqrt(&p, &q);
        if !q.is_zero() || p.value() < 0.0 {
            st.push(
                if q.is_zero() {
                    "A negative number's square roots are imaginary: $\\sqrt{-a}=i\\sqrt{a}$"
                } else {
                    "Square root of a complex number: $\\sqrt{p+qi}=\\sqrt{\\frac{|\\Delta|+p}{2}}\\pm i\\sqrt{\\frac{|\\Delta|-p}{2}}$, with the sign of $q$"
                },
                format!("\\sqrt{{\\Delta}}={}", rect_latex(&root.0, &root.1)),
            );
        }
        let rs = rect(&root.0, &root.1);
        let mut out = Vec::new();
        for sign in [1, -1] {
            let top = add2(neg(b.clone()), mul2(n(sign), rs.clone()));
            let s = nice(&div(top, mul2(n(2), a.clone())));
            let (re, im) = number_parts(&s).ok_or("Solve can't divide these complex numbers")?;
            out.push(rect(&re, &im));
        }
        st.push(
            format!("${x}=\\frac{{-b\\pm\\sqrt{{\\Delta}}}}{{2a}}$"),
            out.iter()
                .map(|s| format!("{x}={}", rect_of(s)))
                .collect::<Vec<_>>()
                .join(",\\quad "),
        );
        return Ok(Roots::Exact(out));
    }
    // Real rational coefficients: take out rational roots, then what's left.
    if let Some(mut p) = poly::rational(c) {
        let mut found = Vec::new();
        while poly::deg(&p) > 2 {
            let Some(r) = poly::rational_root(&p) else {
                break;
            };
            found.push(Sym::Num(r));
            p = poly::deflate(&p, r).ok_or("Solve couldn't divide out a root")?;
        }
        if !found.is_empty() {
            st.push(
                "Rational roots (by the rational root test) divide out",
                found
                    .iter()
                    .map(|s| format!("{x}={}", rect_of(s)))
                    .collect::<Vec<_>>()
                    .join(",\\quad "),
            );
            let rest = poly::to_sym(&p);
            st.push(
                "What's left",
                format!("{}=0", latex(&nice(&poly::build(&rest, v)))),
            );
            match polynomial(&rest, v, st)? {
                Roots::Exact(mut more) => {
                    found.append(&mut more);
                    return Ok(Roots::Exact(found));
                }
                Roots::Numeric(more) => {
                    let mut all: Vec<C> = found.iter().map(value_of).collect();
                    all.extend(more);
                    return Ok(Roots::Numeric(all));
                }
                Roots::Every => return Ok(Roots::Every),
            }
        }
        // A quadratic in vᵐ: v⁴ + 5v² + 4 = 0.
        if let Some(r) = quadratic_in_power(c, v, st) {
            return r;
        }
    }
    let f = poly::build(c, v);
    numeric(&f, v, st)
}

/// a v^{2m} + b v^m + c = 0: a quadratic in u = v^m.
pub(super) fn quadratic_in_power(
    c: &[Sym],
    v: &str,
    st: &mut Steps,
) -> Option<Result<Roots, String>> {
    let d = c.len() - 1;
    if !d.is_multiple_of(2) || d < 4 {
        return None;
    }
    let m = d / 2;
    if c.iter()
        .enumerate()
        .any(|(k, x)| k != 0 && k != m && k != d && !x.is_zero())
    {
        return None;
    }
    let x = name(v);
    st.push(
        format!("A quadratic in $u={x}^{{{m}}}$"),
        format!(
            "{}=0",
            latex(&nice(&poly::build(
                &[c[0].clone(), c[m].clone(), c[d].clone()],
                "u"
            )))
        ),
    );
    let us = match polynomial(&[c[0].clone(), c[m].clone(), c[d].clone()], "u", st) {
        Ok(Roots::Exact(us)) => us,
        Ok(_) => return None,
        Err(e) => return Some(Err(e)),
    };
    let mut out = Vec::new();
    for u in us {
        match nth_roots(&u, m, v, st) {
            Ok(mut r) => out.append(&mut r),
            Err(e) => return Some(Err(e)),
        }
    }
    Some(Ok(Roots::Exact(out)))
}

/// √(p + qi), the principal root.
pub(super) fn complex_sqrt(p: &Sym, q: &Sym) -> (Sym, Sym) {
    if q.is_zero() {
        return if p.value() >= 0.0 {
            (nice(&sqrt(p.clone())), n(0))
        } else {
            (n(0), nice(&sqrt(neg(p.clone()))))
        };
    }
    let size = modulus(p, q);
    let a = nice(&sqrt(div(add2(size.clone(), p.clone()), n(2))));
    let b = nice(&sqrt(div(sub(size, p.clone()), n(2))));
    let b = if q.value() < 0.0 { neg(b) } else { b };
    (a, nice(&b))
}

/// The n n-th roots of w: |w|^{1/n} e^{i(θ + 2πk)/n} for k = 0 … n−1.
pub(super) fn nth_roots(w: &Sym, d: usize, v: &str, st: &mut Steps) -> Result<Vec<Sym>, String> {
    let x = name(v);
    let (wr, wi) = number_parts(w).ok_or("Solve can't put this number in polar form")?;
    if wr.is_zero() && wi.is_zero() {
        st.push(format!("Only $0$ has ${x}^{{{d}}}=0$"), format!("{x}=0"));
        return Ok(vec![n(0)]);
    }
    let r = modulus(&wr, &wi);
    let theta = arg_of(&wr, &wi).ok_or("Solve can't find this number's angle exactly")?;
    st.push(
        "Write the right side in polar form $re^{i\\theta}$",
        format!("{x}^{{{d}}}={}", polar_latex(&r, &theta)),
    );
    let root_r = nice(&pow(r.clone(), frac(1, d as i128)));
    let general = nice(&div(
        add2(theta.clone(), mul(vec![n(2), pi(), var("k")])),
        n(d as i128),
    ));
    st.push(
        format!("Take {} (De Moivre): the size's root, and the angle plus any multiple of $2\\pi$, divided by ${d}$", ordinal_roots(d)),
        format!(
            "{x}={}e^{{i\\left({}\\right)}},\\quad k=0,1,\\dots,{}",
            if root_r.is_one() { String::new() } else { wrap(&root_r) },
            latex(&general),
            d - 1
        ),
    );
    let mut out = Vec::new();
    let mut polar = Vec::new();
    for k in 0..d as i128 {
        let mut angle = nice(&div(
            add2(theta.clone(), mul(vec![n(2), pi(), n(k)])),
            n(d as i128),
        ));
        // Angles in (−π, π].
        if angle.value() > std::f64::consts::PI + 1e-12 {
            angle = nice(&sub(angle, mul2(n(2), pi())));
        }
        polar.push(polar_latex(&root_r, &angle));
        let re = nice(&mul2(root_r.clone(), func(Func::Cos, angle.clone())));
        let im = nice(&mul2(root_r.clone(), func(Func::Sin, angle)));
        out.push(rect(&re, &im));
    }
    st.push(
        format!("$k=0,\\dots,{}$", d - 1),
        polar
            .iter()
            .map(|p| format!("{x}={p}"))
            .collect::<Vec<_>>()
            .join(",\\quad "),
    );
    Ok(out)
}

pub(super) fn ordinal_roots(d: usize) -> String {
    match d {
        2 => "square roots".into(),
        3 => "cube roots".into(),
        _ => format!("${d}$th roots"),
    }
}

/// Undoes the operations around the only v in `u` = `c`, adding the
/// answers to `out`.
pub(super) fn peel(
    u: Sym,
    c: Sym,
    v: &str,
    st: &mut Steps,
    out: &mut Vec<Sym>,
    depth: usize,
) -> Result<(), ()> {
    if depth > 12 {
        return Err(());
    }
    let x = name(v);
    match &u {
        Sym::Var(name) if name == v => {
            let c = match cparts(&c, false) {
                Some((a, b)) => rect(&a, &b),
                None => nice(&c),
            };
            out.push(c);
            Ok(())
        }
        Sym::Add(xs) => {
            let (with, without): (Vec<Sym>, Vec<Sym>) = xs.iter().cloned().partition(|t| t.has(v));
            if with.len() != 1 {
                return Err(());
            }
            let c = nice(&sub(c, add(without)));
            peel(with[0].clone(), c, v, st, out, depth + 1)
        }
        Sym::Mul(xs) => {
            let (with, without): (Vec<Sym>, Vec<Sym>) = xs.iter().cloned().partition(|t| t.has(v));
            if with.len() != 1 {
                return Err(());
            }
            let c = nice(&div(c, mul(without)));
            peel(with[0].clone(), c, v, st, out, depth + 1)
        }
        Sym::Pow(b, a) if **b == var("e") => {
            // e^a = c: a = ln|c| + i(arg c + 2πk).
            let (cr, ci) = cparts(&c, false).ok_or(())?;
            if cr.is_zero() && ci.is_zero() {
                st.push("$e^{w}$ is never $0$", format!("e^{{{}}}=0", latex(a)));
                return Ok(());
            }
            let (lr, li) = log_parts(&cr, &ci, true).ok_or(())?;
            let inner = rect(&lr, &li);
            st.push(
                "Take logarithms: $e^{w}=c$ means $w=\\ln|c|+i(\\arg c+2\\pi k)$ for any whole number $k$",
                format!("{}={},\\ k\\in\\mathbb{{Z}}", latex(a), latex(&inner)),
            );
            peel((**a).clone(), inner, v, st, out, depth + 1)
        }
        Sym::Pow(b, e) if !e.has(v) => {
            let q = e.as_q().ok_or(())?;
            if q.is_int() && q.n >= 2 && q.n <= 12 && !c.has("k") {
                let roots = nth_roots(&c, q.n as usize, "w", st).map_err(|_| ())?;
                for r in roots {
                    peel((**b).clone(), r, v, st, out, depth + 1)?;
                }
                return Ok(());
            }
            if q.is_int() && q.n < 0 {
                let c = nice(&div(n(1), c));
                return peel(powi((**b).clone(), -q.n), c, v, st, out, depth + 1);
            }
            if q.n == 1 && q.d >= 2 && q.d <= 12 {
                // b^{1/m} = c: b = c^m (kept if c is a principal root).
                let c = nice(&powi(c, q.d));
                st.push(
                    format!("Raise both sides to the power ${}$", q.d),
                    format!("{}={}", latex(b), latex(&c)),
                );
                return peel((**b).clone(), c, v, st, out, depth + 1);
            }
            Err(())
        }
        Sym::Fn(Func::Ln, a) => {
            let e_c = nice(&exp(c.clone()));
            let (r, i) = cparts(&e_c, false).ok_or(())?;
            st.push(
                "Undo the logarithm: $\\operatorname{Log}w=c$ means $w=e^{c}$",
                format!("{}={}", latex(a), rect_latex(&r, &i)),
            );
            peel((**a).clone(), rect(&r, &i), v, st, out, depth + 1)
        }
        Sym::Fn(
            f @ (Func::Sin | Func::Cos | Func::Tan | Func::Sinh | Func::Cosh | Func::Tanh),
            a,
        ) => trig(*f, (**a).clone(), c, v, st, out, depth),
        _ => {
            let _ = x;
            Err(())
        }
    }
}

/// sin a = c and the rest, by writing them with w = e^{ia} (or e^{a}),
/// solving the quadratic in w and taking logarithms.
pub(super) fn trig(
    f: Func,
    a: Sym,
    c: Sym,
    v: &str,
    st: &mut Steps,
    out: &mut Vec<Sym>,
    depth: usize,
) -> Result<(), ()> {
    if c.has("k") {
        return Err(());
    }
    let hyper = matches!(f, Func::Sinh | Func::Cosh | Func::Tanh);
    let ic = mul2(var("i"), c.clone());
    let one = n(1);
    // The values of w, and the power of w that is e^{ia} (or e^{a}).
    let (ws, power, how): (Vec<Sym>, i128, &str) = match f {
        Func::Sin => {
            // w² − 2icw − 1 = 0
            let root = csqrt_sym(&sub(one.clone(), powi(c.clone(), 2)))?;
            (
                vec![add2(ic.clone(), root.clone()), sub(ic.clone(), root)],
                1,
                "$\\sin a=\\frac{w-w^{-1}}{2i}$ with $w=e^{ia}$, so $w^2-2icw-1=0$",
            )
        }
        Func::Cos => {
            let root = csqrt_sym(&sub(powi(c.clone(), 2), one.clone()))?;
            (
                vec![add2(c.clone(), root.clone()), sub(c.clone(), root)],
                1,
                "$\\cos a=\\frac{w+w^{-1}}{2}$ with $w=e^{ia}$, so $w^2-2cw+1=0$",
            )
        }
        Func::Tan => (
            vec![div(
                add2(one.clone(), ic.clone()),
                sub(one.clone(), ic.clone()),
            )],
            2,
            "$\\tan a=\\frac{w^2-1}{i(w^2+1)}$ with $w=e^{ia}$, so $w^2=\\frac{1+ic}{1-ic}$",
        ),
        Func::Sinh => {
            let root = csqrt_sym(&add2(powi(c.clone(), 2), one.clone()))?;
            (
                vec![add2(c.clone(), root.clone()), sub(c.clone(), root)],
                1,
                "$\\sinh a=\\frac{w-w^{-1}}{2}$ with $w=e^{a}$, so $w^2-2cw-1=0$",
            )
        }
        Func::Cosh => {
            let root = csqrt_sym(&sub(powi(c.clone(), 2), one.clone()))?;
            (
                vec![add2(c.clone(), root.clone()), sub(c.clone(), root)],
                1,
                "$\\cosh a=\\frac{w+w^{-1}}{2}$ with $w=e^{a}$, so $w^2-2cw+1=0$",
            )
        }
        _ => (
            vec![div(
                add2(one.clone(), c.clone()),
                sub(one.clone(), c.clone()),
            )],
            2,
            "$\\tanh a=\\frac{w^2-1}{w^2+1}$ with $w=e^{a}$, so $w^2=\\frac{1+c}{1-c}$",
        ),
    };
    let mut ws_shown = Vec::new();
    let mut values = Vec::new();
    for w in ws {
        let (wr, wi) = cparts(&w, false).ok_or(())?;
        if wr.is_zero() && wi.is_zero() {
            continue;
        }
        if !(wr.is_constant() && wi.is_constant()) {
            return Err(());
        }
        let w = rect(&wr, &wi);
        if values.iter().any(|x: &Sym| tidy_same(x, &w)) {
            continue;
        }
        ws_shown.push(format!(
            "w{}={}",
            if power == 2 { "^2" } else { "" },
            latex(&w)
        ));
        values.push(w);
    }
    if values.is_empty() {
        st.push("No value of $w$ works", String::new());
        return Ok(());
    }
    st.push(how, ws_shown.join(",\\quad "));
    let a_latex = latex(&a);
    for w in values {
        let (wr, wi) = cparts(&w, false).ok_or(())?;
        let (lr, li) = log_parts(&wr, &wi, true).ok_or(())?;
        let log = rect(&lr, &li);
        // power·(i·a or a) = Log w + 2πik.
        let scale = if hyper {
            n(power)
        } else {
            mul2(n(power), var("i"))
        };
        let inner = nice(&div(log, scale));
        let inner = match cparts(&inner, false) {
            Some((p, q)) => rect(&p, &q),
            None => inner,
        };
        st.push(
            "Take logarithms (any multiple of $2\\pi i$ can be added) and solve for the inside",
            format!("{a_latex}={}", latex(&inner)),
        );
        peel(a.clone(), inner, v, st, out, depth + 1)?;
    }
    Ok(())
}

/// √c as a complex expression.
pub(super) fn csqrt_sym(c: &Sym) -> Result<Sym, ()> {
    let (p, q) = number_parts(&nice(c)).ok_or(())?;
    let (a, b) = complex_sqrt(&p, &q);
    Ok(rect(&a, &b))
}

/// A polynomial in e^v: e^{2v} − 3e^{v} + 2 = 0.
pub(super) fn in_exponential(f: &Sym, v: &str, st: &mut Steps) -> Option<Result<Roots, String>> {
    let ev = exp(var(v));
    let w = "w_{e}";
    let g = expand(&replace_power(f, &ev, &var(w)));
    if g.has(v) {
        return None;
    }
    let c = poly::coeffs(&g, w)?;
    if c.len() < 3 || !c.iter().all(|x| x.names().is_empty()) {
        return None;
    }
    st.push(
        format!("A polynomial in $w=e^{{{}}}$", name(v)),
        format!("{}=0", latex(&nice(&poly::build(&c, "w")))),
    );
    let ws = match polynomial(&c, "w", st) {
        Ok(Roots::Exact(ws)) => ws,
        Ok(_) => return None,
        Err(e) => return Some(Err(e)),
    };
    let mut out = Vec::new();
    for w in ws {
        if peel(ev.clone(), w, v, st, &mut out, 0).is_err() {
            return None;
        }
    }
    Some(Ok(Roots::Exact(out)))
}

/// Newton's method from a grid of starting points, when nothing exact
/// works.
pub(super) fn numeric(f: &Sym, v: &str, st: &mut Steps) -> Result<Roots, String> {
    let df = crate::symbolic::diff::derivative(f, v);
    let at = |s: &Sym, z: C| ceval(s, &|name| (name == v).then_some(z));
    let mut found: Vec<C> = Vec::new();
    for a in -4..=4 {
        for b in -4..=4 {
            let mut z = C::new(a as f64 * 1.3 + 0.1, b as f64 * 1.3 + 0.05);
            for _ in 0..80 {
                let fz = at(f, z);
                let d = at(&df, z);
                if !fz.finite() || !d.finite() || d.abs() < 1e-300 {
                    break;
                }
                let step = fz.div(d);
                z = z.sub(step);
                if step.abs() < 1e-14 * (1.0 + z.abs()) {
                    break;
                }
            }
            let fz = at(f, z);
            if z.finite()
                && fz.finite()
                && fz.abs() < 1e-9
                && z.abs() < 50.0
                && !found.iter().any(|g| g.sub(z).abs() < 1e-6)
            {
                found.push(z);
            }
        }
    }
    found.sort_by(|a, b| {
        a.abs()
            .total_cmp(&b.abs())
            .then(a.arg().total_cmp(&b.arg()))
    });
    st.push(
        format!(
            "No exact method fits, so use Newton's method ${0}\\to {0}-\\frac{{f({0})}}{{f'({0})}}$ from a grid of starting points in the plane",
            name(v)
        ),
        String::new(),
    );
    Ok(Roots::Numeric(found))
}
