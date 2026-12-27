//! First-order methods: exact, homogeneous, substitutions and linear
//! combinations.

use super::*;

/// M + N y' = 0 with M_y = N_x, or made so by an integrating factor that
/// depends on x or y alone: the solution is ψ = C.
pub(super) fn exact(
    m: &Sym,
    nn: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let (mut m, mut nn) = (nice(m), nice(nn));
    let gap = |m: &Sym, nn: &Sym| sub(derivative(m, dep), derivative(nn, x));
    let dyx = |m: &Sym, nn: &Sym| {
        format!(
            "\\frac{{\\partial M}}{{\\partial {}}}={},\\ \\frac{{\\partial N}}{{\\partial {}}}={}",
            name(dep),
            latex(&nice(&derivative(m, dep))),
            name(x),
            latex(&nice(&derivative(nn, x)))
        )
    };
    let form = |m: &Sym, nn: &Sym| {
        format!(
            "{}\\ d{}+{}\\ d{}=0",
            paren(m),
            name(x),
            paren(nn),
            name(dep)
        )
    };
    if !zero_everywhere(&gap(&m, &nn)) {
        // An integrating factor μ(x) or μ(y).
        let g = gap(&m, &nn);
        let px = nice(&div(g.clone(), nn.clone()));
        let py = nice(&div(neg(g), m.clone()));
        // The simplifier may not cancel y out of (M_y − N_x)/N; when its
        // values don't change with y, it is a function of x alone.
        let px = if !free_of_dep(&px, dep) && depends_only_on(&px, x, dep) {
            let one = nice(&px.subs_var(dep, &n(1)));
            simple_rate(&one, x).unwrap_or(one)
        } else {
            px
        };
        let mu = if !px.is_zero() && free_of_dep(&px, dep) {
            let i = antiderivative(&px, x, &mut Steps::quiet())?;
            (nice(&tidy_exp(&exp(log_abs_dropped(&i)), true)), x)
        } else if !py.is_zero() && !py.has(x) {
            let i = antiderivative(&py, dep, &mut Steps::quiet())?;
            (nice(&tidy_exp(&exp(log_abs_dropped(&i)), true)), dep)
        } else {
            return None;
        };
        st.push(
            format!(
                "Write it as $M\\ d{}+N\\ d{}=0$. It isn't exact, but multiplying by $\\mu\\left({}\\right)={}$ makes it so",
                name(x),
                name(dep),
                name(mu.1),
                latex(&mu.0)
            ),
            form(&m, &nn),
        );
        m = nice(&mul2(mu.0.clone(), m));
        nn = nice(&mul2(mu.0, nn));
        if !zero_everywhere(&gap(&m, &nn)) {
            return None;
        }
        st.push(
            "Multiplied through, the cross derivatives now match",
            format!("{},\\quad {}", form(&m, &nn), dyx(&m, &nn)),
        );
    } else {
        if free_of_dep(&m, dep) && nn.is_one() {
            return None;
        }
        st.push(
            format!(
                "Write it as $M\\ d{}+N\\ d{}=0$. The cross derivatives match, so it is exact",
                name(x),
                name(dep)
            ),
            format!("{},\\quad {}", form(&m, &nn), dyx(&m, &nn)),
        );
    }
    let psi_x = integrate(
        &m,
        x,
        Some(format!(
            "Find $\\psi$ with $\\psi_{{{}}}=M$: integrate $M$ with respect to ${}$",
            name(x),
            name(x)
        )),
        st,
    )?;
    let h_prime = nice(&expand(&sub(nn.clone(), derivative(&psi_x, dep))));
    if h_prime.has(x) && !zero_everywhere(&derivative(&h_prime, x)) {
        return None;
    }
    let h = if h_prime.is_zero() {
        n(0)
    } else {
        integrate(
            &h_prime,
            dep,
            Some(format!(
                "Add $h\\left({}\\right)$ so that $\\psi_{{{}}}=N$, which needs $h'={}$",
                name(dep),
                name(dep),
                latex(&h_prime)
            )),
            st,
        )?
    };
    let psi = nice(&add2(psi_x, h));
    let c = ctx.constant();
    st.push(
        "The solution is $\\psi = C$".replace('C', &name(&c)),
        eq_latex(&psi, &var(&c)),
    );
    Some(explicit(psi, var(&c), dep, &[c], st).unwrap_or_else(|(l, r)| Sol::Implicit(l, r)))
}

