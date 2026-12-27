//! Largest and smallest values of a function of one letter: where its
//! derivative is zero, the second derivative test at each of those points,
//! and whether the best of them is the function's overall maximum or
//! minimum.

use super::latex::{latex, name};
use super::solve::{self, integer_name, Outcome};
use super::sym::*;
use super::{diff, nice, partial_derivative, simplify_first, tidy, Done, Steps};

/// What the person asked for: both, or only the largest or smallest value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Want {
    Both,
    Max,
    Min,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Max,
    Min,
    Neither,
}

/// A critical point: where, of which kind, and the function's value there.
struct Point {
    at: Sym,
    kind: Kind,
    value: Sym,
    number: f64,
}

/// `at` with the integer letter `k` set to `i`.
fn with_k(at: &Sym, k: &str, i: i128) -> Sym {
    at.subs_var(k, &n(i))
}

pub(super) fn tidy_value(s: &Sym) -> Sym {
    let first = nice(&expand(s));
    if first.size() > 120 {
        return first;
    }
    // The final pass knows cos(π − a) = −cos a and trig of arctan.
    let mut quiet = Steps::new();
    let done = tidy::final_form(&first, &mut quiet);
    // With letters left (the k of a family of points), compare at a
    // sample value of each.
    let at = |e: &Sym| {
        let mut e = e.clone();
        for name in first.names() {
            e = e.subs_var(&name, &Sym::Real(1.37));
        }
        e.value()
    };
    if (at(&done) - at(&first)).abs() <= 1e-9 * (1.0 + at(&first).abs()) {
        done
    } else {
        first
    }
}

/// The kind of critical point at the number `x`: from the second
/// derivative, or by looking either side when it is zero there.
fn kind_at(f: &Sym, f2: &Sym, v: &str, x: f64) -> Kind {
    let d2 = f2.at(v, x);
    let scale = 1.0 + f.at(v, x).abs();
    if d2.is_finite() && d2.abs() > 1e-9 * scale {
        return if d2 < 0.0 { Kind::Max } else { Kind::Min };
    }
    let mut here = f.at(v, x);
    if !here.is_finite() {
        // Rounding can step just outside the domain at the point itself
        // (arcsin(1 + ε)): use where f joins up from both sides.
        let e = 1e-9 * (1.0 + x.abs());
        here = 0.5 * (f.at(v, x - e) + f.at(v, x + e));
    }
    let h = 1e-4 * (1.0 + x.abs());
    let (l, r) = (f.at(v, x - h), f.at(v, x + h));
    if l < here && r < here {
        Kind::Max
    } else if l > here && r > here {
        Kind::Min
    } else {
        Kind::Neither
    }
}

/// The largest and smallest values `f` takes on a wide sample of points,
/// to tell an overall maximum from a merely local one.
pub(super) fn sampled_range(f: &Sym, v: &str) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut take = |x: f64| {
        let y = f.at(v, x);
        if y.is_nan() {
            return;
        }
        lo = lo.min(y);
        hi = hi.max(y);
    };
    for i in -4000..=4000 {
        take(i as f64 * 0.025 + 0.0012345);
    }
    for i in 0..=140 {
        let x = 10f64.powf(i as f64 / 20.0);
        take(x);
        take(-x);
        take(1.0 / x);
        take(-1.0 / x);
    }
    (lo, hi)
}

/// Splits a family of roots x = a + kp whose kind alternates with k into
/// its even and odd members, so each has one kind.
fn by_kind(at: &Sym, k: &str, f: &Sym, f2: &Sym, v: &str) -> Vec<(Sym, Kind)> {
    if !at.has(k) {
        let x = at.value();
        return vec![(at.clone(), kind_at(f, f2, v, x))];
    }
    // From the first member inside the row's set, as {x > π/4}.
    let inside =
        |x: f64| super::sets::domain_of(v).is_none_or(|d| d.domain.contains(x).unwrap_or(true));
    let i0 = (-50..=50)
        .find(|i| inside(with_k(at, k, *i).value()))
        .unwrap_or(0);
    let mut kinds: Vec<Kind> = (i0..i0 + 4)
        .map(|i| kind_at(f, f2, v, with_k(at, k, i).value()))
        .collect();
    if i0.rem_euclid(2) == 1 {
        kinds.swap(0, 1);
        kinds.swap(2, 3);
    }
    if kinds.iter().all(|c| *c == kinds[0]) {
        return vec![(at.clone(), kinds[0])];
    }
    if kinds[0] == kinds[2] && kinds[1] == kinds[3] {
        let even = tidy_value(&at.subs_var(k, &mul(vec![n(2), var(k)])));
        let odd = tidy_value(&at.subs_var(k, &add(vec![mul(vec![n(2), var(k)]), n(1)])));
        return vec![(even, kinds[0]), (odd, kinds[1])];
    }
    vec![(at.clone(), Kind::Neither)]
}

