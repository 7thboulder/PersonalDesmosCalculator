//! Writes symbolic expressions as LaTeX that reads back in the calculator,
//! so a result can be added to the graph as a row.

use super::sym::{neg, num_den, Func, Sym, Q};

/// How tightly something binds, so brackets go only where they must.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Level {
    Sum,
    Product,
    Power,
    Atom,
}

pub fn latex(s: &Sym) -> String {
    write(s).0
}

/// The LaTeX for a name: `a_1` as a_{1}, `theta` as \theta.
pub fn name(v: &str) -> String {
    // y'' keeps its primes after the letter.
    let primes = v.len() - v.trim_end_matches('\'').len();
    if primes > 0 {
        return format!("{}{}", name(&v[..v.len() - primes]), "'".repeat(primes));
    }
    let (base, sub) = match v.split_once('_') {
        Some((b, s)) => (b, Some(s)),
        None => (v, None),
    };
    let base = if crate::lexer::accented(base) {
        crate::format::letter_latex(base)
    } else if base.chars().count() > 1 {
        format!("\\{base} ")
    } else {
        base.to_owned()
    };
    match sub {
        Some(s) => format!("{}_{{{s}}}", base.trim_end()),
        None => base,
    }
}

fn number(q: Q) -> (String, Level) {
    if q.is_int() {
        let level = if q.n < 0 { Level::Sum } else { Level::Atom };
        (q.n.to_string(), level)
    } else if q.n < 0 {
        (format!("-\\frac{{{}}}{{{}}}", -q.n, q.d), Level::Sum)
    } else {
        (format!("\\frac{{{}}}{{{}}}", q.n, q.d), Level::Atom)
    }
}

fn real(r: f64) -> (String, Level) {
    let s = crate::format::value_latex(r);
    let level = if r < 0.0 { Level::Sum } else { Level::Atom };
    (s, level)
}

pub fn func_name(f: Func) -> &'static str {
    match f {
        Func::Sin => "\\sin",
        Func::Cos => "\\cos",
        Func::Tan => "\\tan",
        Func::Csc => "\\csc",
        Func::Sec => "\\sec",
        Func::Cot => "\\cot",
        Func::Asin => "\\arcsin",
        Func::Acos => "\\arccos",
        Func::Atan => "\\arctan",
        Func::Sinh => "\\sinh",
        Func::Cosh => "\\cosh",
        Func::Tanh => "\\tanh",
        Func::Asinh => "\\operatorname{arcsinh}",
        Func::Acosh => "\\operatorname{arccosh}",
        Func::Atanh => "\\operatorname{arctanh}",
        Func::Ln => "\\ln",
        Func::Log => "\\log",
        Func::Abs => "",
        Func::Sign => "\\operatorname{sgn}",
        Func::Gamma => "\\Gamma",
        Func::Digamma => "\\psi",
        Func::Polygamma(_) => "\\psi",
        Func::Zeta => "\\zeta",
        Func::ZetaPrime => "\\zeta'",
        Func::Erf => "\\operatorname{erf}",
        Func::Erfc => "\\operatorname{erfc}",
        Func::Erfi => "\\operatorname{erfi}",
        Func::Si => "\\operatorname{Si}",
        Func::Ci => "\\operatorname{Ci}",
        Func::Ei => "\\operatorname{Ei}",
        Func::LogInt => "\\operatorname{li}",
        Func::LambertW => "W",
        Func::EllipticK => "K",
        Func::EllipticE => "E",
        Func::AiryAi => "\\operatorname{Ai}",
        Func::AiryBi => "\\operatorname{Bi}",
        Func::Polylog(_) => "\\operatorname{Li}",
        Func::Bessel(..) => "J",
        Func::EllipticF(_) => "F",
        Func::EllipticEInc(_) => "E",
        Func::EllipticPiInc(..) | Func::EllipticPi(_) => "\\Pi",
        Func::Jacobi(kind, _) => match kind {
            super::sym::JacobiKind::Sn => "\\operatorname{sn}",
            super::sym::JacobiKind::Cn => "\\operatorname{cn}",
            super::sym::JacobiKind::Dn => "\\operatorname{dn}",
        },
        Func::Dirac(_) => "\\delta",
        Func::Heaviside => "H",
        Func::FresnelS => "S",
        Func::FresnelC => "C",
        Func::GammaInc(_, true) => "\\Gamma",
        Func::GammaInc(_, false) => "\\gamma",
    }
}

