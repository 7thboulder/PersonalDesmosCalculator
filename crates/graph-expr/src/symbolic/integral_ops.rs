//! Definite, improper and indefinite integrals.

use super::*;

/// Symmetric bounds: an odd integrand gives 0, and an even one twice the
/// integral from 0, where |x| and √(x²) are just x.
pub(super) fn symmetric(s: &Sym, v: &str, lo: &Bound, hi: &Bound, st: &mut Steps) -> Option<Done> {
    let top = match (lo, hi) {
        (Bound::Infinite(a), Bound::Infinite(b)) if *a < 0.0 && *b > 0.0 => Bound::Infinite(*b),
        (Bound::At(a), Bound::At(b))
            if a.is_constant() && b.value() > 0.0 && *a == neg(b.clone()) =>
        {
            Bound::At(b.clone())
        }
        _ => return None,
    };
    if s.names().iter().any(|n| n != v) {
        return None;
    }
    let mut even = true;
    let mut odd = true;
    for t in [0.3, 0.71, 1.37, 2.9] {
        let (p, q) = (s.at(v, t), s.at(v, -t));
        if !p.is_finite() || !q.is_finite() {
            return None;
        }
        even &= (p - q).abs() <= 1e-12 * p.abs().max(1.0);
        odd &= (p + q).abs() <= 1e-12 * p.abs().max(1.0);
    }
    let x = name(v);
    let shown = |b: &Bound| match b {
        Bound::At(a) => latex(a),
        Bound::Infinite(_) => "\\infty".into(),
    };
    if odd && !even {
        st.push(
            format!("The integrand is odd (changing ${x}$ to $-{x}$ flips its sign) and the bounds are symmetric, so the two halves cancel"),
            "0",
        );
        return Some(Ok(("0".into(), Some("0".into()))));
    }
    if !even {
        return None;
    }
    let positive = tidy::map(s, &|t| match t {
        Sym::Fn(Func::Abs, a) if **a == var(v) => Some(var(v)),
        _ => None,
    });
    let doubled = mul2(n(2), positive.clone());
    st.push(
        format!(
            "The integrand is even (the same at ${x}$ and $-{x}$) and the bounds are symmetric, so it is twice the integral from 0{}",
            if positive != *s { format!(", where ${x}\\ge 0$ makes $\\left|{x}\\right|={x}$") } else { String::new() }
        ),
        format!("2\\int_{{0}}^{{{}}}{}\\ d{x}", shown(&top), diff::paren(&positive)),
    );
    Some(integral_op(&doubled, v, Some((Bound::At(n(0)), top)), st))
}

pub(super) fn integral_op(
    s: &Sym,
    v: &str,
    bounds: Option<(Bound, Bound)>,
    st: &mut Steps,
) -> Done {
    // Over x > 0, ln(xᵇ) = b ln x (ln x⁴ = 4 ln x, ln xˣ = x ln x).
    let positive = |b: &Bound| match b {
        Bound::At(a) => a.is_constant() && a.value() >= 0.0,
        Bound::Infinite(i) => *i > 0.0,
    };
    let s = &match &bounds {
        Some((lo, hi)) if positive(lo) && positive(hi) => {
            let out = tidy::map(s, &|t| match t {
                Sym::Fn(Func::Ln, a) => match &**a {
                    Sym::Pow(b, e) if **b == var(v) => {
                        Some(mul2((**e).clone(), func(Func::Ln, var(v))))
                    }
                    _ => None,
                },
                _ => None,
            });
            if out != *s {
                st.push(
                    format!("Log rule: $\\ln(a^b)=b\\ln a$, as ${}>0$ here", name(v)),
                    latex(&out),
                );
            }
            out
        }
        _ => s.clone(),
    };
    // The same number at both ends: no area at all.
    if let Some((Bound::At(lo), Bound::At(hi))) = &bounds {
        if lo.is_constant() && hi.is_constant() && nice(&sub(hi.clone(), lo.clone())).is_zero() {
            st.push(
                format!(
                    "The bounds are the same number, ${}={}$, so the integral is $0$",
                    latex(lo),
                    latex(hi)
                ),
                format!("{}=0", integrate::di(s, v, &latex(lo), &latex(hi))),
            );
            return Ok(("0".into(), Some("0".into())));
        }
    }
    let s = &simplify_first(s, "integrand", st);
    // δ sifts out a value and H cuts the interval.
    if let Some(done) = impulse::integral(s, v, &bounds, st) {
        return done;
    }
    if let Some((Bound::At(lo), Bound::Infinite(i))) = &bounds {
        if lo.is_zero() && *i > 0.0 {
            if let Some(done) = mellin::integral(s, v, st) {
                return done;
            }
        }
    }
    if let Some((Bound::At(lo), Bound::At(hi))) = &bounds {
        if let Some(done) = split_absolute(s, v, lo, hi, st) {
            return done;
        }
    }
    if let Some((lo, hi)) = &bounds {
        let mut quiet = Steps::quiet();
        if integrate::antiderivative(s, v, &mut quiet).is_none() {
            if let Some(done) = symmetric(s, v, lo, hi, st) {
                if done.is_ok() {
                    return done;
                }
            }
        }
    }
    let f = integrate::antiderivative(s, v, st);
    integral_with(s, v, bounds, f, st)
}

