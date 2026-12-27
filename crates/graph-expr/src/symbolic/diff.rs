//! Derivatives, written out one rule at a time.

use super::latex::{latex, name};
use super::sym::*;
use super::Steps;

/// The derivative of `e` with respect to `v`, with no working shown.
pub fn derivative(e: &Sym, v: &str) -> Sym {
    d(e, v, &mut Steps::quiet())
}

/// The derivative, with each rule it uses written into `steps`.
pub fn derivative_steps(e: &Sym, v: &str, steps: &mut Steps) -> Sym {
    d(e, v, steps)
}

/// `\frac{d}{dx}\left[u\right]`.
pub fn dd(u: &Sym, v: &str) -> String {
    format!("\\frac{{d}}{{d{}}}\\left[{}\\right]", name(v), latex(u))
}

/// LaTeX with brackets when the expression is a sum or starts with a minus.
pub fn paren(s: &Sym) -> String {
    let l = latex(s);
    if matches!(s, Sym::Add(_)) || s.is_negative() {
        format!("\\left({l}\\right)")
    } else {
        l
    }
}

/// `a·b` in LaTeX, leaving out factors of 1.
fn times(parts: &[String]) -> String {
    let parts: Vec<&String> = parts.iter().filter(|p| p.as_str() != "1").collect();
    if parts.is_empty() {
        return "1".into();
    }
    let mut out = String::new();
    for (i, p) in parts.iter().enumerate() {
        // 2x and 2\frac{d}{dx}[...] read fine; 2·3 and x·(-1) need the dot.
        if i > 0
            && (p.starts_with(|c: char| c.is_ascii_digit() || c == '-')
                || p.starts_with("\\frac{1"))
        {
            out.push_str("\\cdot ");
        }
        out.push_str(p);
    }
    out
}