/// The LaTeX that starts a call of `f`: the name, with an order or
/// subscript where the function has one (ψ⁽¹⁾, Li₂, J₀).
pub fn func_head(f: Func) -> String {
    let order = |o: super::sym::Order| {
        if o.1 == 1 {
            o.0.to_string()
        } else {
            let q = o.q();
            number(q).0
        }
    };
    match f {
        Func::Polygamma(m) => format!("\\psi^{{({m})}}"),
        Func::Polylog(s) => format!("\\operatorname{{Li}}_{{{s}}}"),
        Func::Bessel(kind, o) => {
            let letter = match kind {
                super::sym::BesselKind::J => "J",
                super::sym::BesselKind::Y => "Y",
                super::sym::BesselKind::I => "I",
                super::sym::BesselKind::K => "K",
                super::sym::BesselKind::StruveH => "H",
                super::sym::BesselKind::StruveL => "L",
            };
            format!("{letter}_{{{}}}", order(o))
        }
        // δ', δ'', then δ⁽ⁿ⁾.
        Func::Dirac(k @ 1..=2) => format!("\\delta {}", "'".repeat(k as usize)),
        Func::Dirac(k @ 3..) => format!("\\delta^{{\\left({k}\\right)}}"),
        f => func_name(f).to_owned(),
    }
}

/// The arguments written inside a call of `f` whose own argument is
/// `arg`: the elliptic functions carry their modulus (and Π its n) too.
pub fn func_args(f: Func, arg: &str) -> String {
    use super::sym::{modulus, Sym};
    let k = |m| write(&modulus(m)).0;
    match f {
        Func::EllipticF(m) | Func::EllipticEInc(m) | Func::EllipticPi(m) | Func::Jacobi(_, m) => {
            format!("{arg},{}", k(m))
        }
        Func::EllipticPiInc(nn, m) => format!("{},{arg},{}", write(&Sym::Num(nn.q())).0, k(m)),
        Func::GammaInc(s, _) => format!("{},{arg}", write(&Sym::Num(s.q())).0),
        _ => arg.to_owned(),
    }
}

fn wrap(s: (String, Level), at_least: Level) -> String {
    if s.1 < at_least {
        format!("\\left({}\\right)", s.0)
    } else {
        s.0
    }
}