/// ∫ₐᵇ s dv numerically. With an infinite bound the value is only kept
/// when the integrals out to growing distances settle on it (directly, or
/// in t = ln v, which turns slow power-and-log tails into fast exponential
/// ones); an oscillating tail that never settles gives NaN rather than a
/// confident wrong number.
/// ∫ₐᵇ of something with |u| in it: split where u = 0, so on each piece
/// |u| is u or −u, and integrate each piece.
pub(super) fn split_absolute(s: &Sym, v: &str, lo: &Sym, hi: &Sym, st: &mut Steps) -> Option<Done> {
    if !lo.is_constant() || !hi.is_constant() {
        return None;
    }
    let (a, b) = (lo.value(), hi.value());
    if a >= b || !a.is_finite() || !b.is_finite() {
        return None;
    }
    let mut inside: Vec<Sym> = Vec::new();
    trigint::walk(s, &mut |t| {
        if let Sym::Fn(Func::Abs, u) = t {
            if u.has(v) && !inside.contains(u) {
                inside.push((**u).clone());
            }
        }
    });
    if inside.is_empty()
        || inside.len() > 2
        || s.names().iter().any(|n| n != v && !is_constant_name(n))
    {
        return None;
    }
    // Where each inside is zero, strictly between the bounds.
    let mut cuts: Vec<Sym> = Vec::new();
    for u in &inside {
        let roots = match solve::solve(u.clone(), n(0), v, &mut Steps::quiet(), 0) {
            solve::Outcome::Roots(r) => r,
            _ => return None,
        };
        let k = solve::integer_name(v);
        for r in roots {
            let family: Vec<Sym> = if r.has(k) {
                (-200..=200).map(|j| nice(&r.subs_var(k, &n(j)))).collect()
            } else {
                vec![r]
            };
            for c in family {
                let x = c.value();
                if x > a + 1e-12
                    && x < b - 1e-12
                    && !cuts.iter().any(|d| (d.value() - x).abs() < 1e-9)
                {
                    cuts.push(c);
                }
            }
            if cuts.len() > 40 {
                return None;
            }
        }
    }
    cuts.sort_by(|p, q| p.value().total_cmp(&q.value()));
    let mut points = vec![lo.clone()];
    points.extend(cuts.iter().cloned());
    points.push(hi.clone());
    let mark = st.mark();
    let x = name(v);
    if cuts.is_empty() {
        st.push(
            "Inside the absolute value the sign doesn't change between the bounds",
            "",
        );
    } else {
        st.push(
            format!(
                "The absolute value changes form where its inside is zero: split the integral at ${}$",
                cuts.iter().map(|c| format!("{x}={}", latex(c))).collect::<Vec<_>>().join(",\\ ")
            ),
            "",
        );
    }
    let mut total = Vec::new();
    for w in points.windows(2) {
        let (p, q) = (&w[0], &w[1]);
        let mid = (p.value() + q.value()) / 2.0;
        let piece = nice(&tidy::map(s, &|t| match t {
            Sym::Fn(Func::Abs, u) if u.has(v) => Some(if u.at(v, mid) >= 0.0 {
                (**u).clone()
            } else {
                neg((**u).clone())
            }),
            _ => None,
        }));
        st.push(
            format!(
                "From ${}$ to ${}$ the absolute value is the inside{}",
                latex(p),
                latex(q),
                if inside.iter().all(|u| u.at(v, mid) >= 0.0) {
                    ""
                } else {
                    " with its sign changed"
                }
            ),
            format!(
                "\\int_{{{}}}^{{{}}}{}\\ d{x}",
                latex(p),
                latex(q),
                latex(&piece)
            ),
        );
        let Some(f) = integrate::antiderivative(&piece, v, st) else {
            st.undo(mark);
            return None;
        };
        let value = nice(&sub(f.subs_var(v, q), f.subs_var(v, p)));
        if !value.value().is_finite() {
            st.undo(mark);
            return None;
        }
        st.push(
            "Put in the bounds",
            format!(
                "\\int_{{{}}}^{{{}}}{}\\ d{x}={}",
                latex(p),
                latex(q),
                latex(&piece),
                latex(&value)
            ),
        );
        total.push(value);
    }
    let sum = nice(&add(total));
    if points.len() > 2 {
        st.push("Add the pieces", latex(&sum));
    }
    let sum = tidy::final_form(&sum, st);
    let check = settled_integral(s, v, a, b);
    if check.is_finite() && (check - sum.value()).abs() > 1e-6 * (1.0 + check.abs()) {
        st.undo(mark);
        return None;
    }
    st.push("Checked numerically", "");
    Some(Ok((with_approx(&sum), Some(latex(&sum)))))
}

