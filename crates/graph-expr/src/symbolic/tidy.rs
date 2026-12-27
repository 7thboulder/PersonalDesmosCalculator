//! The last pass over a final answer: forms the everyday simplifier leaves
//! alone because they make working longer, but that make an answer shorter.
//! Each change is a step of its own.

use super::latex::latex;
use super::sym::*;
use super::{nice, Steps};

/// Rebuilds `s` bottom up, with `f` given the chance to replace each node.
pub fn map(s: &Sym, f: &dyn Fn(&Sym) -> Option<Sym>) -> Sym {
    let inner = match s {
        Sym::Add(xs) => add(xs.iter().map(|x| map(x, f)).collect()),
        Sym::Mul(xs) => mul(xs.iter().map(|x| map(x, f)).collect()),
        Sym::Pow(a, b) => pow(map(a, f), map(b, f)),
        Sym::Fn(g, a) => func(*g, map(a, f)),
        other => other.clone(),
    };
    f(&inner).unwrap_or(inner)
}

/// sin, cos and tan of odd twelfths of π as radicals: sin(π/12) = (√6 − √2)/4.
fn twelfths(s: &Sym) -> Option<Sym> {
    let Sym::Fn(g, a) = s else { return None };
    let c = pi_multiple(a)?;
    let t = c.mul(Q::int(12)).filter(|t| t.is_int())?.n.rem_euclid(24);
    if t % 2 == 0 || t % 3 == 0 {
        return None;
    }
    let r6 = sqrt(n(6));
    let r2 = sqrt(n(2));
    let low = div(sub(r6.clone(), r2.clone()), n(4)); // sin 15°
    let high = div(add2(r6, r2), n(4)); // sin 75°
                                        // sin of t twelfths of π, t odd and not a multiple of 3.
    let sin_t = |t: i128| -> Sym {
        let (sign, t) = if t >= 12 { (-1, t - 12) } else { (1, t) };
        let t = if t > 6 { 12 - t } else { t };
        mul2(n(sign), if t == 1 { low.clone() } else { high.clone() })
    };
    let sin = sin_t(t);
    let cos = sin_t((t + 6).rem_euclid(24));
    Some(match g {
        Func::Sin => sin,
        Func::Cos => cos,
        Func::Tan => div(sin, cos),
        Func::Cot => div(cos, sin),
        Func::Sec => div(n(1), cos),
        Func::Csc => div(n(1), sin),
        _ => return None,
    })
}

fn len(s: &Sym) -> usize {
    latex(s).len()
}

/// Whether `a` and `b` agree: as numbers, or as functions at a few points.
pub fn same(a: &Sym, b: &Sym) -> bool {
    let mut names = a.names();
    for v in b.names() {
        if !names.contains(&v) {
            names.push(v);
        }
    }
    let close = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0);
    if names.is_empty() {
        let (x, y) = (a.value(), b.value());
        return x.is_finite() && y.is_finite() && close(x, y);
    }
    let mut agree = 0;
    for t in [0.37, 1.29, 2.13, 3.71, -0.61, -1.83, 0.83, 5.3] {
        let env = |name: &str| {
            names
                .iter()
                .position(|v| v == name)
                .map(|k| t + 0.173 * k as f64)
        };
        let (x, y) = (a.eval(&env), b.eval(&env));
        if x.is_finite() && y.is_finite() {
            if !close(x, y) {
                return false;
            }
            agree += 1;
        }
    }
    agree >= 2
}

fn has_real(s: &Sym) -> bool {
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= matches!(t, Sym::Real(_)));
    found
}

/// Whether the bottom of `s` has a root of a number in it.
fn root_below(s: &Sym) -> bool {
    let (_, bottom) = num_den(s);
    let mut found = false;
    super::trigint::walk(&bottom, &mut |t| {
        if let Sym::Pow(b, e) = t {
            found |= b.is_constant() && e.as_q().is_some_and(|q| !q.is_int());
        }
    });
    found
}

fn count_logs(s: &Sym) -> usize {
    let mut k = 0;
    super::trigint::walk(s, &mut |t| {
        k += usize::from(matches!(t, Sym::Fn(Func::Ln, _)))
    });
    k
}

/// One simplifying rule: a rewrite of the whole answer, the words for its
/// step, and whether to keep the result.
type Rewrite = fn(&Sym) -> Option<(Sym, String)>;
type Keep = fn(&Sym, &Sym) -> bool;

fn shorter(old: &Sym, new: &Sym) -> bool {
    len(new) < len(old)
}

/// The final answer in its simplest exact form, with each change shown as
/// a step that names the rule it uses. Never trades an exact answer for a
/// decimal.
pub fn final_form(value: &Sym, st: &mut Steps) -> Sym {
    final_form_within(value, st, &|s| s.clone())
}

/// The form an answer was asked for, which the final pass must keep: a
/// factorization stays a product, an expansion or a partial fraction
/// decomposition stays a sum of its terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Factor: simplify each factor, never multiply them back out.
    Product,
    /// Expand or partial fractions: simplify each term, never put them
    /// back over one denominator or factor them.
    Sum,
}

/// [`final_form`] that keeps `shape`: each factor (or term) of `value` is
/// put in its simplest form on its own, and the pieces are put back
/// together as they were. Each step shows the whole answer.
pub fn final_form_in(value: &Sym, shape: Shape, st: &mut Steps) -> Sym {
    let pieces: Vec<Sym> = match (shape, value) {
        (Shape::Product, Sym::Mul(xs)) | (Shape::Sum, Sym::Add(xs)) => xs.clone(),
        _ => vec![value.clone()],
    };
    let join = |xs: Vec<Sym>| match shape {
        Shape::Product => mul(xs),
        Shape::Sum => add(xs),
    };
    let mut done = pieces.clone();
    for k in 0..pieces.len() {
        // In a product, a power of a factor keeps its power: (x-1)^2 has
        // its bracket simplified, not multiplied out.
        let (inner, power) = match (shape, &pieces[k]) {
            (Shape::Product, Sym::Pow(b, e)) if e.as_q().is_some() => {
                ((**b).clone(), Some((**e).clone()))
            }
            (_, p) => (p.clone(), None),
        };
        let rebuild = |x: &Sym| match &power {
            Some(e) => pow(x.clone(), e.clone()),
            None => x.clone(),
        };
        let before = done.clone();
        let whole = |x: &Sym| {
            let mut ys = before.clone();
            ys[k] = rebuild(x);
            join(ys)
        };
        let best = final_form_within(&inner, st, &whole);
        done[k] = rebuild(&best);
    }
    join(done)
}

