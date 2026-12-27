//! Exact real and imaginary parts, and showing complex numbers.

use super::*;

// ---- Exact real and imaginary parts --------------------------------------

/// |a + bi| exactly.
pub(super) fn modulus(re: &Sym, im: &Sym) -> Sym {
    nice(&sqrt(add2(powi(re.clone(), 2), powi(im.clone(), 2))))
}

/// arg(a + bi) in (−π, π] for a number, exactly where the angle is a nice
/// one.
pub(super) fn arg_of(re: &Sym, im: &Sym) -> Option<Sym> {
    if !re.is_constant() || !im.is_constant() {
        return None;
    }
    let (a, b) = (re.value(), im.value());
    if !(a.is_finite() && b.is_finite()) || (a == 0.0 && b == 0.0) {
        return None;
    }
    let tiny = 1e-13 * a.abs().max(b.abs());
    if b.abs() <= tiny {
        return Some(if a > 0.0 { n(0) } else { pi() });
    }
    if a.abs() <= tiny {
        return Some(mul2(pi(), frac(if b > 0.0 { 1 } else { -1 }, 2)));
    }
    let base = func(Func::Atan, div(im.clone(), re.clone()));
    let out = if a > 0.0 {
        base
    } else if b > 0.0 {
        add2(base, pi())
    } else {
        sub(base, pi())
    };
    let mut out = nice(&out);
    // tan⁻¹(sin 1/cos 1) is 1: a simple fraction (of π) when it is one.
    let angle = b.atan2(a);
    for d in 1..=12i128 {
        for (unit, scale) in [(n(1), 1.0), (pi(), std::f64::consts::PI)] {
            let k = angle / scale * d as f64;
            if (k - k.round()).abs() < 1e-11 && k.round().abs() < 1e6 {
                let q = mul2(frac(k.round() as i128, d), unit);
                if latex(&q).len() < latex(&out).len() {
                    out = nice(&q);
                }
            }
        }
    }
    if let Some(known) = crate::symbolic::identify(angle) {
        if latex(&known).len() < latex(&out).len() {
            out = known;
        }
    }
    // The angle must come out as the numbers say.
    (out.is_constant() && (out.value() - b.atan2(a)).abs() < 1e-9).then_some(out)
}

pub(super) fn times((a, b): &(Sym, Sym), (c, d): &(Sym, Sym)) -> (Sym, Sym) {
    (
        sub(mul2(a.clone(), c.clone()), mul2(b.clone(), d.clone())),
        add2(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())),
    )
}

pub(super) fn quotient((a, b): &(Sym, Sym), (c, d): &(Sym, Sym)) -> (Sym, Sym) {
    let size = add2(powi(c.clone(), 2), powi(d.clone(), 2));
    let (re, im) = times(&(a.clone(), b.clone()), &(c.clone(), neg(d.clone())));
    (div(re, size.clone()), div(im, size))
}

/// e^(a + bi) = e^a (cos b + i sin b).
pub(super) fn exp_parts((a, b): &(Sym, Sym)) -> (Sym, Sym) {
    if b.is_zero() {
        return (exp(a.clone()), n(0));
    }
    let r = exp(a.clone());
    (
        mul2(r.clone(), func(Func::Cos, b.clone())),
        mul2(r, func(Func::Sin, b.clone())),
    )
}

/// The principal logarithm of a + bi, plus 2πik when `general`.
pub(super) fn log_parts(re: &Sym, im: &Sym, general: bool) -> Option<(Sym, Sym)> {
    if im.is_zero() && !re.is_constant() {
        // A real letter: ln x, taken where x > 0.
        return Some((func(Func::Ln, re.clone()), n(0)));
    }
    let r = modulus(re, im);
    let theta = match arg_of(re, im) {
        Some(t) => t,
        // ln(x + iy) with letters: the angle in the right half plane.
        None if !re.is_constant() || !im.is_constant() => {
            func(Func::Atan, div(im.clone(), re.clone()))
        }
        None => return None,
    };
    let theta = if general {
        add2(theta, mul(vec![n(2), pi(), var("k")]))
    } else {
        theta
    };
    Some((nice(&func(Func::Ln, r)), theta))
}

/// (Re s, Im s) exactly, with every letter other than i taken as real and
/// many-valued functions on their principal branch (or every branch, in k,
/// when `general`).
pub fn cparts(s: &Sym, general: bool) -> Option<(Sym, Sym)> {
    let (re, im) = parts_raw(s, general)?;
    Some((nice(&re), nice(&im)))
}