pub(crate) fn settled_integral(s: &Sym, v: &str, a: f64, b: f64) -> f64 {
    let integrate = crate::calculus::integrate;
    if a.is_finite() && b.is_finite() {
        return integrate(&mut |t| s.at(v, t), a, b);
    }
    if a > b {
        return -settled_integral(s, v, b, a);
    }
    if a.is_infinite() && b.is_infinite() {
        return settled_integral(s, v, a, 0.0) + settled_integral(s, v, 0.0, b);
    }
    // One end at ±∞: the integral out to growing distances from the other.
    let settles = |f: &dyn Fn(f64) -> f64, start: f64, dir: f64, radii: &[f64]| -> Option<f64> {
        let total = integrate(
            &mut |t| f(t),
            if dir > 0.0 { start } else { f64::NEG_INFINITY },
            if dir > 0.0 { f64::INFINITY } else { start },
        );
        let mut acc = 0.0;
        let mut prev = start;
        let mut partials = Vec::new();
        for &r in radii {
            let end = start + dir * r;
            acc += integrate(&mut |t| f(t), prev.min(end), prev.max(end));
            partials.push(acc);
            prev = end;
        }
        let n = partials.len();
        let (p, q) = (partials[n - 1], partials[n - 2]);
        let tol = 1e-7 * (1.0 + p.abs());
        if !p.is_finite() || (p - q).abs() > tol {
            return None;
        }
        // The full integral agrees with the settled partial ones.
        Some(if total.is_finite() && (total - p).abs() <= 10.0 * tol {
            total
        } else {
            p
        })
    };
    let (start, dir) = if b.is_infinite() {
        (a, b.signum())
    } else {
        (b, a.signum())
    };
    let direct = |t: f64| s.at(v, t);
    if let Some(value) = settles(&direct, start, dir, &[16.0, 64.0, 256.0, 1024.0, 4096.0]) {
        return value;
    }
    // v = eᵗ for an integral out to +∞ from a point ≥ 0.
    if dir > 0.0 && start >= 0.0 {
        let logged = |t: f64| {
            let x = t.exp();
            let y = s.at(v, x) * x;
            // Past where eᵗ over- or underflows, a decaying tail is 0.
            if !y.is_finite() && t.abs() > 600.0 {
                0.0
            } else {
                y
            }
        };
        let from = if start == 0.0 {
            f64::NEG_INFINITY
        } else {
            start.ln()
        };
        // Out to t = 512 only: eᵗ itself overflows past about 709.
        let radii = [16.0, 32.0, 64.0, 128.0, 256.0, 512.0];
        let value = if from.is_infinite() {
            let left = settles(&logged, 0.0, -1.0, &radii);
            let right = settles(&logged, 0.0, 1.0, &radii);
            left.zip(right).map(|(l, r)| l + r)
        } else {
            settles(&logged, from, 1.0, &radii)
        };
        if let Some(value) = value {
            return value;
        }
    }
    f64::NAN
}

