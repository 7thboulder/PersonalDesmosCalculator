//! Linear equations of higher order: the characteristic roots and the
//! homogeneous solution.

use super::*;

/// The coefficients a₀ … aₙ and right side g of a linear equation
/// aₙ y⁽ⁿ⁾ + … + a₀ y = g.
pub(super) fn linear_coeffs(eq: &Sym, dep: &str, order: usize) -> Option<(Vec<Sym>, Sym)> {
    let mut rest = expand(eq);
    let mut a = vec![n(0); order + 1];
    for k in (0..=order).rev() {
        let c = poly::coeffs(&rest, &dname(dep, k))?;
        if c.len() > 2 {
            return None;
        }
        if c.len() == 2 {
            if !free_of_dep(&c[1], dep) {
                return None;
            }
            a[k] = nice(&c[1]);
        }
        rest = c[0].clone();
    }
    if !free_of_dep(&rest, dep) || a[order].is_zero() {
        return None;
    }
    Some((a, nice(&neg(rest))))
}

pub(super) fn operator_latex(a: &[Sym], dep: &str) -> String {
    let terms: Vec<Sym> = a
        .iter()
        .enumerate()
        .rev()
        .map(|(k, c)| mul2(c.clone(), var(&dname(dep, k))))
        .collect();
    latex(&Sym::Add(terms.into_iter().filter(|t| !t.is_zero()).collect()).flat())
}

impl Sym {
    pub(super) fn flat(self) -> Sym {
        match self {
            Sym::Add(mut xs) if xs.len() == 1 => xs.pop().unwrap(),
            Sym::Add(xs) if xs.is_empty() => n(0),
            other => other,
        }
    }
}