/// y' = F(y/x): y = vx makes it separable.
pub(super) fn homogeneous(
    f: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if !f.has(x) || free_of_dep(f, dep) {
        return None;
    }
    // F(tx, ty) = F(x, y).
    for t in [2, 3] {
        let scaled = f
            .subs_var(x, &mul2(n(t), var("\u{3}x")))
            .subs_var(dep, &mul2(n(t), var("\u{3}y")))
            .subs_var("\u{3}x", &var(x))
            .subs_var("\u{3}y", &var(dep));
        if !zero_everywhere(&sub(scaled, f.clone())) {
            return None;
        }
    }
    let v = if dep == "v" { "w" } else { "v" };
    let vv = var(v);
    let fv = nice(
        &f.subs_var(dep, &mul2(vv.clone(), var(x)))
            .subs_var(x, &n(1)),
    );
    let fv = if fv.has(x) { return None } else { fv };
    st.push(
        format!(
            "The right side only depends on ${}/{}$, so substitute ${}={}{}$, with ${}'={}+{}{}'$",
            name(dep),
            name(x),
            name(dep),
            name(v),
            name(x),
            name(dep),
            name(v),
            name(x),
            name(v)
        ),
        eq_latex(&add2(vv.clone(), mul2(var(x), var(&dname(v, 1)))), &fv),
    );
    let g = nice(&sub(fv, vv.clone()));
    if g.is_zero() {
        return None;
    }
    let left = nice(&div(n(1), g));
    st.push(
        "Separate the variables",
        format!(
            "{}\\ d{}=\\frac{{1}}{{{}}}\\ d{}",
            paren(&left),
            name(v),
            name(x),
            name(x)
        ),
    );
    let gl = integrate(&left, v, Some("Integrate the left side".into()), st)?;
    let hr = func(Func::Ln, func(Func::Abs, var(x)));
    let c = ctx.constant();
    let rhs = add2(hr, var(&c));
    st.push(
        "Integrate the right side and put them together",
        eq_latex(&gl, &rhs),
    );
    let ratio = div(var(dep), var(x));
    let l = nice(&gl.subs_var(v, &ratio));
    st.push(
        format!("Put ${}={}/{}$ back", name(v), name(dep), name(x)),
        eq_latex(&l, &rhs),
    );
    Some(explicit(l, rhs, dep, &[c], st).unwrap_or_else(|(l, r)| Sol::Implicit(l, r)))
}

/// y′ = F((a₁x + b₁y + c₁)/(a₂x + b₂y + c₂)) with the lines crossing at
/// (h, k): x = X + h, y = Y + k makes it homogeneous in X and Y.
pub(super) fn shifted_homogeneous(
    f: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let (top, bottom) = num_den(f);
    let line = |s: &Sym| -> Option<(Sym, Sym, Sym)> {
        let cx = poly::coeffs(s, x)?;
        if cx.len() != 2 || !cx[1].is_constant() {
            return None;
        }
        let cy = poly::coeffs(&cx[0], dep)?;
        if cy.len() != 2 || !cy.iter().all(Sym::is_constant) {
            return None;
        }
        Some((cx[1].clone(), cy[1].clone(), cy[0].clone()))
    };
    let (a1, b1, c1) = line(&expand(&top))?;
    let (a2, b2, c2) = line(&expand(&bottom))?;
    if c1.is_zero() && c2.is_zero() {
        return None;
    }
    let det = nice(&sub(
        mul2(a1.clone(), b2.clone()),
        mul2(a2.clone(), b1.clone()),
    ));
    if det.is_zero() {
        return None;
    }
    // a₁h + b₁k + c₁ = 0 and a₂h + b₂k + c₂ = 0.
    let h = nice(&div(
        sub(mul2(b1.clone(), c2.clone()), mul2(b2.clone(), c1.clone())),
        det.clone(),
    ));
    let k = nice(&div(
        sub(mul2(a2.clone(), c1.clone()), mul2(a1.clone(), c2.clone())),
        det,
    ));
    let shifted = nice(
        &f.subs_var(x, &add2(var(x), h.clone()))
            .subs_var(dep, &add2(var(dep), k.clone())),
    );
    st.push(
        format!(
            "The lines on top and bottom cross at $\\left({},{}\\right)$: shift there with ${}={}+{}$, ${}={}+{}$, which leaves only $\\frac{{d{}}}{{d{}}}$ in the new letters",
            latex(&h),
            latex(&k),
            name(x),
            name(x),
            latex(&h),
            name(dep),
            name(dep),
            latex(&k),
            name(dep),
            name(x),
        ),
        eq_latex(&var(&dname(dep, 1)), &shifted),
    );
    let sol = homogeneous(&shifted, dep, x, ctx, st)?;
    let back_x = sub(var(x), h.clone());
    let back_y = sub(var(dep), k.clone());
    let sol = match sol {
        Sol::Explicit(fs) => Sol::Explicit(
            fs.iter()
                .map(|g| nice(&add2(g.subs_var(x, &back_x), k.clone())))
                .collect(),
        ),
        Sol::Implicit(l, r) => {
            let at = |s: &Sym| {
                nice(
                    &s.subs_var(dep, &var("\u{3}y"))
                        .subs_var(x, &back_x)
                        .subs_var("\u{3}y", &back_y),
                )
            };
            Sol::Implicit(at(&l), at(&r))
        }
    };
    st.push(
        format!("Shift back to ${}$ and ${}$", name(x), name(dep)),
        match &sol {
            Sol::Explicit(fs) => fs
                .iter()
                .map(|g| eq_latex(&var(dep), g))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
            Sol::Implicit(l, r) => eq_latex(l, r),
        },
    );
    Some(sol)
}

