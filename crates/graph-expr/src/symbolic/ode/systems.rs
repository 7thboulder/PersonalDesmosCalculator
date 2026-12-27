//! Reduction of order, forced systems and systems of ODEs.

use super::*;

/// Renames the derivatives of `dep` by `shift`: y'' → p' for shift 1.
pub(super) fn rename_derivs(eq: &Sym, dep: &str, to: &str, shift: usize, order: usize) -> Sym {
    let mut out = eq.clone();
    for k in shift..=order {
        out = out.subs_var(&dname(dep, k), &var(&format!("\u{4}{}", k - shift)));
    }
    for k in 0..=order - shift {
        out = out.subs_var(&format!("\u{4}{k}"), &var(&dname(to, k)));
    }
    out
}

/// No y itself: p = y⁽ᵏ⁾ lowers the order.
pub(super) fn missing_dep(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let lowest = (0..=order).find(|&k| eq.has(&dname(dep, k)))?;
    if lowest == 0 || lowest == order {
        return None;
    }
    let p = if dep == "p" { "q" } else { "p" };
    let reduced = rename_derivs(eq, dep, p, lowest, order);
    let new_order = order - lowest;
    st.push(
        format!(
            "There's no ${}$ itself, so let ${}={}$. That lowers the order to {}",
            name(dep),
            name(p),
            name(&dname(dep, lowest)),
            new_order
        ),
        format!("{}=0", latex(&reduced)),
    );
    let sol = if new_order == 1 {
        first_order(&reduced, p, x, ctx, st)?
    } else {
        higher_order(&reduced, new_order, p, x, ctx, st)?
    };
    let Sol::Explicit(ps) = sol else { return None };
    let mut cur = ps.into_iter().next()?;
    st.push(
        format!(
            "So ${}={}$; integrate {} times to get ${}$",
            name(&dname(dep, lowest)),
            latex(&cur),
            lowest,
            name(dep)
        ),
        "",
    );
    for k in (0..lowest).rev() {
        let r = integrate(&cur, x, None, st)?;
        let c = ctx.constant();
        cur = nice(&add2(r, var(&c)));
        st.push("Integrate", eq_latex(&var(&dname(dep, k)), &cur));
    }
    Some(Sol::Explicit(vec![cur]))
}

/// No x, second order: p(y) = y' turns y'' into p dp/dy.
pub(super) fn missing_x(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if order != 2 || eq.has(x) || !eq.has(dep) {
        return None;
    }
    let p = if dep == "p" { "q" } else { "p" };
    let pv = var(p);
    let reduced = eq
        .subs_var(&dname(dep, 2), &mul2(pv.clone(), var(&dname(p, 1))))
        .subs_var(&dname(dep, 1), &pv);
    let reduced = nice(&reduced);
    st.push(
        format!(
            "There's no ${}$, so let ${}={}'$ as a function of ${}$: then ${}''={}\\frac{{d{}}}{{d{}}}$",
            name(x),
            name(p),
            name(dep),
            name(dep),
            name(dep),
            name(p),
            name(p),
            name(dep)
        ),
        format!("{}=0", latex(&reduced)),
    );
    let Sol::Explicit(ps) = first_order(&reduced, p, dep, ctx, st)? else {
        return None;
    };
    let pf = ps.into_iter().next()?;
    st.push(format!("Now solve ${}'={}$", name(dep), latex(&pf)), "");
    let next = sub(var(&dname(dep, 1)), pf);
    first_order(&next, dep, x, ctx, st)
}

// ---- Systems -----------------------------------------------------------------------