/// f'(u) for each function, in terms of u.
pub fn outer(f: Func, u: &Sym) -> Sym {
    let u = u.clone();
    let inv_sqrt = |s: Sym| pow(s, frac(-1, 2));
    match f {
        Func::Sin => func(Func::Cos, u),
        Func::Cos => neg(func(Func::Sin, u)),
        Func::Tan => powi(func(Func::Sec, u), 2),
        Func::Csc => neg(mul2(func(Func::Csc, u.clone()), func(Func::Cot, u))),
        Func::Sec => mul2(func(Func::Sec, u.clone()), func(Func::Tan, u)),
        Func::Cot => neg(powi(func(Func::Csc, u), 2)),
        Func::Asin => inv_sqrt(sub(n(1), powi(u, 2))),
        Func::Acos => neg(inv_sqrt(sub(n(1), powi(u, 2)))),
        Func::Atan => div(n(1), add2(n(1), powi(u, 2))),
        Func::Sinh => func(Func::Cosh, u),
        Func::Cosh => func(Func::Sinh, u),
        Func::Tanh => pow(func(Func::Cosh, u), n(-2)),
        Func::Asinh => inv_sqrt(add2(powi(u, 2), n(1))),
        Func::Acosh => inv_sqrt(sub(powi(u, 2), n(1))),
        Func::Atanh => div(n(1), sub(n(1), powi(u, 2))),
        Func::Ln => div(n(1), u),
        Func::Log => div(n(1), mul2(u, func(Func::Ln, n(10)))),
        Func::Abs => div(u.clone(), func(Func::Abs, u)),
        // Flat everywhere but 0, where it jumps.
        Func::Sign => n(0),
        Func::Gamma => mul2(func(Func::Gamma, u.clone()), func(Func::Digamma, u)),
        Func::Digamma => func(Func::Polygamma(1), u),
        Func::Polygamma(m) => func(Func::Polygamma(m.saturating_add(1)), u),
        Func::Erf => mul2(div(n(2), sqrt(pi())), exp(neg(powi(u, 2)))),
        Func::Erfc => neg(mul2(div(n(2), sqrt(pi())), exp(neg(powi(u, 2))))),
        Func::Erfi => mul2(div(n(2), sqrt(pi())), exp(powi(u, 2))),
        Func::Si => div(func(Func::Sin, u.clone()), u),
        Func::Ci => div(func(Func::Cos, u.clone()), u),
        Func::Ei => div(exp(u.clone()), u),
        Func::LogInt => div(n(1), func(Func::Ln, u)),
        Func::LambertW => {
            let w = func(Func::LambertW, u.clone());
            div(w.clone(), mul2(u, add2(n(1), w)))
        }
        Func::EllipticK => {
            let k = func(Func::EllipticK, u.clone());
            let e = func(Func::EllipticE, u.clone());
            let q = sub(n(1), powi(u.clone(), 2));
            div(sub(e, mul2(q.clone(), k)), mul2(u, q))
        }
        Func::EllipticE => div(
            sub(
                func(Func::EllipticE, u.clone()),
                func(Func::EllipticK, u.clone()),
            ),
            u,
        ),
        Func::Polylog(s) => div(func(Func::Polylog(s - 1), u.clone()), u),
        Func::Bessel(kind @ (BesselKind::StruveH | BesselKind::StruveL), o) => {
            // H_ν' = −H_{ν+1} + (ν/x)H_ν + (x/2)^ν/(√π Γ(ν+3/2)), and
            // L_ν' = L_{ν+1} + (ν/x)L_ν + the same last term.
            let at = |k: i128| func(Func::Bessel(kind, o.shift(k)), u.clone());
            let nu = Sym::Num(o.q());
            let extra = div(
                pow(div(u.clone(), n(2)), nu.clone()),
                mul2(sqrt(pi()), func(Func::Gamma, add2(nu.clone(), frac(3, 2)))),
            );
            let next = if kind == BesselKind::StruveH {
                neg(at(1))
            } else {
                at(1)
            };
            add(vec![next, div(mul2(nu, at(0)), u), extra])
        }
        Func::EllipticF(m) | Func::EllipticEInc(m) | Func::EllipticPiInc(_, m) => {
            let delta = sqrt(sub(
                n(1),
                mul2(Sym::Num(m.q()), powi(func(Func::Sin, u.clone()), 2)),
            ));
            match f {
                Func::EllipticF(_) => div(n(1), delta),
                Func::EllipticEInc(_) => delta,
                Func::EllipticPiInc(nn, _) => div(
                    n(1),
                    mul2(
                        sub(
                            n(1),
                            mul2(Sym::Num(nn.q()), powi(func(Func::Sin, u.clone()), 2)),
                        ),
                        delta,
                    ),
                ),
                _ => unreachable!(),
            }
        }
        Func::EllipticPi(m) => {
            // ∂Π/∂n = (E + (k²−n)K/n + (n²−k²)Π/n) / (2(k²−n)(n−1)).
            let k2 = Sym::Num(m.q());
            let k = modulus(m);
            let big_e = func(Func::EllipticE, k.clone());
            let big_k = func(Func::EllipticK, k);
            let pi_n = func(Func::EllipticPi(m), u.clone());
            div(
                add(vec![
                    big_e,
                    div(mul2(sub(k2.clone(), u.clone()), big_k), u.clone()),
                    div(mul2(sub(powi(u.clone(), 2), k2.clone()), pi_n), u.clone()),
                ]),
                mul(vec![n(2), sub(k2, u.clone()), sub(u, n(1))]),
            )
        }
        Func::Jacobi(kind, m) => {
            let at = |j: JacobiKind| func(Func::Jacobi(j, m), u.clone());
            match kind {
                JacobiKind::Sn => mul2(at(JacobiKind::Cn), at(JacobiKind::Dn)),
                JacobiKind::Cn => neg(mul2(at(JacobiKind::Sn), at(JacobiKind::Dn))),
                JacobiKind::Dn => neg(mul(vec![
                    Sym::Num(m.q()),
                    at(JacobiKind::Sn),
                    at(JacobiKind::Cn),
                ])),
            }
        }
        Func::Bessel(kind, o) => {
            let at = |k: i128| func(Func::Bessel(kind, o.shift(k)), u.clone());
            match kind {
                BesselKind::J | BesselKind::Y => div(sub(at(-1), at(1)), n(2)),
                BesselKind::I => div(add2(at(-1), at(1)), n(2)),
                BesselKind::K => neg(div(add2(at(-1), at(1)), n(2))),
                BesselKind::StruveH | BesselKind::StruveL => unreachable!(),
            }
        }
        // A step's slope is an impulse: H' = δ, and δ⁽ⁿ⁾' = δ⁽ⁿ⁺¹⁾.
        Func::Heaviside => func(Func::Dirac(0), u),
        Func::Dirac(k) => func(Func::Dirac(k.saturating_add(1)), u),
        Func::FresnelS => func(Func::Sin, mul(vec![div(pi(), n(2)), powi(u, 2)])),
        Func::FresnelC => func(Func::Cos, mul(vec![div(pi(), n(2)), powi(u, 2)])),
        // d/dx Γ(s, x) = −x^{s−1}e^{−x}, and γ gains what Γ loses.
        Func::GammaInc(s, upper) => {
            let slope = mul2(
                pow(u.clone(), Sym::Num(s.q().sub(Q::ONE).unwrap_or(Q::ZERO))),
                exp(neg(u)),
            );
            if upper {
                neg(slope)
            } else {
                slope
            }
        }
        // No closed form for the derivative in the functions Solve knows.
        Func::Zeta => func(Func::ZetaPrime, u),
        Func::ZetaPrime | Func::AiryAi | Func::AiryBi => Sym::Real(f64::NAN),
    }
}