pub(super) fn parts_raw(s: &Sym, general: bool) -> Option<(Sym, Sym)> {
    Some(match s {
        Sym::Var(v) if v == "i" => (n(0), n(1)),
        Sym::Num(_) | Sym::Real(_) | Sym::Var(_) => (s.clone(), n(0)),
        Sym::Add(xs) => {
            let (mut re, mut im) = (Vec::new(), Vec::new());
            for x in xs {
                let (a, b) = parts_raw(x, general)?;
                re.push(a);
                im.push(b);
            }
            (add(re), add(im))
        }
        Sym::Mul(xs) => {
            let mut acc = (n(1), n(0));
            for x in xs {
                acc = times(&acc, &parts_raw(x, general)?);
                acc = (expand(&acc.0), expand(&acc.1));
            }
            acc
        }
        Sym::Pow(b, e) if **b == var("e") => exp_parts(&parts_raw(e, general)?),
        Sym::Pow(b, e) => {
            let w = parts_raw(b, general)?;
            if let Some(k) = e
                .as_q()
                .filter(|q| q.is_int() && q.n.abs() <= 64)
                .map(|q| q.n)
            {
                let mut acc = (n(1), n(0));
                for _ in 0..k.abs() {
                    acc = times(&acc, &w);
                    acc = (expand(&acc.0), expand(&acc.1));
                }
                return Some(if k < 0 {
                    quotient(&(n(1), n(0)), &acc)
                } else {
                    acc
                });
            }
            let p = parts_raw(e, general)?;
            let (br, bi) = (nice(&w.0), nice(&w.1));
            if bi.is_zero() && p.1.is_zero() {
                // A real power of a real number: real unless the number is
                // negative.
                if !br.is_constant() || br.value() >= 0.0 {
                    return Some((s.clone(), n(0)));
                }
            }
            if !br.is_constant() || !bi.is_constant() {
                return None;
            }
            // b^p = e^{p Log b}.
            let log = log_parts(&br, &bi, general)?;
            let w = times(&p, &log);
            exp_parts(&(expand(&w.0), expand(&w.1)))
        }
        Sym::Fn(f, a) => {
            let (x, y) = parts_raw(a, general)?;
            let (x, y) = (nice(&x), nice(&y));
            let real_arg = y.is_zero();
            match f {
                Func::Abs => (modulus(&x, &y), n(0)),
                Func::Ln if real_arg && (!x.is_constant() || x.value() > 0.0) => (s.clone(), n(0)),
                Func::Ln => log_parts(&x, &y, general)?,
                _ if real_arg => (s.clone(), n(0)),
                Func::Sin => (
                    mul2(func(Func::Sin, x.clone()), func(Func::Cosh, y.clone())),
                    mul2(func(Func::Cos, x), func(Func::Sinh, y)),
                ),
                Func::Cos => (
                    mul2(func(Func::Cos, x.clone()), func(Func::Cosh, y.clone())),
                    neg(mul2(func(Func::Sin, x), func(Func::Sinh, y))),
                ),
                Func::Sinh => (
                    mul2(func(Func::Sinh, x.clone()), func(Func::Cos, y.clone())),
                    mul2(func(Func::Cosh, x), func(Func::Sin, y)),
                ),
                Func::Cosh => (
                    mul2(func(Func::Cosh, x.clone()), func(Func::Cos, y.clone())),
                    mul2(func(Func::Sinh, x), func(Func::Sin, y)),
                ),
                Func::Tan | Func::Tanh => {
                    let (s_, c_) = if *f == Func::Tan {
                        (Func::Sin, Func::Cos)
                    } else {
                        (Func::Sinh, Func::Cosh)
                    };
                    let top = parts_raw(&func(s_, (**a).clone()), general)?;
                    let bottom = parts_raw(&func(c_, (**a).clone()), general)?;
                    quotient(&top, &bottom)
                }
                _ => return None,
            }
        }
    })
}

// ---- Showing complex numbers ----------------------------------------------

/// a + bi as one expression.
pub(super) fn rect(re: &Sym, im: &Sym) -> Sym {
    nice(&add2(re.clone(), mul2(im.clone(), var("i"))))
}

