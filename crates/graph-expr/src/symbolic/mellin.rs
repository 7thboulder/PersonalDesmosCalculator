//! Integrals from 0 to ∞ by the Mellin transform: an integrand
//! c·tᵃ·(ln t)ʲ·g(bt), where g is a Bessel or Struve function, e^{−t},
//! sin t or cos t, is the j-th derivative of g's Mellin transform
//! M(s) = ∫₀^∞ t^{s−1} g(t) dt at s = a + 1. M is a product of Γ, powers
//! and trig functions, so its derivatives come exactly from expanding each
//! factor in powers of ε = s − (a + 1), poles of Γ included.

use super::latex::{latex, name};
use super::sym::*;
use super::{Done, Steps};

/// How many powers of ε are kept, beyond the poles.
const TERMS: usize = 6;

/// ε^lead · (c₀ + c₁ε + c₂ε² + …).
#[derive(Clone, Debug)]
struct Ser {
    lead: i32,
    c: Vec<Sym>,
}

fn zero(s: &Sym) -> bool {
    s.is_zero() || (s.is_constant() && s.value() == 0.0)
}

impl Ser {
    fn constant(c: Sym) -> Ser {
        let mut v = vec![c];
        v.resize(TERMS, n(0));
        Ser { lead: 0, c: v }
    }

    /// Drops leading zero coefficients into the power of ε.
    fn normal(mut self) -> Option<Ser> {
        let skip = self.c.iter().take_while(|c| zero(c)).count();
        if skip == self.c.len() {
            return None;
        }
        self.c.drain(..skip);
        self.lead += skip as i32;
        self.c.resize(TERMS, n(0));
        Some(self)
    }

    fn mul(&self, o: &Ser) -> Ser {
        let c = (0..TERMS)
            .map(|k| {
                add((0..=k)
                    .map(|i| mul2(self.c[i].clone(), o.c[k - i].clone()))
                    .collect())
            })
            .collect();
        Ser {
            lead: self.lead + o.lead,
            c,
        }
    }

    fn inv(&self) -> Option<Ser> {
        let s = self.clone().normal()?;
        let a0 = s.c[0].clone();
        let mut b = vec![div(n(1), a0.clone())];
        for k in 1..TERMS {
            let sum = add((1..=k)
                .map(|i| mul2(s.c[i].clone(), b[k - i].clone()))
                .collect());
            b.push(neg(div(sum, a0.clone())));
        }
        Some(Ser {
            lead: -s.lead,
            c: b,
        })
    }

    /// e^(d₁ε + d₂ε² + …), d₀ ignored.
    fn exp_of(d: &[Sym]) -> Ser {
        let mut e = vec![n(1)];
        for k in 1..TERMS {
            let sum = add((1..=k)
                .map(|j| mul(vec![n(j as i128), d[j].clone(), e[k - j].clone()]))
                .collect());
            e.push(div(sum, n(k as i128)));
        }
        Ser { lead: 0, c: e }
    }

    fn scale(&self, k: &Sym) -> Ser {
        Ser {
            lead: self.lead,
            c: self.c.iter().map(|c| mul2(k.clone(), c.clone())).collect(),
        }
    }
}

fn fact(k: usize) -> i128 {
    (1..=k as i128).product()
}

/// One factor of M(s): Γ(αs+β), sin/cos/tan(π(αs+β)), B^(αs+β), each to
/// a power ±1.
#[derive(Clone)]
enum Factor {
    Gamma(Q, Q),
    Trig(Func, Q, Q),
    Power(Sym, Q, Q),
}

fn linear(alpha: Q, beta: Q, s: &Sym) -> Sym {
    add2(mul2(Sym::Num(alpha), s.clone()), Sym::Num(beta))
}

impl Factor {
    fn sym(&self, s: &Sym) -> Sym {
        match self {
            Factor::Gamma(a, b) => func(Func::Gamma, linear(*a, *b, s)),
            Factor::Trig(f, a, b) => func(*f, mul2(pi(), linear(*a, *b, s))),
            Factor::Power(base, a, b) => pow(base.clone(), linear(*a, *b, s)),
        }
    }

