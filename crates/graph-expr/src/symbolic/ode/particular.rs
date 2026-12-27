//! Particular solutions: impulses, undetermined coefficients, variation of
//! parameters, and Cauchy-Euler equations.

use super::*;

/// A particular solution for a right side with impulses and switches,
/// each term a constant times δ(x − c), or f(x)·H(x − c), or neither. An
/// impulse at c starts the solution with a kink of the right size there:
/// H(x − c)·K(x − c), K the homogeneous solution with K(0) = … = 0 and
/// K⁽ⁿ⁻¹⁾(0) = 1/aₙ. A switch at c starts the particular solution of f
/// there from rest.
pub(super) fn impulse_particular(
    a: &[Sym],
    g: &Sym,
    roots: &[Root],
    ys: &[Sym],
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sym> {
    let order = a.len() - 1;
    let lead = a[order].clone();
    let line = |arg: &Sym| -> Option<(Sym, Sym)> {
        let c = poly::coeffs(arg, x)?;
        (c.len() == 2 && !c[1].has(x) && !c[1].is_zero())
            .then(|| (nice(&neg(div(c[0].clone(), c[1].clone()))), c[1].clone()))
    };
    let mut parts: Vec<Sym> = Vec::new();
    let mut plain: Vec<Sym> = Vec::new();
    for term in expand(g).terms() {
        let factors = term.factors();
        let found = factors
            .iter()
            .position(|f| matches!(f, Sym::Fn(Func::Dirac(_) | Func::Heaviside, u) if u.has(x)));
        let Some(i) = found else {
            plain.push(term);
            continue;
        };
        let rest = mul(factors
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, f)| f.clone())
            .collect());
        if crate::symbolic::impulse::has_impulse(&rest, x) {
            return None;
        }
        let Sym::Fn(f, u) = &factors[i] else {
            unreachable!()
        };
        let (c, slope) = line(u)?;
        let shifted = sub(var(x), c.clone());
        match f {
            Func::Dirac(0) => {
                // c·δ(k(x − c)) = c/|k| · δ(x − c), with the weight at c.
                let weight = nice(&div(rest.subs_var(x, &c), func(Func::Abs, slope.clone())));
                let mut want = vec![n(0); order];
                want[order - 1] = div(n(1), lead.clone());
                let k = match_at(ys, x, &n(0), &want)?;
                let k = nice(&k.subs_var(x, &shifted));
                let piece = nice(&mul(vec![
                    weight,
                    func(Func::Heaviside, shifted.clone()),
                    k,
                ]));
                st.push(
                    format!(
                        "An impulse at ${}={}$ starts the solution with a jump in ${}^{{({})}}$ of size $\\frac{{1}}{{a_{order}}}$ there: the homogeneous solution with zero start, switched on by $H$",
                        name(x),
                        latex(&c),
                        name(dep),
                        order - 1
                    ),
                    format!("{}_{{p}}\\supset {}", name(dep), latex(&piece)),
                );
                parts.push(piece);
            }
            Func::Heaviside => {
                // On after c (or before, when the line falls): the
                // particular solution of `rest` started from rest at c.
                let p = attempt_sym(&mut Steps::quiet(), |st| {
                    undetermined(a, &rest, roots, dep, x, st)
                })
                .or_else(|| {
                    (ys.len() == 2)
                        .then(|| {
                            let std = nice(&div(rest.clone(), lead.clone()));
                            variation(&ys[0], &ys[1], &std, dep, x, &mut Steps::quiet())
                        })
                        .flatten()
                })?;
                let mut want = Vec::new();
                let mut d = p.clone();
                for _ in 0..order {
                    want.push(nice(&d.subs_var(x, &c)));
                    d = derivative(&d, x);
                }
                let start = match_at(ys, x, &c, &want)?;
                let h = nice(&sub(p, start));
                let piece = nice(&mul2(func(Func::Heaviside, (**u).clone()), h));
                st.push(
                    format!(
                        "A switch at ${}={}$: solve with ${}$ on the right, starting from rest there (value and derivatives 0), and switch it on with $H$",
                        name(x),
                        latex(&c),
                        latex(&rest)
                    ),
                    format!("{}_{{p}}\\supset {}", name(dep), latex(&piece)),
                );
                parts.push(piece);
            }
            _ => return None,
        }
    }
    let plain = nice(&add(plain));
    if !plain.is_zero() {
        let p = attempt_sym(st, |st| undetermined(a, &plain, roots, dep, x, st)).or_else(|| {
            (ys.len() == 2)
                .then(|| {
                    let std = nice(&div(plain.clone(), lead.clone()));
                    variation(&ys[0], &ys[1], &std, dep, x, st)
                })
                .flatten()
        })?;
        parts.push(p);
    }
    let yp = nice(&add(parts));
    st.push(
        "Adding the pieces",
        format!("{}_{{p}}={}", name(dep), latex(&yp)),
    );
    Some(yp)
}