/// a + bi written with the real part first.
pub(super) fn rect_latex(re: &Sym, im: &Sym) -> String {
    if im.is_zero() {
        return latex(re);
    }
    let imag = if im.is_one() {
        "i".to_owned()
    } else if *im == n(-1) {
        "-i".to_owned()
    } else {
        let l = latex(im);
        if matches!(im, Sym::Add(_)) {
            format!("\\left({l}\\right)i")
        } else if l.ends_with("\\right)") {
            // i ln 2 rather than ln 2 · i.
            match l.strip_prefix('-') {
                Some(rest) => format!("-i{rest}"),
                None => format!("i{l}"),
            }
        } else if l.ends_with(|c: char| c.is_ascii_digit() || c == '}' || c == ' ') {
            format!("{l}i")
        } else if l.len() > 1
            && l.ends_with(|c: char| c.is_ascii_alphabetic())
            && !l[..l.len() - 1].ends_with(|c: char| c.is_ascii_alphabetic() || c == '\\')
        {
            // 2πk·i written 2πik.
            format!("{}i{}", &l[..l.len() - 1], &l[l.len() - 1..])
        } else {
            format!("{l}\\cdot i")
        }
    };
    if re.is_zero() {
        return imag;
    }
    if imag.starts_with('-') {
        format!("{}{imag}", latex(re))
    } else {
        format!("{}+{imag}", latex(re))
    }
}

/// The parts of a value when it is a number, shown a + bi; otherwise as
/// it is.
pub(super) fn rect_of(s: &Sym) -> String {
    match number_parts(s) {
        Some((a, b)) => rect_latex(&a, &b),
        None => latex(s),
    }
}

/// Whether an angle is worth showing: no tan⁻¹ of anything but a number.
pub(super) fn tidy_angle(theta: &Sym) -> bool {
    let mut ok = true;
    walk(theta, &mut |t| {
        if let Sym::Fn(Func::Atan, a) = t {
            ok &= a.as_q().is_some();
        }
    });
    ok
}

pub(super) fn wrap(s: &Sym) -> String {
    let l = latex(s);
    if matches!(s, Sym::Add(_)) {
        format!("\\left({l}\\right)")
    } else {
        l
    }
}

/// r e^{iθ}.
pub(super) fn polar_latex(r: &Sym, theta: &Sym) -> String {
    if theta.is_zero() {
        return latex(r);
    }
    let mut size = if r.is_one() { String::new() } else { wrap(r) };
    if size.ends_with('e') {
        size.push_str("\\cdot ");
    }
    let angle = latex(&nice(&mul2(theta.clone(), var("i"))));
    format!("{size}e^{{{angle}}}")
}

pub(super) fn is_plain(s: &Sym) -> bool {
    s.as_q()
        .is_some_and(|q| q.is_int() || (q.d <= 1000 && q.n.abs() < 1_000_000))
}

/// ≈ a + bi in decimals, when either part isn't plain.
pub(super) fn approx_latex(re: &Sym, im: &Sym) -> Option<String> {
    if is_plain(re) && is_plain(im) {
        return None;
    }
    let (a, b) = (re.value(), im.value());
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let short = |v: f64| {
        let r = (v * 1e4).round() / 1e4;
        crate::format::value_latex(if r == 0.0 { 0.0 } else { r })
    };
    let (sa, sb) = (short(a), short(b));
    Some(match (sa == "0", sb.as_str()) {
        (_, "0") => sa,
        (true, "1") => "i".into(),
        (true, "-1") => "-i".into(),
        (true, _) => format!("{sb}i"),
        (false, "1") => format!("{sa}+i"),
        (false, "-1") => format!("{sa}-i"),
        (false, _) if sb.starts_with('-') => format!("{sa}{sb}i"),
        (false, _) => format!("{sa}+{sb}i"),
    })
}

/// A number shown as a + bi, then r e^{iθ}, then ≈ when not plain.
pub(super) fn show_number(re: &Sym, im: &Sym) -> String {
    let mut out = rect_latex(re, im);
    if let Some(theta) = arg_of(re, im).filter(|t| !im.is_zero() && tidy_angle(t)) {
        let r = modulus(re, im);
        let polar = polar_latex(&r, &theta);
        if polar != out {
            out = format!("{out}={polar}");
        }
    }
    if let Some(a) = approx_latex(re, im) {
        out = format!("{out}\\approx {a}");
    }
    out
}

pub(super) fn value_of(s: &Sym) -> C {
    ceval(s, &|_| None)
}

/// The number's parts, or None when it isn't a number.
pub(super) fn number_parts(s: &Sym) -> Option<(Sym, Sym)> {
    let (re, im) = cparts(s, false)?;
    (re.is_constant() && im.is_constant()).then_some((re, im))
}