pub(super) fn higher_order(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let check = |sol: &Sol| match sol {
        Sol::Explicit(fs) => fs.iter().all(|g| verify(eq, dep, x, order, g)),
        Sol::Implicit(..) => true,
    };
    let made = ctx.made.len();
    let linear = linear_coeffs(eq, dep, order);
    let mut tries: Vec<Box<dyn FnMut(&mut Steps, &mut Ctx) -> Option<Sol>>> = Vec::new();
    tries.push(Box::new(|st, ctx| {
        repeated_integration(eq, order, dep, x, ctx, st)
    }));
    if let Some((a, g)) = linear.clone() {
        let (a2, g2) = (a.clone(), g.clone());
        let (a3, g3) = (a.clone(), g.clone());
        tries.push(Box::new(move |st, ctx| {
            constant_coefficients(&a, &g, dep, x, ctx, st)
        }));
        tries.push(Box::new(move |st, ctx| {
            cauchy_euler(&a2, &g2, dep, x, ctx, st)
        }));
        tries.push(Box::new(move |st, ctx| {
            hypergeometric(&a3, &g3, dep, x, ctx, st)
        }));
    }
    tries.push(Box::new(|st, ctx| missing_dep(eq, order, dep, x, ctx, st)));
    tries.push(Box::new(|st, ctx| missing_x(eq, order, dep, x, ctx, st)));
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

/// y⁽ⁿ⁾ = f(x): integrate n times.
pub(super) fn repeated_integration(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let top = dname(dep, order);
    let c = poly::coeffs(eq, &top)?;
    if c.len() != 2 || !free_of_dep(&c[0], dep) || !free_of_dep(&c[1], dep) {
        return None;
    }
    let mut cur = nice(&div(neg(c[0].clone()), c[1].clone()));
    st.push(
        format!(
            "Only ${}$ appears, so integrate {} times, adding a constant each time",
            name(&top),
            order
        ),
        eq_latex(&var(&top), &cur),
    );
    for k in (0..order).rev() {
        let r = if cur.is_zero() {
            n(0)
        } else {
            integrate(&cur, x, None, st)?
        };
        let c = ctx.constant();
        cur = nice(&add2(r, var(&c)));
        st.push("Integrate", eq_latex(&var(&dname(dep, k)), &cur));
    }
    Some(Sol::Explicit(vec![cur]))
}

#[derive(Clone, Debug)]
pub(super) enum Root {
    Real(Sym, usize),
    /// α ± βi.
    Complex(Sym, Sym, usize),
}

pub(super) fn strip_abs(s: &Sym) -> Sym {
    match s {
        Sym::Fn(Func::Abs, a) => strip_abs(a),
        Sym::Add(xs) => add(xs.iter().map(strip_abs).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(strip_abs).collect()),
        Sym::Pow(a, b) => pow(strip_abs(a), strip_abs(b)),
        Sym::Fn(f, a) => func(*f, strip_abs(a)),
        other => other.clone(),
    }
}

/// The roots of Σ cₖ rᵏ with their multiplicities.
pub(super) fn char_roots(c: &[Sym]) -> Option<Vec<Root>> {
    let mut c: Vec<Sym> = c.iter().map(nice).collect();
    while c.len() > 1 && c.last().is_some_and(Sym::is_zero) {
        c.pop();
    }
    let mut out = Vec::new();
    let zeros = c.iter().take_while(|k| k.is_zero()).count();
    if zeros > 0 {
        out.push(Root::Real(n(0), zeros));
        c.drain(..zeros);
    }
    if c.len() == 1 {
        return Some(out);
    }
    if let Some(p) = poly::rational(&c) {
        let f = poly::factor(&p)?;
        for (g, m) in &f.factors {
            let m = *m as usize;
            match g.len() {
                2 => out.push(Root::Real(frac(-g[0], g[1]), m)),
                3 => out.extend(quadratic_roots(&n(g[2]), &n(g[1]), &n(g[0]), m)),
                5 if g[1] == 0 && g[3] == 0 => {
                    out.extend(even_quartic_roots(&n(g[4]), &n(g[2]), &n(g[0]), m)?)
                }
                _ => {
                    // No exact roots: find them numerically.
                    let pf: Vec<f64> = g.iter().map(|&k| k as f64).collect();
                    for (re, im) in poly::numeric_roots(&pf) {
                        if im.abs() < 1e-12 {
                            out.push(Root::Real(Sym::Real(re), m));
                        } else if im > 0.0 {
                            out.push(Root::Complex(Sym::Real(re), Sym::Real(im), m));
                        }
                    }
                }
            }
        }
        return Some(out);
    }
    match c.len() {
        2 => out.push(Root::Real(nice(&div(neg(c[0].clone()), c[1].clone())), 1)),
        3 => out.extend(quadratic_roots(&c[2], &c[1], &c[0], 1)),
        5 if c[1].is_zero() && c[3].is_zero() => {
            out.extend(even_quartic_roots(&c[4], &c[2], &c[0], 1)?)
        }
        _ => return None,
    }
    Some(out)
}

/// a r⁴ + b r² + c, a quadratic in r².
pub(super) fn even_quartic_roots(a: &Sym, b: &Sym, c: &Sym, m: usize) -> Option<Vec<Root>> {
    let mut out = Vec::new();
    for r in quadratic_roots(a, b, c, m) {
        match r {
            // r² = s.
            Root::Real(s, k) => {
                if s.is_negative() || (s.is_constant() && s.value() < 0.0) {
                    out.push(Root::Complex(n(0), nice(&strip_abs(&sqrt(neg(s)))), k));
                } else if s.is_zero() {
                    out.push(Root::Real(n(0), 2 * k));
                } else {
                    let q = nice(&strip_abs(&sqrt(s)));
                    out.push(Root::Real(q.clone(), k));
                    out.push(Root::Real(nice(&neg(q)), k));
                }
            }
            // No real r²: r⁴ + B r² + Q² = (r² + pr + Q)(r² - pr + Q) with
            // p = √(2Q - B).
            Root::Complex(..) => {
                let bb = div(b.clone(), a.clone());
                let q = nice(&sqrt(div(c.clone(), a.clone())));
                let p = nice(&sqrt(sub(mul2(n(2), q.clone()), bb)));
                out.extend(quadratic_roots(&n(1), &p, &q, m));
                out.extend(quadratic_roots(&n(1), &neg(p), &q, m));
                return Some(out);
            }
        }
    }
    Some(out)
}

pub(super) fn quadratic_roots(a: &Sym, b: &Sym, c: &Sym, m: usize) -> Vec<Root> {
    let d = nice(&expand(&sub(
        powi(b.clone(), 2),
        mul(vec![n(4), a.clone(), c.clone()]),
    )));
    let two_a = mul2(n(2), a.clone());
    let alpha = nice(&div(neg(b.clone()), two_a.clone()));
    if d.is_zero() {
        return vec![Root::Real(alpha, 2 * m)];
    }
    let negative = if d.is_constant() {
        d.value() < 0.0
    } else {
        d.is_negative()
    };
    if negative {
        let beta = nice(&strip_abs(&div(sqrt(neg(d)), two_a)));
        vec![Root::Complex(alpha, beta, m)]
    } else {
        let s = sqrt(d);
        vec![
            Root::Real(nice(&div(sub(neg(b.clone()), s.clone()), two_a.clone())), m),
            Root::Real(nice(&div(add2(neg(b.clone()), s), two_a)), m),
        ]
    }
}

pub(super) fn roots_latex(r: &str, roots: &[Root]) -> String {
    roots
        .iter()
        .map(|root| match root {
            Root::Real(s, m) => {
                let t = if *m > 1 {
                    format!("\\ \\left(\\text{{{} times}}\\right)", m)
                } else {
                    String::new()
                };
                format!("{r}={}{t}", latex(s))
            }
            Root::Complex(a, b, m) => {
                let bi = if b.is_one() {
                    "i".to_owned()
                } else {
                    format!("{}i", paren(b))
                };
                let t = if *m > 1 {
                    format!("\\ \\left(\\text{{{} times}}\\right)", m)
                } else {
                    String::new()
                };
                if a.is_zero() {
                    format!("{r}=\\pm {bi}{t}")
                } else {
                    format!("{r}={}\\pm {bi}{t}", latex(a))
                }
            }
        })
        .collect::<Vec<_>>()
        .join(",\\quad ")
}

/// The solutions a set of roots gives: `power(r)` is e^(rx) for constant
/// coefficients or x^r for Cauchy–Euler, `angle` is x or ln x, and
/// `extra` multiplies repeated roots (x or ln x).
pub(super) fn basis(roots: &[Root], euler: bool, x: &str) -> (Vec<Sym>, Vec<String>) {
    let xv = var(x);
    let t = if euler {
        func(Func::Ln, xv.clone())
    } else {
        xv.clone()
    };
    let grow = |r: &Sym| -> Sym {
        if euler {
            pow(xv.clone(), r.clone())
        } else {
            exp(mul2(r.clone(), xv.clone()))
        }
    };
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let tl = if euler {
        "\\ln x".replace('x', &name(x))
    } else {
        name(x)
    };
    for root in roots {
        match root {
            Root::Real(r, m) => {
                for j in 0..*m {
                    out.push(nice(&mul2(powi(t.clone(), j as i128), grow(r))));
                }
                let g = latex(&grow(r));
                notes.push(if *m == 1 {
                    format!("${}$ gives ${g}$", latex(r))
                } else {
                    format!(
                        "${}$, repeated {m} times, gives ${g}$ times $1,\\ {tl},\\ \\ldots,\\ \\left({tl}\\right)^{{{}}}$",
                        latex(r),
                        m - 1
                    )
                });
            }
            Root::Complex(a, b, m) => {
                let arg = mul2(b.clone(), t.clone());
                for j in 0..*m {
                    let k = powi(t.clone(), j as i128);
                    out.push(nice(&mul(vec![
                        k.clone(),
                        grow(a),
                        func(Func::Cos, arg.clone()),
                    ])));
                    out.push(nice(&mul(vec![k, grow(a), func(Func::Sin, arg.clone())])));
                }
                let pair = roots_latex("", &[Root::Complex(a.clone(), b.clone(), 1)]);
                notes.push(format!(
                    "the pair ${}$ gives ${}$ and ${}$",
                    pair.trim_start_matches('='),
                    latex(&nice(&mul2(grow(a), func(Func::Cos, arg.clone())))),
                    latex(&nice(&mul2(grow(a), func(Func::Sin, arg.clone()))))
                ));
            }
        }
    }
    (out, notes)
}

pub(super) fn homogeneous_part(ys: &[Sym], ctx: &mut Ctx) -> Sym {
    add(ys
        .iter()
        .map(|y| mul2(var(&ctx.constant()), y.clone()))
        .collect())
}

/// Constant coefficients: the characteristic equation for the homogeneous
/// part, then undetermined coefficients or variation of parameters.
pub(super) fn constant_coefficients(
    a: &[Sym],
    g: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if a.iter().any(|c| c.has(x)) {
        return None;
    }
    let order = a.len() - 1;
    let r = if ctx.avoid.iter().any(|n| n == "r") {
        "m"
    } else {
        "r"
    };
    st.push(
        "This is linear with constant coefficients. First solve it with the right side set to zero",
        format!("{}=0", operator_latex(a, dep)),
    );
    let char_poly = poly::build(a, r);
    st.push(
        format!(
            "Try ${}=e^{{{}{}}}$: each derivative brings down a factor ${}$, which gives the characteristic equation",
            name(dep),
            r,
            name(x),
            r
        ),
        format!("{}=0", latex(&char_poly)),
    );
    let roots = char_roots(a)?;
    st.push("Its roots are", roots_latex(r, &roots));
    let (ys, notes) = basis(&roots, false, x);
    if ys.len() != order {
        return None;
    }
    let yh = homogeneous_part(&ys, ctx);
    st.push(
        format!("Each root gives a solution: {}. So", notes.join("; ")),
        format!("{}_{{h}}={}", name(dep), latex(&yh)),
    );
    finish_linear(a, g, &roots, &ys, yh, false, dep, x, st)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish_linear(
    a: &[Sym],
    g: &Sym,
    roots: &[Root],
    ys: &[Sym],
    yh: Sym,
    euler: bool,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sol> {
    if g.is_zero() {
        return Some(Sol::Explicit(vec![yh]));
    }
    // Impulses δ(x − c) and switches H(x − c) on the right.
    if !euler && crate::symbolic::impulse::has_impulse(g, x) {
        let yp = attempt_sym(st, |st| impulse_particular(a, g, roots, ys, dep, x, st))?;
        let y = add2(yh.clone(), yp.clone());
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
    let yp = (!euler)
        .then(|| attempt_sym(st, |st| undetermined(a, g, roots, dep, x, st)))
        .flatten()
        .or_else(|| {
            if ys.len() == 2 {
                let std = nice(&div(g.clone(), a[2].clone()));
                attempt_sym(st, |st| variation(&ys[0], &ys[1], &std, dep, x, st))
            } else {
                None
            }
        })?;
    let y = add2(yh.clone(), yp.clone());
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
    Some(Sol::Explicit(vec![y]))
}

/// The combination of the homogeneous solutions `ys` whose value and
/// first n − 1 derivatives at x = c are `want`.
pub(super) fn match_at(ys: &[Sym], x: &str, c: &Sym, want: &[Sym]) -> Option<Sym> {
    let n = ys.len();
    let mut rows = Vec::new();
    for (j, w) in want.iter().enumerate().take(n) {
        let mut row: Vec<Sym> = ys
            .iter()
            .map(|y| {
                let mut d = y.clone();
                for _ in 0..j {
                    d = derivative(&d, x);
                }
                nice(&d.subs_var(x, c))
            })
            .collect();
        row.push(w.clone());
        rows.push(row);
    }
    let k = solve_linear_sym(rows, n)?;
    Some(add(ys
        .iter()
        .zip(k)
        .map(|(y, k)| mul2(k, y.clone()))
        .collect()))
}
