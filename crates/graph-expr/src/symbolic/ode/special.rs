//! Clairaut, hypergeometric and polynomial solutions, and the last checks.

use super::*;

/// An equation quadratic in y′ with two roots y′ = f₁ and y′ = f₂: each is
/// a first-order equation of its own, and the solutions of both together
/// solve the original.
pub(super) fn branches(
    roots: &[Sym],
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    let yp = dname(dep, 1);
    let ypv = var(&yp);
    st.push(
        format!(
            "The equation is quadratic in ${}$: solve for it, which gives two first-order equations",
            name(&yp)
        ),
        roots
            .iter()
            .map(|r| eq_latex(&ypv, &nice(r)))
            .collect::<Vec<_>>()
            .join("\\quad\\text{or}\\quad "),
    );
    let mut all = Vec::new();
    for r in roots {
        let one = sub(ypv.clone(), nice(r));
        match first_order(&one, dep, x, ctx, st)? {
            Sol::Explicit(fs) => all.extend(fs),
            Sol::Implicit(..) => return None,
        }
    }
    Some(Sol::Explicit(all))
}

/// Clairaut's equation v = u·P + g(P) with P = dv/du, after a change of
/// letters u = xᵃ, v = yᵇ (a, b = 1 or 2): the general solution is the
/// family of lines v = Cu + g(C), and the singular solution is their
/// envelope, from u + g′(C) = 0.
pub(super) fn clairaut(eq: &Sym, dep: &str, x: &str, ctx: &mut Ctx, st: &mut Steps) -> Option<Sol> {
    // A change of letter s → w: s, s², 1/s or ln s.
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Same,
        Square,
        Reciprocal,
        Log,
    }
    let fwd = |k: Kind, s: Sym| match k {
        Kind::Same => s,
        Kind::Square => powi(s, 2),
        Kind::Reciprocal => div(n(1), s),
        Kind::Log => func(Func::Ln, s),
    };
    let inv = |k: Kind, w: Sym| match k {
        Kind::Same => w,
        Kind::Square => pow(w, frac(1, 2)),
        Kind::Reciprocal => div(n(1), w),
        Kind::Log => exp(w),
    };
    let slope_of = |k: Kind, s: Sym| match k {
        Kind::Same => n(1),
        Kind::Square => mul2(n(2), s),
        Kind::Reciprocal => neg(div(n(1), powi(s, 2))),
        Kind::Log => div(n(1), s),
    };
    let fwd_f = |k: Kind, s: f64| match k {
        Kind::Same => Some(s),
        Kind::Square => Some(s * s),
        Kind::Reciprocal => (s != 0.0).then(|| 1.0 / s),
        Kind::Log => (s > 0.0).then(|| s.ln()),
    };
    let inv_f = |k: Kind, w: f64| match k {
        Kind::Same => Some(w),
        Kind::Square => (w > 0.0).then(|| w.sqrt()),
        Kind::Reciprocal => (w != 0.0).then(|| 1.0 / w),
        Kind::Log => Some(w.exp()),
    };
    let slope_f = |k: Kind, s: f64| match k {
        Kind::Same => 1.0,
        Kind::Square => 2.0 * s,
        Kind::Reciprocal => -1.0 / (s * s),
        Kind::Log => 1.0 / s,
    };
    let yp = dname(dep, 1);
    let (u, v, pp) = ("\u{4}u", "\u{4}v", "\u{4}P");
    use Kind::*;
    for (ka, kb) in [
        (Same, Same),
        (Square, Square),
        (Same, Square),
        (Square, Same),
        (Reciprocal, Reciprocal),
        (Log, Log),
    ] {
        // x = X⁻¹(u), y = Y⁻¹(v), y' = P·X'(x)/Y'(y).
        let xs = inv(ka, var(u));
        let ys = inv(kb, var(v));
        let slope = div(
            mul2(var(pp), slope_of(ka, xs.clone())),
            slope_of(kb, ys.clone()),
        );
        let t = eq.subs_var(&yp, &slope).subs_var(x, &xs).subs_var(dep, &ys);
        let t = nice(&expand(&t));
        let out = solve::solve(t.clone(), n(0), v, &mut Steps::quiet(), 0);
        let Outcome::Roots(rs) = out else {
            continue;
        };
        // Squaring a root can give a second, false root: each is checked.
        if rs.is_empty() || rs.len() > 2 {
            continue;
        }
        for r in &rs {
            if r.has(v) {
                continue;
            }
            // v − uP must not depend on u (checked at sample points; the
            // simplifier may not cancel every root of u by itself).
            let rest = sub(r.clone(), mul2(var(u), var(pp)));
            let free = [(0.7, 1.9), (2.3, 3.1), (1.4, 0.4)].iter().all(|(p0, _)| {
                let at = |u0: f64| {
                    rest.eval(&|nm| {
                        if nm == u {
                            Some(u0)
                        } else if nm == pp {
                            Some(*p0)
                        } else {
                            None
                        }
                    })
                };
                let (g1, g2) = (at(0.8), at(2.6));
                g1.is_finite() && (g1 - g2).abs() < 1e-9 * (1.0 + g1.abs())
            });
            if !free {
                continue;
            }
            let g = clairaut_tidy(&nice(&expand(&rest.subs_var(u, &n(1)))));
            if !g.has(pp) {
                continue;
            }
            // Checked numerically on the original equation: lines of the
            // family, put back in.
            let check = |cv: f64| -> bool {
                let gv = g.at(pp, cv);
                let mut good = 0;
                for x0 in [0.7, 1.3, 2.2] {
                    let Some(uv) = fwd_f(ka, x0) else { continue };
                    let vv = cv * uv + gv;
                    let Some(y0) = inv_f(kb, vv) else { continue };
                    let p0 = cv * slope_f(ka, x0) / slope_f(kb, y0);
                    let val = eq.eval(&|nm| {
                        if nm == x {
                            Some(x0)
                        } else if nm == dep {
                            Some(y0)
                        } else if nm == yp {
                            Some(p0)
                        } else {
                            None
                        }
                    });
                    if !val.is_finite() || val.abs() > 1e-7 * (1.0 + y0.abs()) {
                        return false;
                    }
                    good += 1;
                }
                good >= 2
            };
            if !(check(2.5) && check(3.7)) && !(check(0.4) && check(0.8)) {
                continue;
            }
            let un = nice(&fwd(ka, var(x)));
            let vn = nice(&fwd(kb, var(dep)));
            let (ul, vl) = (latex(&un), latex(&vn));
            // Solved for y when v = 1/y or ln y; y² = … stays as it is.
            let explicit = matches!(kb, Same | Reciprocal | Log);
            let solved = |rhs: &Sym| -> (Sym, Sym) {
                match kb {
                    Same | Square => (vn.clone(), rhs.clone()),
                    _ => (var(dep), clairaut_tidy(&nice(&inv(kb, rhs.clone())))),
                }
            };
            let plain = |s: &Sym| {
                s.subs_var(pp, &var("p"))
                    .subs_var(u, &var("u"))
                    .subs_var(v, &var("v"))
            };
            if (ka, kb) != (Same, Same) {
                st.push(
                format!(
                    "Change letters to $u={ul}$ and $v={vl}$, with $p=\\frac{{dv}}{{du}}$, so ${}=\\frac{{{}}}{{{}}}p$",
                    name(&yp),
                    latex(&nice(&slope_of(ka, var(x)))),
                    latex(&nice(&slope_of(kb, var(dep))))
                ),
                format!("{}=0", latex(&plain(&t))),
            );
            }
            st.push(
                "Solve for $v$: this is Clairaut's equation $v=up+g(p)$",
                format!("v=up{}", signed(&plain(&g))),
            );
            st.push(
            "Differentiating gives $p'(u+g'(p))=0$. Either $p'=0$: $p$ is a constant $C$ and the solutions are the lines",
            format!("v=Cu{}", signed(&g.subs_var(pp, &var("C")))),
        );
            // The envelope: u + g'(C) = 0.
            let gp = nice(&derivative(&g, pp));
            if let Outcome::Roots(cs) =
                solve::solve(add2(var(u), gp.clone()), n(0), pp, &mut Steps::quiet(), 0)
            {
                if !cs.is_empty() && cs.len() <= 2 {
                    let lines: Vec<String> = cs
                        .iter()
                        .map(|cc| {
                            let vs = nice(&add2(mul2(cc.clone(), var(u)), g.subs_var(pp, cc)));
                            let vs = clairaut_tidy(&clairaut_tidy(&vs).subs_var(u, &un));
                            let (l, r) = solved(&vs);
                            SINGULAR.with(|s| s.borrow_mut().push((l.clone(), r.clone())));
                            format!("{}={}", latex(&l), latex(&r))
                        })
                        .collect();
                    st.push(
                    format!(
                        "Or $u+g'(p)=0$, here $u{}=0$: the singular solution, the curve all those lines touch (a solution too, with no constant)",
                        signed(&plain(&gp))
                    ),
                    lines.join("\\quad\\text{or}\\quad "),
                );
                }
            }
            let c = ctx.constant();
            let rhs = nice(&add2(mul2(var(&c), un.clone()), g.subs_var(pp, &var(&c))));
            let (l, r) = solved(&rhs);
            st.push(
                format!(
                    "Back in ${}$ and ${}$, the family of solutions",
                    name(x),
                    name(dep)
                ),
                eq_latex(&l, &r),
            );
            if explicit {
                return Some(Sol::Explicit(vec![r]));
            }
            return Some(Sol::Implicit(l, r));
        }
    }
    None
}