/// top/bottom with a factor of the bottom, polynomial in `t` with
/// constant coefficients, dividing the top exactly (coefficients of the top
/// may hold other letters): the quotient.
pub(super) fn cancel_in(s: &Sym, t: &str) -> Option<Sym> {
    let (top, bottom) = num_den(s);
    let rest: Vec<Sym> = bottom.factors().into_iter().filter(|f| !f.has(t)).collect();
    let b = nice(&div(bottom.clone(), mul(rest.clone())));
    let cb = poly::coeffs(&expand(&b), t)?;
    if cb.len() < 2 || !cb.iter().all(Sym::is_constant) {
        return None;
    }
    let mut ct = poly::coeffs(&expand(&top), t)?;
    if ct.len() < cb.len() {
        return None;
    }
    let lead = cb.last()?.clone();
    let mut q = vec![n(0); ct.len() - cb.len() + 1];
    for i in (0..q.len()).rev() {
        let c = nice(&div(ct[i + cb.len() - 1].clone(), lead.clone()));
        for (j, bj) in cb.iter().enumerate() {
            ct[i + j] = nice(&sub(ct[i + j].clone(), mul2(c.clone(), bj.clone())));
        }
        q[i] = c;
    }
    if !ct.iter().all(|c| zero_everywhere(&expand(c))) {
        return None;
    }
    Some(nice(&div(poly::build(&q, t), mul(rest))))
}