pub(super) fn attempt_sym(
    st: &mut Steps,
    f: impl FnOnce(&mut Steps) -> Option<Sym>,
) -> Option<Sym> {
    let mark = st.mark();
    let r = f(st);
    if r.is_none() {
        st.undo(mark);
    }
    r
}

/// sinh and cosh as exponentials, so they can be matched by e^(ax).
pub(super) fn hyperbolic_to_exp(s: &Sym) -> Sym {
    match s {
        Sym::Fn(f @ (Func::Sinh | Func::Cosh), u) => {
            let u = hyperbolic_to_exp(u);
            let (p, m) = (exp(u.clone()), exp(neg(u)));
            let sign = if *f == Func::Sinh { neg(m) } else { m };
            div(add2(p, sign), n(2))
        }
        Sym::Add(xs) => add(xs.iter().map(hyperbolic_to_exp).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(hyperbolic_to_exp).collect()),
        Sym::Pow(a, b) => pow(hyperbolic_to_exp(a), hyperbolic_to_exp(b)),
        Sym::Fn(f, a) => func(*f, hyperbolic_to_exp(a)),
        other => other.clone(),
    }
}

/// a term c·xᵐ·e^(αx)·[cos or sin](βx): (m, α, β).
pub(crate) fn uc_shape(t: &Sym, x: &str) -> Option<(usize, Sym, Sym)> {
    let mut m = 0usize;
    let mut alpha = n(0);
    let mut beta: Option<Sym> = None;
    for f in t.factors() {
        if !f.has(x) {
            continue;
        }
        match &f {
            Sym::Var(v) if v == x => m += 1,
            Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == x) => {
                let q = e.as_q()?;
                if !q.is_int() || q.n < 0 || q.n > 12 {
                    return None;
                }
                m += q.n as usize;
            }
            Sym::Pow(b, e) if **b == var("e") => {
                let c = poly::coeffs(e, x)?;
                if c.len() != 2 || c[1].has(x) {
                    return None;
                }
                alpha = add2(alpha, c[1].clone());
            }
            Sym::Fn(Func::Sin | Func::Cos, u) if beta.is_none() => {
                let c = poly::coeffs(u, x)?;
                if c.len() != 2 || !c[0].is_zero() {
                    return None;
                }
                beta = Some(c[1].clone());
            }
            _ => return None,
        }
    }
    Some((m, nice(&alpha), beta.map(|b| nice(&b)).unwrap_or(n(0))))
}

pub(super) const UNKNOWNS: [&str; 12] =
    ["A", "B", "D", "E", "F", "G", "H", "J", "K", "L", "M", "N"];