pub(super) fn clairaut_tidy(s: &Sym) -> Sym {
    if s.size() < 120 {
        crate::symbolic::tidy::final_form(s, &mut Steps::quiet())
    } else {
        s.clone()
    }
}

/// ₂F₁(a, b; c; z) in closed form for the parameters where it is a known
/// function (a polynomial when a or b is 0, −1, −2, …), with the identity
/// used.
pub(super) fn hyp2f1_closed(a: Q, b: Q, c: Q, z: &Sym) -> Option<(Sym, String)> {
    let half = Q::new(1, 2)?;
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    let q = |x: Q| Sym::Num(x);
    // A terminating series: a polynomial.
    for (m, other) in [(a, b), (b, a)] {
        if m.is_int() && m.n <= 0 && m.n >= -12 {
            let mut terms = Vec::new();
            let mut coef = Q::ONE;
            for k in 0..=(-m.n) {
                terms.push(mul2(Sym::Num(coef), powi(z.clone(), k)));
                // (m+k)(other+k)/((c+k)(k+1))
                let top = m.add(Q::int(k))?.mul(other.add(Q::int(k))?)?;
                let bottom = c.add(Q::int(k))?.mul(Q::int(k + 1))?;
                if bottom.is_zero() {
                    break;
                }
                coef = coef.mul(top.div(bottom)?)?;
            }
            return Some((
                nice(&add(terms)),
                "The series stops: a parameter is a whole number ≤ 0, so it is a polynomial".into(),
            ));
        }
    }
    if c == b {
        return Some((
            pow(sub(n(1), z.clone()), q(a.neg())),
            "$_2F_1(a,b;b;z)=(1-z)^{-a}$".into(),
        ));
    }
    if c == a {
        return Some((
            pow(sub(n(1), z.clone()), q(b.neg())),
            "$_2F_1(a,b;a;z)=(1-z)^{-b}$".into(),
        ));
    }
    let two_over_pi = div(n(2), pi());
    if a == half && b == half && c == Q::ONE {
        return Some((
            mul2(two_over_pi, func(Func::EllipticK, sqrt(z.clone()))),
            "$_2F_1\\left(\\frac{1}{2},\\frac{1}{2};1;k^{2}\\right)=\\frac{2}{\\pi}K(k)$, the complete elliptic integral of the first kind".into(),
        ));
    }
    if a == half.neg() && b == half && c == Q::ONE {
        return Some((
            mul2(two_over_pi, func(Func::EllipticE, sqrt(z.clone()))),
            "$_2F_1\\left(-\\frac{1}{2},\\frac{1}{2};1;k^{2}\\right)=\\frac{2}{\\pi}E(k)$, the complete elliptic integral of the second kind".into(),
        ));
    }
    if a == Q::ONE && b == Q::ONE && c == Q::int(2) {
        return Some((
            div(neg(func(Func::Ln, sub(n(1), z.clone()))), z.clone()),
            "$_2F_1(1,1;2;z)=-\\frac{\\ln(1-z)}{z}$".into(),
        ));
    }
    let three_halves = Q::new(3, 2)?;
    if a == half && b == half && c == three_halves {
        return Some((
            div(func(Func::Asin, sqrt(z.clone())), sqrt(z.clone())),
            "$_2F_1\\left(\\frac{1}{2},\\frac{1}{2};\\frac{3}{2};z\\right)=\\frac{\\arcsin\\sqrt{z}}{\\sqrt{z}}$".into(),
        ));
    }
    if a == half && b == Q::ONE && c == three_halves {
        return Some((
            div(func(Func::Atanh, sqrt(z.clone())), sqrt(z.clone())),
            "$_2F_1\\left(\\frac{1}{2},1;\\frac{3}{2};z\\right)=\\frac{\\operatorname{artanh}\\sqrt{z}}{\\sqrt{z}}$".into(),
        ));
    }
    None
}

