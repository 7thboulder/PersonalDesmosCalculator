//! Antiderivatives, found the way they are taught: a table of standard
//! integrals, linearity, substitution, partial fractions and integration
//! by parts, with each move written into the steps.

use super::diff::{derivative, paren};
use super::latex::{latex, name};
use super::poly;
use super::sym::*;
use super::trigint;
use super::{nice, out_of_time, Steps};

/// `\int_a^b u\,dx`.
pub fn di(u: &Sym, v: &str, a: &str, b: &str) -> String {
    ii(u, v).replacen("\\int ", &format!("\\int_{{{a}}}^{{{b}}}"), 1)
}

/// `\int u\,dx`.
pub fn ii(u: &Sym, v: &str) -> String {
    let body = if matches!(u, Sym::Add(_)) {
        format!("\\left({}\\right)", latex(u))
    } else {
        latex(u)
    };
    format!("\\int {body}\\ d{}", name(v))
}

/// An antiderivative of `e` in `v` (without the + C), if one is found.
pub fn antiderivative(e: &Sym, v: &str, st: &mut Steps) -> Option<Sym> {
    let mark = st.mark();
    let r = integ(e, v, st, 0)?;
    // Never show an answer whose derivative isn't the integrand.
    if !trigint::same_derivative(&r, e, v) && trigint::checkable(e, v) {
        st.undo(mark);
        return None;
    }
    Some(r)
}