    /// The factor in powers of ε, at s = s₀ + ε.
    fn series(&self, s0: Q) -> Option<Ser> {
        match self {
            Factor::Gamma(a, b) => {
                let x0 = a.mul(s0)?.add(*b)?;
                if x0.is_int() && x0.n <= 0 {
                    // Γ(δ − m) = Γ(1 + δ) / (δ(δ − 1)⋯(δ − m)), δ = αε.
                    let mut out = Factor::Gamma(*a, Q::ONE).series(Q::ZERO)?;
                    for k in 0..=(-x0.n) {
                        let mut c = vec![n(-k), Sym::Num(*a)];
                        c.resize(TERMS, n(0));
                        out = out.mul(&Ser { lead: 0, c }.inv()?);
                    }
                    return Some(out);
                }
                // ln Γ(x₀ + δ) = ln Γ(x₀) + Σ ψ⁽ᵏ⁻¹⁾(x₀) δᵏ/k!.
                let x = Sym::Num(x0);
                let mut d = vec![n(0)];
                for k in 1..TERMS {
                    let psi = if k == 1 {
                        func(Func::Digamma, x.clone())
                    } else {
                        func(Func::Polygamma((k - 1) as u8), x.clone())
                    };
                    let ak = Sym::Num(a.pow(k as i64)?);
                    d.push(div(mul2(psi, ak), n(fact(k))));
                }
                Some(Ser::exp_of(&d).scale(&func(Func::Gamma, x)))
            }
            Factor::Trig(f, a, b) => {
                let x0 = mul2(pi(), Sym::Num(a.mul(s0)?.add(*b)?));
                let (s, c) = (func(Func::Sin, x0.clone()), func(Func::Cos, x0));
                // δ = παε.
                let pa = mul2(pi(), Sym::Num(*a));
                let coef = |k: usize| div(pow(pa.clone(), n(k as i128)), n(fact(k)));
                let sin_d: Vec<Sym> = (0..TERMS)
                    .map(|k| match k % 4 {
                        1 => coef(k),
                        3 => neg(coef(k)),
                        _ => n(0),
                    })
                    .collect();
                let cos_d: Vec<Sym> = (0..TERMS)
                    .map(|k| match k % 4 {
                        0 => coef(k),
                        2 => neg(coef(k)),
                        _ => n(0),
                    })
                    .collect();
                let ser = |c: Vec<Sym>| Ser { lead: 0, c };
                let sin = ser(sin_d.clone()).scale(&c);
                let sin = ser(cos_d
                    .iter()
                    .zip(&sin.c)
                    .map(|(cd, sd)| add2(mul2(s.clone(), cd.clone()), sd.clone()))
                    .collect());
                let cos = ser(cos_d
                    .iter()
                    .zip(&sin_d)
                    .map(|(cd, sd)| sub(mul2(c.clone(), cd.clone()), mul2(s.clone(), sd.clone())))
                    .collect());
                match f {
                    Func::Sin => sin.normal(),
                    Func::Cos => cos.normal(),
                    _ => Some(sin.normal()?.mul(&cos.inv()?)),
                }
            }
            Factor::Power(base, a, b) => {
                let x0 = Sym::Num(a.mul(s0)?.add(*b)?);
                let l = mul2(Sym::Num(*a), func(Func::Ln, base.clone()));
                let d: Vec<Sym> = (0..TERMS)
                    .map(|k| {
                        if k == 0 {
                            n(0)
                        } else if k == 1 {
                            l.clone()
                        } else {
                            n(0)
                        }
                    })
                    .collect();
                Some(Ser::exp_of(&d).scale(&pow(base.clone(), x0)))
            }
        }
    }
}

/// A Mellin transform: c · Π factors^±1, valid for lo < s < hi.
struct Transform {
    constant: Sym,
    factors: Vec<(Factor, bool)>,
    lo: f64,
    hi: f64,
}

fn q(a: i128, b: i128) -> Q {
    Q::new(a, b).unwrap_or(Q::ZERO)
}