/// Undetermined coefficients: guess a particular solution shaped like the
/// right side, put it in, and match the coefficients.
pub(super) fn undetermined(
    a: &[Sym],
    g: &Sym,
    roots: &[Root],
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sym> {
    let g = expand(&hyperbolic_to_exp(g));
    // (α, β) → highest power of x.
    let mut groups: Vec<(Sym, Sym, usize)> = Vec::new();
    for t in g.terms() {
        let (m, al, be) = uc_shape(&t, x)?;
        match groups
            .iter_mut()
            .find(|(a2, b2, _)| same(a2, &al) && same(b2, &be))
        {
            Some(gr) => gr.2 = gr.2.max(m),
            None => groups.push((al, be, m)),
        }
    }
    let xv = var(x);
    let mut used: Vec<String> = a.iter().chain([&g]).flat_map(|s| s.names()).collect();
    used.push(dep.into());
    let mut names = UNKNOWNS
        .iter()
        .filter(|u| !used.iter().any(|n| n == *u))
        .map(|s| s.to_string());
    let mut unknowns: Vec<String> = Vec::new();
    let mut guess = Vec::new();
    let mut bumped = Vec::new();
    for (al, be, m) in &groups {
        let mult: usize = roots
            .iter()
            .map(|r| match r {
                Root::Real(r, k) if be.is_zero() && same(r, al) => *k,
                Root::Complex(ra, rb, k)
                    if !be.is_zero()
                        && same(ra, al)
                        && (same(rb, be) || same(rb, &neg(be.clone()))) =>
                {
                    *k
                }
                _ => 0,
            })
            .sum();
        let e = exp(mul2(al.clone(), xv.clone()));
        let kinds: Vec<Sym> = if be.is_zero() {
            vec![n(1)]
        } else {
            let arg = mul2(be.clone(), xv.clone());
            vec![func(Func::Cos, arg.clone()), func(Func::Sin, arg)]
        };
        let mut part = Vec::new();
        for kind in &kinds {
            let mut poly_terms = Vec::new();
            for j in 0..=*m {
                let u = names.next()?;
                poly_terms.push(mul2(var(&u), powi(xv.clone(), j as i128)));
                unknowns.push(u);
            }
            part.push(mul(vec![add(poly_terms), e.clone(), kind.clone()]));
        }
        let piece = mul2(powi(xv.clone(), mult as i128), add(part));
        if mult > 0 {
            bumped.push((mult, latex(&mul2(e, kinds[0].clone()))));
        }
        guess.push(piece);
    }
    let guess = add(guess);
    let mut note =
        "Guess a particular solution shaped like the right side, with unknown coefficients"
            .to_owned();
    for (k, f) in &bumped {
        note.push_str(&format!(
            ". Because ${f}$ already solves the equation with zero on the right, multiply its part by ${}$",
            latex(&powi(xv.clone(), *k as i128))
        ));
    }
    st.push(note, format!("{}_{{p}}={}", name(dep), latex(&guess)));
    // L[guess] - g, collected by the kind of term.
    let mut lhs = Vec::new();
    let mut d = guess.clone();
    for (k, c) in a.iter().enumerate() {
        if k > 0 {
            d = derivative(&d, x);
        }
        if !c.is_zero() {
            lhs.push(mul2(c.clone(), d.clone()));
        }
    }
    let residual = expand(&sub(add(lhs), g.clone()));
    let mut keyed: Vec<(Sym, Sym)> = Vec::new();
    for t in residual.terms() {
        let (with_x, without): (Vec<Sym>, Vec<Sym>) =
            t.factors().into_iter().partition(|f| f.has(x));
        let key = mul(with_x);
        let coef = mul(without);
        match keyed.iter_mut().find(|(k, _)| *k == key) {
            Some(p) => p.1 = add2(p.1.clone(), coef),
            None => keyed.push((key, coef)),
        }
    }
    let zero_args: Vec<(String, Sym)> = unknowns.iter().map(|u| (u.clone(), n(0))).collect();
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    for (_, c) in &keyed {
        let c = nice(c);
        if c.is_zero() {
            continue;
        }
        let mut row: Vec<Sym> = unknowns.iter().map(|u| nice(&derivative(&c, u))).collect();
        let constant = zero_args
            .iter()
            .fold(c.clone(), |s, (u, z)| s.subs_var(u, z));
        let rest = nice(&sub(c.clone(), constant.clone()));
        shown.push(eq_latex(&rest, &nice(&neg(constant.clone()))));
        row.push(nice(&neg(constant)));
        rows.push(row);
    }
    st.push(
        "Put the guess into the equation and match the coefficients of each kind of term",
        shown.join(",\\quad "),
    );
    let values = solve_linear_sym(rows, unknowns.len())?;
    st.push(
        "Solve for the unknowns",
        unknowns
            .iter()
            .zip(&values)
            .map(|(u, v)| format!("{u}={}", latex(v)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let mut yp = guess;
    for (u, v) in unknowns.iter().zip(&values) {
        yp = yp.subs_var(u, v);
    }
    let yp = nice(&yp);
    st.push("So", format!("{}_{{p}}={}", name(dep), latex(&yp)));
    Some(yp)
}

/// Variation of parameters for y'' + p y' + q y = g with known y₁, y₂.
pub(super) fn variation(
    y1: &Sym,
    y2: &Sym,
    g: &Sym,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sym> {
    let w = nice(&expand(&sub(
        mul2(y1.clone(), derivative(y2, x)),
        mul2(derivative(y1, x), y2.clone()),
    )));
    if zero_everywhere(&w) {
        return None;
    }
    st.push(
        format!(
            "Find a particular solution by variation of parameters. Divide through by the coefficient of ${}''$ so the right side is $g={}$; the Wronskian of $y_1={}$ and $y_2={}$ is",
            name(dep),
            latex(g),
            latex(y1),
            latex(y2)
        )
        .replace("y_1", &format!("{}_1", name(dep)))
        .replace("y_2", &format!("{}_2", name(dep))),
        format!("W={}{}'-{}'{}={}", paren(y1), paren(y2), paren(y1), paren(y2), latex(&w)),
    );
    let i1 = nice(&div(mul2(y2.clone(), g.clone()), w.clone()));
    let i2 = nice(&div(mul2(y1.clone(), g.clone()), w.clone()));
    let u1 = integrate(
        &i1,
        x,
        Some("Integrate $y_2 g/W$".replace('y', &name(dep))),
        st,
    )?;
    let u2 = integrate(
        &i2,
        x,
        Some("Integrate $y_1 g/W$".replace('y', &name(dep))),
        st,
    )?;
    let yp = nice(&expand(&sub(mul2(u2, y2.clone()), mul2(u1, y1.clone()))));
    // sec x sin²x - sin x tan x is 0 once written with sin and cos.
    let plain = nice(&expand(&crate::symbolic::trigint::to_sin_cos(&yp)));
    let yp = if latex(&plain).len() < latex(&yp).len() {
        plain
    } else {
        yp
    };
    st.push(
        format!(
            "Then ${}_{{p}}=-{}_1\\int\\frac{{{}_2 g}}{{W}}+{}_2\\int\\frac{{{}_1 g}}{{W}}$",
            name(dep),
            name(dep),
            name(dep),
            name(dep),
            name(dep)
        ),
        format!("{}_{{p}}={}", name(dep), latex(&yp)),
    );
    Some(yp)
}

/// aₖ = cₖ xᵏ: try y = x^r.
pub(super) fn cauchy_euler(
    a: &[Sym],
    g: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let xv = var(x);
    let c: Vec<Sym> = a
        .iter()
        .enumerate()
        .map(|(k, ak)| nice(&div(ak.clone(), powi(xv.clone(), k as i128))))
        .collect();
    if c.iter().any(|k| k.has(x)) || a.iter().all(|k| !k.has(x)) {
        return None;
    }
    let r = if ctx.avoid.iter().any(|n| n == "r") {
        "m"
    } else {
        "r"
    };
    let rv = var(r);
    // Σ cₖ r(r-1)…(r-k+1).
    let mut char_poly = Vec::new();
    for (k, ck) in c.iter().enumerate() {
        let falling = mul((0..k).map(|j| sub(rv.clone(), n(j as i128))).collect());
        char_poly.push(mul2(ck.clone(), falling));
    }
    let char_poly = expand(&add(char_poly));
    let cc = poly::coeffs(&char_poly, r)?;
    st.push(
        format!(
            "Each ${}^{{(k)}}$ is multiplied by ${}^k$, so this is a Cauchy–Euler equation. Try ${}={}^{{{}}}$, which gives",
            name(dep),
            name(x),
            name(dep),
            name(x),
            r
        ),
        format!("{}=0", latex(&char_poly)),
    );
    let roots = char_roots(&cc)?;
    st.push("Its roots are", roots_latex(r, &roots));
    let (ys, notes) = basis(&roots, true, x);
    if ys.len() != a.len() - 1 {
        return None;
    }
    let yh = homogeneous_part(&ys, ctx);
    st.push(
        format!("Each root gives a solution: {}. So", notes.join("; ")),
        format!("{}_{{h}}={}", name(dep), latex(&yh)),
    );
    if !g.is_zero() {
        // With x = eᵗ the equation has constant coefficients (the same
        // characteristic polynomial), so a right side made of xᵃ lnᵏx
        // terms becomes eᵃᵗtᵏ, ready for undetermined coefficients.
        let t = ["t", "s", "u"]
            .into_iter()
            .find(|v| !ctx.avoid.iter().any(|n| n == v) && *v != x)?;
        let tv = var(t);
        let gt = nice(&expand(&g.subs_var(x, &exp(tv.clone()))));
        let yp = attempt_sym(st, |st| {
            st.push(
                format!(
                    "For a particular solution put ${x}=e^{{{t}}}$: each ${x}^k{d}^{{(k)}}$ becomes ${t}$-derivatives with the same characteristic polynomial, so the equation in ${t}$ has constant coefficients and right side",
                    x = name(x),
                    t = t,
                    d = name(dep)
                ),
                latex(&gt),
            );
            let ypt = undetermined(&cc, &gt, &roots, dep, t, st)?;
            let yp = nice(&tidy_exp(&ypt.subs_var(t, &func(Func::Ln, var(x))), false));
            st.push(
                format!("Put ${t}=\\ln {}$ back", name(x)),
                format!("{}_{{p}}={}", name(dep), latex(&yp)),
            );
            Some(yp)
        });
        if let Some(yp) = yp {
            let y = add2(yh.clone(), yp);
            st.push(
                "The general solution is the homogeneous part plus the particular one",
                format!(
                    "{}={}_{{h}}+{}_{{p}}={}",
                    name(dep),
                    name(dep),
                    name(dep),
                    latex(&y)
                ),
            );
            return Some(Sol::Explicit(vec![y]));
        }
    }
    finish_linear(a, g, &roots, &ys, yh, true, dep, x, st)
}