/// An integral finished from the antiderivative `f` (if there is one):
/// + C, or the bounds put in, with limits where the integral is improper.
pub(super) fn integral_with(
    s: &Sym,
    v: &str,
    bounds: Option<(Bound, Bound)>,
    f: Option<Sym>,
    st: &mut Steps,
) -> Done {
    let Some((lo, hi)) = bounds else {
        let f = f.ok_or(if trigint::non_elementary(s, v) {
            "This has no antiderivative made of elementary functions; Solve can still find definite integrals of it numerically"
        } else {
            "Solve couldn't find an antiderivative for this"
        })?;
        let f = tidy::final_form(&nice(&f), st);
        st.push(
            "So, adding the constant of integration",
            format!("{}={}+C", integrate::ii(s, v), latex(&f)),
        );
        return Ok((format!("{}+C", latex(&f)), Some(latex(&f))));
    };
    let numeric_bounds = |b: &Bound| match b {
        Bound::At(x) if x.is_constant() => Some(x.value()),
        Bound::Infinite(i) => Some(*i),
        _ => None,
    };
    let only_v = s.names().iter().all(|n| n == v);
    let numeric = match (numeric_bounds(&lo), numeric_bounds(&hi)) {
        (Some(a), Some(b)) if only_v => Some(settled_integral(s, v, a, b)),
        _ => None,
    };
    let finite = |b: &Bound| match b {
        Bound::At(x) => Some(x.clone()),
        Bound::Infinite(_) => None,
    };
    let infinite_bound = matches!(lo, Bound::Infinite(_)) || matches!(hi, Bound::Infinite(_));
    let singular = match (numeric_bounds(&lo), numeric_bounds(&hi), only_v) {
        (Some(a), Some(b), true) => singularity(s, v, a, b),
        _ => None,
    };
    if infinite_bound || singular.is_some() {
        return improper(v, f, &lo, &hi, singular, numeric, st);
    }
    match (f, finite(&lo), finite(&hi)) {
        (Some(f), Some(a), Some(b)) => {
            let f = nice(&f);
            // Where the antiderivative isn't defined at a bound (sec at
            // π/2), its value there is the limit from inside the interval.
            let inside = |at: &Sym, side: f64, st: &mut Steps| -> Sym {
                let put = f.subs_var(v, at);
                let direct = nice(&put);
                if !at.is_constant() || (direct.value().is_finite() && !has_pole(&put)) {
                    return direct;
                }
                let l = one_sided_value(&f, v, at.value(), side)
                    .or_else(|| {
                        // ln(tan x + 1)/(tan x + 1) → 0 too slowly for the
                        // numbers: the limit worked out.
                        let mut quiet = Steps::quiet();
                        match limits::worked_end(&f, v, Some(at), 0, side as i8, &mut quiet) {
                            limits::End::Exact(s) => Some(s),
                            _ => None,
                        }
                    })
                    .or_else(|| {
                        // f depends on x only through tan x (or sec, cot, csc),
                        // which blows up there: put w = tan x and let w → ±∞.
                        let mut pole: Option<Sym> = None;
                        trigint::walk(&f, &mut |t| {
                            if pole.is_none() {
                                if let Sym::Fn(Func::Tan | Func::Sec | Func::Cot | Func::Csc, a) = t
                                {
                                    if a.has(v) && has_pole(&t.subs_var(v, at)) {
                                        pole = Some(t.clone());
                                    }
                                }
                            }
                        });
                        let g = pole?;
                        let w = "w";
                        let h = tidy::map(&f, &|t| (*t == g).then(|| var(w)));
                        if h.has(v) || f.has(w) {
                            return None;
                        }
                        let near = g.at(v, at.value() + side * 1e-7 * (1.0 + at.value().abs()));
                        let sign = if near > 0.0 { 1 } else { -1 };
                        let l = limits::limit_at_infinity(&h, w, sign, &mut Steps::quiet())?;
                        let num = f.at(v, at.value() + side * 1e-9);
                        (num.is_finite()
                            && (num - l.value()).abs() < 1e-3 * (1.0 + l.value().abs()))
                        .then_some(l)
                    });
                let Some(l) = l else {
                    return direct;
                };
                st.push(
                    format!(
                        "The antiderivative isn't defined at ${}={}$, so use its limit from inside the interval",
                        name(v),
                        latex(at)
                    ),
                    format!(
                        "\\lim_{{{}\\to {}^{{{}}}}}{}={}",
                        name(v),
                        latex(at),
                        if side < 0.0 { "-" } else { "+" },
                        latex(&f),
                        latex(&l)
                    ),
                );
                l
            };
            let at_b = inside(&b, -1.0, st);
            let at_a = inside(&a, 1.0, st);
            st.push(
                "Evaluate the antiderivative at the top bound minus the bottom bound",
                format!(
                    "\\left[{}\\right]_{{{}}}^{{{}}}={}-{}",
                    latex(&f),
                    latex(&a),
                    latex(&b),
                    diff::paren(&at_b),
                    diff::paren(&at_a)
                ),
            );
            let value = nice(&sub(at_b, at_a));
            if let Some(num) = numeric {
                let exact = value.value();
                if value.is_constant() && !((exact - num).abs() <= 1e-6 * num.abs().max(1.0)) {
                    st.push(
                        "That doesn't match adding up the area numerically, so the antiderivative must jump inside the interval (the integrand isn't continuous there). The numerical value is",
                        crate::format::value_latex(num),
                    );
                    return Ok((
                        format!("\\approx {}", crate::format::value_latex(num)),
                        Some(crate::format::value_latex(num)),
                    ));
                }
            }
            let value = tidy::final_form(&value, st);
            let result = with_approx(&value);
            st.push("So", result.clone());
            Ok((result, Some(latex(&value))))
        }
        (_, _, _) => {
            let num = numeric.ok_or("Solve couldn't find an antiderivative for this")?;
            st.push(
                "Solve couldn't find an antiderivative, so it adds up the area numerically",
                "",
            );
            finish_numeric(num, st)
        }
    }
}