/// g's Mellin transform, and the scale b in g(bt).
fn transform(g: &Sym, v: &str) -> Option<(Transform, Sym)> {
    let half = q(1, 2);
    match g {
        Sym::Fn(Func::Bessel(kind, o), arg) => {
            let b = scale_of(arg, v)?;
            let nu = o.q();
            let nuf = o.value();
            let nu2 = nu.div(Q::int(2))?;
            let two = || n(2);
            let t = match kind {
                BesselKind::J => Transform {
                    constant: n(1),
                    factors: vec![
                        (Factor::Power(two(), Q::ONE, Q::int(-1)), true),
                        (Factor::Gamma(half, nu2), true),
                        (Factor::Gamma(half.neg(), nu2.add(Q::ONE)?), false),
                    ],
                    lo: -nuf,
                    hi: 1.5,
                },
                BesselKind::Y => Transform {
                    constant: neg(div(n(1), pi())),
                    factors: vec![
                        (Factor::Power(two(), Q::ONE, Q::int(-1)), true),
                        (Factor::Gamma(half, nu2), true),
                        (Factor::Gamma(half, nu2.neg()), true),
                        (Factor::Trig(Func::Cos, half, nu2.neg()), true),
                    ],
                    lo: nuf.abs(),
                    hi: 1.5,
                },
                BesselKind::K => Transform {
                    constant: n(1),
                    factors: vec![
                        (Factor::Power(two(), Q::ONE, Q::int(-2)), true),
                        (Factor::Gamma(half, nu2.neg()), true),
                        (Factor::Gamma(half, nu2), true),
                    ],
                    lo: nuf.abs(),
                    hi: f64::INFINITY,
                },
                BesselKind::StruveH if nuf >= 0.0 => Transform {
                    constant: n(1),
                    factors: vec![
                        (Factor::Power(two(), Q::ONE, Q::int(-1)), true),
                        (Factor::Gamma(half, nu2), true),
                        (Factor::Trig(Func::Tan, half, nu2), true),
                        (Factor::Gamma(half.neg(), nu2.add(Q::ONE)?), false),
                    ],
                    lo: -nuf - 1.0,
                    hi: (1.0 - nuf).min(1.5),
                },
                _ => return None,
            };
            Some((t, b))
        }
        Sym::Fn(f @ (Func::Sin | Func::Cos), arg) => {
            let b = scale_of(arg, v)?;
            let sin = *f == Func::Sin;
            Some((
                Transform {
                    constant: n(1),
                    factors: vec![
                        (Factor::Gamma(Q::ONE, Q::ZERO), true),
                        (Factor::Trig(*f, half, Q::ZERO), true),
                    ],
                    lo: if sin { -1.0 } else { 0.0 },
                    hi: 1.0,
                },
                b,
            ))
        }
        Sym::Pow(base, e) if **base == var("e") => {
            let b = scale_of(&neg((**e).clone()), v)?;
            Some((
                Transform {
                    constant: n(1),
                    factors: vec![(Factor::Gamma(Q::ONE, Q::ZERO), true)],
                    lo: 0.0,
                    hi: f64::INFINITY,
                },
                b,
            ))
        }
        _ => None,
    }
}

/// b, when `arg` is b·v with a positive constant b.
fn scale_of(arg: &Sym, v: &str) -> Option<Sym> {
    let b = div(arg.clone(), var(v));
    (b.is_constant() && b.value() > 0.0).then_some(b)
}

/// The integrand split as c · vᵃ · (ln v)ʲ · g.
fn split(s: &Sym, v: &str) -> Option<(Sym, Q, usize, Sym)> {
    let mut c = vec![];
    let mut a = Q::ZERO;
    let mut j = 0usize;
    let mut g = None;
    for f in s.factors() {
        if !f.has(v) {
            c.push(f);
            continue;
        }
        match &f {
            Sym::Var(x) if x == v => a = a.add(Q::ONE)?,
            Sym::Pow(b, e) if **b == var(v) => a = a.add(e.as_q()?)?,
            Sym::Fn(Func::Ln, x) if **x == var(v) => j += 1,
            Sym::Pow(b, e) if matches!(&**b, Sym::Fn(Func::Ln, x) if **x == var(v)) => {
                let k = e.as_q()?;
                if !k.is_int() || k.n < 1 {
                    return None;
                }
                j += k.n as usize;
            }
            _ if g.is_none() => g = Some(f.clone()),
            _ => return None,
        }
    }
    (j <= 3).then_some(())?;
    Some((mul(c), a, j, g?))
}