fn write(s: &Sym) -> (String, Level) {
    match s {
        Sym::Num(q) => number(*q),
        Sym::Real(r) => real(*r),
        Sym::Var(v) if v == super::sym::EULER => ("\\gamma".to_owned(), Level::Atom),
        Sym::Var(v) if v == super::sym::CATALAN => ("\\mathrm{G}".to_owned(), Level::Atom),
        Sym::Var(v) => (name(v), Level::Atom),
        Sym::Add(xs) => {
            // A number reads better starting with a positive term: 1 − π/4,
            // not −π/4 + 1.
            // So does a sum of two terms: 3 − x, not −x + 3. Longer sums
            // keep their order, highest power first.
            let mut xs = xs.clone();
            if xs[0].is_negative() && (xs.len() == 2 || xs.iter().all(Sym::is_constant)) {
                if let Some(k) = xs.iter().position(|t| !t.is_negative()) {
                    let t = xs.remove(k);
                    xs.insert(0, t);
                }
            }
            let mut out = String::new();
            for (i, t) in xs.iter().enumerate() {
                if i == 0 {
                    out.push_str(&write(t).0);
                } else if t.is_negative() {
                    out.push('-');
                    out.push_str(&wrap(write(&neg(t.clone())), Level::Product));
                } else {
                    out.push('+');
                    out.push_str(&wrap(write(t), Level::Product));
                }
            }
            (out, Level::Sum)
        }
        Sym::Mul(_) | Sym::Pow(..) if s.is_negative() => {
            // −(1 − x) and −sin x (1 − 2cos x) read better with the minus
            // taken into the sum: x − 1, sin x (2cos x − 1).
            let positive = neg(s.clone());
            let mostly_negative = |t: &Sym| match t {
                Sym::Add(ts) => 2 * ts.iter().filter(|t| t.is_negative()).count() >= ts.len(),
                _ => false,
            };
            let flip = |t: &Sym| match t {
                Sym::Add(ts) => Sym::Add(ts.iter().map(|t| neg(t.clone())).collect()),
                t => t.clone(),
            };
            // −tan(−C − x) is tan(C + x): sin, tan and the like are odd.
            if let Sym::Fn(f, a) = &positive {
                let odd = matches!(
                    f,
                    Func::Sin
                        | Func::Tan
                        | Func::Csc
                        | Func::Cot
                        | Func::Asin
                        | Func::Atan
                        | Func::Sinh
                        | Func::Tanh
                        | Func::Asinh
                        | Func::Atanh
                        | Func::Erf
                        | Func::Erfi
                );
                if odd && mostly_negative(a) {
                    return write(&Sym::Fn(*f, Box::new(flip(a))));
                }
            }
            match &positive {
                Sym::Add(_) if mostly_negative(&positive) => {
                    return write(&flip(&positive));
                }
                Sym::Mul(fs) => {
                    if let Some(k) = fs.iter().position(mostly_negative) {
                        let mut fs = fs.clone();
                        fs[k] = flip(&fs[k]);
                        return write(&Sym::Mul(fs));
                    }
                    // −ln 3/ln(2/3) is ln 3/ln(3/2): ln(1/q) = −ln q.
                    let small_log = |t: &Sym| -> Option<Sym> {
                        let (inner, power) = match t {
                            Sym::Pow(b, e) => ((**b).clone(), Some((**e).clone())),
                            t => (t.clone(), None),
                        };
                        let Sym::Fn(Func::Ln, a) = &inner else {
                            return None;
                        };
                        let q = a.as_q().filter(|q| q.n > 0 && q.n < q.d)?;
                        let flipped = Sym::Fn(Func::Ln, Box::new(Sym::Num(Q::new(q.d, q.n)?)));
                        match power {
                            Some(e) if e.as_q().is_some_and(|q| q.is_int() && q.n % 2 != 0) => {
                                Some(Sym::Pow(Box::new(flipped), Box::new(e)))
                            }
                            None => Some(flipped),
                            _ => None,
                        }
                    };
                    if let Some((k, f)) = fs
                        .iter()
                        .enumerate()
                        .find_map(|(k, t)| Some((k, small_log(t)?)))
                    {
                        let mut fs = fs.clone();
                        fs[k] = f;
                        return write(&Sym::Mul(fs));
                    }
                }
                _ => {}
            }
            let inner = write(&positive);
            (format!("-{}", wrap(inner, Level::Product)), Level::Sum)
        }
        Sym::Mul(xs) => {
            let (top, bottom) = split(xs);
            if bottom.is_empty() {
                (juxtapose(&top), Level::Product)
            } else {
                let t = if top.is_empty() {
                    "1".to_owned()
                } else {
                    juxtapose(&top)
                };
                (
                    format!("\\frac{{{t}}}{{{}}}", juxtapose(&bottom)),
                    Level::Atom,
                )
            }
        }
        Sym::Pow(b, e) => power(b, e),
        Sym::Fn(Func::Abs, a) => (format!("\\left|{}\\right|", write(a).0), Level::Atom),
        Sym::Fn(f, a) => (
            format!(
                "{}\\left({}\\right)",
                func_head(*f),
                func_args(*f, &write(a).0)
            ),
            Level::Atom,
        ),
    }
}

/// The factors of a product that go above and below a fraction bar.
fn split(xs: &[Sym]) -> (Vec<Sym>, Vec<Sym>) {
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for x in xs {
        match x {
            Sym::Num(q) => {
                if q.n != 1 {
                    top.push(Sym::Num(Q::int(q.n)));
                }
                if q.d != 1 {
                    bottom.push(Sym::Num(Q::int(q.d)));
                }
            }
            Sym::Pow(..) if x.is_negative_power() => {
                // 1/(1 + e^{-t}) is e^{t}/(e^{t} + 1): both parts count.
                let (t, d) = num_den(x);
                if !t.is_one() {
                    top.push(t);
                }
                bottom.push(d);
            }
            other => top.push(other.clone()),
        }
    }
    (top, bottom)
}