/// [`final_form`], each step showing `wrap` of the piece being simplified.
fn final_form_within(value: &Sym, st: &mut Steps, wrap: &dyn Fn(&Sym) -> Sym) -> Sym {
    let rules: [(Rewrite, Keep); 22] = [
        (exp_of_log, shorter),
        (square_out_of_root, |old, new| len(new) <= len(old)),
        (pythagorean_root, |old, new| len(new) <= len(old)),
        (reduce_numbers, |old, new| len(new) <= len(old)),
        (perfect_square, |old, new| len(new) <= len(old)),
        (hyperbolic_of_log, |old, new| len(new) <= len(old) + 4),
        (inverse_hyperbolic_values, |old, new| {
            len(new) <= len(old) + 10
        }),
        (shifted_angles, |old, new| len(new) <= len(old)),
        (cancel_poly, shorter),
        (root_of_fraction, |old, new| len(new) <= len(old)),
        (exact_twelfths, shorter),
        (reciprocal_trig, shorter),
        (undo_inverse, shorter),
        (log_roots, |old, new| len(new) <= len(old)),
        (cancel_common, shorter),
        (gamma_rules, shorter),
        (arctan_rule, |_, _| true),
        (rationalize, |old, new| len(new) <= 2 * len(old) + 12),
        (tidy_rule, |old, new| {
            len(new) < len(old) && (root_below(old) || !root_below(new))
        }),
        (factor_rule, shorter),
        (shared_bracket, |old, new| len(new) <= len(old) + 16),
        (combine_logs, |old, new| {
            count_logs(new) < count_logs(old) && len(new) <= len(old) + 6
        }),
    ];
    let mut best = value.clone();
    // Past this size the rules cost more than they find.
    if value.size() > 300 {
        return best;
    }
    let exact = !has_real(value);
    for _ in 0..3 {
        let mut changed = false;
        for (rule, keep) in rules {
            if super::out_of_time() {
                return best;
            }
            let Some((next, note)) = deep(rule, &best) else {
                continue;
            };
            if next == best || latex(&next) == latex(&best) {
                continue;
            }
            if (exact && has_real(&next)) || !keep(&best, &next) || !same(&next, &best) {
                continue;
            }
            st.push(note, latex(&wrap(&next)));
            best = next;
            changed = true;
        }
        if !changed {
            break;
        }
    }
    best
}

/// `rule` applied to the whole of `s`, or else to the first part of it
/// (inside a function, a power or a sum) where it does something.
fn deep(rule: Rewrite, s: &Sym) -> Option<(Sym, String)> {
    if let Some(found) = rule(s) {
        if found.0 != *s {
            return Some(found);
        }
    }
    match s {
        Sym::Fn(f, a) => deep(rule, a).map(|(a2, note)| (func(*f, a2), note)),
        Sym::Pow(b, e) => {
            if let Some((b2, note)) = deep(rule, b) {
                return Some((pow(b2, (**e).clone()), note));
            }
            deep(rule, e).map(|(e2, note)| (pow((**b).clone(), e2), note))
        }
        Sym::Add(xs) | Sym::Mul(xs) => {
            for (k, x) in xs.iter().enumerate() {
                if let Some((x2, note)) = deep(rule, x) {
                    let mut ys = xs.clone();
                    ys[k] = x2;
                    return Some((
                        if matches!(s, Sym::Add(_)) {
                            add(ys)
                        } else {
                            mul(ys)
                        },
                        note,
                    ));
                }
            }
            None
        }
        _ => None,
    }
}

fn exact_twelfths(s: &Sym) -> Option<(Sym, String)> {
    let mut has = false;
    super::trigint::walk(s, &mut |t| has |= twelfths(t).is_some());
    if has {
        return Some((
            nice(&map(s, &twelfths)),
            "Use the exact values $\\sin\\frac{\\pi}{12}=\\frac{\\sqrt{6}-\\sqrt{2}}{4}$ and $\\cos\\frac{\\pi}{12}=\\frac{\\sqrt{6}+\\sqrt{2}}{4}$ and simplify".into(),
        ));
    }
    super::trigint::walk(s, &mut |t| has |= eighths(t).is_some());
    has.then(|| {
        (
            nice(&map(s, &eighths)),
            "Use the half-angle values $\\tan\\frac{\\pi}{8}=\\sqrt{2}-1$, $\\sin\\frac{\\pi}{8}=\\frac{\\sqrt{2-\\sqrt{2}}}{2}$, $\\cos\\frac{\\pi}{8}=\\frac{\\sqrt{2+\\sqrt{2}}}{2}$ and simplify".into(),
        )
    })
}

/// sin, cos, tan … of odd eighths of π (half-angle values).
fn eighths(s: &Sym) -> Option<Sym> {
    let Sym::Fn(g, a) = s else { return None };
    let c = pi_multiple(a)?;
    let t = c.mul(Q::int(8)).filter(|t| t.is_int())?.n.rem_euclid(16);
    if t % 2 == 0 {
        return None;
    }
    let r2 = sqrt(n(2));
    let low = div(sqrt(sub(n(2), r2.clone())), n(2)); // sin π/8
    let high = div(sqrt(add2(n(2), r2.clone())), n(2)); // sin 3π/8
    let sin_t = |t: i128| -> Sym {
        let (sign, t) = if t >= 8 { (-1, t - 8) } else { (1, t) };
        let t = if t > 4 { 8 - t } else { t };
        mul2(n(sign), if t == 1 { low.clone() } else { high.clone() })
    };
    // tan of t eighths: ±(√2 − 1) or ±(√2 + 1).
    let tan_t = |t: i128| -> Sym {
        let small = matches!(t.rem_euclid(8), 1 | 7);
        let sign = if matches!(t.rem_euclid(8), 1 | 3) {
            1
        } else {
            -1
        };
        let v = if small {
            sub(r2.clone(), n(1))
        } else {
            add2(r2.clone(), n(1))
        };
        mul2(n(sign), v)
    };
    let sin = sin_t(t);
    let cos = sin_t((t + 4).rem_euclid(16));
    Some(match g {
        Func::Sin => sin,
        Func::Cos => cos,
        Func::Tan => tan_t(t),
        Func::Cot => div(n(1), tan_t(t)),
        Func::Sec => div(n(1), cos),
        Func::Csc => div(n(1), sin),
        _ => return None,
    })
}

fn log_roots(s: &Sym) -> Option<(Sym, String)> {
    let mut first: Option<(Sym, Sym)> = None;
    super::trigint::walk(s, &mut |t| {
        if first.is_none() {
            if let Some(r) = log_root(t) {
                first = Some((t.clone(), r));
            }
        }
    });
    let (was, now) = first?;
    let note = match &was {
        Sym::Fn(_, a) if matches!(&now, Sym::Mul(_)) => format!(
            "Clear any root from the bottom of the log and write what is inside as a square: ${}={}$",
            latex(&Sym::Fn(Func::Ln, a.clone())),
            latex(&now)
        ),
        _ => format!(
            "Clear the root from the bottom of the log: ${}={}$",
            latex(&was),
            latex(&now)
        ),
    };
    Some((nice(&map(s, &log_root)), note))
}