/// x' = ax + by, y' = cx + dy, by the eigenvalues of [[a, b], [c, d]].
/// x' = ax + by + p(t), y' = cx + dy + q(t) with constant a, b, c, d:
/// y = (x' − ax − p)/b turns it into
/// x'' − (a + d)x' + (ad − bc)x = p' − dp + bq, solved as a second order
/// equation, then y comes from x.
pub(super) fn forced_system(
    f: &Sym,
    g: &Sym,
    start: Option<&(Sym, Sym)>,
    st: &mut Steps,
) -> Option<(String, Option<String>)> {
    // e = αx + βy + r(t).
    let split = |e: &Sym| -> Option<(Sym, Sym, Sym)> {
        let e = expand(e);
        let alpha = nice(&derivative(&e, "x"));
        let beta = nice(&derivative(&e, "y"));
        let r = nice(&e.subs_var("x", &n(0)).subs_var("y", &n(0)));
        let constant = |k: &Sym| !k.has("x") && !k.has("y") && !k.has("t");
        (constant(&alpha) && constant(&beta) && !r.has("x") && !r.has("y"))
            .then_some((alpha, beta, r))
    };
    let (a, b, p) = split(f)?;
    let (c, d, q) = split(g)?;
    if p.is_zero() && q.is_zero() {
        return None;
    }
    // Eliminate the unknown whose partner appears: x needs b ≠ 0.
    let swap = b.is_zero();
    let (a, b, c, d, p, q) = if swap {
        (d, c, b, a, q, p)
    } else {
        (a, b, c, d, p, q)
    };
    if b.is_zero() {
        return None;
    }
    let (u, w) = if swap { ("y", "x") } else { ("x", "y") };
    let tv = var("t");
    let rhs = nice(&add(vec![
        derivative(&p, "t"),
        neg(mul2(d.clone(), p.clone())),
        mul2(b.clone(), q.clone()),
    ]));
    let tr = nice(&add2(a.clone(), d.clone()));
    let det = nice(&sub(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())));
    let w_of_u = nice(&div(
        sub(
            sub(var(&format!("{u}'")), mul2(a.clone(), var(u))),
            p.clone(),
        ),
        b.clone(),
    ));
    st.push(
        format!(
            "There is a forcing term, so eliminate ${w}$: the first equation gives ${w}={}$; put that into the second",
            latex(&w_of_u)
        ),
        format!(
            "{}={}",
            latex(&add(vec![
                var(&format!("{u}''")),
                neg(mul2(tr.clone(), var(&format!("{u}'")))),
                mul2(det.clone(), var(u)),
            ])),
            latex(&rhs)
        ),
    );
    // Solved as y(x): y stands for u, x for t.
    let eq = add(vec![
        var("y''"),
        neg(mul2(tr, var("y'"))),
        mul2(det, var("y")),
        neg(rhs.subs_var("t", &var("x"))),
    ]);
    let cond = start.map(|(x0, y0)| {
        let (u0, w0) = if swap {
            (y0.clone(), x0.clone())
        } else {
            (x0.clone(), y0.clone())
        };
        let du0 = nice(&add(vec![
            mul2(a.clone(), u0.clone()),
            mul2(b.clone(), w0),
            p.subs_var("t", &n(0)),
        ]));
        Conditions {
            x0: n(0),
            values: vec![u0, du0],
            points: Vec::new(),
        }
    });
    if let Some(cond) = &cond {
        st.push(
            format!("At $t=0$: ${u}(0)$ is given, and the first equation gives ${u}'(0)$"),
            format!(
                "{u}(0)={},\\ {u}'(0)={}",
                latex(&cond.values[0]),
                latex(&cond.values[1])
            ),
        );
    }
    let mut inner = Steps::new();
    let (_, answer) = solve_ode(&eq, 2, cond.as_ref(), &mut inner).ok()?;
    let rename = |l: &str| {
        crate::symbolic::feed::map_letters(l, &|ch| match ch {
            'y' => Some(u.to_owned()),
            'x' => Some("t".to_owned()),
            _ => None,
        })
    };
    let rename_note = |s: &str| {
        s.split('$')
            .enumerate()
            .map(|(i, part)| {
                if i % 2 == 1 {
                    rename(part)
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("$")
    };
    for step in inner.into_steps() {
        st.push(rename_note(&step.note), rename(&step.latex));
    }
    let body = answer?;
    let body = body.strip_prefix("y=")?;
    let Ok(crate::ast::Statement::Expr(e)) = crate::parse(body) else {
        return None;
    };
    let us = to_sym_plain(&e)?.subs_var("x", &tv);
    let ws = nice(&div(
        sub(
            sub(derivative(&us, "t"), mul2(a.clone(), us.clone())),
            p.clone(),
        ),
        b.clone(),
    ));
    let ws = crate::symbolic::tidy::final_form(&ws, &mut Steps::quiet());
    st.push(
        format!("Then ${w}={}$", latex(&w_of_u)),
        format!("{w}={}", latex(&ws)),
    );
    let (xs, ys) = if swap { (ws, us) } else { (us, ws) };
    // Check both equations.
    for (lhs, rhs) in [(derivative(&xs, "t"), f), (derivative(&ys, "t"), g)] {
        let r = sub(
            lhs,
            rhs.subs_var("x", &var("\u{5}"))
                .subs_var("y", &ys)
                .subs_var("\u{5}", &xs),
        );
        if !zero_everywhere(&nice(&expand(&r))) {
            return None;
        }
    }
    let pair = format!("\\left({},{}\\right)", latex(&xs), latex(&ys));
    st.push("So", format!("\\left(x,y\\right)={pair}"));
    Some((format!("\\left(x,y\\right)={pair}"), Some(pair)))
}

pub(super) fn to_sym_plain(e: &crate::ast::Expr) -> Option<Sym> {
    crate::symbolic::convert::to_sym(e, &crate::symbolic::convert::Defs::from_rows(&[])).ok()
}

pub fn solve_system(
    f: &Sym,
    g: &Sym,
    start: Option<(Sym, Sym)>,
    st: &mut Steps,
) -> Result<(String, Option<String>), String> {
    let fail = || {
        "Solve only solves systems that are linear with constant coefficients, like x' = x - y, y' = x + y".to_owned()
    };
    let lin = |e: &Sym| -> Option<(Sym, Sym)> {
        let cx = poly::coeffs(e, "x")?;
        if cx.len() > 2 {
            return None;
        }
        let rest = cx[0].clone();
        let cy = poly::coeffs(&rest, "y")?;
        if cy.len() > 2 || !cy[0].is_zero() {
            return None;
        }
        let a = cx.get(1).cloned().unwrap_or(n(0));
        let b = cy.get(1).cloned().unwrap_or(n(0));
        if a.has("x") || a.has("y") || a.has("t") || b.has("x") || b.has("y") || b.has("t") {
            return None;
        }
        Some((nice(&a), nice(&b)))
    };
    let (Some((a, b)), Some((c, d))) = (lin(f), lin(g)) else {
        // With a forcing term in t: eliminate y and solve one second
        // order equation for x.
        let mark = st.mark();
        if let Some(done) = forced_system(f, g, start.as_ref(), st) {
            return Ok(done);
        }
        st.undo(mark);
        return Err(fail());
    };
    let t = var("t");
    st.push(
        "This is a linear system with constant coefficients: find the eigenvalues of its matrix",
        format!(
            "\\left(x',y'\\right)=\\left({},{}\\right)",
            latex(&add2(mul2(a.clone(), var("x")), mul2(b.clone(), var("y")))),
            latex(&add2(mul2(c.clone(), var("x")), mul2(d.clone(), var("y"))))
        ),
    );
    let tr = nice(&add2(a.clone(), d.clone()));
    let det = nice(&sub(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())));
    let lv = var("lambda");
    let char_poly = add(vec![
        powi(lv.clone(), 2),
        neg(mul2(tr.clone(), lv)),
        det.clone(),
    ]);
    st.push(
        "The characteristic equation is $\\lambda^2-(a+d)\\lambda+(ad-bc)=0$",
        format!("{}=0", latex(&char_poly)),
    );
    let roots = quadratic_roots(&n(1), &neg(tr), &det, 1);
    st.push("Its roots are", roots_latex("\\lambda", &roots));
    let c1 = var("C_1");
    let c2 = var("C_2");
    // An eigenvector for λ: (b, λ - a), or (λ - d, c).
    let vector = |l: &Sym| -> (Sym, Sym) {
        if !b.is_zero() {
            (b.clone(), nice(&sub(l.clone(), a.clone())))
        } else if !c.is_zero() {
            (nice(&sub(l.clone(), d.clone())), c.clone())
        } else if same(l, &a) {
            (n(1), n(0))
        } else {
            (n(0), n(1))
        }
    };
    let vl = |v: &(Sym, Sym)| format!("\\left({},{}\\right)", latex(&v.0), latex(&v.1));
    let (xs, ys) = match roots.as_slice() {
        [Root::Real(l1, 1), Root::Real(l2, 1)] => {
            let (v1, v2) = (vector(l1), vector(l2));
            let (v1, v2) = if b.is_zero() && c.is_zero() {
                (
                    if same(l1, &a) {
                        (n(1), n(0))
                    } else {
                        (n(0), n(1))
                    },
                    if same(l2, &a) {
                        (n(1), n(0))
                    } else {
                        (n(0), n(1))
                    },
                )
            } else {
                (v1, v2)
            };
            st.push(
                "Each eigenvalue $\\lambda$ has an eigenvector $v$, and $e^{\\lambda t}v$ is a solution",
                format!("\\lambda={}:\\ v={},\\quad \\lambda={}:\\ v={}", latex(l1), vl(&v1), latex(l2), vl(&v2)),
            );
            let e1 = exp(mul2(l1.clone(), t.clone()));
            let e2 = exp(mul2(l2.clone(), t.clone()));
            (
                add2(
                    mul(vec![c1.clone(), v1.0, e1.clone()]),
                    mul(vec![c2.clone(), v2.0, e2.clone()]),
                ),
                add2(
                    mul(vec![c1.clone(), v1.1, e1]),
                    mul(vec![c2.clone(), v2.1, e2]),
                ),
            )
        }
        [Root::Real(l, 2)] => {
            let e = exp(mul2(l.clone(), t.clone()));
            if b.is_zero() && c.is_zero() {
                st.push(
                    "The matrix is a multiple of the identity, so each part grows on its own",
                    "",
                );
                (mul2(c1.clone(), e.clone()), mul2(c2.clone(), e))
            } else {
                let v = vector(l);
                // (A - λI) w = v.
                let w = if !b.is_zero() {
                    (n(0), n(1))
                } else {
                    (n(1), n(0))
                };
                let scale = if !b.is_zero() { b.clone() } else { c.clone() };
                let w = (div(w.0, scale.clone()), div(w.1, scale));
                let v = (v.0, v.1);
                let (w0, w1) = (nice(&w.0), nice(&w.1));
                st.push(
                    "The eigenvalue is repeated: with eigenvector $v$ and $w$ solving $(A-\\lambda I)w=v$, the solutions are $e^{\\lambda t}v$ and $e^{\\lambda t}(tv+w)$",
                    format!("v={},\\ w={}", vl(&v), vl(&(w0.clone(), w1.clone()))),
                );
                (
                    mul2(
                        e.clone(),
                        add2(
                            mul2(c1.clone(), v.0.clone()),
                            mul2(c2.clone(), add2(mul2(t.clone(), v.0), w0)),
                        ),
                    ),
                    mul2(
                        e,
                        add2(
                            mul2(c1.clone(), v.1.clone()),
                            mul2(c2.clone(), add2(mul2(t.clone(), v.1), w1)),
                        ),
                    ),
                )
            }
        }
        [Root::Complex(al, be, 1)] => {
            // v = (b, α - a + βi) = p + qi.
            let (p, q) = if !b.is_zero() {
                (
                    (b.clone(), nice(&sub(al.clone(), a.clone()))),
                    (n(0), be.clone()),
                )
            } else {
                (
                    (nice(&sub(al.clone(), d.clone())), c.clone()),
                    (be.clone(), n(0)),
                )
            };
            st.push(
                "The eigenvalues are complex, $\\alpha\\pm\\beta i$, with eigenvector $p+qi$; the real solutions are $e^{\\alpha t}(p\\cos\\beta t-q\\sin\\beta t)$ and $e^{\\alpha t}(p\\sin\\beta t+q\\cos\\beta t)$",
                format!("p={},\\ q={}", vl(&p), vl(&q)),
            );
            let e = exp(mul2(al.clone(), t.clone()));
            let co = func(Func::Cos, mul2(be.clone(), t.clone()));
            let si = func(Func::Sin, mul2(be.clone(), t.clone()));
            let part = |pk: &Sym, qk: &Sym| {
                mul2(
                    e.clone(),
                    add2(
                        mul2(
                            c1.clone(),
                            sub(mul2(pk.clone(), co.clone()), mul2(qk.clone(), si.clone())),
                        ),
                        mul2(
                            c2.clone(),
                            add2(mul2(pk.clone(), si.clone()), mul2(qk.clone(), co.clone())),
                        ),
                    ),
                )
            };
            (part(&p.0, &q.0), part(&p.1, &q.1))
        }
        _ => return Err(fail()),
    };
    let (mut xs, mut ys) = (nice(&expand(&xs)), nice(&expand(&ys)));
    // Check: x' = f(x, y), y' = g(x, y).
    for (lhs, rhs) in [(derivative(&xs, "t"), f), (derivative(&ys, "t"), g)] {
        let r = sub(
            lhs,
            rhs.subs_var("x", &var("\u{5}"))
                .subs_var("y", &ys)
                .subs_var("\u{5}", &xs),
        );
        if !zero_everywhere(&r) {
            return Err(fail());
        }
    }
    let pair = |xs: &Sym, ys: &Sym| format!("\\left({},{}\\right)", latex(xs), latex(ys));
    st.push(
        "So the general solution is, for any constants $C_1$, $C_2$",
        format!("\\left(x,y\\right)={}", pair(&xs, &ys)),
    );
    if let Some((x0, y0)) = start {
        let at0 = |s: &Sym| nice(&s.subs_var("t", &n(0)));
        let (ex, ey) = (at0(&xs), at0(&ys));
        st.push(
            "Start at the initial point when $t=0$",
            format!(
                "{}={},\\ {}={}",
                latex(&ex),
                latex(&x0),
                latex(&ey),
                latex(&y0)
            ),
        );
        let row = |e: &Sym, v: &Sym| {
            vec![
                nice(&derivative(e, "C_1")),
                nice(&derivative(e, "C_2")),
                nice(v),
            ]
        };
        if let Some(vals) = solve_linear_sym(vec![row(&ex, &x0), row(&ey, &y0)], 2) {
            st.push(
                "So",
                format!("C_{{1}}={},\\ C_{{2}}={}", latex(&vals[0]), latex(&vals[1])),
            );
            let put = |s: &Sym| {
                nice(&expand(
                    &s.subs_var("C_1", &vals[0]).subs_var("C_2", &vals[1]),
                ))
            };
            xs = put(&xs);
            ys = put(&ys);
            st.push(
                format!(
                    "The trajectory from $\\left({},{}\\right)$ is",
                    latex(&x0),
                    latex(&y0)
                ),
                pair(&xs, &ys),
            );
        }
    }
    let shown = pair(&xs, &ys);
    Ok((format!("\\left(x,y\\right)={shown}"), Some(shown)))
}