/// Gauss's hypergeometric equation z(1 − z)y″ + [c − (a + b + 1)z]y′ − ab·y = 0,
/// with z = kx: the solution that is a power series at 0 is ₂F₁(a, b; c; z).
/// When the other solutions blow up at 0 (c ≥ 1: a ln x or x^{1−c} term)
/// that is every solution finite at x = 0.
pub(super) fn hypergeometric(
    a: &[Sym],
    g: &Sym,
    dep: &str,
    x: &str,
    ctx: &mut Ctx,
    st: &mut Steps,
) -> Option<Sol> {
    if a.len() != 3 || !g.is_zero() {
        return None;
    }
    let p2 = poly::rational(&poly::coeffs(&a[2], x)?)?;
    let p1 = poly::rational(&poly::coeffs(&a[1], x)?)?;
    let p0 = poly::rational(&poly::coeffs(&a[0], x)?)?;
    // a₂ = s·(x − kx²), a₁ = s·(c + d x), a₀ = s·e.
    if p2.len() != 3 || !p2[0].is_zero() || p1.len() > 2 || p0.len() > 1 {
        return None;
    }
    let s = p2[1];
    if s.is_zero() {
        return None;
    }
    let k = p2[2].neg().div(s)?;
    if k.is_zero() {
        return None;
    }
    let c = p1.first().copied().unwrap_or(Q::ZERO).div(s)?;
    let d = p1.get(1).copied().unwrap_or(Q::ZERO).div(s)?;
    let e = p0.first().copied().unwrap_or(Q::ZERO).div(s)?;
    // a + b = −d/k − 1, ab = −e/k.
    let sum = d.neg().div(k)?.sub(Q::ONE)?;
    let prod = e.neg().div(k)?;
    let disc = sum.mul(sum)?.sub(prod.mul(Q::int(4))?)?;
    let root = poly::rational_sqrt(disc)?;
    let half = Q::new(1, 2)?;
    let pa = sum.sub(root)?.mul(half)?;
    let pb = sum.add(root)?.mul(half)?;
    // The other solutions must blow up at 0 for this one to be all of them
    // that stay finite there.
    if c < Q::ONE {
        return None;
    }
    let z = nice(&mul2(Sym::Num(k), var(x)));
    let (closed, why) = hyp2f1_closed(pa, pb, c, &z)?;
    let ql = |q: Q| latex(&Sym::Num(q));
    let xl = name(x);
    st.push(
        format!(
            "This is Gauss's hypergeometric equation $z(1-z){y}''+[c-(a+b+1)z]{y}'-ab\\,{y}=0$ in $z={}$, with $c={}$, $a+b+1={}$ and $ab={}$, so $a={}$ and $b={}$",
            latex(&z),
            ql(c),
            ql(sum.add(Q::ONE)?),
            ql(prod),
            ql(pa),
            ql(pb),
            y = name(dep)
        ),
        format!(
            "z\\left(1-z\\right)\\frac{{d^{{2}}{y}}}{{dz^{{2}}}}+\\left({}{}\\right)\\frac{{d{y}}}{{dz}}{}=0",
            ql(c),
            signed(&mul2(Sym::Num(sum.add(Q::ONE)?.neg()), var("z"))),
            signed(&mul2(Sym::Num(prod.neg()), var(dep))),
            y = name(dep)
        ),
    );
    st.push(
        format!(
            "Its solution that is a power series at ${xl}=0$ is the hypergeometric series $_2F_1(a,b;c;z)=\\sum_{{n\\ge 0}}\\frac{{(a)_n(b)_n}}{{(c)_n\\,n!}}z^{{n}}$. The other solutions have {} at ${xl}=0$, so they are not finite there",
            if c == Q::ONE {
                "a $\\ln x$ term".to_owned()
            } else {
                format!("an ${xl}^{{{}}}$ factor", ql(Q::ONE.sub(c)?))
            }
        ),
        format!(
            "{}={}\\,{{}}_2F_1\\left({},{};{};{}\\right)",
            name(dep),
            "C",
            ql(pa),
            ql(pb),
            ql(c),
            latex(&z)
        ),
    );
    st.push(why, latex(&closed));
    let cn = ctx.constant();
    let f = nice(&mul2(var(&cn), closed));
    st.push(
        format!("So the solutions finite at ${xl}=0$ are"),
        eq_latex(&var(dep), &f),
    );
    Some(Sol::Explicit(vec![f]))
}