fn arctan_rule(s: &Sym) -> Option<(Sym, String)> {
    arctan_pairs(s).map(|p| {
        (
            nice(&p),
            "Pair the arctangents whose arguments multiply to 1: $\\arctan a+\\arctan\\frac{1}{a}=\\frac{\\pi}{2}$ for $a>0$".into(),
        )
    })
}

fn tidy_rule(s: &Sym) -> Option<(Sym, String)> {
    Some((
        nice(s),
        "Collect like terms and write it over one denominator where that is shorter".into(),
    ))
}

/// 1/tan u as cot u (and the like), which then has exact values where
/// tan u has none: 1/tan(π/2) = cot(π/2) = 0.
fn reciprocal_trig(s: &Sym) -> Option<(Sym, String)> {
    let flip = |f: Func| match f {
        Func::Tan => Some(Func::Cot),
        Func::Cot => Some(Func::Tan),
        Func::Sin => Some(Func::Csc),
        Func::Csc => Some(Func::Sin),
        Func::Cos => Some(Func::Sec),
        Func::Sec => Some(Func::Cos),
        _ => None,
    };
    let mut first: Option<(Func, Func)> = None;
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Pow(b, e) = t else { return None };
        let k = e.as_q().filter(|q| q.is_int() && q.n < 0)?;
        let Sym::Fn(f, a) = &**b else { return None };
        let g = flip(*f)?;
        Some(powi(func(g, (**a).clone()), -k.n))
    };
    super::trigint::walk(s, &mut |t| {
        if first.is_none() && rewrite(t).is_some() {
            if let Sym::Pow(b, _) = t {
                if let Sym::Fn(f, _) = &**b {
                    first = flip(*f).map(|g| (*f, g));
                }
            }
        }
    });
    let (f, g) = first?;
    let out = nice(&map(s, &rewrite));
    let u = Sym::Fn(f, Box::new(var("u")));
    let w = Sym::Fn(g, Box::new(var("u")));
    Some((
        out,
        format!(
            "Write $\\frac{{1}}{{{}}}$ as ${}$ and use its exact value",
            latex(&u),
            latex(&w)
        ),
    ))
}

/// e^x written with exponentials: cosh, sinh and tanh.
fn hyperbolic_as_exp(s: &Sym) -> Sym {
    map(s, &|t| {
        let Sym::Fn(f, a) = t else { return None };
        let (p, m) = (exp((**a).clone()), exp(neg((**a).clone())));
        Some(match f {
            Func::Cosh => div(add2(p, m), n(2)),
            Func::Sinh => div(sub(p, m), n(2)),
            Func::Tanh => div(sub(p.clone(), m.clone()), add2(p, m)),
            _ => return None,
        })
    })
}

/// arccosh(e/2 + 1/(2e)) = 1: an inverse function of a number that is the
/// function's value at a simple number.
fn undo_inverse(s: &Sym) -> Option<(Sym, String)> {
    let forward = |f: Func| match f {
        Func::Asinh => Some(Func::Sinh),
        Func::Acosh => Some(Func::Cosh),
        Func::Atanh => Some(Func::Tanh),
        _ => None,
    };
    let undo = |t: &Sym| -> Option<Sym> {
        let Sym::Fn(f, a) = t else { return None };
        let g = forward(*f)?;
        if !a.is_constant() || a.as_q().is_some() {
            return None;
        }
        // arccosh(cosh u) = u for u ≥ 0, and the others for any u.
        if let Sym::Fn(h, inner) = &**a {
            if *h == g && (g != Func::Cosh || inner.value() >= 0.0) {
                return Some((**inner).clone());
            }
        }
        let v = t.value();
        let guess = super::recognize(v)?;
        guess.as_q()?;
        let back = hyperbolic_as_exp(&func(g, guess.clone()));
        let zero = nice(&expand(&sub(back, hyperbolic_as_exp(a))));
        zero.is_zero().then_some(guess)
    };
    let mut shown = None;
    super::trigint::walk(s, &mut |t| {
        if shown.is_none() {
            if let (Some(r), Sym::Fn(f, a)) = (undo(t), t) {
                shown = Some(format!(
                    "Undo the inverse function: ${}={}$, because ${}={}$",
                    latex(t),
                    latex(&r),
                    latex(&Sym::Fn(forward(*f).unwrap(), Box::new(r.clone()))),
                    latex(a)
                ));
            }
        }
    });
    let note = shown?;
    Some((nice(&map(s, &undo)), note))
}

