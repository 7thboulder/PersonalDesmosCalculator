//! The n-th derivative of sums of sines, cosines, exponentials and
//! polynomials, by pattern, for n too large to write each derivative out.

use super::latex::{latex, name};
use super::sym::*;
use super::Steps;

/// One piece of the rewritten function: `coef · kind(a·v + b)`.
#[derive(Clone, Debug)]
enum Piece {
    Sin(Sym, Sym, Sym),
    Cos(Sym, Sym, Sym),
    /// coef · e^(a·v + b)
    Exp(Sym, Sym, Sym),
    /// coef · v^m
    Power(Sym, u32),
    /// coef · v^m · e^(a·v + b)
    PolyExp(Sym, u32, Sym, Sym),
}

/// `a` and `b` when `s` is a·v + b with constant a, b.
fn linear(s: &Sym, v: &str) -> Option<(Sym, Sym)> {
    let c = super::poly::coeffs(s, v)?;
    match c.len() {
        1 => Some((n(0), c[0].clone())),
        2 if c.iter().all(Sym::is_constant) => Some((c[1].clone(), c[0].clone())),
        _ => None,
    }
}

/// Product-to-sum on a list of sines and cosines (with their arguments):
/// the result as (coef, is_sin, arg) terms with one trig function each.
fn product_to_sum(factors: &[(bool, Sym)]) -> Vec<(Sym, bool, Sym)> {
    let Some(((first_sin, first), rest)) = factors.split_first() else {
        return Vec::new();
    };
    let mut acc: Vec<(Sym, bool, Sym)> = vec![(n(1), *first_sin, first.clone())];
    for (is_sin, b) in rest {
        let mut next = Vec::new();
        for (c, a_sin, a) in &acc {
            let half = mul2(c.clone(), frac(1, 2));
            let plus = add2(a.clone(), b.clone());
            let minus = sub(a.clone(), b.clone());
            match (a_sin, is_sin) {
                // sin A cos B = (sin(A+B) + sin(A−B))/2
                (true, false) => {
                    next.push((half.clone(), true, plus));
                    next.push((half, true, minus));
                }
                // cos A sin B = (sin(A+B) − sin(A−B))/2
                (false, true) => {
                    next.push((half.clone(), true, plus));
                    next.push((neg(half), true, minus));
                }
                // sin A sin B = (cos(A−B) − cos(A+B))/2
                (true, true) => {
                    next.push((half.clone(), false, minus));
                    next.push((neg(half), false, plus));
                }
                // cos A cos B = (cos(A−B) + cos(A+B))/2
                (false, false) => {
                    next.push((half.clone(), false, minus));
                    next.push((half, false, plus));
                }
            }
        }
        acc = next;
    }
    acc
}

