//! First-order methods: direct integration, linear, separable and Bernoulli.

use super::*;

/// Tries one method, keeping its working only when it finds a solution.
pub(super) fn attempt(st: &mut Steps, f: impl FnOnce(&mut Steps) -> Option<Sol>) -> Option<Sol> {
    let mark = st.mark();
    let r = f(st);
    if r.is_none() {
        st.undo(mark);
    }
    r
}

pub(super) fn first_order(
    eq: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let yp = dname(dep, 1);
    let c = poly::coeffs(eq, &yp);
    let (f, mn) = match c.as_deref() {
        Some([c0, c1]) if !c1.has(&yp) && !c1.is_zero() => (
            nice(&div(neg(c0.clone()), c1.clone())),
            Some((c0.clone(), c1.clone())),
        ),
        _ => match solve::solve(eq.clone(), n(0), &yp, &mut Steps::quiet(), 0) {
            Outcome::Roots(rs) if rs.len() == 1 && !rs[0].has(&yp) => {
                // y − xy′ = √(y⁴ + x⁴y′²) has one root for y′ but is
                // Clairaut's equation in 1/x and 1/y, with a singular
                // solution too.
                if c.is_none() {
                    if let Some(sol) = attempt(st, |st| clairaut(eq, dep, x, ctx, st)) {
                        return Some(sol);
                    }
                }
                (nice(&rs[0]), None)
            }
            Outcome::Roots(rs)
                if rs.len() == 2 && rs.iter().all(|r| !r.has(&yp) && !r.has("i")) =>
            {
                if let Some(sol) = attempt(st, |st| clairaut(eq, dep, x, ctx, st)) {
                    return Some(sol);
                }
                return attempt(st, |st| branches(&rs, dep, x, ctx, st));
            }
            _ => return attempt(st, |st| clairaut(eq, dep, x, ctx, st)),
        },
    };
    let ypv = var(&yp);
    let shown = eq_latex(&ypv, &f);
    if !same(eq, &sub(ypv.clone(), f.clone())) {
        st.push(format!("Solve for ${}$", name(&yp)), shown.clone());
    }
    let check = |sol: &Sol| match sol {
        Sol::Explicit(fs) => fs.iter().all(|g| verify(eq, dep, x, 1, g)),
        Sol::Implicit(l, r) => verify_implicit(&sub(l.clone(), r.clone()), &f, dep, x),
    };
    let made = ctx.made.len();
    let mut tries: Vec<Box<dyn FnMut(&mut Steps, &mut Ctx) -> Option<Sol>>> = vec![
        Box::new(|st, ctx| direct(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| linear_first(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| separable(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| bernoulli(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| {
            let (m, nn) = mn.clone().unwrap_or((neg(f.clone()), n(1)));
            exact(&m, &nn, dep, x, ctx, st)
        }),
        Box::new(|st, ctx| homogeneous(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| shifted_homogeneous(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| linear_combination(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| substituted(&f, dep, x, ctx, st)),
        Box::new(|st, ctx| {
            // y' = −P/Q as P dx + Q dy = 0, for an integrating factor of
            // the original pair.
            let (top, bottom) = num_den(&neg(f.clone()));
            if bottom.is_one() {
                return None;
            }
            exact(&top, &bottom, dep, x, ctx, st)
        }),
    ];
    for t in tries.iter_mut() {
        if out_of_time() {
            return None;
        }
        ctx.made.truncate(made);
        if let Some(sol) = attempt(st, |st| t(st, ctx).filter(check)) {
            return Some(sol);
        }
    }
    ctx.made.truncate(made);
    None
}

/// y' = f(x): integrate both sides.
pub(super) fn direct(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    if !free_of_dep(f, dep) {
        return None;
    }
    let r = integrate(
        f,
        x,
        Some(format!(
            "The right side has no ${}$, so integrate both sides",
            name(dep)
        )),
        st,
    )?;
    let c = ctx.constant();
    let y = add2(r, var(&c));
    Some(Sol::Explicit(vec![y]))
}

/// The coefficients P, Q when f = P·y + Q with P, Q free of y.
pub(super) fn linear_in(f: &Sym, dep: &str) -> Option<(Sym, Sym)> {
    let c = poly::coeffs(f, dep)?;
    if c.len() != 2 || c.iter().any(|k| !free_of_dep(k, dep)) {
        return None;
    }
    Some((c[1].clone(), c[0].clone()))
}

/// y' + P y = Q, by the integrating factor e^(∫P dx).
pub(super) fn linear_first(
    f: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let (a, q) = linear_in(f, dep)?;
    let p = nice(&neg(a));
    let yv = var(dep);
    st.push(
        format!(
            "This is linear in ${}$: write it as ${}+P\\left({}\\right){}=Q\\left({}\\right)$",
            name(dep),
            name(&dname(dep, 1)),
            name(x),
            name(dep),
            name(x)
        ),
        format!(
            "{}{}={}",
            name(&dname(dep, 1)),
            signed(&mul2(p.clone(), yv.clone())),
            latex(&q)
        ),
    );
    let int_p = nice(&antiderivative(&p, x, &mut Steps::quiet())?);
    let mu = nice(&tidy_exp(&exp(log_abs_dropped(&int_p)), true));
    let shown_mu = if exp(int_p.clone()) == mu {
        latex(&mu)
    } else {
        format!("e^{{{}}}={}", latex(&int_p), latex(&mu))
    };
    st.push(
        format!(
            "The integrating factor is $\\mu=e^{{\\int P\\ d{}}}$ (any one will do, so absolute values can go)",
            name(x)
        ),
        format!("\\mu={shown_mu}"),
    );
    let rhs = nice(&mul2(mu.clone(), q.clone()));
    st.push(
        format!(
            "Multiply both sides by $\\mu$: the left side is then the derivative of $\\mu {}$",
            name(dep)
        ),
        format!(
            "\\frac{{d}}{{d{}}}\\left[{}\\right]={}",
            name(x),
            latex(&mul2(mu.clone(), yv.clone())),
            latex(&rhs)
        ),
    );
    let r = if rhs.is_zero() {
        n(0)
    } else {
        integrate(&rhs, x, Some("Integrate both sides".into()), st)?
    };
    let c = ctx.constant();
    let total = add2(r, var(&c));
    st.push(
        "With the constant of integration",
        eq_latex(&mul2(mu.clone(), yv.clone()), &total),
    );
    let y = nice(&expand(&div(total, mu.clone())));
    let y = nice(&y);
    st.push(format!("Divide by ${}$", latex(&mu)), eq_latex(&yv, &y));
    Some(Sol::Explicit(vec![y]))
}

/// A product's factors, with e^(a + b) as e^a and e^b so they can be told
/// apart.
pub(super) fn split_exp(s: &Sym) -> Vec<Sym> {
    s.factors()
        .into_iter()
        .flat_map(|f| match &f {
            Sym::Pow(b, e) if **b == var("e") && matches!(**e, Sym::Add(_)) => {
                e.terms().into_iter().map(exp).collect()
            }
            _ => vec![f],
        })
        .collect()
}

/// f(x, y) as f(x)·g(y), when it splits.
pub(super) fn separate(f: &Sym, dep: &str, x: &str) -> Option<(Sym, Sym)> {
    let try_factors = |s: &Sym| -> Option<(Sym, Sym)> {
        let (mut fx, mut gy) = (Vec::new(), Vec::new());
        for k in split_exp(s) {
            match (k.has(x), !free_of_dep(&k, dep)) {
                (true, true) => return None,
                (_, true) => gy.push(k),
                _ => fx.push(k),
            }
        }
        Some((mul(fx), mul(gy)))
    };
    for form in [
        f.clone(),
        solve::common_factor(&expand(f)),
        together(f),
        solve::common_factor(&together(f)),
    ] {
        if let Some(p) = try_factors(&form) {
            return Some(p);
        }
    }
    // f(x, y) f(x₀, y₀) = f(x, y₀) f(x₀, y) for every x and y when it splits.
    for (x0, y0) in [(1, 1), (0, 0), (1, 0), (0, 1), (2, 1), (1, 2), (2, 3)] {
        let at = f.subs_var(x, &n(x0)).subs_var(dep, &n(y0));
        if zero_everywhere(&at) || !at.eval(&|_| Some(0.7)).is_finite() {
            continue;
        }
        let g = nice(&f.subs_var(x, &n(x0)));
        let h = nice(&div(f.subs_var(dep, &n(y0)), at));
        if zero_everywhere(&sub(mul2(g.clone(), h.clone()), f.clone())) {
            return Some((h, g));
        }
        break;
    }
    None
}

/// y' = f(x) g(y): ∫ dy/g(y) = ∫ f(x) dx.
pub(super) fn separable(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let (fx, gy) = separate(f, dep, x)?;
    if free_of_dep(&gy, dep) {
        return None;
    }
    let left = nice(&div(n(1), gy.clone()));
    let yv = var(dep);
    st.push(
        "Separate the variables: everything with $y$ on the left, everything with $x$ on the right"
            .replace("$y$", &format!("${}$", name(dep)))
            .replace("$x$", &format!("${}$", name(x))),
        format!(
            "{}\\ d{}={}\\ d{}",
            paren(&left),
            name(dep),
            paren(&fx),
            name(x)
        ),
    );
    let gl = integrate(&left, dep, Some("Integrate the left side".into()), st)?;
    let hr = integrate(&fx, x, Some("Integrate the right side".into()), st)?;
    let c = ctx.constant();
    let rhs = add2(hr, var(&c));
    st.push(
        "Put the sides together, with one constant for both",
        eq_latex(&gl, &rhs),
    );
    Some(explicit(gl, rhs, dep, &[c], st).unwrap_or_else(|(l, r)| Sol::Implicit(l, r))).inspect(
        |_s| {
            let _ = &yv;
        },
    )
}

/// Solves l = r for y when Solve can, folding constants together.
pub(super) fn explicit(
    l: Sym,
    r: Sym,
    dep: &str,
    consts: &[String],
    st: &mut Steps,
) -> Result<Sol, (Sym, Sym)> {
    let (l, r) = unlog(l, r, consts, st);
    let roots = match solve::solve(l.clone(), r.clone(), dep, &mut Steps::quiet(), 0) {
        Outcome::Roots(rs) => rs,
        _ => return Err((l, r)),
    };
    if roots.is_empty()
        || roots.len() > 2
        || roots
            .iter()
            .any(|r| r.has("k") || r.has("n") || r.has(dep) || r.has("i"))
    {
        return Err((l, r));
    }
    let yv = var(dep);
    let raw: Vec<Sym> = roots.iter().map(nice).collect();
    st.push(
        format!("Solve for ${}$", name(dep)),
        raw.iter()
            .map(|f| eq_latex(&yv, f))
            .collect::<Vec<_>>()
            .join("\\quad\\text{or}\\quad "),
    );
    let mut out: Vec<Sym> = Vec::new();
    for f in &raw {
        let g = nice(&absorb_all(&tidy_exp(f, false), consts));
        if !out.iter().any(|h| same(h, &g)) {
            out.push(g);
        }
    }
    if out != raw {
        st.push(
            "A constant times, plus or raised to a number is just another constant, so rename it",
            out.iter()
                .map(|f| eq_latex(&yv, f))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
    }
    Ok(Sol::Explicit(out))
}

/// a ln|u| + b ln|v| = H + C becomes uᵃ vᵇ = C e^H: the logs combine, e
/// is raised to both sides, and ±e^C is just another constant.
pub(super) fn unlog(l: Sym, r: Sym, consts: &[String], st: &mut Steps) -> (Sym, Sym) {
    let [c] = consts else { return (l, r) };
    let cv = var(c);
    if !r.terms().contains(&cv) || l.has(c) {
        return (l, r);
    }
    let mut parts = Vec::new();
    for t in l.terms() {
        let (k, rest) = split_coef(&t);
        let Sym::Fn(Func::Ln, u) = rest else {
            return (l, r);
        };
        if !k.is_num() {
            return (l, r);
        }
        let u = match *u {
            Sym::Fn(Func::Abs, inner) => *inner,
            u => u,
        };
        parts.push(pow(u, k));
    }
    let left = nice(&mul(parts));
    let right = nice(&mul2(cv.clone(), tidy_exp(&exp(sub(r, cv)), true)));
    st.push(
        format!(
            "Combine the logarithms and raise $e$ to both sides; $\\pm e^{{{0}}}$ is just another constant, so call it ${0}$ again",
            name(c)
        ),
        eq_latex(&left, &right),
    );
    (left, right)
}

/// The powers of y in f and their coefficients, when every term is a
/// coefficient free of y times a power of y.
pub(super) fn powers_of(f: &Sym, dep: &str) -> Option<Vec<(Q, Sym)>> {
    let mut out: Vec<(Q, Sym)> = Vec::new();
    for t in expand(f).terms() {
        let mut k = Q::ZERO;
        let mut rest = Vec::new();
        for fac in t.factors() {
            match &fac {
                Sym::Var(v) if v == dep => k = k.add(Q::ONE)?,
                Sym::Pow(b, e) if matches!(&**b, Sym::Var(v) if v == dep) => {
                    k = k.add(e.as_q()?)?
                }
                other if !free_of_dep(other, dep) => return None,
                other => rest.push(other.clone()),
            }
        }
        match out.iter_mut().find(|(q, _)| *q == k) {
            Some(p) => p.1 = add2(p.1.clone(), mul(rest)),
            None => out.push((k, mul(rest))),
        }
    }
    Some(out)
}

/// y' = P y + Q yⁿ: v = y^(1-n) makes it linear.
pub(super) fn bernoulli(f: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    let ps = powers_of(f, dep)?;
    let a = ps
        .iter()
        .find(|(k, _)| *k == Q::ONE)
        .map(|(_, c)| c.clone())
        .unwrap_or(n(0));
    let others: Vec<&(Q, Sym)> = ps.iter().filter(|(k, _)| *k != Q::ONE).collect();
    let [(k, b)] = others.as_slice() else {
        return None;
    };
    if *k == Q::ZERO || b.is_zero() {
        return None;
    }
    let one_minus = Q::ONE.sub(*k)?;
    let v = if dep == "v" { "w" } else { "v" };
    let vv = var(v);
    let kk = Sym::Num(*k);
    st.push(
        format!(
            "This is a Bernoulli equation, ${}={}$: substitute ${}={}^{{{}}}$ to make it linear",
            name(&dname(dep, 1)),
            latex(&add2(
                mul2(a.clone(), var(dep)),
                mul2(b.clone(), pow(var(dep), kk))
            )),
            name(v),
            name(dep),
            latex(&Sym::Num(one_minus))
        ),
        eq_latex(
            &var(&dname(v, 1)),
            &mul(vec![
                Sym::Num(one_minus),
                pow(var(dep), Sym::Num(k.neg())),
                var(&dname(dep, 1)),
            ]),
        ),
    );
    let fv = nice(&mul2(
        Sym::Num(one_minus),
        add2(mul2(a.clone(), vv.clone()), b.clone()),
    ));
    st.push(
        format!(
            "Put in ${}'$ to get a linear equation in ${}$",
            name(dep),
            name(v)
        ),
        eq_latex(&var(&dname(v, 1)), &fv),
    );
    let Sol::Explicit(vs) = linear_first(&fv, v, x, ctx, st)? else {
        return None;
    };
    let back = nice(&pow(vs[0].clone(), Sym::Num(Q::ONE.div(one_minus)?)));
    st.push(
        format!(
            "Undo the substitution: ${}={}^{{{}}}$",
            name(dep),
            name(v),
            latex(&Sym::Num(Q::ONE.div(one_minus)?))
        ),
        eq_latex(&var(dep), &back),
    );
    Some(Sol::Explicit(vec![back]))
}