/// Whether a constant expression has sec, tan, csc or cot at a pole, or
/// ln of 0, in it (which floating point can hide as a huge number).
pub(super) fn has_pole(s: &Sym) -> bool {
    let mut found = false;
    trigint::walk(s, &mut |t| {
        if let Sym::Fn(f, a) = t {
            if !a.is_constant() {
                return;
            }
            let x = a.value();
            found |= match f {
                Func::Sec | Func::Tan => x.cos().abs() < 1e-12,
                Func::Csc | Func::Cot => x.sin().abs() < 1e-12,
                Func::Ln => x.abs() < 1e-300,
                _ => false,
            };
        }
    });
    found
}

/// The limit of `f` at a from one side (side −1: from below), when the
/// values settle on a whole number or a known constant.
pub(super) fn one_sided_value(f: &Sym, v: &str, a: f64, side: f64) -> Option<Sym> {
    let vals: Vec<f64> = (2..=11)
        .map(|k| f.at(v, a + side * 10f64.powi(-k) * a.abs().max(1.0)))
        .collect();
    if !vals.iter().all(|x| x.is_finite()) {
        return None;
    }
    let last = vals[vals.len() - 1];
    let gaps: Vec<f64> = vals.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    if gaps[gaps.len() - 1] > 1e-9 * (1.0 + last.abs()) {
        return None;
    }
    if (last - last.round()).abs() < 1e-9 {
        return Some(n(last.round() as i128));
    }
    identify(last)
}