pub(super) fn integ(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    if depth > 8 || out_of_time() {
        return None;
    }
    if !e.has(v) {
        let r = mul2(e.clone(), var(v));
        st.push(
            "The integral of a constant c is cx",
            format!("{}={}", ii(e, v), latex(&r)),
        );
        return Some(r);
    }
    if let Some((r, note)) = table(e, v).or_else(|| elliptic(e, v)) {
        st.push(note, format!("{}={}", ii(e, v), latex(&r)));
        return Some(r);
    }
    // A sum like xˣ + xˣ ln x whose terms have no antiderivatives of
    // their own, but that is the derivative of xˣ.
    if depth <= 2 && matches!(e, Sym::Add(_)) {
        if let Some(r) = derivative_of_part(e, v, st) {
            return Some(r);
        }
    }
    match e {
        Sym::Add(ts) => {
            let mark = st.mark();
            let parts: Vec<String> = ts.iter().map(|t| ii(t, v)).collect();
            st.push(
                "Integrate term by term",
                format!("{}={}", ii(e, v), parts.join("+")),
            );
            let mut out = Vec::new();
            for t in ts {
                match integ(t, v, st, depth + 1) {
                    Some(r) => out.push(r),
                    None => {
                        st.undo(mark);
                        return rational(e, v, st, depth);
                    }
                }
            }
            return Some(add(out));
        }
        Sym::Mul(fs) if fs.iter().any(|f| !f.has(v)) => {
            let (constant, varying): (Vec<Sym>, Vec<Sym>) =
                fs.iter().cloned().partition(|f| !f.has(v));
            let c = mul(constant);
            let rest = mul(varying);
            let mark = st.mark();
            if c.is_int(-1) {
                st.push(
                    "Take the minus sign outside the integral",
                    format!("{}=-{}", ii(e, v), ii(&rest, v)),
                );
            } else {
                st.push(
                    format!("Take the constant ${}$ outside the integral", latex(&c)),
                    format!("{}={}{}", ii(e, v), paren(&c), ii(&rest, v)),
                );
            }
            if let Some(r) = integ(&rest, v, st, depth + 1) {
                return Some(mul2(c, r));
            }
            st.undo(mark);
            return None;
        }
        _ => {}
    }
    // Products of polynomials multiply out first.
    if poly::coeffs(e, v).is_some() {
        let x = expand(e);
        if x != *e {
            let mark = st.mark();
            st.push("Multiply out", format!("{}={}", ii(e, v), ii(&x, v)));
            if let Some(r) = integ(&x, v, st, depth + 1) {
                return Some(r);
            }
            st.undo(mark);
        }
    }
    if let Some(r) = odd_power(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = gaussian_moment(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = exp_trig(e, v, st) {
        return Some(r);
    }
    // xᵏeᵃˣ: straight to parts, not a substitution u = eᵃˣ that only
    // turns it into lnᵏu.
    if let Some((m, _, b)) = super::ode::uc_shape(e, v) {
        if m >= 3 && b.is_zero() {
            if let Some(r) = tabular(e, v, m) {
                st.push(
                    format!(
                        "Integrate by parts {m} times (tabular method): differentiate ${}$ down to a constant and integrate the exponential each time, with alternating signs",
                        latex(&powi(var(v), m as i128))
                    ),
                    format!("{}={}", ii(e, v), latex(&r)),
                );
                return Some(r);
            }
        }
        if m >= 1 && b.is_zero() {
            if let Some(r) = parts(e, v, st, depth) {
                return Some(r);
            }
        }
    }
    if let Some(r) = trigint::trig_products(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = trigint::trig_power(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = substitution(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = derivative_of_part(e, v, st) {
        return Some(r);
    }
    if let Some(r) = quadratic_power(e, v, st) {
        return Some(r);
    }
    if let Some(r) = rational(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = trigint::trig_sub(e, v, st, depth) {
        return Some(r);
    }
    if let Some(r) = parts(e, v, st, depth) {
        return Some(r);
    }
    let x = expand(e);
    if x != *e && x.size() <= 4 * e.size() + 8 {
        let mark = st.mark();
        st.push("Multiply out", format!("{}={}", ii(e, v), ii(&x, v)));
        if let Some(r) = integ(&x, v, st, depth + 1) {
            return Some(r);
        }
        st.undo(mark);
    }
    // Simpler forms of the same thing.
    let w = together(e);
    if w != *e && rational_in(&w, v) && !rational_in(e, v) {
        let mark = st.mark();
        st.push(
            "Write it as one fraction",
            format!("{}={}", ii(e, v), ii(&w, v)),
        );
        if let Some(r) = integ(&w, v, st, depth + 1) {
            return Some(r);
        }
        st.undo(mark);
    }
    if trigint::has_trig(e) {
        let w = trigint::to_sin_cos(e);
        if w != *e && depth < 6 {
            let mark = st.mark();
            st.push(
                "Write everything with sin and cos",
                format!("{}={}", ii(e, v), ii(&w, v)),
            );
            if let Some(r) = integ(&w, v, st, depth + 1) {
                return Some(r);
            }
            st.undo(mark);
        }
        if let Some(r) = trigint::tan_sub(e, v, st, depth) {
            return Some(r);
        }
        if let Some(r) = trigint::weierstrass(e, v, st, depth) {
            return Some(r);
        }
    }
    trigint::hyperbolic(e, v, st, depth)
}

/// Whether the bottom of `e` is a power of one linear factor, like (2x + 1)³.
fn over_linear_power(e: &Sym, v: &str) -> bool {
    let (_, bottom) = num_den(e);
    let varying: Vec<Sym> = bottom.factors().into_iter().filter(|f| f.has(v)).collect();
    match varying.as_slice() {
        [] => true,
        [Sym::Pow(b, _)] => linear(b, v).is_some(),
        [f] => linear(f, v).is_some(),
        _ => false,
    }
}

/// Whether `e` is a ratio of polynomials in `v` with rational coefficients.
pub(super) fn rational_in(e: &Sym, v: &str) -> bool {
    let (top, bottom) = num_den(e);
    [top, bottom].iter().all(|p| {
        poly::coeffs(p, v)
            .and_then(|c| poly::rational(&c))
            .is_some()
    })
}

/// The standard integrals, for the variable on its own.
/// (√(a + b sin²x))^{±1} with constants a > 0 and b, or the same with
/// cos²x: the incomplete elliptic integrals E(x, k) and F(x, k), with
/// a + b sin²x = a(1 − k² sin²x).
fn elliptic(e: &Sym, v: &str) -> Option<(Sym, String)> {
    let Sym::Pow(inside, p) = e else {
        return None;
    };
    let p = p.as_q()?;
    let up = if p == Q::new(1, 2)? {
        true
    } else if p == Q::new(-1, 2)? {
        false
    } else {
        return None;
    };
    let x = var(v);
    let mut constant = Q::ZERO;
    let mut b = None;
    let mut cos = false;
    for t in inside.terms() {
        if let Some(q) = t.as_q() {
            constant = constant.add(q)?;
            continue;
        }
        let (c, rest) = split_coef(&t);
        let c = c.as_q()?;
        match &rest {
            Sym::Pow(base, two) if two.is_int(2) && b.is_none() => match &**base {
                Sym::Fn(Func::Sin, a) if **a == x => b = Some(c),
                Sym::Fn(Func::Cos, a) if **a == x => {
                    b = Some(c);
                    cos = true;
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    let b = b?;
    if constant.cmp_zero() != std::cmp::Ordering::Greater || b.is_zero() {
        return None;
    }
    // a + b sin²x = a(1 − m sin²x); with cos²x, x → π/2 − x turns it into
    // the sine form, so the antiderivative is −F(π/2 − x) (or −E).
    let mq = b.neg().div(constant)?;
    if mq.cmp_zero() != std::cmp::Ordering::Greater || mq >= Q::ONE {
        return None;
    }
    let m = Order::of(mq)?;
    let a = Sym::Num(constant);
    let k = latex(&modulus(m));
    let amp = if cos { sub(div(pi(), n(2)), x) } else { x };
    let (r, what) = if up {
        (
            mul2(sqrt(a.clone()), func(Func::EllipticEInc(m), amp)),
            "second",
        )
    } else {
        (div(func(Func::EllipticF(m), amp), sqrt(a.clone())), "first")
    };
    let r = if cos { neg(r) } else { r };
    let pulled = if constant == Q::ONE {
        String::new()
    } else {
        format!(" after taking out ${}$", latex(&a))
    };
    let trig = if cos { "\\cos" } else { "\\sin" };
    let sub_note = if cos {
        format!(
            " (substituting ${0}\\to\\frac{{\\pi}}{{2}}-{0}$ turns $\\cos$ into $\\sin$)",
            name(v)
        )
    } else {
        String::new()
    };
    Some((
        r,
        format!(
            "Elliptic integral of the {what} kind: written as $\\sqrt{{1-k^{{2}}{trig}^{{2}}{}}}${pulled}, with $k={k}${sub_note}; it has no elementary antiderivative",
            name(v)
        ),
    ))
}

fn table(e: &Sym, v: &str) -> Option<(Sym, String)> {
    let x = var(v);
    let is_x = |s: &Sym| *s == x;
    let ln_abs = |s: Sym| func(Func::Ln, func(Func::Abs, s));
    let f = |g: Func| func(g, x.clone());
    let out = |r: Sym, note: &str| Some((r, note.to_owned()));
    // e^{ax² + bx + c}: completing the square gives erf (a < 0) or erfi
    // (a > 0), the Gaussian integral.
    if let Sym::Pow(b, k) = e {
        if **b == var("e") {
            if let Some(c) =
                poly::coeffs(k, v).filter(|c| c.len() == 3 && c.iter().all(Sym::is_constant))
            {
                let (a, bb, cc) = (c[2].clone(), c[1].clone(), c[0].clone());
                let av = a.value();
                if av != 0.0 && av.is_finite() {
                    let r = sqrt(if av < 0.0 { neg(a.clone()) } else { a.clone() });
                    let shift = add2(x.clone(), div(bb.clone(), mul2(n(2), a.clone())));
                    let outside = exp(sub(cc, div(powi(bb, 2), mul2(n(4), a.clone()))));
                    let (g, note) = if av < 0.0 {
                        (Func::Erf, "Complete the square in the exponent: the Gaussian integral $\\int e^{-a^{2}u^{2}}du=\\frac{\\sqrt{\\pi}}{2a}\\operatorname{erf}(au)$")
                    } else {
                        (Func::Erfi, "Complete the square in the exponent: $\\int e^{a^{2}u^{2}}du=\\frac{\\sqrt{\\pi}}{2a}\\operatorname{erfi}(au)$")
                    };
                    let res = mul(vec![
                        div(sqrt(pi()), mul2(n(2), r.clone())),
                        outside,
                        func(g, mul2(r, shift)),
                    ]);
                    return out(super::nice(&res), note);
                }
            }
        }
    }
    match e {
        Sym::Var(_) => out(
            div(powi(x.clone(), 2), n(2)),
            "Power rule: raise the power by one and divide by the new power",
        ),
        Sym::Pow(b, k) if is_x(b) && !k.has(v) => {
            if k.is_int(-1) {
                out(ln_abs(x.clone()), "The integral of 1/x is ln|x|")
            } else {
                let k1 = add2((**k).clone(), n(1));
                out(
                    div(pow(x.clone(), k1.clone()), k1),
                    "Power rule: raise the power by one and divide by the new power",
                )
            }
        }
        Sym::Pow(b, k) if is_x(k) && !b.has(v) => {
            if **b == var("e") {
                out(e.clone(), "The integral of eˣ is eˣ")
            } else {
                out(
                    div(e.clone(), func(Func::Ln, (**b).clone())),
                    "The integral of aˣ is aˣ/ln a",
                )
            }
        }
        Sym::Fn(g, a) if is_x(a) => match g {
            Func::Sin => out(neg(f(Func::Cos)), "The integral of sin x is -cos x"),
            Func::Cos => out(f(Func::Sin), "The integral of cos x is sin x"),
            Func::Tan => out(
                neg(ln_abs(f(Func::Cos))),
                "The integral of tan x is -ln|cos x|",
            ),
            Func::Cot => out(ln_abs(f(Func::Sin)), "The integral of cot x is ln|sin x|"),
            Func::Sec => out(
                ln_abs(add2(f(Func::Sec), f(Func::Tan))),
                "The integral of sec x is ln|sec x + tan x|",
            ),
            Func::Csc => out(
                neg(ln_abs(add2(f(Func::Csc), f(Func::Cot)))),
                "The integral of csc x is -ln|csc x + cot x|",
            ),
            Func::Sinh => out(f(Func::Cosh), "The integral of sinh x is cosh x"),
            Func::Cosh => out(f(Func::Sinh), "The integral of cosh x is sinh x"),
            Func::Tanh => out(
                func(Func::Ln, f(Func::Cosh)),
                "The integral of tanh x is ln(cosh x)",
            ),
            Func::Sign => out(
                f(Func::Abs),
                "The integral of sgn x is |x|: its slope is −1 left of 0 and 1 right of it",
            ),
            _ => None,
        },
        Sym::Pow(b, k) => {
            let Sym::Fn(g, a) = &**b else {
                return quadratic_roots(e, v);
            };
            if !is_x(a) {
                return None;
            }
            match (g, k.as_q()?.n, k.as_q()?.d) {
                (Func::Cos, -2, 1) | (Func::Sec, 2, 1) => {
                    out(f(Func::Tan), "The integral of sec²x is tan x")
                }
                (Func::Sin, -2, 1) | (Func::Csc, 2, 1) => {
                    out(neg(f(Func::Cot)), "The integral of csc²x is -cot x")
                }
                (Func::Cosh, -2, 1) => out(f(Func::Tanh), "The integral of sech²x is tanh x"),
                (Func::Sin, 2, 1) => out(
                    sub(
                        div(x.clone(), n(2)),
                        div(func(Func::Sin, mul2(n(2), x.clone())), n(4)),
                    ),
                    "Use sin²x = (1 - cos 2x)/2, then integrate each part",
                ),
                (Func::Cos, 2, 1) => out(
                    add2(
                        div(x.clone(), n(2)),
                        div(func(Func::Sin, mul2(n(2), x.clone())), n(4)),
                    ),
                    "Use cos²x = (1 + cos 2x)/2, then integrate each part",
                ),
                (Func::Tan, 2, 1) => out(
                    sub(f(Func::Tan), x.clone()),
                    "Use tan²x = sec²x - 1, then integrate each part",
                ),
                (Func::Cot, 2, 1) => out(
                    neg(add2(f(Func::Cot), x.clone())),
                    "Use cot²x = csc²x - 1, then integrate each part",
                ),
                _ => None,
            }
        }
        Sym::Mul(fs) if fs.len() == 2 => {
            let has = |g: Func| fs.contains(&f(g));
            if has(Func::Sec) && has(Func::Tan) {
                out(f(Func::Sec), "The integral of sec x tan x is sec x")
            } else if has(Func::Csc) && has(Func::Cot) {
                out(neg(f(Func::Csc)), "The integral of csc x cot x is -csc x")
            } else if fs.contains(&powi(x.clone(), -1)) && has(Func::Sin) {
                out(
                    f(Func::Si),
                    "The integral of sin x/x has no elementary form: it is the sine integral, $\\int\\frac{\\sin x}{x}dx=\\operatorname{Si}(x)$",
                )
            } else if fs.contains(&powi(x.clone(), -1)) && has(Func::Cos) {
                out(
                    f(Func::Ci),
                    "The integral of cos x/x has no elementary form: it is the cosine integral, $\\int\\frac{\\cos x}{x}dx=\\operatorname{Ci}(x)$",
                )
            } else if fs.contains(&powi(x.clone(), -1)) && fs.contains(&exp(x.clone())) {
                out(
                    f(Func::Ei),
                    "The integral of eˣ/x has no elementary form: it is the exponential integral, $\\int\\frac{e^x}{x}dx=\\operatorname{Ei}(x)$",
                )
            } else {
                None
            }
        }
        _ => None,
    }
}

/// 1/(x² + c), 1/√(c - x²) and 1/√(x² + c).
fn quadratic_roots(e: &Sym, v: &str) -> Option<(Sym, String)> {
    let Sym::Pow(b, k) = e else { return None };
    let c = poly::coeffs(b, v)?;
    if c.len() != 3 || !c[1].is_zero() {
        return None;
    }
    let x = var(v);
    let (c0, c2) = (c[0].as_q()?, c[2].as_q()?);
    let k = k.as_q()?;
    if k == Q::int(-1) && c2 == Q::ONE && c0.n > 0 {
        let r = sqrt(Sym::Num(c0));
        return Some((
            div(func(Func::Atan, div(x, r.clone())), r),
            "The integral of 1/(x² + a²) is (1/a) arctan(x/a)".into(),
        ));
    }
    if k == Q::new(-1, 2).unwrap() && c2 == Q::int(-1) && c0.n > 0 {
        let r = sqrt(Sym::Num(c0));
        return Some((
            func(Func::Asin, div(x, r)),
            "The integral of 1/√(a² - x²) is arcsin(x/a)".into(),
        ));
    }
    if k == Q::new(-1, 2).unwrap() && c2 == Q::ONE {
        return Some((
            func(Func::Ln, func(Func::Abs, add2(x, (**b).clone().pow_half()))),
            "The integral of 1/√(x² + c) is ln|x + √(x² + c)|".into(),
        ));
    }
    None
}

impl Sym {
    fn pow_half(self) -> Sym {
        sqrt(self)
    }
}

/// The coefficients a, b when `s` is ax + b.
fn linear(s: &Sym, v: &str) -> Option<(Sym, Sym)> {
    let c = poly::coeffs(s, v)?;
    (c.len() == 2).then(|| (c[1].clone(), c[0].clone()))
}

/// sin³x and other odd powers: keep one sin x for du and write the rest
/// with sin²x = 1 - cos²x, then substitute u = cos x.
fn odd_power(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    let Sym::Pow(b, k) = e else { return None };
    let Sym::Fn(g @ (Func::Sin | Func::Cos), a) = &**b else {
        return None;
    };
    let k = k.as_q()?;
    if !k.is_int() || k.n < 3 || k.n % 2 == 0 || k.n > 15 {
        return None;
    }
    let other = func(
        if *g == Func::Sin {
            Func::Cos
        } else {
            Func::Sin
        },
        (**a).clone(),
    );
    let rewritten = mul2(
        (**b).clone(),
        powi(sub(n(1), powi(other.clone(), 2)), (k.n - 1) / 2),
    );
    let (s, c) = if *g == Func::Sin {
        ("sin", "cos")
    } else {
        ("cos", "sin")
    };
    let mark = st.mark();
    st.push(
        format!("Keep one {s} for the substitution and write the rest with {s}² = 1 - {c}²"),
        format!("{}={}", ii(e, v), ii(&rewritten, v)),
    );
    match integ(&expand(&rewritten), v, st, depth + 1) {
        Some(r) => Some(r),
        None => {
            st.undo(mark);
            None
        }
    }
}

/// e^(ax) sin(bx) and e^(ax) cos(bx): by parts twice, solving for the
/// integral when it comes back.
fn exp_trig(e: &Sym, v: &str, st: &mut Steps) -> Option<Sym> {
    let Sym::Mul(fs) = e else { return None };
    if fs.len() != 2 {
        return None;
    }
    let (expo, trig) = match (&fs[0], &fs[1]) {
        (t @ Sym::Fn(..), x @ Sym::Pow(..)) | (x @ Sym::Pow(..), t @ Sym::Fn(..)) => (x, t),
        _ => return None,
    };
    let (Sym::Pow(base, p), Sym::Fn(g, q)) = (expo, trig) else {
        return None;
    };
    if **base != var("e") || !matches!(g, Func::Sin | Func::Cos) {
        return None;
    }
    let (a, _) = linear(p, v)?;
    let (b, _) = linear(q, v)?;
    let s = func(Func::Sin, (**q).clone());
    let c = func(Func::Cos, (**q).clone());
    let top = if *g == Func::Sin {
        sub(mul2(a.clone(), s), mul2(b.clone(), c))
    } else {
        add2(mul2(a.clone(), c), mul2(b.clone(), s))
    };
    let r = div(mul2(expo.clone(), top), add2(powi(a, 2), powi(b, 2)));
    st.push(
        "Integrate by parts twice: the original integral comes back, so solve for it",
        format!("{}={}", ii(e, v), latex(&r)),
    );
    Some(r)
}

/// The pieces of `e` that a substitution u = ... could replace.
fn candidates(e: &Sym, v: &str, out: &mut Vec<Sym>) {
    let push = |s: &Sym, out: &mut Vec<Sym>| {
        if s.has(v) && *s != var(v) && !out.contains(s) {
            out.push(s.clone());
        }
    };
    match e {
        Sym::Fn(_, a) => {
            push(a, out);
            push(e, out);
            candidates(a, v, out);
        }
        Sym::Pow(b, x) => {
            push(b, out);
            push(x, out);
            // e^(f(x)) and roots like √x can be u themselves.
            let root = x.as_q().is_some_and(|q| q.d > 1 && q.n == 1);
            if (**b == var("e") && x.has(v)) || (root && b.has(v)) {
                push(e, out);
            }
            // 1/√g: u = √g.
            if let Some(q) = x.as_q().filter(|q| q.d > 1 && q.n == -1) {
                if b.has(v) {
                    push(&pow((**b).clone(), Sym::Num(Q::new(1, q.d).unwrap())), out);
                }
            }
            // x⁴ = (x²)² and x^(2π) = (x^π)²: a power of a smaller power.
            if b.has(v) && !x.has(v) && **b != var("e") {
                for k in [2, 3] {
                    let part = div((**x).clone(), n(k));
                    let whole = part.as_q().is_some_and(|q| q.is_int() && q.n > 1);
                    if whole || (part.as_q().is_none() && part.is_constant()) {
                        push(&pow((**b).clone(), part), out);
                    }
                }
            }
            candidates(b, v, out);
            candidates(x, v, out);
        }
        Sym::Add(xs) | Sym::Mul(xs) => {
            for x in xs {
                if matches!(x, Sym::Add(_)) {
                    push(x, out);
                }
                candidates(x, v, out);
            }
        }
        _ => {}
    }
}

/// x in terms of u = f(x), for the f that are easy to undo: ax + b,
/// (ax + b)ᵏ, ln(ax + b) and e^(ax + b).
fn invert(u: &Sym, v: &str, w: &Sym) -> Option<Sym> {
    let undo_linear = |s: &Sym, inner: Sym| -> Option<Sym> {
        let (a, b) = linear(s, v)?;
        if a.has(v) || b.has(v) {
            return None;
        }
        Some(div(sub(inner, b), a))
    };
    if let Some(r) = undo_linear(u, w.clone()) {
        return Some(r);
    }
    match u {
        // u = g^(1/k): g = uᵏ, then undo g.
        Sym::Pow(b, k) if **b != var("e") && k.as_q().is_some_and(|q| q.n == 1 && q.d > 1) => {
            invert(b, v, &powi(w.clone(), k.as_q().unwrap().d))
        }
        Sym::Pow(b, p) if **b == var("e") => invert(p, v, &func(Func::Ln, w.clone())),
        Sym::Fn(Func::Ln, a) => invert(a, v, &exp(w.clone())),
        // u = c + g or c·g with c constant.
        Sym::Add(ts) if ts.iter().filter(|t| t.has(v)).count() == 1 => {
            let (inner, rest): (Vec<Sym>, Vec<Sym>) = ts.iter().cloned().partition(|t| t.has(v));
            invert(&inner[0], v, &sub(w.clone(), add(rest)))
        }
        Sym::Mul(fs) if fs.iter().filter(|f| f.has(v)).count() == 1 => {
            let (inner, rest): (Vec<Sym>, Vec<Sym>) = fs.iter().cloned().partition(|f| f.has(v));
            invert(&inner[0], v, &div(w.clone(), mul(rest)))
        }
        _ => None,
    }
}

fn substitution(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    let mut cands = Vec::new();
    candidates(e, v, &mut cands);
    cands.sort_by_key(|c| std::cmp::Reverse(c.size()));
    let u_name = if e.has("u") { "w" } else { "u" };
    let u_var = var(u_name);
    for u in cands.into_iter().take(16) {
        if out_of_time() {
            return None;
        }
        let du = derivative(&u, v);
        if du.is_zero() {
            continue;
        }
        // Partial fractions does ratios of polynomials better.
        if linear(&u, v).is_some() && rational_in(e, v) && !over_linear_power(e, v) {
            continue;
        }
        let q = div(e.clone(), du.clone());
        let mut w = replace_power(&q, &u, &u_var);
        // sin 2x over 2 sin x cos x: write double angles out first.
        let mut identity = "";
        if w.has(v) && q.size() < 60 && trigint::has_trig(&q) {
            let x = super::nice(&expand(&trigint::expand_angles(
                &trigint::to_sin_cos(&q),
                v,
            )));
            let tried = replace_power(&x, &u, &u_var);
            if !tried.has(v) {
                w = tried;
                identity = " (using $\\sin 2x=2\\sin x\\cos x$)";
            }
        }
        if w.has(v) {
            // What x is in terms of u: (u - b)/a for u = ax + b, and so on.
            let Some(x_of_u) = invert(&u, v, &u_var) else {
                continue;
            };
            w = expand(&replace_power(&q, &u, &u_var).subs_var(v, &x_of_u));
            if w.has(v) {
                continue;
            }
        }
        if w.size() > 3 * e.size() + 10 || w == *e {
            continue;
        }
        let mark = st.mark();
        st.push(
            format!(
                "Substitute ${} = {}$, so $d{} = {}\\ d{}${identity}",
                name(u_name),
                latex(&u),
                name(u_name),
                latex(&du),
                name(v)
            ),
            format!("{}={}", ii(e, v), ii(&w, u_name)),
        );
        if let Some(r) = integ(&w, u_name, st, depth + 1) {
            let back = super::ode::tidy_exp(&r.subs_var(u_name, &u), false);
            st.push(
                format!("Put ${} = {}$ back", name(u_name), latex(&u)),
                format!("{}={}", ii(e, v), latex(&back)),
            );
            return Some(back);
        }
        st.undo(mark);
    }
    None
}

/// Ratios of polynomials: long division, then partial fractions.
fn rational(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    let mark = st.mark();
    let r = rational_steps(e, v, st, depth);
    if r.is_none() {
        st.undo(mark);
    }
    r
}

fn rational_steps(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    let (top, bottom) = num_den(e);
    if !bottom.has(v) {
        return None;
    }
    let nt = poly::rational(&poly::coeffs(&top, v)?)?;
    let nb = poly::rational(&poly::coeffs(&bottom, v)?)?;
    let x = var(v);
    let mut parts: Vec<Sym> = Vec::new();
    let mark = st.mark();
    let (quot, rem) = poly::divmod(&nt, &nb)?;
    let bottom_sym = poly::build(&poly::to_sym(&nb), v);
    if poly::deg(&nt) >= poly::deg(&nb) {
        let q = poly::build(&poly::to_sym(&quot), v);
        let r = poly::build(&poly::to_sym(&rem), v);
        st.push(
            "Divide the polynomials first",
            format!(
                "{}={}",
                ii(e, v),
                ii(&add2(q.clone(), div(r, bottom_sym.clone())), v)
            ),
        );
        parts.push(q);
    }
    if rem.iter().all(|c| c.is_zero()) {
        return finish(parts, e, v, st, mark, depth);
    }
    let fb = poly::factor(&nb)?;
    // x⁴ + px² + q with no rational factors: two real quadratics with an
    // irrational middle coefficient, (x² + r)² − (2r − p)x².
    if let [(f, 1)] = fb.factors.as_slice() {
        if f.len() == 5 && f[1] == 0 && f[3] == 0 && poly::deg(&rem) <= 3 {
            if let Some(split) = biquadratic(f, &rem, fb.unit, v, st) {
                parts.extend(split);
                return finish(parts, e, v, st, mark, depth);
            }
        }
    }
    // A quadratic that does not factor: complete the square.
    if fb.factors.len() == 1
        && fb.factors[0].0.len() == 3
        && fb.factors[0].1 == 1
        && poly::deg(&rem) <= 1
    {
        let term = div(poly::build(&poly::to_sym(&rem), v), bottom_sym);
        parts.push(term);
        return finish(parts, e, v, st, mark, depth);
    }
    // rem/nb = Σ cᵢ basisᵢ over the unknowns A/(x - r)ʲ and (Bx + C)/q,
    // each written over the product of the factors.
    let whole = product_of_factors(&fb);
    let mut basis: Vec<(Sym, poly::P)> = Vec::new();
    for (f, m) in &fb.factors {
        let fq: poly::P = f.iter().map(|&c| Q::int(c)).collect();
        let fs = poly::build(&poly::to_sym(&fq), v);
        let mut power = vec![Q::ONE];
        for j in 1..=*m {
            power = mul_poly(&power, &fq);
            let (rest, r) = poly::divmod(&whole, &power)?;
            if !r.iter().all(|c| c.is_zero()) {
                return None;
            }
            match f.len() {
                2 => basis.push((div(n(1), powi(fs.clone(), j as i128)), rest)),
                3 => {
                    let fj = powi(fs.clone(), j as i128);
                    basis.push((
                        div(x.clone(), fj.clone()),
                        mul_poly(&rest, &[Q::ZERO, Q::ONE]),
                    ));
                    basis.push((div(n(1), fj), rest));
                }
                _ => {
                    st.undo(mark);
                    return None;
                }
            }
        }
    }
    let _ = &x;
    let target: poly::P = rem.iter().map(|c| c.div(fb.unit)).collect::<Option<_>>()?;
    let size = basis.len();
    let mut rows: Vec<Vec<Q>> = (0..size)
        .map(|i| {
            let mut row: Vec<Q> = basis
                .iter()
                .map(|(_, p)| *p.get(i).unwrap_or(&Q::ZERO))
                .collect();
            row.push(*target.get(i).unwrap_or(&Q::ZERO));
            row
        })
        .collect();
    let coef = solve_linear(&mut rows)?;
    let terms: Vec<Sym> = basis
        .iter()
        .zip(&coef)
        .filter(|(_, c)| !c.is_zero())
        .map(|((b, _), c)| mul2(Sym::Num(*c), b.clone()))
        .collect();
    // x/q and 1/q terms go back together as one fraction over q.
    let shown = together_quadratics(&terms, v);
    st.push(
        "Split into partial fractions",
        format!(
            "\\frac{{{}}}{{{}}}={}",
            latex(&poly::build(&poly::to_sym(&rem), v)),
            latex(&bottom_sym),
            latex(&shown)
        ),
    );
    parts.extend(shown.terms());
    finish(parts, e, v, st, mark, depth)
}

/// The product of a factored polynomial's whole-number factors.
pub(crate) fn product_of_factors(fb: &poly::Factored) -> poly::P {
    let mut out = vec![Q::ONE];
    for (f, m) in &fb.factors {
        let fq: poly::P = f.iter().map(|&c| Q::int(c)).collect();
        for _ in 0..*m {
            out = mul_poly(&out, &fq);
        }
    }
    out
}

fn together_quadratics(terms: &[Sym], v: &str) -> Sym {
    let mut out: Vec<Sym> = Vec::new();
    let mut quad: Vec<(Sym, Sym)> = Vec::new();
    for t in terms {
        let (top, bottom) = num_den(t);
        if poly::coeffs(&bottom, v).is_some_and(|c| c.len() == 3) {
            match quad.iter_mut().find(|(b, _)| *b == bottom) {
                Some(q) => q.1 = add2(q.1.clone(), top),
                None => quad.push((bottom, top)),
            }
        } else {
            out.push(t.clone());
        }
    }
    for (b, t) in quad {
        out.push(Sym::Mul(vec![t, Sym::Pow(Box::new(b), Box::new(n(-1)))]));
    }
    Sym::Add(out).flatten_one()
}

impl Sym {
    fn flatten_one(self) -> Sym {
        match self {
            Sym::Add(mut xs) if xs.len() == 1 => xs.pop().unwrap(),
            other => other,
        }
    }
}

pub(crate) fn mul_poly(a: &[Q], b: &[Q]) -> poly::P {
    let mut out = vec![Q::ZERO; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] = out[i + j]
                .add(x.mul(*y).unwrap_or(Q::ZERO))
                .unwrap_or(Q::ZERO);
        }
    }
    out
}

/// Gaussian elimination on an augmented matrix of fractions.
pub(crate) fn solve_linear(rows: &mut [Vec<Q>]) -> Option<Vec<Q>> {
    let size = rows.len();
    for col in 0..size {
        let pivot = (col..size).find(|&r| !rows[r][col].is_zero())?;
        rows.swap(col, pivot);
        let p = rows[col][col];
        for k in col..=size {
            rows[col][k] = rows[col][k].div(p)?;
        }
        for r in 0..size {
            if r != col && !rows[r][col].is_zero() {
                let f = rows[r][col];
                for k in col..=size {
                    rows[r][k] = rows[r][k].sub(f.mul(rows[col][k])?)?;
                }
            }
        }
    }
    Some(rows.iter().map(|r| r[size]).collect())
}

/// Integrates each piece of a split-up fraction.
fn finish(
    parts: Vec<Sym>,
    e: &Sym,
    v: &str,
    st: &mut Steps,
    mark: usize,
    depth: usize,
) -> Option<Sym> {
    let mut out = Vec::new();
    for p in parts {
        let r = match quadratic_fraction(&p, v, st) {
            Some(r) => Some(r),
            None => integ(&p, v, st, depth + 1),
        };
        match r {
            Some(r) => out.push(r),
            None => {
                st.undo(mark);
                return None;
            }
        }
    }
    let r = add(out);
    st.push("Add the pieces", format!("{}={}", ii(e, v), latex(&r)));
    Some(r)
}

/// rem / (unit·(x⁴ + px² + q)) as (Ax + B)/(x² + αx + r) + (Cx + D)/(x² − αx + r)
/// with r = √q and α = √(2r − p), when 2r − p > 0 and 2r + p > 0 (so both
/// quadratics have no real roots). The coefficients come from matching
/// powers: A + C = c₃, B + D = c₀/r, α(A − C) = B + D − c₂, α(B − D) = rc₃ − c₁.
fn biquadratic(f: &[i128], rem: &poly::P, unit: Q, v: &str, st: &mut Steps) -> Option<Vec<Sym>> {
    let (q0, p2, lead) = (f[0], f[2], f[4]);
    if lead <= 0 || q0 <= 0 {
        return None;
    }
    let lead_q = Q::int(lead);
    let p = Q::int(p2).div(lead_q)?;
    let q = Q::int(q0).div(lead_q)?;
    let r = super::nice(&sqrt(Sym::Num(q)));
    let rv = r.value();
    if 2.0 * rv - p.to_f64() <= 0.0 || 2.0 * rv + p.to_f64() <= 0.0 {
        return None;
    }
    let alpha = super::nice(&sqrt(sub(mul2(n(2), r.clone()), Sym::Num(p))));
    let scale = unit.mul(lead_q)?;
    let c = |i: usize| -> Sym {
        Sym::Num(
            rem.get(i)
                .copied()
                .unwrap_or(Q::ZERO)
                .div(scale)
                .unwrap_or(Q::ZERO),
        )
    };
    let (c0, c1, c2, c3) = (c(0), c(1), c(2), c(3));
    let nn = |s: Sym| super::nice(&expand(&s));
    let sum_ac = c3.clone();
    let sum_bd = nn(div(c0, r.clone()));
    let diff_ac = nn(div(sub(sum_bd.clone(), c2), alpha.clone()));
    let diff_bd = nn(div(sub(mul2(r.clone(), c3), c1), alpha.clone()));
    let half = |a: Sym, b: Sym| nn(div(add2(a, b), n(2)));
    let a = half(sum_ac.clone(), diff_ac.clone());
    let cc = half(sum_ac, neg(diff_ac));
    let b = half(sum_bd.clone(), diff_bd.clone());
    let d = half(sum_bd, neg(diff_bd));
    let x = var(v);
    let q1 = add(vec![
        powi(x.clone(), 2),
        mul2(alpha.clone(), x.clone()),
        r.clone(),
    ]);
    let q2 = add(vec![
        powi(x.clone(), 2),
        neg(mul2(alpha.clone(), x.clone())),
        r.clone(),
    ]);
    let t1 = div(add2(mul2(a, x.clone()), b), q1.clone());
    let t2 = div(add2(mul2(cc, x.clone()), d), q2.clone());
    let quartic = poly::build(&f.iter().map(|&k| n(k)).collect::<Vec<_>>(), v);
    st.push(
        format!(
            "Factor the bottom by completing the square: $(x^2+{})^2-({})x^2$ is a difference of squares",
            latex(&r),
            latex(&mul2(alpha.clone(), alpha.clone()))
        ),
        format!(
            "{}={}\\left({}\\right)\\left({}\\right)",
            latex(&quartic),
            if lead == 1 { String::new() } else { lead.to_string() },
            latex(&q1),
            latex(&q2)
        ),
    );
    let pieces = vec![super::nice(&t1), super::nice(&t2)];
    // The split must give back the fraction.
    let top = poly::build(&poly::to_sym(rem), v);
    let whole = div(top, mul2(Sym::Num(unit), quartic));
    for t in [0.3, 1.7, -2.2] {
        let lhs = whole.at(v, t);
        let rhs: f64 = pieces.iter().map(|p| p.at(v, t)).sum();
        if (lhs - rhs).abs() > 1e-9 * (1.0 + lhs.abs()) {
            return None;
        }
    }
    st.push(
        "Split into partial fractions over the two quadratics",
        format!("{}={}", latex(&whole), latex(&add(pieces.clone()))),
    );
    Some(pieces.into_iter().filter(|p| !p.is_zero()).collect())
}

/// (Bx + C)/(ax² + bx + c) with constant, possibly irrational coefficients
/// (as x² + √2x + 1) and no real roots below.
fn quadratic_fraction_sym(t: &Sym, v: &str, st: &mut Steps) -> Option<Sym> {
    let (top, bottom) = num_den(t);
    let cb = poly::coeffs(&bottom, v)?;
    let ct = poly::coeffs(&top, v)?;
    if cb.len() != 3 || ct.len() > 2 || cb.iter().chain(&ct).any(|c| c.has(v)) {
        return None;
    }
    let (c, b, a) = (cb[0].clone(), cb[1].clone(), cb[2].clone());
    let nn = |s: Sym| super::nice(&expand(&s));
    let disc = nn(sub(
        mul2(b.clone(), b.clone()),
        mul(vec![n(4), a.clone(), c.clone()]),
    ));
    let dv = disc.value();
    if dv.is_nan() || dv >= 0.0 || !a.value().is_finite() {
        return None;
    }
    let big_b = ct.get(1).cloned().unwrap_or(n(0));
    let big_c = ct[0].clone();
    let x = var(v);
    let k = nn(div(big_b, mul2(n(2), a.clone())));
    let rest = nn(sub(big_c, mul2(k.clone(), b.clone())));
    let root = super::nice(&sqrt(neg(disc)));
    let bottom_sym = add(vec![
        mul2(a.clone(), powi(x.clone(), 2)),
        mul2(b.clone(), x.clone()),
        c,
    ]);
    let log_part = if a.value() > 0.0 {
        mul2(k, func(Func::Ln, super::nice(&bottom_sym)))
    } else {
        mul2(k, func(Func::Ln, super::nice(&neg(bottom_sym))))
    };
    let atan_part = nn(mul(vec![
        rest,
        n(2),
        pow(root.clone(), n(-1)),
        func(
            Func::Atan,
            super::nice(&div(add2(mul2(mul2(n(2), a), x), b), root)),
        ),
    ]));
    let r = add2(log_part, atan_part);
    st.push(
        "The bottom has no real roots: the part of the top that is its derivative gives a log, and completing the square gives an arctangent",
        format!("{}={}", ii(t, v), latex(&r)),
    );
    Some(r)
}

/// (Bx + C)/(ax² + bx + c) with no real roots below: a log for the part
/// that is the bottom's derivative, and an arctangent for the rest.
fn quadratic_fraction(t: &Sym, v: &str, st: &mut Steps) -> Option<Sym> {
    let (top, bottom) = num_den(t);
    let (Some(qb), Some(qt)) = (
        poly::coeffs(&bottom, v).and_then(|c| poly::rational(&c)),
        poly::coeffs(&top, v).and_then(|c| poly::rational(&c)),
    ) else {
        return quadratic_fraction_sym(t, v, st);
    };
    if qb.len() != 3 || qt.len() > 2 {
        return None;
    }
    let (c, b, a) = (qb[0], qb[1], qb[2]);
    let disc = b.mul(b)?.sub(Q::int(4).mul(a)?.mul(c)?)?;
    if disc.n >= 0 {
        return None;
    }
    let big_b = *qt.get(1).unwrap_or(&Q::ZERO);
    let big_c = qt[0];
    let x = var(v);
    // Bx + C = (B/2a)(2ax + b) + (C - Bb/2a).
    let k = big_b.div(Q::int(2).mul(a)?)?;
    let rest = big_c.sub(k.mul(b)?)?;
    let root = sqrt(Sym::Num(disc.neg()));
    // The bottom never changes sign, so its log needs no absolute value,
    // and a constant factor only shifts the constant of integration.
    let (_, ints) = poly::primitive(&qb)?;
    let sign = if ints[2] < 0 { -1 } else { 1 };
    let plain: Vec<Sym> = ints.iter().map(|&c| n(sign * c)).collect();
    let log_part = mul2(Sym::Num(k), func(Func::Ln, poly::build(&plain, v)));
    let atan_part = mul(vec![
        Sym::Num(rest),
        n(2),
        pow(root.clone(), n(-1)),
        func(
            Func::Atan,
            div(
                add2(mul2(Sym::Num(Q::int(2).mul(a)?), x), Sym::Num(b)),
                root,
            ),
        ),
    ]);
    let r = add2(log_part, atan_part);
    st.push(
        "The bottom has no real roots: the part of the top that is its derivative gives a log, and completing the square gives an arctangent",
        format!("{}={}", ii(t, v), latex(&r)),
    );
    Some(r)
}

/// Where a factor ranks as the u in integration by parts (LIATE).
fn rank(f: &Sym, v: &str) -> u8 {
    match f {
        Sym::Pow(b, k)
            if k.as_q().is_some_and(|q| q.is_int() && q.n > 1) && matches!(**b, Sym::Fn(..)) =>
        {
            rank(b, v)
        }
        Sym::Fn(Func::Ln | Func::Log, _) => 5,
        Sym::Fn(
            Func::Asin | Func::Acos | Func::Atan | Func::Asinh | Func::Acosh | Func::Atanh,
            _,
        ) => 4,
        _ if poly::coeffs(f, v).is_some() => 3,
        Sym::Fn(..) => 2,
        Sym::Pow(_, x) if x.has(v) => 1,
        _ => 0,
    }
}

fn parts(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    if depth > 5 {
        return None;
    }
    let fs = e.factors();
    let (u, dv) = if fs.len() == 1 {
        if rank(e, v) < 4 {
            return None;
        }
        (e.clone(), n(1))
    } else {
        let best = (0..fs.len()).max_by_key(|&i| rank(&fs[i], v))?;
        if rank(&fs[best], v) == 0 {
            return None;
        }
        let rest: Vec<Sym> = fs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != best)
            .map(|(_, f)| f.clone())
            .collect();
        (fs[best].clone(), mul(rest))
    };
    if rank(&dv, v) >= 3 && rank(&u, v) == 3 {
        return None;
    }
    let mut quiet = Steps::quiet();
    let w = integ(&dv, v, &mut quiet, depth + 1)?;
    let du = derivative(&u, v);
    let inner = mul2(w.clone(), du.clone());
    let mark = st.mark();
    st.push(
        format!(
            "Integrate by parts, ∫u dv = uv - ∫v du, with $u = {}$ and $dv = {}\\ d{}$, so $du = {}\\ d{}$ and $v = {}$",
            latex(&u),
            latex(&dv),
            name(v),
            latex(&du),
            name(v),
            latex(&w)
        ),
        format!("{}={}-{}", ii(e, v), latex(&mul2(u.clone(), w.clone())), ii(&inner, v)),
    );
    match integ(&inner, v, st, depth + 1) {
        Some(r) => {
            let out = sub(mul2(u, w), r);
            st.push("Put it together", format!("{}={}", ii(e, v), latex(&out)));
            Some(out)
        }
        None => {
            st.undo(mark);
            None
        }
    }
}

/// x^x(1 + ln x) is the derivative of x^x: when the integrand is a
/// constant times the derivative of one of its own parts, that part (times
/// the constant) is the antiderivative.
fn derivative_of_part(e: &Sym, v: &str, st: &mut Steps) -> Option<Sym> {
    let mut parts: Vec<Sym> = Vec::new();
    trigint::walk(e, &mut |t| {
        if parts.len() < 40
            && t.has(v)
            && *t != var(v)
            && t != e
            && t.size() <= 30
            && matches!(t, Sym::Pow(..) | Sym::Fn(..))
            && !parts.contains(t)
        {
            parts.push(t.clone());
        }
    });
    for h in parts {
        let d = super::nice(&expand(&derivative(&h, v)));
        if d.is_zero() {
            continue;
        }
        // The ratio integrand / derivative, when it is the same number at
        // every point.
        let ratio = |x: f64| e.at(v, x) / d.at(v, x);
        let samples: Vec<f64> = [0.37, 0.91, 1.63, 2.47]
            .iter()
            .map(|&x| ratio(x))
            .filter(|r| r.is_finite())
            .collect();
        if samples.len() < 3
            || samples
                .iter()
                .any(|r| (r - samples[0]).abs() > 1e-9 * (1.0 + samples[0].abs()))
        {
            continue;
        }
        let Some(q) = Q::from_f64(samples[0]) else {
            continue;
        };
        let c = Sym::Num(q);
        if c.is_zero() {
            continue;
        }
        let r = mul2(c.clone(), h.clone());
        if !trigint::same_derivative(&r, e, v) {
            continue;
        }
        st.push(
            format!(
                "The integrand is {}the derivative of ${}$: $\\frac{{d}}{{d{}}}{}={}$",
                if c.is_one() {
                    String::new()
                } else {
                    format!("${}$ times ", latex(&c))
                },
                latex(&h),
                name(v),
                paren(&h),
                latex(&d)
            ),
            format!("{}={}", ii(e, v), latex(&r)),
        );
        return Some(r);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(e: Sym) {
        let f = antiderivative(&e, "x", &mut Steps::quiet())
            .unwrap_or_else(|| panic!("no antiderivative for {e:?}"));
        // The derivative of the answer is the integrand, checked at points.
        let d = derivative(&f, "x");
        for x in [0.3, 0.7, 1.9, 2.6] {
            let (a, b) = (d.at("x", x), e.at("x", x));
            assert!(
                (a - b).abs() < 1e-9 * b.abs().max(1.0),
                "{e:?} at {x}: {a} vs {b}"
            );
        }
    }

    #[test]
    fn standard_integrals() {
        let x = var("x");
        check(powi(x.clone(), 3));
        check(mul2(x.clone(), exp(powi(x.clone(), 2))));
        check(mul2(x.clone(), func(Func::Sin, x.clone())));
        check(func(Func::Ln, x.clone()));
        check(div(n(1), add2(powi(x.clone(), 2), n(1))));
        check(div(n(1), sub(powi(x.clone(), 2), n(1))));
        check(div(
            add2(x.clone(), n(3)),
            add(vec![powi(x.clone(), 2), x.clone(), n(1)]),
        ));
        check(mul2(exp(x.clone()), func(Func::Cos, x.clone())));
        check(mul2(x.clone(), sqrt(add2(x.clone(), n(1)))));
        check(powi(add2(mul2(n(2), x.clone()), n(1)), 5));
        check(mul2(func(Func::Sin, x.clone()), func(Func::Cos, x.clone())));
        check(div(powi(x.clone(), 3), sub(powi(x.clone(), 2), n(4))));
        check(div(n(1), mul2(x.clone(), powi(add2(x.clone(), n(1)), 2))));
    }
}

/// xᵏe^{ax²} for k ≥ 1, by parts with u = xᵏ⁻¹ and dv = x e^{ax²} dx:
/// ∫xᵏe^{ax²} = xᵏ⁻¹e^{ax²}/(2a) − (k−1)/(2a) ∫xᵏ⁻²e^{ax²}, down to
/// x e^{ax²} (a power of e) or e^{ax²} (erf).
fn gaussian_moment(e: &Sym, v: &str, st: &mut Steps, depth: usize) -> Option<Sym> {
    let mut k: i128 = 0;
    let mut a: Option<Sym> = None;
    for f in e.factors() {
        match &f {
            Sym::Var(x) if x == v => k += 1,
            Sym::Pow(b, p) if matches!(&**b, Sym::Var(x) if x == v) => {
                let q = p.as_q().filter(|q| q.is_int() && q.n > 0 && q.n < 40)?;
                k += q.n;
            }
            Sym::Pow(b, p) if **b == var("e") => {
                let c = poly::coeffs(p, v)?;
                if c.len() != 3
                    || !c[1].is_zero()
                    || !c[0].is_zero()
                    || !c[2].is_constant()
                    || a.is_some()
                {
                    return None;
                }
                a = Some(c[2].clone());
            }
            _ => return None,
        }
    }
    let a = a?;
    if k < 2 {
        return None;
    }
    let x = var(v);
    let g = exp(mul2(a.clone(), powi(x.clone(), 2)));
    let two_a = mul2(n(2), a.clone());
    let first = div(mul2(powi(x.clone(), k - 1), g.clone()), two_a.clone());
    let lower = if k == 2 {
        g.clone()
    } else {
        mul2(powi(x.clone(), k - 2), g.clone())
    };
    let coef = div(n(k - 1), two_a);
    st.push(
        format!(
            "By parts with $u={}$ and $dv={}e^{{{}}}\\ d{}$, so $v=\\frac{{e^{{{}}}}}{{{}}}$",
            latex(&powi(x.clone(), k - 1)),
            name(v),
            latex(&mul2(a.clone(), powi(x.clone(), 2))),
            name(v),
            latex(&mul2(a.clone(), powi(x.clone(), 2))),
            latex(&mul2(n(2), a.clone())),
        ),
        format!(
            "{}={}-{}{}",
            ii(e, v),
            latex(&first),
            paren(&coef),
            ii(&lower, v)
        ),
    );
    let rest = integ(&lower, v, st, depth + 1)?;
    Some(sub(first, mul2(coef, rest)))
}

/// 1/(ax² + c)ⁿ with a, c > 0 and n ≥ 2, by the reduction formula
/// Iₙ = x/(2k(n−1)(x²+k)ⁿ⁻¹) + (2n−3)/(2k(n−1)) Iₙ₋₁ with k = c/a,
/// down to I₁ = arctan(x/√k)/√k: one step per use, and no nesting of
/// substitutions deep enough to run out of room.
fn quadratic_power(e: &Sym, v: &str, st: &mut Steps) -> Option<Sym> {
    let Sym::Pow(b, p) = e else { return None };
    let q = p.as_q().filter(|q| q.is_int() && q.n <= -2 && q.n >= -12)?;
    let c = poly::rational(&poly::coeffs(b, v)?)?;
    if c.len() != 3 || !c[1].is_zero() || c[0].n <= 0 || c[2].n <= 0 {
        return None;
    }
    let big_n = -q.n;
    let k = c[0].div(c[2])?;
    let x = var(v);
    let kk = Sym::Num(k);
    let base = add2(powi(x.clone(), 2), kk.clone());
    let scale = nice(&pow(Sym::Num(c[2]), n(-big_n)));
    let i_of = |m: i128| ii(&pow(base.clone(), n(-m)), v);
    let mark = st.mark();
    if !scale.is_int(1) {
        st.push(
            format!("Take ${}$ out of the bracket", latex(&Sym::Num(c[2]))),
            format!("{}={}{}", ii(e, v), paren(&scale), i_of(big_n)),
        );
    }
    let rk = sqrt(kk.clone());
    let mut acc = nice(&div(
        func(Func::Atan, div(x.clone(), rk.clone())),
        rk.clone(),
    ));
    // Build Iₙ from I₁ upward; show the steps from the top down.
    let mut lines = Vec::new();
    for m in 2..=big_n {
        let d = mul2(n(2 * (m - 1)), kk.clone());
        let first = div(x.clone(), mul2(d.clone(), pow(base.clone(), n(m - 1))));
        let coef = nice(&div(n(2 * m - 3), d));
        lines.push((
            m,
            format!(
                "{}={}+{}{}",
                i_of(m),
                latex(&first),
                paren(&coef),
                i_of(m - 1)
            ),
        ));
        acc = nice(&add2(first, mul2(coef, acc)));
    }
    for (i, (m, l)) in lines.into_iter().rev().enumerate() {
        let note = if i == 0 {
            format!(
                "Reduction formula: $\\int\\frac{{d{x}}}{{({x}^2+k)^n}}=\\frac{{{x}}}{{2k(n-1)({x}^2+k)^{{n-1}}}}+\\frac{{2n-3}}{{2k(n-1)}}\\int\\frac{{d{x}}}{{({x}^2+k)^{{n-1}}}}$, with $n={m}$",
                x = name(v)
            )
        } else {
            format!("The reduction formula again, with $n={m}$")
        };
        st.push(note, l);
    }
    st.push(
        "The integral of 1/(x² + k) is arctan(x/√k)/√k",
        format!(
            "{}={}",
            i_of(1),
            latex(&div(func(Func::Atan, div(x.clone(), rk.clone())), rk))
        ),
    );
    let out = nice(&mul2(scale, acc));
    if !trigint::same_derivative(&out, e, v) {
        st.undo(mark);
        return None;
    }
    st.push(
        "Put the pieces together",
        format!("{}={}", ii(e, v), latex(&out)),
    );
    Some(out)
}

/// ∫ c·xᵐe^{ax} dx = c·e^{ax} Σⱼ (−1)ʲ m!/(m−j)! x^{m−j}/a^{j+1}: parts m
/// times at once.
fn tabular(e: &Sym, v: &str, m: usize) -> Option<Sym> {
    let (_, a, _) = super::ode::uc_shape(e, v)?;
    if a.is_zero() || a.has(v) {
        return None;
    }
    let x = var(v);
    let g = exp(mul2(a.clone(), x.clone()));
    let c = nice(&div(e.clone(), mul2(powi(x.clone(), m as i128), g.clone())));
    if c.has(v) {
        return None;
    }
    let mut terms = Vec::new();
    let mut fall: i128 = 1;
    for j in 0..=m {
        let sign = if j % 2 == 0 { 1 } else { -1 };
        terms.push(div(
            mul2(n(sign * fall), powi(x.clone(), (m - j) as i128)),
            pow(a.clone(), n(j as i128 + 1)),
        ));
        fall *= (m - j) as i128;
    }
    let out = nice(&mul(vec![c, g, add(terms)]));
    trigint::same_derivative(&out, e, v).then_some(out)
}