/// The function as pieces, or None when it has a part the patterns don't
/// cover. Says whether product-to-sum was needed.
fn pieces(s: &Sym, v: &str) -> Option<(Vec<Piece>, bool)> {
    let mut out = Vec::new();
    let mut rewrote = false;
    for t in expand(s).terms() {
        let (c, rest) = split_coef(&t);
        if !rest.has(v) {
            continue;
        }
        let mut coef = c;
        let mut trig: Vec<(bool, Sym)> = Vec::new();
        let mut power: u32 = 0;
        let mut expo: Option<(Sym, Sym)> = None;
        for f in rest.factors() {
            if !f.has(v) {
                coef = mul2(coef, f);
                continue;
            }
            match &f {
                Sym::Var(x) if x == v => power += 1,
                Sym::Pow(b, e) if matches!(&**b, Sym::Var(x) if x == v) => {
                    let q = e.as_q().filter(|q| q.is_int() && q.n > 0 && q.n < 64)?;
                    power += q.n as u32;
                }
                Sym::Fn(Func::Sin, a) | Sym::Fn(Func::Cos, a) => {
                    linear(a, v)?;
                    trig.push((matches!(f, Sym::Fn(Func::Sin, _)), (**a).clone()));
                }
                Sym::Pow(b, e) if matches!(&**b, Sym::Fn(Func::Sin | Func::Cos, _)) => {
                    let Sym::Fn(g, a) = &**b else { unreachable!() };
                    linear(a, v)?;
                    let q = e.as_q().filter(|q| q.is_int() && q.n > 0 && q.n <= 8)?;
                    for _ in 0..q.n {
                        trig.push((*g == Func::Sin, (**a).clone()));
                    }
                }
                Sym::Pow(b, e) if **b == var("e") => {
                    if expo.is_some() {
                        return None;
                    }
                    expo = Some(linear(e, v)?);
                }
                _ => return None,
            }
        }
        // xᵐeᵃˣ⁺ᵇ goes by Leibniz's rule.
        if let (Some((a, b)), true, true) = (&expo, power > 0, trig.is_empty()) {
            out.push(Piece::PolyExp(coef, power, a.clone(), b.clone()));
            continue;
        }
        // Only one kind of factor per term.
        let kinds = (!trig.is_empty()) as u8 + (power > 0) as u8 + expo.is_some() as u8;
        if kinds != 1 {
            return None;
        }
        if let Some((a, b)) = expo {
            out.push(Piece::Exp(coef, a, b));
        } else if power > 0 {
            out.push(Piece::Power(coef, power));
        } else {
            if trig.len() > 1 {
                rewrote = true;
            }
            for (c2, is_sin, arg) in product_to_sum(&trig) {
                let (mut a, mut b) = linear(&arg, v)?;
                let mut c2 = mul2(coef.clone(), c2);
                // sin(−u) = −sin u and cos(−u) = cos u.
                if a.is_negative() {
                    a = neg(a);
                    b = neg(b);
                    if is_sin {
                        c2 = neg(c2);
                    }
                }
                if a.is_zero() {
                    continue; // a constant: gone after one derivative
                }
                out.push(if is_sin {
                    Piece::Sin(c2, a, b)
                } else {
                    Piece::Cos(c2, a, b)
                });
            }
        }
    }
    Some((out, rewrote))
}

fn piece_sym(p: &Piece, v: &str) -> Sym {
    let x = var(v);
    match p {
        Piece::Sin(c, a, b) => mul2(
            c.clone(),
            func(Func::Sin, add2(mul2(a.clone(), x), b.clone())),
        ),
        Piece::Cos(c, a, b) => mul2(
            c.clone(),
            func(Func::Cos, add2(mul2(a.clone(), x), b.clone())),
        ),
        Piece::Exp(c, a, b) => mul2(c.clone(), exp(add2(mul2(a.clone(), x), b.clone()))),
        Piece::Power(c, m) => mul2(c.clone(), powi(x, *m as i128)),
        Piece::PolyExp(c, m, a, b) => mul(vec![
            c.clone(),
            powi(x.clone(), *m as i128),
            exp(add2(mul2(a.clone(), x), b.clone())),
        ]),
    }
}