impl Sym {
    fn is_negative_power(&self) -> bool {
        matches!(self, Sym::Pow(_, e) if e.is_negative())
    }
}

/// Factors written side by side, with a dot where two numbers would run
/// together.
fn juxtapose(fs: &[Sym]) -> String {
    let mut out = String::new();
    for (i, f) in fs.iter().enumerate() {
        let piece = write(f);
        let level = piece.1;
        let text = if level < Level::Power || (i > 0 && level == Level::Product) {
            if fs.len() == 1 {
                piece.0
            } else {
                format!("\\left({}\\right)", piece.0)
            }
        } else {
            piece.0
        };
        let starts_with_digit =
            text.starts_with(|c: char| c.is_ascii_digit()) || text.starts_with("\\frac");
        if i > 0 && starts_with_digit {
            out.push_str("\\cdot ");
        }
        out.push_str(&text);
    }
    out
}

fn power(b: &Sym, e: &Sym) -> (String, Level) {
    if let Some(q) = e.as_q() {
        if q.n < 0 {
            // (1 − 1/a)^(−1/2) is √a/√(a − 1): both parts count.
            let (t, d) = num_den(&Sym::Pow(Box::new(b.clone()), Box::new(e.clone())));
            let top = if t.is_one() {
                "1".to_owned()
            } else {
                write(&t).0
            };
            return (format!("\\frac{{{top}}}{{{}}}", write(&d).0), Level::Atom);
        }
        if q.n == 1 && q.d == 2 {
            return (format!("\\sqrt{{{}}}", write(b).0), Level::Atom);
        }
        if q.n == 1 {
            return (format!("\\sqrt[{}]{{{}}}", q.d, write(b).0), Level::Atom);
        }
        // sin²x, as Desmos writes it.
        if let Sym::Fn(f, a) = b {
            if q.is_int() && *f != Func::Abs && !f.special() {
                return (
                    format!("{}^{{{}}}\\left({}\\right)", func_name(*f), q.n, write(a).0),
                    Level::Atom,
                );
            }
        }
    }
    let base = write(b);
    let base = match b {
        Sym::Fn(..) | Sym::Pow(..) => format!("\\left({}\\right)", base.0),
        Sym::Num(q) if !q.is_int() => format!("\\left({}\\right)", base.0),
        // A fraction raised to a power keeps its brackets: (a/b)^{3/2}.
        Sym::Mul(_) if base.0.starts_with("\\frac") || base.0.starts_with('-') => {
            format!("\\left({}\\right)", base.0)
        }
        _ => wrap(base, Level::Atom),
    };
    (format!("{base}^{{{}}}", write(e).0), Level::Power)
}

#[cfg(test)]
mod tests {
    use super::super::sym::*;
    use super::latex;

    #[test]
    fn reads_like_desmos() {
        let x = var("x");
        let p = add(vec![powi(x.clone(), 2), mul2(n(-3), x.clone()), n(2)]);
        assert_eq!(latex(&p), "x^{2}-3x+2");
        assert_eq!(latex(&div(x.clone(), n(2))), "\\frac{x}{2}");
        assert_eq!(latex(&div(n(1), x.clone())), "\\frac{1}{x}");
        assert_eq!(latex(&sqrt(n(12))), "2\\sqrt{3}");
        assert_eq!(
            latex(&mul2(n(2), func(Func::Sin, x.clone()))),
            "2\\sin\\left(x\\right)"
        );
        assert_eq!(
            latex(&powi(func(Func::Sin, x.clone()), 2)),
            "\\sin^{2}\\left(x\\right)"
        );
        assert_eq!(
            latex(&mul2(n(2), add2(x.clone(), n(1)))),
            "2\\left(x+1\\right)"
        );
        assert_eq!(latex(&exp(mul2(n(2), x.clone()))), "e^{2x}");
        assert_eq!(latex(&neg(x.clone())), "-x");
        assert_eq!(latex(&mul2(var("theta"), x)), "\\theta x");
    }
}