/// sin, cos and tan of u + mπk for the integer letter k: whole turns
/// dropped, and a half turn as a sign (−1)^k.
pub(super) fn drop_turns(s: &Sym, k: &str) -> Sym {
    let inner = match s {
        Sym::Add(xs) => add(xs.iter().map(|x| drop_turns(x, k)).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(|x| drop_turns(x, k)).collect()),
        Sym::Pow(a, b) => pow(drop_turns(a, k), drop_turns(b, k)),
        Sym::Fn(g, a) => func(*g, nice(&expand(&drop_turns(a, k)))),
        other => other.clone(),
    };
    // An odd function of (−1)^k c is (−1)^k times its value at c.
    let sign = pow(n(-1), var(k));
    if let Sym::Fn(g @ (Func::Asin | Func::Atan | Func::Sin | Func::Tan), a) = &inner {
        if let Sym::Mul(fs) = &**a {
            if let Some(i) = fs.iter().position(|f| *f == sign) {
                let rest: Vec<Sym> = fs
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, f)| f.clone())
                    .collect();
                return mul(vec![sign, func(*g, mul(rest))]);
            }
        }
        if **a == sign {
            return mul(vec![sign, func(*g, n(1))]);
        }
    }
    let Sym::Fn(g @ (Func::Sin | Func::Cos | Func::Tan), a) = &inner else {
        return inner;
    };
    let arg = expand(a);
    let mut m: i128 = 0;
    let mut rest = Vec::new();
    for t in arg.terms() {
        let (c, r) = split_coef(&t);
        let whole = c.as_q().filter(|q| q.d == 1).map(|q| q.n);
        match whole {
            Some(w) if t.has(k) && r == mul(vec![var(k), pi()]) => m += w,
            _ if t.has(k) => return inner,
            _ => rest.push(t),
        }
    }
    if m == 0 {
        return inner;
    }
    let base = func(*g, add(rest));
    if *g == Func::Tan || m % 2 == 0 {
        base
    } else {
        mul(vec![pow(n(-1), var(k)), base])
    }
}

/// `x = 2πk + π/4` as typed in the answer, with the k that the row's set
/// allows when it cuts the family off on one side (k ≥ 1 for x > π/4).
fn family(x: &str, at: &Sym, k: &str, v: &str) -> String {
    let shown = format!("{x}={}", latex(at));
    let Some(d) = super::sets::domain_of(v) else {
        return shown;
    };
    if !at.has(k) {
        return shown;
    }
    let inside: Vec<i128> = (-60..=60)
        .filter(|i| d.domain.contains(with_k(at, k, *i).value()).unwrap_or(true))
        .collect();
    match (inside.first(), inside.last()) {
        (Some(&lo), Some(&hi)) if lo > -60 && hi == 60 => format!("{shown},\\ {k}\\ge {lo}"),
        (Some(&lo), Some(&hi)) if lo == -60 && hi < 60 => format!("{shown},\\ {k}\\le {hi}"),
        _ => shown,
    }
}

/// The value of `f` at a critical point: the same for every k when the
/// function repeats, so worked out at k = 0.
fn value_at(f: &Sym, v: &str, at: &Sym, k: &str) -> Option<(Sym, f64)> {
    let first = tidy_value(&f.subs_var(v, &with_k(at, k, 0)));
    let x = first.value();
    if !x.is_finite() {
        return None;
    }
    if at.has(k) {
        for i in 1..4 {
            let y = f.at(v, with_k(at, k, i).value());
            if (y - x).abs() > 1e-9 * (1.0 + x.abs()) {
                let general = tidy_value(&drop_turns(&f.subs_var(v, at), k));
                return Some((general, x));
            }
        }
    }
    Some((first, x))
}