/// ∫₀^∞ s dv by the Mellin transform, or None when it doesn't apply.
pub(crate) fn integral(s: &Sym, v: &str, st: &mut Steps) -> Option<Done> {
    let (c, a, j, g) = split(s, v)?;
    let (t, b) = transform(&g, v)?;
    let s0 = a.add(Q::ONE)?;
    let s0f = s0.to_f64();
    if !(t.lo < s0f && s0f < t.hi) {
        return None;
    }
    let mut factors = t.factors.clone();
    if !b.is_one() {
        factors.push((Factor::Power(b.clone(), Q::int(-1), Q::ZERO), true));
    }
    let mut total = Ser::constant(mul2(c.clone(), t.constant.clone()));
    for (f, up) in &factors {
        let ser = f.series(s0)?.normal()?;
        total = total.mul(&if *up { ser } else { ser.inv()? });
    }
    let total = total.normal()?;
    let k = j as i32 - total.lead;
    let value = if k < 0 {
        n(0)
    } else if (k as usize) < TERMS {
        super::nice(&mul2(n(fact(j)), total.c[k as usize].clone()))
    } else {
        return None;
    };
    if total.lead < 0 || !value.value().is_finite() {
        return None;
    }
    // The exact value must match adding up the area numerically. Bessel
    // and Struve tails decay too slowly for that to be trusted (their
    // transforms are checked against reference values in the tests).
    let num = if matches!(g, Sym::Fn(Func::Bessel(..), _)) {
        f64::NAN
    } else {
        super::settled_integral(s, v, 0.0, f64::INFINITY)
    };
    let exact = value.value();
    if num.is_finite() && (num - exact).abs() > 1e-6 * exact.abs().max(1.0) {
        return None;
    }

    let x = name(v);
    let sv = var("s");
    let m = mul(std::iter::once(t.constant.clone())
        .chain(t.factors.iter().map(|(f, up)| {
            let e = f.sym(&sv);
            if *up {
                e
            } else {
                div(n(1), e)
            }
        }))
        .collect());
    let strip = |lo: f64, hi: f64| {
        let side = |v: f64| crate::format::value_latex(v);
        match (lo.is_finite(), hi.is_finite()) {
            (true, true) => format!("${}<s<{}$", side(lo), side(hi)),
            (true, false) => format!("$s>{}$", side(lo)),
            _ => String::new(),
        }
    };
    let g1 = g.subs_var(v, &div(var(v), b.clone()));
    st.push(
        format!(
            "Mellin transform from the table, for {}: $M(s)=\\int_{{0}}^{{\\infty}}{x}^{{s-1}}{}\\ d{x}$",
            strip(t.lo, t.hi),
            latex(&g1)
        ),
        format!("M\\left(s\\right)={}", latex(&m)),
    );
    if !b.is_one() {
        st.push(
            format!(
                "Scaling: substituting ${x}\\to {}{x}$ multiplies the transform by ${}^{{-s}}$",
                super::diff::paren(&b),
                super::diff::paren(&b)
            ),
            format!(
                "\\int_{{0}}^{{\\infty}}{x}^{{s-1}}{}\\ d{x}={}^{{-s}}M\\left(s\\right)",
                latex(&g),
                super::diff::paren(&b)
            ),
        );
    }
    let primes = "'".repeat(j);
    let whole = if b.is_one() {
        format!("M{primes}\\left({}\\right)", latex(&Sym::Num(s0)))
    } else {
        format!(
            "\\left({}^{{-s}}M\\right){primes}\\left({}\\right)",
            super::diff::paren(&b),
            latex(&Sym::Num(s0))
        )
    };
    let c_shown = if c.is_one() {
        String::new()
    } else {
        super::diff::paren(&c)
    };
    if j > 0 {
        st.push(
            format!(
                "Differentiating under the integral sign: each $\\frac{{d}}{{ds}}$ of ${x}^{{s-1}}$ brings down $\\ln {x}$, so with $s={}$",
                latex(&Sym::Num(s0))
            ),
            format!("{}={c_shown}{whole}", super::integrate::di(s, v, "0", "\\infty")),
        );
    } else {
        st.push(
            format!(
                "The integrand is ${x}^{{s-1}}$ times that, with $s={}$",
                latex(&Sym::Num(s0))
            ),
            format!(
                "{}={c_shown}{whole}",
                super::integrate::di(s, v, "0", "\\infty")
            ),
        );
    }
    let shown_terms: Vec<String> = total
        .c
        .iter()
        .take(j + 1)
        .enumerate()
        .filter(|(_, c)| !zero(c))
        .map(|(i, c)| {
            let p = total.lead + i as i32;
            let c = latex(&super::nice(c));
            match p {
                0 => c,
                1 => format!("\\left({c}\\right)\\varepsilon"),
                _ => format!("\\left({c}\\right)\\varepsilon^{{{p}}}"),
            }
        })
        .collect();
    let eps = if s0.is_zero() {
        "\\varepsilon=s".to_string()
    } else {
        format!("\\varepsilon=s-{}", super::diff::paren(&Sym::Num(s0)))
    };
    let poles = factors
        .iter()
        .any(|(f, _)| matches!(f, Factor::Gamma(a, b) if a.mul(s0).and_then(|x| x.add(*b)).is_some_and(|x| x.is_int() && x.n <= 0)));
    st.push(
        format!(
            "Series expansion: write each factor in powers of ${eps}${} and multiply",
            if poles {
                " (the pole of $\\Gamma$ there cancels against a zero)"
            } else {
                ""
            }
        ),
        format!(
            "{c_shown}{}\\left({}\\right)={}+\\cdots",
            if b.is_one() {
                "M".to_string()
            } else {
                format!("{}^{{-s}}M", super::diff::paren(&b))
            },
            if s0.is_zero() {
                "\\varepsilon".to_string()
            } else {
                format!("{}+\\varepsilon", latex(&Sym::Num(s0)))
            },
            shown_terms.join("+")
        ),
    );
    let value = super::tidy::final_form(&value, st);
    let result = super::with_approx(&value);
    st.push(
        if j == 0 {
            "Read off the constant term".to_string()
        } else {
            format!(
                "Read off ${}!$ times the coefficient of $\\varepsilon^{{{j}}}$",
                j
            )
        },
        result.clone(),
    );
    Some(Ok((result, Some(latex(&value)))))
}