/// d^k/dv^k of `s` when it is a sum of the patterns above, with the
/// pattern used written as steps.
pub fn nth_derivative(s: &Sym, v: &str, k: usize, st: &mut Steps) -> Option<Sym> {
    let (list, rewrote) = pieces(s, v)?;
    let x = name(v);
    if rewrote {
        let rewritten = add(list.iter().map(|p| piece_sym(p, v)).collect());
        st.push(
            "Write the products of sines and cosines as sums (product-to-sum), so each term has one sine or cosine",
            latex(&rewritten),
        );
    }
    let kk = n(k as i128);
    let mut terms = Vec::new();
    let mut said = [false; 5];
    for p in &list {
        match p {
            Piece::Sin(c, a, b) | Piece::Cos(c, a, b) => {
                let is_sin = matches!(p, Piece::Sin(..));
                let i = if is_sin { 0 } else { 1 };
                if !said[i] {
                    said[i] = true;
                    st.push(
                        format!(
                            "Each derivative of ${f}(a{x}+b)$ multiplies by $a$ and shifts the angle by $\\frac{{\\pi}}{{2}}$, so the ${k}$th derivative is $a^{{{k}}}{f}\\left(a{x}+b+\\frac{{{k}\\pi}}{{2}}\\right)$; only ${k}\\bmod 4={}$ quarter turns matter",
                            k % 4,
                            f = if is_sin { "\\sin" } else { "\\cos" },
                        ),
                        "",
                    );
                }
                // sin(u + jπ/2) for j = k mod 4.
                let u = add2(mul2(a.clone(), var(v)), b.clone());
                let (g, sign) = match (is_sin, k % 4) {
                    (true, 0) => (Func::Sin, 1),
                    (true, 1) => (Func::Cos, 1),
                    (true, 2) => (Func::Sin, -1),
                    (true, _) => (Func::Cos, -1),
                    (false, 0) => (Func::Cos, 1),
                    (false, 1) => (Func::Sin, -1),
                    (false, 2) => (Func::Cos, -1),
                    (false, _) => (Func::Sin, 1),
                };
                terms.push(mul(vec![
                    n(sign),
                    c.clone(),
                    pow(a.clone(), kk.clone()),
                    func(g, u),
                ]));
            }
            Piece::Exp(c, a, b) => {
                if !said[2] {
                    said[2] = true;
                    st.push(
                        format!("Each derivative of $e^{{a{x}+b}}$ multiplies by $a$, so the ${k}$th derivative is $a^{{{k}}}e^{{a{x}+b}}$"),
                        "",
                    );
                }
                terms.push(mul(vec![
                    c.clone(),
                    pow(a.clone(), kk.clone()),
                    exp(add2(mul2(a.clone(), var(v)), b.clone())),
                ]));
            }
            Piece::PolyExp(c, m, a, b) => {
                if !said[4] {
                    said[4] = true;
                    st.push(
                        format!("Leibniz's rule: $\\frac{{d^{{{k}}}}}{{d{x}^{{{k}}}}}(uv)=\\sum_{{j}}\\binom{{{k}}}{{j}}u^{{(j)}}v^{{({k}-j)}}$ with $u={x}^{{m}}$, whose derivatives stop after $m$ of them, and $v=e^{{a{x}+b}}$, whose $j$th derivative is $a^{{j}}e^{{a{x}+b}}$"),
                        "",
                    );
                }
                let mut inner = Vec::new();
                let mut binom: i128 = 1;
                let mut falling: i128 = 1;
                for j in 0..=(*m as usize).min(k) {
                    if j > 0 {
                        binom = binom.checked_mul((k - j + 1) as i128)? / j as i128;
                        falling = falling.checked_mul((*m as usize - j + 1) as i128)?;
                    }
                    inner.push(mul(vec![
                        n(binom.checked_mul(falling)?),
                        pow(a.clone(), n((k - j) as i128)),
                        powi(var(v), (*m as usize - j) as i128),
                    ]));
                }
                terms.push(mul(vec![
                    c.clone(),
                    add(inner),
                    exp(add2(mul2(a.clone(), var(v)), b.clone())),
                ]));
            }
            Piece::Power(c, m) => {
                if !said[3] {
                    said[3] = true;
                    st.push(
                        format!("A power of ${x}$ below ${k}$ is gone after ${k}$ derivatives"),
                        "",
                    );
                }
                if *m as usize >= k {
                    let falling: i128 = ((*m as usize - k + 1)..=*m as usize)
                        .try_fold(1i128, |acc, j| acc.checked_mul(j as i128))?;
                    terms.push(mul(vec![
                        c.clone(),
                        n(falling),
                        powi(var(v), (*m as usize - k) as i128),
                    ]));
                }
            }
        }
    }
    Some(add(terms))
}