/// Critical points of f(v), each classified, and its maximum and minimum
/// values when it has them.
pub(crate) fn extrema(f: &Sym, v: &str, fname: &str, want: Want, st: &mut Steps) -> Done {
    let f = simplify_first(f, "function", st);
    let x = name(v);
    let fl = name(fname);
    st.push(
        format!("Differentiate ${fl}$"),
        format!("{fl}\\left({x}\\right)={}", latex(&f)),
    );
    let d = partial_derivative(&f, &[v.to_owned()], st)?;
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    st.push(
        format!("Critical points are where ${fl}'\\left({x}\\right)=0$"),
        format!("{}=0", latex(&d)),
    );
    let roots = match solve::solve(d.clone(), n(0), v, st, 0) {
        Outcome::Roots(r) => r,
        Outcome::All => {
            return Ok((
                format!("{fl}\\text{{ is constant, so every point is critical}}"),
                None,
            ))
        }
        Outcome::Fail => {
            return Err(format!(
                "Solve couldn't solve ${fl}'\\left({x}\\right)=0$ to find the critical points"
            ))
        }
    };
    let k = integer_name(v);
    // Squaring both sides can add roots that don't make f′ zero: check
    // each one in f′ itself.
    let zero_at = |x: f64| {
        let y = d.at(v, x);
        y.is_finite() && y.abs() <= 1e-6 * (1.0 + f.at(v, x).abs())
    };
    let mut dropped = 0;
    let mut roots: Vec<Sym> = roots
        .into_iter()
        .filter(|r| {
            let xs: Vec<f64> = if r.has(k) {
                (0..3).map(|i| with_k(r, k, i).value()).collect()
            } else {
                vec![r.value()]
            };
            let ok = xs.iter().all(|x| !x.is_finite() || zero_at(*x));
            if !ok {
                dropped += 1;
            }
            if !ok && dropped <= 3 {
                st.push(
                    format!(
                        "${x}={}$ doesn't make ${fl}'$ zero (it came from squaring), so drop it",
                        latex(r)
                    ),
                    "",
                );
            }
            ok
        })
        .collect();
    if dropped > 3 {
        st.push(
            format!(
                "{} more solutions from squaring don't make ${fl}'$ zero either",
                dropped - 3
            ),
            "",
        );
    }
    // Corners: where f′ is undefined but f is defined on both sides.
    for c in super::curve::undefined_points(&d, v) {
        let x0 = with_k(&c, k, 0).value();
        let h = 1e-6 * (1.0 + x0.abs());
        let defined = |x: f64| f.at(v, x).is_finite();
        // Right at the point, rounding can put arcsin's input at 1 + ε (NaN
        // with some maths libraries), so a point where f joins up from both
        // sides counts as defined too.
        let joins =
            || (f.at(v, x0 - h) - f.at(v, x0 + h)).abs() < 1e-3 * (1.0 + f.at(v, x0 - h).abs());
        if x0.is_finite()
            && (defined(x0) || joins())
            && defined(x0 - h)
            && defined(x0 + h)
            && !roots
                .iter()
                .any(|r| (with_k(r, k, 0).value() - x0).abs() < 1e-9)
        {
            st.push(
                format!(
                    "${fl}'$ is undefined at ${x}={}$, where ${fl}$ is defined: a critical point too",
                    latex(&c)
                ),
                "",
            );
            roots.push(c);
        }
    }
    // Only the points in the row's set, as {x > π/4}.
    let roots = super::sets::restrict(roots, v, st);
    let f2 = nice(&expand(&diff::derivative(&d, v)));
    if !roots.is_empty() {
        st.push(
            "The second derivative tells a maximum ($f''<0$) from a minimum ($f''>0$)",
            format!("{fl}''\\left({x}\\right)={}", latex(&f2)),
        );
    }
    let mut points: Vec<Point> = Vec::new();
    for r in &roots {
        for (at, kind) in by_kind(r, k, &f, &f2, v) {
            let Some((value, number)) = value_at(&f, v, &at, k) else {
                continue;
            };
            let where_ = format!("{x}={}", latex(&at));
            let first = with_k(&at, k, 0);
            let d2 = f2.at(v, first.value());
            let reason = match kind {
                Kind::Max if d2.abs() > 1e-12 => format!(
                    "${fl}''$ is negative there ($\\approx {}$), so a local maximum",
                    short(d2)
                ),
                Kind::Min if d2.abs() > 1e-12 => format!(
                    "${fl}''$ is positive there ($\\approx {}$), so a local minimum",
                    short(d2)
                ),
                Kind::Max if !d2.is_finite() => format!(
                    "${fl}'$ is undefined there (a corner), and ${fl}$ is smaller on both sides: a local maximum"
                ),
                Kind::Min if !d2.is_finite() => format!(
                    "${fl}'$ is undefined there (a corner), and ${fl}$ is larger on both sides: a local minimum"
                ),
                Kind::Max => format!(
                    "${fl}''$ is zero there, but ${fl}$ is smaller on both sides: a local maximum"
                ),
                Kind::Min => format!(
                    "${fl}''$ is zero there, but ${fl}$ is larger on both sides: a local minimum"
                ),
                Kind::Neither => {
                    "neither a maximum nor a minimum (the function keeps going the same way)"
                        .to_owned()
                }
            };
            if points.len() == 8 {
                st.push("The other critical points work the same way", "");
            }
            if points.len() >= 8 {
                points.push(Point {
                    at,
                    kind,
                    value,
                    number,
                });
                continue;
            }
            st.push(
                format!("At ${where_}$: {reason}"),
                format!("{fl}\\left({}\\right)={}", latex(&at), latex(&value)),
            );
            points.push(Point {
                at,
                kind,
                value,
                number,
            });
        }
    }
    if points.is_empty() {
        return Ok((format!("\\text{{{fl} has no critical points}}"), None));
    }
    let (lo, hi) = sampled_range(&f, v);
    let best = |kind: Kind| -> Option<&Point> {
        points.iter().filter(|p| p.kind == kind).max_by(|a, b| {
            let (a, b) = if kind == Kind::Max {
                (a.number, b.number)
            } else {
                (-a.number, -b.number)
            };
            a.total_cmp(&b)
        })
    };
    let tol = |y: f64| 1e-7 * (1.0 + y.abs());
    let max = best(Kind::Max).filter(|p| hi <= p.number + tol(p.number));
    let min = best(Kind::Min).filter(|p| lo >= p.number - tol(p.number));
    // Every point with the overall value, as x = π/4 + kπ.
    let at_all = |p: &Point| -> String {
        points
            .iter()
            .filter(|q| q.kind == p.kind && (q.number - p.number).abs() <= tol(p.number))
            .map(|q| family(&x, &q.at, k, v))
            .take(5)
            .collect::<Vec<_>>()
            .join("\\text{ or }")
    };
    let mut parts = Vec::new();
    let mut answer = None;
    if want != Want::Min {
        match max {
            Some(p) => {
                st.push(
                    format!(
                        "No other point gives more than ${}$, so it is the maximum value",
                        latex(&p.value)
                    ),
                    format!("\\max {fl}={}", latex(&p.value)),
                );
                parts.push(format!(
                    "\\max {fl}={}\\text{{ at }}{}",
                    super::with_approx(&p.value),
                    at_all(p)
                ));
                if want == Want::Max {
                    answer = Some(latex(&p.value));
                }
            }
            None if want == Want::Max => {
                return Err(format!(
                    "${fl}$ has no largest value: it grows past every local maximum"
                ))
            }
            None => {}
        }
    }
    if want != Want::Max {
        match min {
            Some(p) => {
                st.push(
                    format!(
                        "No other point gives less than ${}$, so it is the minimum value",
                        latex(&p.value)
                    ),
                    format!("\\min {fl}={}", latex(&p.value)),
                );
                parts.push(format!(
                    "\\min {fl}={}\\text{{ at }}{}",
                    super::with_approx(&p.value),
                    at_all(p)
                ));
                if want == Want::Min {
                    answer = Some(latex(&p.value));
                }
            }
            None if want == Want::Min => {
                return Err(format!(
                    "${fl}$ has no smallest value: it drops below every local minimum"
                ))
            }
            None => {}
        }
    }
    if want == Want::Both {
        // Local ones that aren't the overall maximum or minimum.
        for p in &points {
            let overall = |o: Option<&Point>| {
                o.is_some_and(|o| o.kind == p.kind && (o.number - p.number).abs() <= tol(o.number))
            };
            if overall(max) || overall(min) {
                continue;
            }
            let what = match p.kind {
                Kind::Max => "local maximum",
                Kind::Min => "local minimum",
                Kind::Neither => "critical point",
            };
            parts.push(format!(
                "\\text{{{what} }}{}\\text{{ at }}{}",
                latex(&p.value),
                family(&x, &p.at, k, v)
            ));
        }
    }
    Ok((parts.join(",\\ "), answer))
}