/// Where an improper integral's pieces start and end.
#[derive(Clone)]
pub(super) enum At {
    Point(Sym),
    Infinity(i8),
}

/// An integral over an infinite range, or across a point where the
/// integrand is undefined: the antiderivative's limits at those ends, each
/// piece on its own. It diverges when one of them is infinite, or doesn't
/// exist because the antiderivative keeps oscillating.
pub(super) fn improper(
    v: &str,
    f: Option<Sym>,
    lo: &Bound,
    hi: &Bound,
    singular: Option<Sym>,
    numeric: Option<f64>,
    st: &mut Steps,
) -> Done {
    let x = name(v);
    let at = |b: &Bound| match b {
        Bound::At(s) => At::Point(s.clone()),
        Bound::Infinite(i) => At::Infinity(if *i > 0.0 { 1 } else { -1 }),
    };
    let shown = |p: &At| match p {
        At::Point(s) => latex(s),
        At::Infinity(1) => "\\infty".into(),
        At::Infinity(_) => "-\\infty".into(),
    };
    match &singular {
        Some(c) => st.push(
            format!(
                "The integrand is undefined at ${x}={}$, so this is an improper integral: split it there and take limits of the antiderivative",
                latex(c)
            ),
            "",
        ),
        None => st.push(
            "A bound is infinite, so this is an improper integral: take the limit of the antiderivative there",
            "",
        ),
    }
    let Some(f) = f.map(|f| nice(&f)) else {
        let num = numeric.filter(|n| n.is_finite()).ok_or(
            "Solve couldn't find an antiderivative, and the area doesn't settle when added up numerically",
        )?;
        st.push(
            "Solve couldn't find an antiderivative, so it adds up the area numerically",
            "",
        );
        return finish_numeric(num, st);
    };
    let fl = latex(&f);
    let mut points = vec![at(lo)];
    // A bad point strictly inside splits the range; at an end it is
    // approached from inside.
    let same = |p: &At, c: &Sym| matches!(p, At::Point(a) if (a.value() - c.value()).abs() < 1e-12);
    if let Some(c) = &singular {
        if !same(&at(lo), c) && !same(&at(hi), c) {
            points.push(At::Point(c.clone()));
        }
    }
    points.push(at(hi));
    // Reversed bounds are worked out the right way round, then negated.
    let flip = match (&points[0], &points[points.len() - 1]) {
        (At::Point(a), At::Point(b)) => a.value() > b.value(),
        (At::Infinity(1), _) | (_, At::Infinity(-1)) => true,
        _ => false,
    };
    if flip {
        points.reverse();
    }
    // Each piece's top end from below, minus its bottom end from above.
    let mut exact: Option<Sym> = Some(n(0));
    let mut total = 0.0;
    let mut runaway: Vec<i8> = Vec::new();
    for pair in points.windows(2) {
        for (p, side, sign) in [(&pair[1], -1i8, 1i8), (&pair[0], 1, -1)] {
            let is_singular = singular.as_ref().is_some_and(|c| same(p, c));
            let end = match p {
                At::Point(a) if !is_singular => {
                    let val = nice(&f.subs_var(v, a));
                    if val.value().is_finite() {
                        limits::End::Exact(val)
                    } else {
                        limits::end_value(&f, v, Some(a), 0, side)
                    }
                }
                At::Point(a) => {
                    // An antiderivative that is continuous there (√x at 0)
                    // has its value as the limit.
                    let a = &match a {
                        Sym::Real(r) => recognize(*r).unwrap_or_else(|| a.clone()),
                        _ => a.clone(),
                    };
                    let val = nice(&f.subs_var(v, a));
                    let at = a.value();
                    let here = val.value();
                    let gap = |h: f64| (f.at(v, at + side as f64 * h) - here).abs();
                    let (far, near) = (gap(1e-6), gap(1e-12));
                    if !has_decimal(&val)
                        && here.is_finite()
                        && near.is_finite()
                        && near <= far
                        && near < 1e-4 * here.abs().max(1.0)
                    {
                        limits::End::Exact(val)
                    } else {
                        limits::end_value(&f, v, Some(a), 0, side)
                    }
                }
                At::Infinity(s) => limits::end_value(&f, v, None, *s, 0),
            };
            let limit_latex = match p {
                At::Point(a) if is_singular => format!(
                    "\\lim_{{{x}\\to {}^{{{}}}}}\\left({fl}\\right)",
                    latex(a),
                    if side > 0 { "+" } else { "-" }
                ),
                At::Infinity(_) => {
                    format!("\\lim_{{{x}\\to {}}}\\left({fl}\\right)", shown(p))
                }
                At::Point(_) => String::new(),
            };
            match end {
                limits::End::Exact(val) => {
                    if !matches!(p, At::Point(_)) || is_singular {
                        st.push(
                            format!("Take the limit of the antiderivative ${fl}$"),
                            format!("{limit_latex}={}", latex(&val)),
                        );
                    }
                    total += sign as f64 * val.value();
                    exact = exact.map(|e| add2(e, mul2(n(sign as i128), val)));
                }
                limits::End::Number(num) => {
                    st.push(
                        format!("Take the limit of the antiderivative ${fl}$ numerically"),
                        format!("{limit_latex}\\approx {}", crate::format::value_latex(num)),
                    );
                    total += sign as f64 * num;
                    exact = None;
                }
                limits::End::Infinite(s) => {
                    st.push(
                        format!("The antiderivative ${fl}$ grows without bound there"),
                        format!(
                            "{limit_latex}={}",
                            if s > 0 { "\\infty" } else { "-\\infty" }
                        ),
                    );
                    runaway.push(s * sign);
                }
                limits::End::None => {
                    st.push(
                        format!(
                            "The antiderivative ${fl}$ keeps oscillating as ${x}\\to {}$ and never settles, so the integral diverges",
                            shown(p)
                        ),
                        format!("{limit_latex}\\ \\text{{does not exist}}"),
                    );
                    return Ok(("\\text{diverges}".into(), None));
                }
            }
        }
    }
    if !runaway.is_empty() {
        let all = runaway[0];
        let flip_sign = if flip { -1 } else { 1 };
        if runaway.iter().all(|s| *s == all) {
            let inf = if all * flip_sign > 0 {
                "\\infty"
            } else {
                "-\\infty"
            };
            st.push(
                format!("So the area grows without bound: the integral diverges to ${inf}$"),
                "",
            );
            return Ok((format!("\\text{{diverges to }}{inf}"), None));
        }
        st.push(
            "The pieces run off to ∞ and -∞, and each must converge on its own, so the integral diverges",
            "",
        );
        return Ok(("\\text{diverges}".into(), None));
    }
    if flip {
        total = -total;
        exact = exact.map(|e| mul2(n(-1), e));
    }
    // The antiderivative must not jump in between: compare with the area
    // added up numerically.
    if let Some(num) = numeric.filter(|n| n.is_finite()) {
        if (num - total).abs() > 1e-6 * num.abs().max(1.0) {
            st.push(
                "That doesn't match adding up the area numerically, so the antiderivative must jump inside the interval (the integrand isn't continuous there). The numerical value is",
                crate::format::value_latex(num),
            );
            let shown = crate::format::value_latex(num);
            return Ok((format!("\\approx {shown}"), Some(shown)));
        }
    }
    match exact.map(|e| nice(&e)) {
        Some(value) => {
            let result = with_approx(&value);
            st.push("So", result.clone());
            Ok((result, Some(latex(&value))))
        }
        None => finish_numeric(total, st),
    }
}