/// The factor every term of `s` shares, numbers included, when there is one.
fn shared_factor(s: &Sym) -> Option<Sym> {
    let x = expand(s);
    let f = super::solve::common_factor(&x);
    let mut g: Vec<Sym> = match &f {
        Sym::Mul(fs) => fs
            .iter()
            .filter(|t| !matches!(t, Sym::Add(_)))
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    // e^{3t} + e^{4t} shares e^{3t}.
    if let Sym::Add(ts) = &x {
        let mut least: Option<(Q, Sym)> = None;
        let mut all = true;
        for t in ts {
            let found = t.factors().iter().find_map(exp_part);
            match (found, &least) {
                (Some((c, u)), None) => least = Some((c, u)),
                (Some((c, u)), Some((m, w))) if u == *w => {
                    if c < *m {
                        least = Some((c, u));
                    }
                }
                _ => {
                    all = false;
                    break;
                }
            }
        }
        if let (true, Some((c, u))) = (all, least) {
            if c > Q::ZERO {
                g.push(exp(mul2(Sym::Num(c), u)));
            }
        }
    }
    let g = mul(g);
    (!g.is_one() && !g.is_int(-1)).then_some(g)
}

/// A polynomial factor shared by the top and bottom, cancelled:
/// (x⁵ − 1)/(x − 1) = x⁴ + x³ + x² + x + 1.
pub fn cancel_poly(s: &Sym) -> Option<(Sym, String)> {
    use super::poly;
    let names = s.names();
    if names.len() != 1 {
        return None;
    }
    let v = &names[0];
    let (top, bottom) = num_den(s);
    if !bottom.has(v) {
        return None;
    }
    // The polynomial factors of each side, and the rest.
    let split = |side: &Sym| -> (Sym, Vec<Sym>) {
        let mut p = Vec::new();
        let mut other = Vec::new();
        for f in side.factors() {
            if f.has(v)
                && poly::coeffs_upto(&f, v, 4000)
                    .and_then(|c| poly::rational(&c))
                    .is_some()
            {
                p.push(f);
            } else {
                other.push(f);
            }
        }
        (expand(&mul(p)), other)
    };
    let (pt, ot) = split(&top);
    let (pb, ob) = split(&bottom);
    let qt = poly::rational(&poly::coeffs_upto(&pt, v, 4000)?)?;
    let qb = poly::rational(&poly::coeffs_upto(&pb, v, 4000)?)?;
    let g = poly::gcd_poly(&qt, &qb)?;
    if poly::deg(&g) == 0 {
        return None;
    }
    let (rt, _) = poly::divmod(&qt, &g)?;
    let (rb, _) = poly::divmod(&qb, &g)?;
    let gs = (poly::deg(&g) <= 40)
        .then(|| poly::factor(&g).map(|f| f.to_sym(v)))
        .flatten()
        .unwrap_or_else(|| poly::build(&poly::to_sym(&g), v));
    let mut up = ot;
    up.push(poly::build(&poly::to_sym(&rt), v));
    let mut down = ob;
    down.push(poly::build(&poly::to_sym(&rb), v));
    Some((
        div(mul(up), mul(down)),
        format!(
            "Cancel the common factor ${}$ from the top and bottom (where it is zero the original is undefined, but that doesn't change the value anywhere else)",
            latex(&gs)
        ),
    ))
}

/// The factors of one side of a fraction: what every term shares, then
/// the bracket that is left.
fn decompose(side: &Sym) -> Vec<Sym> {
    let fs = split_powers(side);
    if fs.iter().any(|f| matches!(f, Sym::Add(_))) && fs.len() > 1 {
        return fs
            .into_iter()
            .flat_map(|f| match &f {
                Sym::Add(_) => decompose(&f),
                _ => vec![f],
            })
            .collect();
    }
    let Some(g) = shared_factor(side) else {
        return fs;
    };
    let rest = expand(&div(side.clone(), g.clone()));
    let mut out = split_powers(&g);
    out.push(rest);
    out
}

/// e^{cu} as (c, u).
fn exp_part(f: &Sym) -> Option<(Q, Sym)> {
    let Sym::Pow(b, e) = f else { return None };
    if **b != var("e") {
        return None;
    }
    let (c, u) = split_coef(e);
    Some((c.as_q()?, u))
}

/// A fraction whose top and bottom share a factor, with it cancelled.
fn cancel_common(s: &Sym) -> Option<(Sym, String)> {
    let (top, bottom) = num_den(s);
    if bottom.is_one() || bottom.is_num() {
        return None;
    }
    let mut tf = decompose(&top);
    let mut bf = decompose(&bottom);
    let mut common: Vec<Sym> = Vec::new();
    // Whole factors (brackets compared multiplied out).
    let mut i = 0;
    while i < tf.len() {
        let f = tf[i].clone();
        if f.is_num() {
            i += 1;
            continue;
        }
        let fx = expand(&f);
        if let Some(k) = bf.iter().position(|g| *g == f || expand(g) == fx) {
            bf.remove(k);
            tf.remove(i);
            common.push(f);
        } else {
            i += 1;
        }
    }
    // e^{3t} and e^{t} share e^{t}.
    for a in tf.iter_mut() {
        let Some((c, u)) = exp_part(a) else { continue };
        for b in bf.iter_mut() {
            let Some((d, w)) = exp_part(b) else { continue };
            if w == u && c > Q::ZERO && d > Q::ZERO {
                let m = if c < d { c } else { d };
                common.push(exp(mul2(Sym::Num(m), u.clone())));
                *a = exp(mul2(Sym::Num(c.sub(m)?), u.clone()));
                *b = exp(mul2(Sym::Num(d.sub(m)?), w.clone()));
                break;
            }
        }
    }
    // And the whole numbers they share.
    let num = |fs: &[Sym]| mul(fs.iter().filter(|f| f.is_num()).cloned().collect());
    let (nt, nb) = (num(&tf), num(&bf));
    if let (Some(a), Some(b)) = (
        nt.as_q().filter(|q| q.is_int()),
        nb.as_q().filter(|q| q.is_int()),
    ) {
        let g = gcd(a.n, b.n);
        if g > 1 {
            common.push(n(g));
            tf.push(frac(1, g));
            bf.push(frac(1, g));
        }
    }
    if common.is_empty() {
        return None;
    }
    let c = mul(common);
    let out = div(mul(tf), mul(bf));
    Some((
        out,
        format!(
            "Cancel the common factor ${}$ from the top and bottom",
            latex(&c)
        ),
    ))
}

/// Factors of a product, with whole-number powers split into repeats so
/// x² shares x with x.
fn split_powers(s: &Sym) -> Vec<Sym> {
    let mut out = Vec::new();
    for f in s.factors() {
        match &f {
            Sym::Pow(b, e)
                if e.as_q()
                    .is_some_and(|q| q.is_int() && (1..=6).contains(&q.n)) =>
            {
                for _ in 0..e.as_q().unwrap().n {
                    out.push((**b).clone());
                }
            }
            _ => out.push(f.clone()),
        }
    }
    out
}

/// A number with a root below the line, written with a whole number
/// below: 1/(1 − √2) = −(1 + √2), and 1/√2 = √2/2.
fn rationalize(s: &Sym) -> Option<(Sym, String)> {
    if !s.is_constant() || !root_below(s) {
        return None;
    }
    let (top, bottom) = num_den(s);
    if let Some((p, q, d)) = surd(&bottom) {
        if p.is_zero() {
            // q√d below: times √d/√d.
            let r = sqrt(n(d));
            let out = div(expand(&mul2(top, r.clone())), mul2(Sym::Num(q), n(d)));
            return Some((
                nice(&out),
                format!(
                    "Rationalize the denominator: multiply top and bottom by ${}$",
                    latex(&r)
                ),
            ));
        }
        let conj = add2(Sym::Num(p), mul2(Sym::Num(q.neg()), sqrt(n(d))));
        let below = p.mul(p)?.sub(Q::int(d).mul(q)?.mul(q)?)?;
        if below.is_zero() {
            return None;
        }
        let out = div(expand(&mul2(top, conj.clone())), Sym::Num(below));
        return Some((
            expand(&out),
            format!(
                "Rationalize the denominator: multiply top and bottom by the conjugate ${}$",
                latex(&conj)
            ),
        ));
    }
    // A product with roots of numbers: times what makes each whole.
    let mut extra = Vec::new();
    for f in bottom.factors() {
        if let Sym::Pow(b, e) = &f {
            if let (Some(_), Some(q)) = (b.as_q(), e.as_q()) {
                if !q.is_int() && q.n > 0 {
                    let up = Q::int((q.n / q.d) + 1).sub(q)?;
                    extra.push(pow((**b).clone(), Sym::Num(up)));
                }
            }
        }
    }
    if extra.is_empty() {
        return None;
    }
    let m = mul(extra);
    let out = div(mul2(top, m.clone()), mul2(bottom, m.clone()));
    Some((
        out,
        format!(
            "Rationalize the denominator: multiply top and bottom by ${}$",
            latex(&m)
        ),
    ))
}

/// A square root of a number written with fractions inside, as
/// √(1 − 1/e), over one denominator and with the denominator out of the
/// root: √(p/q) = √(pq)/q, which can then cancel (2e√(1 − 1/e) = 2√(e(e − 1))).
/// √(4p² + 4) = 2√(p² + 1): a square that divides every whole-number
/// coefficient under a root comes out of it.
fn square_out_of_root(s: &Sym) -> Option<(Sym, String)> {
    let factor = |b: &Sym| -> Option<i128> {
        let Sym::Add(ts) = b else { return None };
        let mut g: i128 = 0;
        for t in ts {
            let c = match t {
                Sym::Num(q) => *q,
                Sym::Mul(xs) => xs
                    .iter()
                    .filter_map(|x| if let Sym::Num(q) = x { Some(*q) } else { None })
                    .fold(Q::ONE, |a, q| a.mul(q).unwrap_or(a)),
                _ => Q::ONE,
            };
            if !c.is_int() || c.n == 0 {
                return None;
            }
            let (mut a, mut b) = (g, c.n.abs());
            while b != 0 {
                (a, b) = (b, a % b);
            }
            g = a;
        }
        let mut best = 1;
        let mut k = 2;
        while k * k <= g && k < 1000 {
            if g % (k * k) == 0 {
                best = k;
            }
            k += 1;
        }
        (best > 1).then_some(best)
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| {
        if let Sym::Pow(b, e) = t {
            found |= e.as_q() == Q::new(1, 2) && factor(b).is_some();
        }
    });
    if !found {
        return None;
    }
    let out = map(s, &|t| {
        let Sym::Pow(b, e) = t else { return None };
        if e.as_q() != Q::new(1, 2) {
            return None;
        }
        let k = factor(b)?;
        Some(mul2(n(k), sqrt(expand(&div((**b).clone(), n(k * k))))))
    });
    Some((
        nice(&out),
        "Take a square factor out of the root: $\\sqrt{k^2a}=k\\sqrt{a}$".into(),
    ))
}

fn root_of_fraction(s: &Sym) -> Option<(Sym, String)> {
    if !s.is_constant() {
        return None;
    }
    let mut found = false;
    let out = map(s, &|t| {
        let Sym::Pow(b, e) = t else { return None };
        if e.as_q() != Q::new(1, 2) || !matches!(&**b, Sym::Add(_)) {
            return None;
        }
        let (p, q) = num_den(&together(b));
        if q.is_one() || q.value() <= 0.0 {
            return None;
        }
        Some(div(sqrt(expand(&mul2(p, q.clone()))), q))
    });
    super::trigint::walk(s, &mut |t| {
        if let Sym::Pow(b, e) = t {
            found |= e.as_q() == Q::new(1, 2)
                && matches!(&**b, Sym::Add(_))
                && !num_den(&together(b)).1.is_one();
        }
    });
    found.then(|| {
        (
            nice(&out),
            "Write what is under the root over one denominator and take the denominator out: $\\sqrt{\\frac{p}{q}}=\\frac{\\sqrt{pq}}{q}$".into(),
        )
    })
}

/// Γ of fractions brought together: Γ(a + 1) = aΓ(a) takes each argument
/// into (0, 1], and Γ(a)Γ(1 − a) = π/sin(πa) pairs them.
fn gamma_rules(s: &Sym) -> Option<(Sym, String)> {
    let mut args: Vec<Q> = Vec::new();
    super::trigint::walk(s, &mut |t| {
        if let Sym::Fn(Func::Gamma, a) = t {
            if let Some(q) = a.as_q() {
                if !q.is_int() && !args.contains(&q) {
                    args.push(q);
                }
            }
        }
    });
    if args.is_empty() {
        return None;
    }
    let mut notes = Vec::new();
    // Γ(a) for a > 1 as (a − 1)(a − 2)…·Γ(frac a).
    let reduce = |t: &Sym| -> Option<Sym> {
        let Sym::Fn(Func::Gamma, a) = t else {
            return None;
        };
        let q = a.as_q().filter(|q| !q.is_int())?;
        let base = Q::new(q.n.rem_euclid(q.d), q.d)?;
        if base == q {
            return None;
        }
        let mut c = Q::ONE;
        let mut k = base;
        if q > base {
            while k < q {
                c = c.mul(k)?;
                k = k.add(Q::ONE)?;
            }
            Some(mul2(Sym::Num(c), func(Func::Gamma, Sym::Num(base))))
        } else {
            while k > q {
                k = k.sub(Q::ONE)?;
                c = c.mul(k)?;
            }
            Some(div(func(Func::Gamma, Sym::Num(base)), Sym::Num(c)))
        }
    };
    let mut out = map(s, &reduce);
    if out != *s {
        notes.push("$\\Gamma(a+1)=a\\Gamma(a)$ brings each argument between 0 and 1".to_owned());
    }
    // Reflection: Γ(a) with ½ < a < 1 next to Γ(1 − a).
    let mut present: Vec<Q> = Vec::new();
    super::trigint::walk(&out, &mut |t| {
        if let Sym::Fn(Func::Gamma, a) = t {
            if let Some(q) = a.as_q() {
                if !present.contains(&q) {
                    present.push(q);
                }
            }
        }
    });
    for a in present.clone() {
        let half = Q::new(1, 2)?;
        let b = Q::ONE.sub(a)?;
        if a > half && a < Q::ONE && present.contains(&b) {
            // Γ(a) = π / (sin(πa) Γ(1 − a))
            let with = div(
                pi(),
                mul2(
                    func(Func::Sin, mul2(Sym::Num(a), pi())),
                    func(Func::Gamma, Sym::Num(b)),
                ),
            );
            out = out.subs(&func(Func::Gamma, Sym::Num(a)), &with);
            notes.push(format!(
                "Reflection formula: $\\Gamma({})\\Gamma({})=\\frac{{\\pi}}{{\\sin({}\\pi)}}$",
                latex(&Sym::Num(b)),
                latex(&Sym::Num(a)),
                latex(&Sym::Num(b))
            ));
        }
    }
    if notes.is_empty() {
        return None;
    }
    Some((nice(&out), notes.join("; ")))
}

/// A polynomial in one letter, factored when that is shorter.
fn factor_rule(s: &Sym) -> Option<(Sym, String)> {
    let names = s.names();
    if names.len() != 1 {
        return None;
    }
    let v = &names[0];
    let p = super::poly::coeffs(s, v).and_then(|c| super::poly::rational(&c))?;
    if super::poly::deg(&p) < 2 {
        return None;
    }
    let f = super::poly::factor(&p)?;
    if f.factors.len() < 2 && f.factors.iter().all(|(_, m)| *m == 1) {
        return None;
    }
    Some((f.to_sym(v), "Factor it, which is shorter".into()))
}

/// a ln p + b ln q − c ln r as one log: 2 ln 2 + 2 ln 5 − 2 ln 6 = 2 ln(5/3).
fn combine_logs(s: &Sym) -> Option<(Sym, String)> {
    let terms = s.terms();
    // Each log term as q·K·ln a, with K a constant that isn't a plain
    // number (as √2), so √2 ln p − √2 ln q combine too.
    let mut found: Vec<(Q, Sym, Sym, Sym)> = Vec::new();
    let mut rest = Vec::new();
    for t in &terms {
        let (c, r) = split_coef(t);
        let parts = r.factors();
        let logs_in: Vec<&Sym> = parts
            .iter()
            .filter(|f| matches!(f, Sym::Fn(Func::Ln, _)))
            .collect();
        let others: Vec<Sym> = parts
            .iter()
            .filter(|f| !matches!(f, Sym::Fn(Func::Ln, _)))
            .cloned()
            .collect();
        match (c.as_q(), logs_in.as_slice()) {
            (Some(q), [Sym::Fn(_, a)]) if others.iter().all(|o| o.is_constant()) => {
                found.push((q, mul(others), (**a).clone(), t.clone()))
            }
            _ => rest.push(t.clone()),
        }
    }
    // The biggest group with one K.
    let key = found
        .iter()
        .map(|(_, k, _, _)| k.clone())
        .max_by_key(|k| found.iter().filter(|(_, j, _, _)| j == k).count())?;
    let mut logs: Vec<(Q, Sym)> = Vec::new();
    for (q, k, a, t) in found {
        if k == key {
            logs.push((q, a));
        } else {
            rest.push(t);
        }
    }
    if logs.len() < 2 {
        return None;
    }
    // The common coefficient: gcd of the tops over lcm of the bottoms.
    let mut top = 0i128;
    let mut bottom = 1i128;
    for (q, _) in &logs {
        top = gcd(top, q.n);
        bottom = bottom / gcd(bottom, q.d) * q.d;
    }
    let mut g = Q::new(top, bottom)?;
    if logs.iter().all(|(q, _)| q.n < 0) {
        g = g.neg();
    }
    let constant = logs.iter().all(|(_, a)| a.is_constant());
    let mut up = Vec::new();
    let mut down = Vec::new();
    for (q, a) in &logs {
        let k = q.div(g)?;
        if !k.is_int() || k.n.abs() > 12 {
            return None;
        }
        let a = match a {
            Sym::Fn(Func::Abs, inner) => (**inner).clone(),
            other => other.clone(),
        };
        if k.n > 0 {
            up.push(powi(a, k.n));
        } else {
            down.push(powi(a, -k.n));
        }
    }
    let inside = div(mul(up), mul(down));
    let inside = if constant {
        nice(&inside)
    } else {
        nice(&inside)
    };
    let any_abs = logs.iter().any(|(_, a)| matches!(a, Sym::Fn(Func::Abs, _)));
    let inside = if any_abs && !constant {
        Sym::Fn(Func::Abs, Box::new(inside))
    } else {
        inside
    };
    if constant && !(inside.value() > 0.0) {
        return None;
    }
    // Built by hand: the usual constructor would split ln(5/3) again.
    let log = Sym::Fn(Func::Ln, Box::new(inside));
    let one = if g == Q::ONE && key.is_one() {
        log
    } else if key.is_one() {
        Sym::Mul(vec![Sym::Num(g), log])
    } else {
        let mut fs = vec![];
        if g != Q::ONE {
            fs.push(Sym::Num(g));
        }
        fs.extend(key.factors());
        fs.push(log);
        Sym::Mul(fs)
    };
    rest.push(one.clone());
    let out = if rest.len() == 1 { one } else { Sym::Add(rest) };
    Some((
        out,
        "Combine the logs into one: $a\\ln p+b\\ln q=\\ln(p^aq^b)$".into(),
    ))
}

/// c·arctan a + c·arctan b with ab = 1 and a, b > 0, as c·π/2, in a
/// constant sum (over one denominator or not).
fn arctan_pairs(s: &Sym) -> Option<Sym> {
    let (top, bottom) = num_den(s);
    let terms = expand(&top).terms();
    let split = |t: &Sym| -> Option<(Sym, f64)> {
        let (c, rest) = split_coef(t);
        let mut other = vec![c];
        let mut arg = None;
        for f in rest.factors() {
            match f {
                Sym::Fn(Func::Atan, a) if arg.is_none() && a.is_constant() => arg = Some(a.value()),
                f => other.push(f),
            }
        }
        Some((mul(other), arg?))
    };
    let mut used = vec![false; terms.len()];
    let mut out = Vec::new();
    let mut any = false;
    for i in 0..terms.len() {
        if used[i] {
            continue;
        }
        if let Some((c, a)) = split(&terms[i]) {
            let partner = (i + 1..terms.len()).find(|&j| {
                !used[j]
                    && split(&terms[j]).is_some_and(|(d, b)| {
                        d == c && a > 0.0 && b > 0.0 && (a * b - 1.0).abs() < 1e-12
                    })
            });
            if let Some(j) = partner {
                used[i] = true;
                used[j] = true;
                any = true;
                out.push(mul(vec![c, pi(), frac(1, 2)]));
                continue;
            }
        }
        used[i] = true;
        out.push(terms[i].clone());
    }
    any.then(|| div(add(out), bottom))
}

/// `p + q√d` as rationals p, q and whole d, when `s` is that.
fn surd(s: &Sym) -> Option<(Q, Q, i128)> {
    let mut p = Q::ZERO;
    let mut q = Q::ZERO;
    let mut d = 0;
    for t in expand(s).terms() {
        match &t {
            Sym::Num(x) => p = p.add(*x)?,
            _ => {
                let (c, rest) = split_coef(&t);
                let Sym::Pow(b, e) = &rest else { return None };
                let (Some(b), true) = (b.as_q(), e.as_q() == Some(Q::new(1, 2)?)) else {
                    return None;
                };
                if !b.is_int() || (d != 0 && d != b.n) {
                    return None;
                }
                d = b.n;
                q = q.add(c.as_q()?)?;
            }
        }
    }
    (d != 0).then_some((p, q, d))
}

/// ln of a number with a root in it, tidier: the bottom's root cleared
/// with its conjugate, and a perfect square inside taken out as a factor 2.
fn log_root(s: &Sym) -> Option<Sym> {
    let Sym::Fn(Func::Ln, a) = s else { return None };
    if !a.is_constant() || a.value() <= 0.0 {
        return None;
    }
    let (top, bottom) = num_den(a);
    let (p, q, d) = match (surd(&top), surd(&bottom)) {
        (Some((p, q, d)), None) if bottom.as_q().is_some() => {
            let b = bottom.as_q()?;
            (p.div(b)?, q.div(b)?, d)
        }
        (t, Some((bp, bq, d))) => {
            // (top)(bp − bq√d)/(bp² − d·bq²)
            let (tp, tq) = match t {
                Some((tp, tq, td)) if td == d => (tp, tq),
                None => (top.as_q()?, Q::ZERO),
                _ => return None,
            };
            let den = bp.mul(bp)?.sub(Q::int(d).mul(bq)?.mul(bq)?)?;
            let np = tp.mul(bp)?.sub(Q::int(d).mul(tq)?.mul(bq)?)?;
            let nq = tq.mul(bp)?.sub(tp.mul(bq)?)?;
            (np.div(den)?, nq.div(den)?, d)
        }
        _ => return None,
    };
    let rebuilt = |p: Q, q: Q| add2(Sym::Num(p), mul2(Sym::Num(q), sqrt(n(d))));
    // p + q√d = (a + b√d)² for small whole a, b.
    for a in -20i128..=20 {
        for b in 1i128..=20 {
            let (a2, b2) = (Q::int(a * a + d * b * b), Q::int(2 * a * b));
            if a2 == p && b2 == q {
                let base = rebuilt(Q::int(a), Q::int(b));
                if base.value() > 0.0 {
                    return Some(mul2(n(2), func(Func::Ln, base)));
                }
            }
        }
    }
    if q.is_zero() {
        return Some(func(Func::Ln, Sym::Num(p)));
    }
    // Otherwise only clearing the bottom helps.
    bottom
        .as_q()
        .is_none()
        .then(|| func(Func::Ln, rebuilt(p, q)))
}

/// sinh, cosh and tanh of c·ln u are powers of u:
/// sinh(c ln u) = (u^c − u^{−c})/2, cosh(c ln u) = (u^c + u^{−c})/2.
fn hyperbolic_of_log(s: &Sym) -> Option<(Sym, String)> {
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Fn(f @ (Func::Sinh | Func::Cosh | Func::Tanh), a) = t else {
            return None;
        };
        let (c, rest) = split_coef(a);
        let Sym::Fn(Func::Ln, u) = &rest else {
            return None;
        };
        let up = pow((**u).clone(), c.clone());
        let down = pow((**u).clone(), neg(c));
        Some(match f {
            Func::Sinh => div(sub(up, down), n(2)),
            Func::Cosh => div(add2(up, down), n(2)),
            _ => div(sub(up.clone(), down.clone()), add2(up, down)),
        })
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    if !found {
        return None;
    }
    Some((
        nice(&map(s, &rewrite)),
        "Write hyperbolic functions of a log as powers: $\\sinh(\\ln u)=\\frac{u-u^{-1}}{2}$, $\\cosh(\\ln u)=\\frac{u+u^{-1}}{2}$".into(),
    ))
}

/// sin(iz) = i sinh z, cos(iz) = cosh z, tan(iz) = i tanh z (and the
/// same for sinh, cosh, tanh of iz): trig of an imaginary argument.
pub(crate) fn imaginary_arguments(s: &Sym) -> Option<Sym> {
    let i = var("i");
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Fn(f, a) = t else { return None };
        if !a.has("i") {
            return None;
        }
        let z = nice(&mul2((**a).clone(), neg(i.clone())));
        if z.has("i") {
            return None;
        }
        Some(match f {
            Func::Sin => mul2(i.clone(), func(Func::Sinh, z)),
            Func::Cos => func(Func::Cosh, z),
            Func::Tan => mul2(i.clone(), func(Func::Tanh, z)),
            Func::Sinh => mul2(i.clone(), func(Func::Sin, z)),
            Func::Cosh => func(Func::Cos, z),
            Func::Tanh => mul2(i.clone(), func(Func::Tan, z)),
            _ => return None,
        })
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    found.then(|| nice(&map(s, &rewrite)))
}

/// Trig of u + kπ/2 as trig of u: sin(u + π/2) = cos u, cos(u + π) = −cos u, …
pub(crate) fn shifted_angles(s: &Sym) -> Option<(Sym, String)> {
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Fn(f, a) = t else { return None };
        if !matches!(
            f,
            Func::Sin | Func::Cos | Func::Tan | Func::Cot | Func::Sec | Func::Csc
        ) {
            return None;
        }
        let Sym::Add(terms) = &**a else { return None };
        let mut quarter: Option<i128> = None;
        let mut rest = Vec::new();
        for x in terms {
            match pi_multiple(x)
                .and_then(|q| q.mul(Q::int(2)))
                .filter(|q| q.is_int())
            {
                Some(q) if quarter.is_none() && !q.is_zero() => quarter = Some(q.n.rem_euclid(4)),
                _ => rest.push(x.clone()),
            }
        }
        let k = quarter?;
        let u = add(rest);
        // A plain number left over is no simpler shifted; arctan(4/3) is,
        // as its sine and cosine are exact.
        if u.as_q().is_some() || (u.is_constant() && !has_inverse_trig(&u)) {
            return None;
        }
        let (sin, cos) = (func(Func::Sin, u.clone()), func(Func::Cos, u.clone()));
        // sin and cos of u + kπ/2.
        let (s2, c2) = match k {
            0 => (sin, cos),
            1 => (cos, neg(sin)),
            2 => (neg(sin), neg(cos)),
            _ => (neg(cos), sin),
        };
        Some(nice(&match f {
            Func::Sin => s2,
            Func::Cos => c2,
            Func::Tan => div(s2, c2),
            Func::Cot => div(c2, s2),
            Func::Sec => div(n(1), c2),
            _ => div(n(1), s2),
        }))
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    found.then(|| {
        (
            nice(&map(s, &rewrite)),
            "Shift the angle: adding a multiple of $\\frac{\\pi}{2}$ swaps sine and cosine ($\\sin(u+\\frac{\\pi}{2})=\\cos u$, $\\cos(u+\\frac{\\pi}{2})=-\\sin u$)".into(),
        )
    })
}

fn has_inverse_trig(s: &Sym) -> bool {
    let mut found = false;
    super::trigint::walk(s, &mut |t| {
        found |= matches!(t, Sym::Fn(Func::Atan | Func::Asin | Func::Acos, _))
    });
    found
}

/// Inverse hyperbolic functions of numbers as logarithms:
/// arcsinh a = ln(a + √(a²+1)), arccosh a = ln(a + √(a²−1)) for a ≥ 1,
/// arctanh a = ½ ln((1+a)/(1−a)) for |a| < 1. So arccosh 1 = 0.
fn inverse_hyperbolic_values(s: &Sym) -> Option<(Sym, String)> {
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Fn(f, a) = t else { return None };
        if !a.is_constant() || a.size() > 12 {
            return None;
        }
        let x = (**a).clone();
        let v = x.value();
        let sq = |c: i128| sqrt(nice(&expand(&add2(powi(x.clone(), 2), n(c)))));
        Some(nice(&match f {
            Func::Asinh => func(Func::Ln, add2(x.clone(), sq(1))),
            Func::Acosh if v >= 1.0 => func(Func::Ln, add2(x.clone(), sq(-1))),
            Func::Atanh if v.abs() < 1.0 => mul2(
                frac(1, 2),
                func(Func::Ln, div(add2(n(1), x.clone()), sub(n(1), x.clone()))),
            ),
            _ => return None,
        }))
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    found.then(|| {
        (
            nice(&map(s, &rewrite)),
            "Inverse hyperbolic values as logarithms: $\\operatorname{arcsinh}a=\\ln\\left(a+\\sqrt{a^{2}+1}\\right)$, $\\operatorname{arccosh}a=\\ln\\left(a+\\sqrt{a^{2}-1}\\right)$".into(),
        )
    })
}

/// (−70π − 92)/4: the whole numbers on top and the bottom share 2, so it
/// is (−35π − 46)/2, or −35π/2 − 23 when that is shorter.
fn reduce_numbers(s: &Sym) -> Option<(Sym, String)> {
    let (top, bottom) = num_den(s);
    let d = bottom.as_q()?;
    if !d.is_int() || d.n.abs() <= 1 {
        return None;
    }
    let Sym::Add(ts) = &top else { return None };
    let mut g = d.n.abs();
    for t in ts {
        let (c, _) = split_coef(t);
        let q = c.as_q()?;
        if !q.is_int() {
            return None;
        }
        g = gcd(g, q.n.abs());
    }
    if g <= 1 {
        return None;
    }
    let reduced_top = add(ts.iter().map(|t| div(t.clone(), n(g))).collect());
    let together = div(reduced_top, n(d.n / g));
    let apart = nice(&expand(&together));
    let best = if len(&apart) < len(&together) {
        apart
    } else {
        together
    };
    Some((
        best,
        format!("Cancel the common factor ${g}$ of the top and the bottom"),
    ))
}

/// A quadratic in one constant that is a perfect square, as
/// π² + 42π + 441 = (π + 21)², written as the square.
fn perfect_square(s: &Sym) -> Option<(Sym, String)> {
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Add(ts) = t else { return None };
        if ts.len() != 3 || !t.is_constant() {
            return None;
        }
        // The one symbol it is a polynomial in: π, e or a root.
        let mut base: Option<Sym> = None;
        for x in ts {
            let (_, rest) = split_coef(x);
            let b = match &rest {
                Sym::Pow(b, e) if e.is_int(2) => (**b).clone(),
                r if r.is_one() => continue,
                r => r.clone(),
            };
            if base.as_ref().is_some_and(|c| *c != b) {
                return None;
            }
            base = Some(b);
        }
        let b = base?;
        let u = "u__sq";
        let p = t.subs(&b, &var(u));
        let c = super::poly::coeffs(&nice(&expand(&p)), u)?;
        let [c0, c1, c2] = c.as_slice() else {
            return None;
        };
        let (c0, c1, c2) = (c0.as_q()?, c1.as_q()?, c2.as_q()?);
        // a²u² + 2abu + b²: a = √c2, b = c1/(2a).
        let a = Q::from_f64(c2.to_f64().sqrt())?;
        if a.mul(a)? != c2 || a.is_zero() {
            return None;
        }
        let bb = c1.div(a.mul(Q::int(2))?)?;
        if bb.mul(bb)? != c0 {
            return None;
        }
        Some(powi(add2(mul2(Sym::Num(a), b.clone()), Sym::Num(bb)), 2))
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    found.then(|| {
        (
            map(s, &rewrite),
            "Spot a perfect square: $a^{2}+2ab+b^{2}=\\left(a+b\\right)^{2}$".into(),
        )
    })
}

/// A bracket every term on top shares, as (π + 21) in
/// cos c (π + 21)² + 2π sin c (π + 21): taken out in front.
fn shared_bracket(s: &Sym) -> Option<(Sym, String)> {
    let (top, bottom) = num_den(s);
    let (c, top) = split_coef(&top);
    let Sym::Add(ts) = &top else { return None };
    if ts.len() < 2 {
        return None;
    }
    let common = super::solve::common_factor(&top);
    let Sym::Mul(fs) = &common else { return None };
    // Only a bracket (a sum, or a power of one) counts: numbers and
    // single letters come out anyway.
    let in_every_term = |b: &Sym| {
        ts.iter().all(|t| {
            t.factors()
                .iter()
                .any(|f| f == b || matches!(f, Sym::Pow(c, _) if **c == *b))
        })
    };
    let bracket = fs.iter().any(|f| match f {
        Sym::Add(_) => in_every_term(f),
        Sym::Pow(b, _) => matches!(&**b, Sym::Add(_)) && in_every_term(b),
        _ => false,
    });
    if !bracket {
        return None;
    }
    Some((
        div(mul2(c, common), bottom),
        "Take out the bracket the terms share".into(),
    ))
}

/// √(1 − sin²u) = |cos u|, √(1 − cos²u) = |sin u|, √(1 + tan²u) = |sec u|
/// (and a common factor out front: √(4 − 4sin²u) = 2|cos u|).
fn pythagorean_root(s: &Sym) -> Option<(Sym, String)> {
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Pow(b, e) = t else { return None };
        if e.as_q() != Q::new(1, 2) {
            return None;
        }
        let Sym::Add(ts) = &**b else { return None };
        let [p, q] = ts.as_slice() else { return None };
        let (c, rest) = if p.is_num() { (p, q) } else { (q, p) };
        let c = c.as_q()?;
        let (k, sq) = split_coef(rest);
        let k = k.as_q()?;
        let Sym::Pow(f, two) = &sq else { return None };
        if !two.is_int(2) || c.is_zero() || c.to_f64() < 0.0 {
            return None;
        }
        let Sym::Fn(g, u) = &**f else { return None };
        let u = (**u).clone();
        let other = match (g, k == c.neg(), k == c) {
            (Func::Sin, true, _) => func(Func::Cos, u),
            (Func::Cos, true, _) => func(Func::Sin, u),
            (Func::Tan, _, true) => func(Func::Sec, u),
            (Func::Sinh, _, true) => return Some(mul2(sqrt(Sym::Num(c)), func(Func::Cosh, u))),
            _ => return None,
        };
        Some(mul2(sqrt(Sym::Num(c)), func(Func::Abs, other)))
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    found.then(|| {
        (
            nice(&map(s, &rewrite)),
            "Pythagorean identity under the root: $1-\\sin^{2}u=\\cos^{2}u$, and $\\sqrt{\\cos^{2}u}=\\left|\\cos u\\right|$".into(),
        )
    })
}

/// e^{u ln v} = vᵘ: e^{x ln x} is xˣ.
fn exp_of_log(s: &Sym) -> Option<(Sym, String)> {
    let rewrite = |t: &Sym| -> Option<Sym> {
        let Sym::Pow(b, e) = t else { return None };
        if **b != var("e") {
            return None;
        }
        let fs = e.factors();
        let k = fs.iter().position(|f| matches!(f, Sym::Fn(Func::Ln, _)))?;
        let Sym::Fn(_, base) = &fs[k] else {
            return None;
        };
        let rest: Vec<Sym> = fs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != k)
            .map(|(_, f)| f.clone())
            .collect();
        Some(pow((**base).clone(), mul(rest)))
    };
    let mut found = false;
    super::trigint::walk(s, &mut |t| found |= rewrite(t).is_some());
    found.then(|| (map(s, &rewrite), "Write $e^{u\\ln v}$ as $v^{u}$".into()))
}