fn d(e: &Sym, v: &str, st: &mut Steps) -> Sym {
    if !e.has(v) {
        return n(0);
    }
    match e {
        Sym::Var(_) => n(1),
        Sym::Add(ts) => {
            if st.on() {
                let parts: Vec<String> = ts.iter().filter(|t| t.has(v)).map(|t| dd(t, v)).collect();
                let note = if ts.iter().any(|t| !t.has(v)) {
                    "Sum rule: differentiate each term (constants give 0)"
                } else {
                    "Sum rule: differentiate each term"
                };
                st.push(note, format!("{}={}", dd(e, v), parts.join("+")));
            }
            add(ts.iter().map(|t| d(t, v, st)).collect())
        }
        Sym::Mul(fs) => {
            let (constant, varying): (Vec<Sym>, Vec<Sym>) =
                fs.iter().cloned().partition(|f| !f.has(v));
            if !constant.is_empty() {
                let c = mul(constant);
                let rest = mul(varying);
                st.push(
                    format!(
                        "Constant multiple rule: keep ${}$ and differentiate the rest",
                        latex(&c)
                    ),
                    format!("{}={}", dd(e, v), times(&[paren(&c), dd(&rest, v)])),
                );
                return mul2(c, d(&rest, v, st));
            }
            let (top, bottom): (Vec<Sym>, Vec<Sym>) = varying
                .iter()
                .cloned()
                .partition(|f| !matches!(f, Sym::Pow(_, x) if x.is_negative()));
            if !top.is_empty() && !bottom.is_empty() {
                let u = mul(top);
                let w = div(n(1), mul(bottom));
                st.push(
                    "Quotient rule: (u/w)' = (u'w - uw')/w²",
                    format!(
                        "{}=\\frac{{{}-{}}}{{{}}}",
                        dd(e, v),
                        times(&[dd(&u, v), paren(&w)]),
                        times(&[paren(&u), dd(&w, v)]),
                        latex(&powi(w.clone(), 2))
                    ),
                );
                let du = d(&u, v, st);
                let dw = d(&w, v, st);
                return div(sub(mul2(du, w.clone()), mul2(u, dw)), powi(w, 2));
            }
            let first = varying[0].clone();
            let rest = mul(varying[1..].to_vec());
            st.push(
                "Product rule: (uw)' = u'w + uw'",
                format!(
                    "{}={}+{}",
                    dd(e, v),
                    times(&[dd(&first, v), paren(&rest)]),
                    times(&[paren(&first), dd(&rest, v)])
                ),
            );
            let a = d(&first, v, st);
            let b = d(&rest, v, st);
            add2(mul2(a, rest), mul2(first, b))
        }
        Sym::Pow(b, x) if !x.has(v) => {
            let bare = **b == var(v);
            let lowered = pow((**b).clone(), sub((**x).clone(), n(1)));
            let note = match (bare, x.as_q()) {
                (true, Some(q)) if q == Q::new(1, 2).unwrap() => {
                    "Power rule, writing the root as a power of 1/2".to_owned()
                }
                (true, _) => "Power rule: bring the power down and lower it by one".to_owned(),
                (false, _) => {
                    "Power rule with the chain rule: also multiply by the inside's derivative"
                        .to_owned()
                }
            };
            let mut parts = vec![paren(x), paren(&lowered)];
            if !bare {
                parts.push(dd(b, v));
            }
            st.push(note, format!("{}={}", dd(e, v), times(&parts)));
            let inner = d(b, v, st);
            mul(vec![(**x).clone(), lowered, inner])
        }
        Sym::Pow(b, x) if !b.has(v) => {
            let bare = **x == var(v);
            let natural = **b == var("e");
            let mut parts = vec![latex(e)];
            if !natural {
                parts.push(format!("\\ln\\left({}\\right)", latex(b)));
            }
            if !bare {
                parts.push(dd(x, v));
            }
            let note = match (natural, bare) {
                (true, true) => "The derivative of eˣ is itself",
                (true, false) => "Exponential rule with the chain rule",
                (false, true) => "Exponential rule: the derivative of aˣ is aˣ ln a",
                (false, false) => "Exponential rule (aᵘ)' = aᵘ ln a · u' with the chain rule",
            };
            st.push(note, format!("{}={}", dd(e, v), times(&parts)));
            let inner = d(x, v, st);
            mul(vec![e.clone(), func(Func::Ln, (**b).clone()), inner])
        }
        Sym::Pow(b, x) => {
            st.push(
                "Logarithmic differentiation: (fᵍ)' = fᵍ(g' ln f + g f'/f)",
                format!(
                    "{}={}\\left({}\\ln\\left({}\\right)+\\frac{{{}}}{{{}}}\\right)",
                    dd(e, v),
                    latex(e),
                    dd(x, v),
                    latex(b),
                    times(&[paren(x), dd(b, v)]),
                    latex(b)
                ),
            );
            let dx = d(x, v, st);
            let db = d(b, v, st);
            mul2(
                e.clone(),
                add2(
                    mul2(dx, func(Func::Ln, (**b).clone())),
                    div(mul2((**x).clone(), db), (**b).clone()),
                ),
            )
        }
        Sym::Fn(f, u) => {
            let bare = **u == var(v);
            let o = outer(*f, u);
            let general = Sym::Fn(*f, Box::new(var("u")));
            let rule = format!(
                "the derivative of ${}$ is ${}$",
                latex(&general),
                latex(&outer(*f, &var("u")))
            );
            let note = if bare {
                capitalize(&rule)
            } else {
                format!("Chain rule: {rule}, times the inside's derivative")
            };
            let mut parts = vec![paren(&o)];
            if !bare {
                parts.push(dd(u, v));
            }
            st.push(note, format!("{}={}", dd(e, v), times(&parts)));
            let inner = d(u, v, st);
            mul2(o, inner)
        }
        _ => n(0),
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        let x = var("x");
        assert_eq!(
            derivative(&powi(x.clone(), 3), "x"),
            mul2(n(3), powi(x.clone(), 2))
        );
        let s = func(Func::Sin, powi(x.clone(), 2));
        assert_eq!(
            derivative(&s, "x"),
            mul(vec![n(2), x.clone(), func(Func::Cos, powi(x.clone(), 2))])
        );
        assert_eq!(derivative(&exp(x.clone()), "x"), exp(x.clone()));
        assert_eq!(derivative(&func(Func::Ln, x.clone()), "x"), div(n(1), x));
    }
}