fn short(v: f64) -> String {
    let r = (v * 1e4).round() / 1e4;
    crate::format::value_latex(r)
}

/// The largest or smallest value of f on [a, b]: compare f at the critical
/// points inside the interval with f at its two ends.
pub(crate) fn on_interval(f: &Sym, v: &str, a: &Sym, b: &Sym, want: Want, st: &mut Steps) -> Done {
    let f = &simplify_first(f, "function", st);
    let x = name(v);
    let d = nice(&partial_derivative(
        f,
        &[v.to_owned()],
        &mut Steps::quiet(),
    )?);
    st.push(
        format!(
            "On a closed interval the extreme values are at critical points inside it or at its ends. Critical points: ${x}$ where the derivative is zero"
        ),
        format!("{}=0", latex(&d)),
    );
    let (lo, hi) = (a.value(), b.value());
    let mut candidates: Vec<Sym> = vec![a.clone(), b.clone()];
    if let Outcome::Roots(roots) = solve::solve(d.clone(), n(0), v, &mut Steps::quiet(), 0) {
        let k = integer_name(v);
        for r in roots {
            if r.has(k) {
                for i in -50..=50 {
                    let at = tidy_value(&with_k(&r, k, i));
                    let p = at.value();
                    if p > lo && p < hi {
                        candidates.push(at);
                    }
                }
            } else {
                let p = r.value();
                if p > lo && p < hi {
                    candidates.push(tidy_value(&r));
                }
            }
        }
    }
    let mut rows = Vec::new();
    let mut best: Option<(Sym, Sym, f64)> = None;
    for c in candidates.iter().take(12) {
        let val = tidy_value(&f.subs_var(v, c));
        let num = val.value();
        if !num.is_finite() {
            continue;
        }
        rows.push(format!("f\\left({}\\right)={}", latex(c), latex(&val)));
        let better = match (&best, want) {
            (None, _) => true,
            (Some((_, _, b)), Want::Min) => num < *b - 1e-12,
            (Some((_, _, b)), _) => num > *b + 1e-12,
        };
        if better {
            best = Some((c.clone(), val, num));
        }
    }
    st.push("Compare the values", rows.join(",\\quad "));
    let (at, val, _) = best.ok_or("Solve couldn't evaluate the function on this interval")?;
    let word = if want == Want::Min { "\\min" } else { "\\max" };
    let result = format!(
        "{word} f={}\\text{{ at }}{x}={}",
        super::with_approx(&val),
        latex(&at)
    );
    st.push("So", result.clone());
    Ok((result, Some(latex(&val))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_where_rounding_leaves_the_domain() {
        // sin x / x − 2|x| is 0/0 at x = 0 in floating point but joins up
        // at 1 from both sides, so x = 0 is still a maximum (as arcsin of
        // 1 + ε is at a corner on some maths libraries).
        let x = var("x");
        let f = sub(
            div(func(Func::Sin, x.clone()), x.clone()),
            mul2(n(2), func(Func::Abs, x.clone())),
        );
        assert!(f.at("x", 0.0).is_nan());
        assert!(matches!(
            kind_at(&f, &num_f64(f64::NAN), "x", 0.0),
            Kind::Max
        ));
    }
}