#[cfg(test)]
mod tests {
    /// Solve's answer for ∫₀^∞ `body` dt, and its decimal value.
    fn solved(body: &str) -> (String, f64) {
        let src = format!("\\int_{{0}}^{{\\infty}}{body}dt");
        let r = super::super::run(&src, &[], None);
        let result = r.result.unwrap_or_else(|| panic!("{src}: {:?}", r.error));
        let value = match result.split_once("\\approx ") {
            Some((_, v)) => v.trim().parse().unwrap(),
            None => result.parse().unwrap_or(f64::NAN),
        };
        (result, value)
    }

    fn close(body: &str, want: f64, exact_part: &str) {
        let (result, v) = solved(body);
        assert!(
            (v - want).abs() < 1e-9 * want.abs().max(1.0),
            "{body}: {result} vs {want}"
        );
        assert!(result.contains(exact_part), "{body}: {result}");
    }

    #[test]
    fn transforms_match_reference_values() {
        // References from mpmath (H₀ split as Y₀ + (H₀ − Y₀) for the tail).
        close(
            "\\frac{H_{0}\\left(t\\right)\\ln t}{t}",
            0.182_104_798_955_999_3,
            "\\gamma",
        );
        close("J_{0}\\left(t\\right)", 1.0, "1");
        close("e^{-t}\\ln t", -0.577_215_664_901_532_9, "\\gamma");
        close("\\frac{\\sin t}{t}", std::f64::consts::FRAC_PI_2, "\\pi");
        close(
            "t^{-\\frac{1}{2}}K_{0}\\left(t\\right)",
            4.647_476_009_400_967_2,
            "\\Gamma",
        );
        close(
            "K_{0}\\left(2t\\right)\\ln\\left(t\\right)^{2}",
            4.965_894_083_877_315_3,
            "\\pi",
        );
    }
}