/// y′ = F(x, y) where u = g(y) (tan y, arctan y, e^{−y}, e^{y}, sin y,
/// ln y) turns it into a linear or Bernoulli equation in u, as when
/// g′(y) multiplies dy.
pub(super) fn substituted(
    f: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if !f.has(x) || free_of_dep(f, dep) {
        return None;
    }
    let u = if dep == "u" { "w" } else { "u" };
    let yv = var(dep);
    let uv = var(u);
    let has_fn = |want: &dyn Fn(&Sym) -> bool| {
        let mut found = false;
        crate::symbolic::trigint::walk(f, &mut |t| found |= want(t));
        found
    };
    let reads_y = |a: &Sym| a.has(dep);
    let trig = has_fn(
        &|t| matches!(t, Sym::Fn(Func::Tan | Func::Sec | Func::Cos | Func::Sin | Func::Cot, a) if reads_y(a)),
    );
    let atan = has_fn(&|t| matches!(t, Sym::Fn(Func::Atan, a) if reads_y(a)));
    let expy = has_fn(&|t| matches!(t, Sym::Pow(b, e) if **b == var("e") && reads_y(e)));
    let logy = has_fn(&|t| matches!(t, Sym::Fn(Func::Ln, a) if reads_y(a)));
    // (g(y), y in terms of u)
    let mut candidates: Vec<(Sym, Sym)> = Vec::new();
    if trig {
        candidates.push((func(Func::Tan, yv.clone()), func(Func::Atan, uv.clone())));
        candidates.push((func(Func::Sin, yv.clone()), func(Func::Asin, uv.clone())));
    }
    if atan {
        candidates.push((func(Func::Atan, yv.clone()), func(Func::Tan, uv.clone())));
    }
    if expy {
        candidates.push((exp(neg(yv.clone())), neg(func(Func::Ln, uv.clone()))));
        candidates.push((exp(yv.clone()), func(Func::Ln, uv.clone())));
    }
    if logy {
        candidates.push((func(Func::Ln, yv.clone()), exp(uv.clone())));
    }
    for (g, inv) in candidates {
        let r = crate::symbolic::tidy::final_form(
            &nice(&mul2(derivative(&g, dep), f.clone())),
            &mut Steps::quiet(),
        );
        // g(y) itself becomes u before the rest of y is written in u, so
        // arctan(tan u) never appears.
        let direct = crate::symbolic::tidy::map(&r, &|t| (*t == g).then(|| uv.clone()));
        let undo = |t: &Sym| -> Option<Sym> {
            match t {
                Sym::Fn(Func::Atan, a) => match &**a {
                    Sym::Fn(Func::Tan, b) if **b == uv => Some(uv.clone()),
                    _ => None,
                },
                Sym::Fn(Func::Tan, a) => match &**a {
                    Sym::Fn(Func::Atan, b) if **b == uv => Some(uv.clone()),
                    _ => None,
                },
                Sym::Fn(Func::Sin, a) => match &**a {
                    Sym::Fn(Func::Asin, b) if **b == uv => Some(uv.clone()),
                    _ => None,
                },
                _ => None,
            }
        };
        let put = crate::symbolic::tidy::map(&nice(&direct.subs_var(dep, &inv)), &undo);
        // tan u (or e^u) as one letter while common factors cancel:
        // (1 + tan²u) on top and bottom.
        let hold = "\u{3}T";
        let frozen = crate::symbolic::tidy::map(&put, &|t| (*t == inv).then(|| var(hold)));
        let cancelled = cancel_in(&nice(&frozen), hold).unwrap_or_else(|| {
            crate::symbolic::tidy::final_form(&nice(&frozen), &mut Steps::quiet())
        });
        let in_u = nice(&crate::symbolic::tidy::final_form(
            &nice(&cancelled.subs_var(hold, &inv)),
            &mut Steps::quiet(),
        ));
        if in_u.has(dep) || !in_u.has(u) {
            continue;
        }
        let linear = linear_in(&in_u, u).is_some();
        let bern = !linear && {
            let ps = powers_of(&in_u, u);
            ps.is_some_and(|ps| {
                ps.len() <= 2 && ps.iter().any(|(k, _)| *k != Q::ONE && *k != Q::ZERO)
            })
        };
        if !linear && !bern {
            continue;
        }
        let mark = st.mark();
        st.push(
            format!(
                "Substitute ${}={}$, so ${}'={}{}'$",
                name(u),
                latex(&g),
                name(u),
                paren(&nice(&derivative(&g, dep))),
                name(dep)
            ),
            eq_latex(&var(&dname(u, 1)), &in_u),
        );
        let made = ctx.made.len();
        let solved = if linear {
            linear_first(&in_u, u, x, ctx, st)
        } else {
            bernoulli(&in_u, u, x, ctx, st)
        };
        let Some(Sol::Explicit(us)) = solved else {
            ctx.made.truncate(made);
            st.undo(mark);
            continue;
        };
        let ys: Vec<Sym> = us.iter().map(|w| nice(&inv.subs_var(u, w))).collect();
        st.push(
            format!(
                "Put ${}={}$ back and solve for ${}$",
                name(u),
                latex(&g),
                name(dep)
            ),
            ys.iter()
                .map(|y| eq_latex(&yv, y))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
        return Some(Sol::Explicit(ys));
    }
    None
}

/// y′ = F(ax + by + c): with v = ax + by + c, v′ = a + bF(v), which
/// separates.
pub(super) fn linear_combination(
    f: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if !f.has(x) || free_of_dep(f, dep) {
        return None;
    }
    // A sum inside f that is linear in both x and y.
    let mut found: Option<(Sym, Sym, Sym, Sym)> = None;
    crate::symbolic::trigint::walk(f, &mut |t| {
        if found.is_some() || !matches!(t, Sym::Add(_)) || !t.has(x) || !t.has(dep) {
            return;
        }
        let Some(cx) = poly::coeffs(t, x) else { return };
        let Some(cy) = poly::coeffs(&cx[0], dep) else {
            return;
        };
        if cx.len() != 2 || cy.len() != 2 || !cx[1].is_constant() || !cy[1].is_constant() {
            return;
        }
        if !cy[0].is_constant() {
            return;
        }
        found = Some((t.clone(), nice(&cx[1]), nice(&cy[1]), nice(&cy[0])));
    });
    let v = if dep == "v" { "w" } else { "v" };
    let vv = var(v);
    // f in terms of v = ax + by + c, when x drops out.
    let in_v = |a: &Sym, b: &Sym, c: &Sym| -> Option<Sym> {
        let y_of = nice(&div(
            sub(sub(vv.clone(), mul2(a.clone(), var(x))), c.clone()),
            b.clone(),
        ));
        let fv = nice(&f.subs_var(dep, &y_of));
        (!fv.has(x) && !fv.has(dep)).then_some(fv)
    };
    // Multiplied out, (x + y)² hides its sum: try x + ky for small k.
    let found = found
        .filter(|(_, a, b, c)| in_v(a, b, c).is_some())
        .or_else(|| {
            [1, -1, 2, -2, 3, -3]
                .iter()
                .map(|k| (n(1), n(*k), n(0)))
                .chain([(n(1), frac(1, 2), n(0)), (n(1), frac(-1, 2), n(0))])
                .find(|(a, b, c)| in_v(a, b, c).is_some())
                .map(|(a, b, c)| {
                    (
                        nice(&add2(mul2(a.clone(), var(x)), mul2(b.clone(), var(dep)))),
                        a,
                        b,
                        c,
                    )
                })
        });
    let (l, a, b, c) = found?;
    let fv = in_v(&a, &b, &c)?;
    let vprime = nice(&add2(a.clone(), mul2(b.clone(), fv)));
    if vprime.is_zero() || !vprime.has(v) {
        return None;
    }
    st.push(
        format!(
            "The right side only depends on ${}$, so substitute ${}={}$: then ${}'={}+{}{}'$",
            latex(&l),
            name(v),
            latex(&l),
            name(v),
            latex(&a),
            paren(&b),
            name(dep)
        ),
        eq_latex(&var(&dname(v, 1)), &vprime),
    );
    let left = nice(&div(n(1), vprime));
    st.push(
        "Separate the variables",
        format!("{}\\ d{}=d{}", paren(&left), name(v), name(x)),
    );
    let gl = integrate(&left, v, Some("Integrate the left side".into()), st)?;
    let k = ctx.constant();
    let rhs = add2(var(x), var(&k));
    st.push(
        "Integrate the right side and put them together",
        eq_latex(&gl, &rhs),
    );
    let back = |s: &Sym| nice(&s.subs_var(v, &l));
    match explicit(
        gl.clone(),
        rhs.clone(),
        v,
        std::slice::from_ref(&k),
        &mut Steps::quiet(),
    ) {
        Ok(Sol::Explicit(vs)) => {
            let ys: Vec<Sym> = vs
                .iter()
                .map(|w| {
                    nice(&div(
                        sub(sub(w.clone(), mul2(a.clone(), var(x))), c.clone()),
                        b.clone(),
                    ))
                })
                .collect();
            st.push(
                format!(
                    "Solve for ${}$, then ${}$ from ${}={}$",
                    name(v),
                    name(dep),
                    name(v),
                    latex(&l)
                ),
                ys.iter()
                    .map(|y| eq_latex(&var(dep), y))
                    .collect::<Vec<_>>()
                    .join("\\quad\\text{or}\\quad "),
            );
            Some(Sol::Explicit(ys))
        }
        _ => {
            let lhs = back(&gl);
            st.push(
                format!("Put ${}={}$ back", name(v), latex(&l)),
                eq_latex(&lhs, &rhs),
            );
            Some(Sol::Implicit(lhs, rhs))
        }
    }
}

// ---- Higher order ------------------------------------------------------------------