/// Whether y = f meets every condition (checked numerically).
pub(super) fn meets(f: &Sym, x: &str, c: &Conditions) -> bool {
    (0..c.values.len()).all(|k| {
        let (order, at) = c.at(k);
        let mut d = f.clone();
        for _ in 0..order {
            d = derivative(&d, x);
        }
        let got = nice(&d.subs_var(x, &at)).value();
        let want = c.values[k].value();
        got.is_finite() && want.is_finite() && (got - want).abs() <= 1e-9 * (1.0 + want.abs())
    })
}

/// Polynomial solutions y = aₙxⁿ + … + a₀ of an equation that is a
/// polynomial in x, y and its derivatives: put the polynomial in and match
/// the coefficients of each power of x, from the top down (each new
/// equation brings in one new coefficient).
pub(crate) fn polynomial_solutions(
    eq: &Sym,
    order: usize,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Vec<Sym>> {
    // Only x and y, y', … (other functions make the coefficient match fail).
    if eq.names().iter().any(|nm| nm != x && !is_dep(dep, nm)) {
        return None;
    }
    let names: Vec<String> = (0..=6).map(|i| format!("\u{5}a{i}")).collect();
    for d in 0..=6usize {
        let p: Sym = add((0..=d)
            .map(|i| mul2(var(&names[i]), powi(var(x), i as i128)))
            .collect());
        let mut e = eq.clone();
        let mut dk = p.clone();
        for k in 0..=order {
            e = e.subs_var(&dname(dep, k), &dk);
            dk = derivative(&dk, x);
        }
        let Some(eqs) = poly::coeffs(&expand(&e), x) else {
            continue;
        };
        let mut found: Vec<Vec<(usize, Sym)>> = Vec::new();
        let mut known: Vec<(usize, Sym)> = Vec::new();
        settle(&eqs, &names[..=d], &mut known, &mut found, 0);
        let sols: Vec<Sym> = found
            .iter()
            .filter(|vals| vals.iter().any(|(i, v)| *i == d && !v.is_zero()) || d == 0)
            .map(|vals| {
                let mut q = p.clone();
                for (i, v) in vals {
                    q = q.subs_var(&names[*i], v);
                }
                nice(&expand(&q))
            })
            .filter(|q| !q.names().iter().any(|nm| names.contains(nm)))
            .filter(|q| verify(eq, dep, x, order, q))
            .collect();
        if sols.is_empty() {
            continue;
        }
        let shown_p: Sym = add((0..=d)
            .map(|i| mul2(var(&format!("a_{i}")), powi(var(x), i as i128)))
            .collect());
        st.push(
            format!(
                "Look for a polynomial solution, trying degrees 0, 1, 2, … in turn: degree {d} works, so try",
            ),
            format!("{}={}", name(dep), latex(&shown_p)),
        );
        st.push(
            "Put it in and match the coefficient of each power of x, from the highest down: each equation gives the next coefficient",
            eqs.iter()
                .rev()
                .filter(|q| !q.is_zero())
                .take(4)
                .map(|q| format!("{}=0", latex(&rename_coeffs(q, &names))))
                .collect::<Vec<_>>()
                .join(",\\quad "),
        );
        st.push(
            "So the polynomial solutions are (non-polynomial solutions, if any, are not found this way)",
            sols.iter()
                .map(|f| eq_latex(&var(dep), f))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
        return Some(sols);
    }
    None
}

pub(super) fn rename_coeffs(s: &Sym, names: &[String]) -> Sym {
    let mut out = s.clone();
    for (i, nm) in names.iter().enumerate() {
        out = out.subs_var(nm, &var(&format!("a_{i}")));
    }
    out
}

/// Works through the coefficient equations: one with a single unknown left
/// is solved (each root a branch); one with none left must hold.
pub(super) fn settle(
    eqs: &[Sym],
    names: &[String],
    known: &mut Vec<(usize, Sym)>,
    found: &mut Vec<Vec<(usize, Sym)>>,
    depth: usize,
) {
    if depth > 12 || found.len() > 6 {
        return;
    }
    let put = |q: &Sym, known: &[(usize, Sym)]| {
        let mut q = q.clone();
        for (i, v) in known {
            q = q.subs_var(&names[*i], v);
        }
        nice(&expand(&q))
    };
    let mut open_eq = None;
    for q in eqs.iter().rev() {
        let q = put(q, known);
        let left: Vec<usize> = (0..names.len()).filter(|i| q.has(&names[*i])).collect();
        match left.len() {
            0 => {
                if q.value().abs() > 1e-9 {
                    return;
                }
            }
            1 if open_eq.is_none() => open_eq = Some((q, left[0])),
            _ => {}
        }
    }
    let Some((q, i)) = open_eq else {
        if known.len() == names.len() {
            found.push(known.clone());
        }
        return;
    };
    let Outcome::Roots(roots) = solve::solve(q, n(0), &names[i], &mut Steps::quiet(), 0) else {
        return;
    };
    for r in roots.into_iter().take(4) {
        if r.has("i") || r.has("k") || r.has("n") || !r.is_constant() {
            continue;
        }
        known.push((i, nice(&r)));
        settle(eqs, names, known, found, depth + 1);
        known.pop();
    }
}

/// Whether `s` (a function of x and y) takes the same values for different
/// y at a few x: then it depends on x only.
pub(super) fn depends_only_on(s: &Sym, x: &str, dep: &str) -> bool {
    let mut seen = 0;
    for x0 in [0.37, 1.21, 2.9] {
        let at = |y0: f64| {
            s.eval(&|nm| {
                if nm == x {
                    Some(x0)
                } else if nm == dep {
                    Some(y0)
                } else {
                    None
                }
            })
        };
        let (a, b, c) = (at(0.43), at(1.7), at(-0.9));
        if !a.is_finite() || !b.is_finite() {
            continue;
        }
        if (a - b).abs() > 1e-9 * (1.0 + a.abs())
            || (c.is_finite() && (a - c).abs() > 1e-9 * (1.0 + a.abs()))
        {
            return false;
        }
        seen += 1;
    }
    seen >= 2 && s.names().iter().all(|nm| nm == x || nm == dep)
}

/// μ′/μ in a plain form when it is one, found from its values: a constant
/// k (μ = e^{kx}) or k/(x − a) (μ = (x − a)^k) for a point a where a factor
/// of it is zero.
pub(super) fn simple_rate(p: &Sym, x: &str) -> Option<Sym> {
    let mut points = vec![Q::ZERO];
    crate::symbolic::trigint::walk(p, &mut |t| {
        if let Some(c) = poly::coeffs(t, x).and_then(|c| poly::rational(&c)) {
            if c.len() == 2 && !c[1].is_zero() {
                if let Some(a) = c[0].neg().div(c[1]) {
                    if !points.contains(&a) {
                        points.push(a);
                    }
                }
            }
        }
    });
    let shapes: Vec<Sym> = std::iter::once(n(1))
        .chain(points.iter().map(|a| div(n(1), sub(var(x), Sym::Num(*a)))))
        .collect();
    for h in shapes {
        let at = |v: f64| p.at(x, v) / h.at(x, v);
        let k = at(1.37);
        if !k.is_finite() {
            continue;
        }
        if [2.61, 0.53, 5.2]
            .iter()
            .all(|v| (at(*v) - k).abs() < 1e-9 * (1.0 + k.abs()))
        {
            let kq = crate::symbolic::recognize(k)?;
            if kq.as_q().is_some() {
                return Some(nice(&mul2(kq, h)));
            }
        }
    }
    None
}
