//! Desmos's built-in functions and the numeric rules they follow.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::special;
use crate::stats;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Builtin {
    Sin,
    Cos,
    Tan,
    Csc,
    Sec,
    Cot,
    Arcsin,
    Arccos,
    Arctan,
    Arccsc,
    Arcsec,
    Arccot,
    Sinh,
    Cosh,
    Tanh,
    Csch,
    Sech,
    Coth,
    Arcsinh,
    Arccosh,
    Arctanh,
    Arccsch,
    Arcsech,
    Arccoth,
    Ln,
    Log,
    LogBase,
    Exp,
    Sqrt,
    Root,
    Abs,
    Floor,
    Ceil,
    Round,
    Sign,
    Mod,
    Min,
    Max,
    Gcd,
    Lcm,
    NCr,
    NPr,
    Mean,
    Median,
    Total,
    Length,
    // Statistics of whole lists, as in Desmos.
    Stdev,
    Stdevp,
    Var,
    Varp,
    Mad,
    /// Two lists of the same length, passed one after the other.
    Cov,
    Covp,
    Corr,
    Spearman,
    /// A list, then the quantile (or quartile) wanted last.
    Quantile,
    Quartile,
    /// A list, then μ₀ last.
    TScore,
    /// A distribution's density, cumulative probability and so on: its
    /// parameters, then the arguments.
    Dist(crate::stats::DistKind, crate::stats::DistOp),
    Factorial,
    // Special functions, beyond Desmos.
    Gamma,
    Digamma,
    Beta,
    Erf,
    Erfc,
    Erfi,
    Zeta,
    BesselJ,
    BesselY,
    BesselI,
    BesselK,
    AiryAi,
    AiryBi,
    Si,
    Ci,
    Ei,
    Li,
    LambertW,
    Polylog,
    EllipticK,
    EllipticE,
    /// F(φ, k), E(φ, k), Π(n, k) and Π(n, φ, k): the incomplete elliptic
    /// integrals and the complete third kind, in the modulus k.
    EllipticF,
    EllipticEInc,
    EllipticPi,
    EllipticPiInc,
    /// The Struve functions H_ν(x) and L_ν(x): the order first, as for
    /// the Bessel functions.
    StruveH,
    StruveL,
    /// The Jacobi elliptic functions sn(u, k), cn(u, k), dn(u, k).
    JacobiSn,
    JacobiCn,
    JacobiDn,
    /// The Dirac delta δ(x): 0 away from 0, an impulse of weight 1 at 0.
    /// An optional second argument is how many times it was
    /// differentiated, δ⁽ⁿ⁾(x). Integrals and graphs treat it specially.
    Dirac,
    /// The Heaviside step H(x): 0 for x < 0, 1 for x > 0, ½ at 0.
    Heaviside,
    /// The Kronecker delta δ_{mn}: 1 when m = n, else 0.
    Kronecker,
    /// sinc x = sin(x)/x, 1 at 0.
    Sinc,
    /// The box rect(x): 1 for |x| < ½, ½ at the edges, 0 outside.
    Rect,
    /// The triangle tri(x) = max(1 − |x|, 0).
    Tri,
    /// The Fresnel integrals S(x) = ∫₀ˣ sin(πt²/2) dt and C(x).
    FresnelS,
    FresnelC,
    /// The upper and lower incomplete gamma functions Γ(s, x), γ(s, x).
    GammaUpper,
    GammaLower,
    /// Orthogonal polynomials of degree n, the degree first: Legendre
    /// Pₙ(x), Chebyshev Tₙ(x) and Uₙ(x), Hermite Hₙ(x) (physicists') and
    /// Laguerre Lₙ(x).
    Legendre,
    ChebyshevT,
    ChebyshevU,
    Hermite,
    Laguerre,
    /// The real and imaginary parts of Γ and ζ at a complex number,
    /// for complex rows. They take (re, im) and are never typed.
    GammaRe,
    GammaIm,
    ZetaRe,
    ZetaIm,
    /// 1 when the number is in a number system (ℕ, ℤ, ℚ, ℝ, ℙ, …) and 0
    /// when it isn't: membership in a restriction such as `\{x ∈ ℤ\}`.
    InSet(crate::logic::NumSet),
}

/// How many arguments a function takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arity {
    pub min: usize,
    pub max: usize,
}

use Builtin::*;

const NAMES: &[(&str, Builtin)] = &[
    ("sin", Sin),
    ("cos", Cos),
    ("tan", Tan),
    ("csc", Csc),
    ("sec", Sec),
    ("cot", Cot),
    ("arcsin", Arcsin),
    ("arccos", Arccos),
    ("arctan", Arctan),
    ("arccsc", Arccsc),
    ("arcsec", Arcsec),
    ("arccot", Arccot),
    ("sinh", Sinh),
    ("cosh", Cosh),
    ("tanh", Tanh),
    ("csch", Csch),
    ("sech", Sech),
    ("coth", Coth),
    ("arcsinh", Arcsinh),
    ("arccosh", Arccosh),
    ("arctanh", Arctanh),
    ("arccsch", Arccsch),
    ("arcsech", Arcsech),
    ("arccoth", Arccoth),
    ("arsinh", Arcsinh),
    ("arcosh", Arccosh),
    ("artanh", Arctanh),
    ("ln", Ln),
    ("log", Log),
    ("exp", Exp),
    ("abs", Abs),
    ("floor", Floor),
    ("ceil", Ceil),
    ("round", Round),
    ("sign", Sign),
    ("sgn", Sign),
    ("signum", Sign),
    ("mod", Mod),
    ("min", Min),
    ("max", Max),
    ("gcd", Gcd),
    ("lcm", Lcm),
    ("nCr", NCr),
    ("nPr", NPr),
    ("mean", Mean),
    ("median", Median),
    ("total", Total),
    ("length", Length),
    ("count", Length),
    ("stdev", Stdev),
    ("stddev", Stdev),
    ("stdevp", Stdevp),
    ("stddevp", Stdevp),
    ("var", Var),
    ("variance", Var),
    ("varp", Varp),
    ("mad", Mad),
    ("cov", Cov),
    ("covp", Covp),
    ("corr", Corr),
    ("spearman", Spearman),
    ("quantile", Quantile),
    ("quartile", Quartile),
    ("tscore", TScore),
    ("erf", Erf),
    ("erfc", Erfc),
    ("erfi", Erfi),
    ("Si", Si),
    ("Ci", Ci),
    ("Ei", Ei),
    ("li", Li),
    ("Ai", AiryAi),
    ("Bi", AiryBi),
    ("sn", JacobiSn),
    ("cn", JacobiCn),
    ("dn", JacobiDn),
    ("sinc", Sinc),
    ("rect", Rect),
    ("tri", Tri),
    ("hermite", Hermite),
    ("laguerre", Laguerre),
    ("legendre", Legendre),
    ("heaviside", Heaviside),
    ("dirac", Dirac),
    // Li_s(x), with the order as a subscript.
    ("Li", Polylog),
];

/// Special functions written with a letter rather than a name, such as
/// Γ(x) or J_n(x). They are only functions when the name isn't defined in
/// the graph, and `args` is how many arguments each takes as written.
pub fn from_letter(name: &str, args: usize) -> Option<Builtin> {
    Some(match (name, args) {
        ("Gamma", 1) => Gamma,
        ("psi", 1) => Digamma,
        ("B", 2) => Beta,
        ("zeta", 1) => Zeta,
        ("W", 1) => LambertW,
        ("K", 1) => EllipticK,
        ("E", 1) => EllipticE,
        ("F", 2) => EllipticF,
        ("E", 2) => EllipticEInc,
        ("Pi", 2) => EllipticPi,
        ("Pi", 3) => EllipticPiInc,
        ("Gamma", 2) => GammaUpper,
        ("gamma", 2) => GammaLower,
        ("delta", 1) => Dirac,
        ("delta", 2) => Kronecker,
        ("H", 1) => Heaviside,
        ("S", 1) => FresnelS,
        ("C", 1) => FresnelC,
        _ => return None,
    })
}

/// Whether `name(a)` with one argument calls a special function written
/// with a letter: Γ(x), ψ(x), J_n(x) and the rest, when no row sets that
/// letter.
pub fn letter_function(name: &str) -> bool {
    (1..=3).any(|k| from_letter(name, k).is_some())
        || name
            .split_once('_')
            .is_some_and(|(letter, _)| bessel(letter).is_some())
}

/// The function of an order a subscripted letter names: the Bessel J, Y,
/// I, K, the Struve H, L, or the Legendre Pₙ and Chebyshev Tₙ, Uₙ
/// polynomials of degree n.
pub fn bessel(letter: &str) -> Option<Builtin> {
    Some(match letter {
        "P" => Legendre,
        "T" => ChebyshevT,
        "U" => ChebyshevU,
        "J" => BesselJ,
        "Y" => BesselY,
        "I" => BesselI,
        "K" => BesselK,
        "H" => StruveH,
        "L" => StruveL,
        _ => return None,
    })
}

pub fn from_name(name: &str) -> Option<Builtin> {
    NAMES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// Whether `v`, a sine or cosine of `x`, is only rounding away from 0: `x`
/// is a float just beside a multiple of π (or of π/2 for cosine), so the
/// true answer at the multiple the person meant, such as sin(π), is 0.
/// Values near x = 0 are left alone, where sin x ≈ x is tiny but real.
fn rounding_zero(v: f64, x: f64) -> bool {
    x.abs() > 1.0 && v.abs() <= 4.0 * f64::EPSILON * x.abs()
}

/// sin x, exactly 0 at the multiples of π.
pub fn sin(x: f64) -> f64 {
    let v = x.sin();
    if rounding_zero(v, x) {
        0.0
    } else {
        v
    }
}

/// cos x, exactly 0 at the odd multiples of π/2.
pub fn cos(x: f64) -> f64 {
    let v = x.cos();
    if rounding_zero(v, x) {
        0.0
    } else {
        v
    }
}

fn nonzero(v: f64) -> Option<f64> {
    (v != 0.0).then_some(v)
}

pub fn is_operator_name(name: &str) -> bool {
    from_name(name).is_some()
}

impl Builtin {
    pub fn name(self) -> &'static str {
        match self {
            Sqrt => "sqrt",
            Root => "nthroot",
            LogBase => "log",
            Factorial => "factorial",
            Gamma | GammaRe | GammaIm => "Γ",
            Digamma => "ψ",
            Beta => "B",
            Zeta | ZetaRe | ZetaIm => "ζ",
            InSet(_) => "∈",
            BesselJ => "J",
            BesselY => "Y",
            BesselI => "I",
            BesselK => "K",
            LambertW => "W",
            EllipticK => "K",
            EllipticE | EllipticEInc => "E",
            EllipticF => "F",
            EllipticPi | EllipticPiInc => "Π",
            StruveH => "H",
            StruveL => "L",
            Dirac | Kronecker => "δ",
            Heaviside => "H",
            FresnelS => "S",
            FresnelC => "C",
            GammaUpper => "Γ",
            GammaLower => "γ",
            Legendre => "P",
            ChebyshevT => "T",
            ChebyshevU => "U",
            Dist(_, op) => match op {
                stats::DistOp::Pdf => "pdf",
                stats::DistOp::Cdf | stats::DistOp::CdfBetween => "cdf",
                stats::DistOp::Quantile => "quantile",
                stats::DistOp::Mean => "mean",
                stats::DistOp::Var => "var",
            },
            other => NAMES
                .iter()
                .find(|(_, b)| *b == other)
                .map(|(n, _)| *n)
                .unwrap_or("?"),
        }
    }

    pub fn arity(self) -> Arity {
        let (min, max) = match self {
            LogBase | Root | Mod | NCr | NPr | Beta | BesselJ | BesselY | BesselI | BesselK
            | StruveH | StruveL | EllipticF | EllipticEInc | EllipticPi | JacobiSn | JacobiCn
            | JacobiDn | Polylog | GammaRe | GammaIm | ZetaRe | ZetaIm | Kronecker | GammaUpper
            | GammaLower | Legendre | ChebyshevT | ChebyshevU | Hermite | Laguerre => (2, 2),
            Dirac => (1, 2),
            Arctan | Round => (1, 2),
            EllipticPiInc => (3, 3),
            Min | Max | Gcd | Lcm | Mean | Median | Total | Length => (1, usize::MAX),
            Stdev | Stdevp | Var | Varp | Mad => (1, usize::MAX),
            Cov | Covp | Corr | Spearman | Quantile | Quartile => (2, 2),
            TScore => (1, 2),
            Dist(..) => (1, usize::MAX),
            _ => (1, 1),
        };
        Arity { min, max }
    }

    /// `\sin^{-1}` means arcsin, as in Desmos.
    /// Functions that take a whole list, such as `total`, rather than being
    /// applied to each element.
    pub fn takes_list(self) -> bool {
        matches!(
            self,
            Min | Max
                | Gcd
                | Lcm
                | Mean
                | Median
                | Total
                | Length
                | Stdev
                | Stdevp
                | Var
                | Varp
                | Mad
        )
    }

    /// Functions that read whole lists in any argument, including the
    /// statistics of two lists and quantiles.
    pub fn reads_whole_list(self) -> bool {
        self.takes_list()
            || matches!(
                self,
                Cov | Covp | Corr | Spearman | Quantile | Quartile | TScore
            )
    }

    pub fn inverse(self) -> Option<Builtin> {
        Some(match self {
            Sin => Arcsin,
            Cos => Arccos,
            Tan => Arctan,
            Csc => Arccsc,
            Sec => Arcsec,
            Cot => Arccot,
            Sinh => Arcsinh,
            Cosh => Arccosh,
            Tanh => Arctanh,
            Csch => Arccsch,
            Sech => Arcsech,
            Coth => Arccoth,
            _ => return None,
        })
    }

    pub fn eval(self, a: &[f64]) -> f64 {
        let x = a.first().copied().unwrap_or(f64::NAN);
        match self {
            InSet(_) if x.is_nan() => f64::NAN,
            InSet(set) => match set.contains(x) {
                Ok(true) => 1.0,
                Ok(false) => 0.0,
                Err(_) => f64::NAN,
            },
            Sin => sin(x),
            Cos => cos(x),
            Tan => match (sin(x), cos(x)) {
                (_, c) if c == 0.0 => f64::NAN,
                (s, _) if s == 0.0 => 0.0,
                _ => x.tan(),
            },
            Csc => nonzero(sin(x)).map_or(f64::NAN, |s| 1.0 / s),
            Sec => nonzero(cos(x)).map_or(f64::NAN, |c| 1.0 / c),
            Cot => match (sin(x), cos(x)) {
                (s, _) if s == 0.0 => f64::NAN,
                (_, c) if c == 0.0 => 0.0,
                _ => 1.0 / x.tan(),
            },
            Arcsin => x.asin(),
            Arccos => x.acos(),
            Arctan if a.len() == 2 => x.atan2(a[1]),
            Arctan => x.atan(),
            Arccsc => (1.0 / x).asin(),
            Arcsec => (1.0 / x).acos(),
            Arccot => FRAC_PI_2 - x.atan(),
            Sinh => x.sinh(),
            Cosh => x.cosh(),
            Tanh => x.tanh(),
            Csch => 1.0 / x.sinh(),
            Sech => 1.0 / x.cosh(),
            Coth => 1.0 / x.tanh(),
            Arcsinh => x.asinh(),
            Arccosh => x.acosh(),
            Arctanh => x.atanh(),
            Arccsch => (1.0 / x).asinh(),
            Arcsech => (1.0 / x).acosh(),
            Arccoth => (1.0 / x).atanh(),
            Ln => x.ln(),
            Log => x.log10(),
            LogBase => a[1].ln() / x.ln(),
            Exp => x.exp(),
            Sqrt => x.sqrt(),
            Root => nth_root(a[1], x),
            Abs => x.abs(),
            Floor => x.floor(),
            Ceil => x.ceil(),
            Round if a.len() == 2 => {
                let scale = 10f64.powf(a[1].round());
                (x * scale).round() / scale
            }
            Round => x.round(),
            Sign => {
                if x > 0.0 {
                    1.0
                } else if x < 0.0 {
                    -1.0
                } else {
                    x // 0 or NaN
                }
            }
            Mod => x - a[1] * (x / a[1]).floor(),
            Min => a.iter().copied().fold(f64::INFINITY, f64::min),
            Max => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            Gcd => integer_fold(a, gcd),
            Lcm => integer_fold(a, |p, q| {
                if p == 0.0 || q == 0.0 {
                    0.0
                } else {
                    (p / gcd(p, q) * q).abs()
                }
            }),
            NCr => choose(x, a[1]),
            NPr => permutations(x, a[1]),
            Mean => a.iter().sum::<f64>() / a.len() as f64,
            Median => median(a),
            Total => a.iter().sum(),
            Length => a.len() as f64,
            Stdev => stats::var(a).sqrt(),
            Stdevp => stats::varp(a).sqrt(),
            Var => stats::var(a),
            Varp => stats::varp(a),
            Mad => stats::mad(a),
            Cov | Covp | Corr | Spearman => {
                if !a.len().is_multiple_of(2) {
                    return f64::NAN;
                }
                let (l, r) = a.split_at(a.len() / 2);
                match self {
                    Cov => stats::cov(l, r),
                    Covp => stats::covp(l, r),
                    Corr => stats::corr(l, r),
                    _ => stats::spearman(l, r),
                }
            }
            Quantile | Quartile | TScore => match a.split_last() {
                Some((q, l)) if !l.is_empty() => match self {
                    Quantile => stats::quantile(l, *q),
                    Quartile => stats::quartile(l, *q),
                    _ => stats::tscore(l, *q),
                },
                _ => f64::NAN,
            },
            Dist(kind, op) => {
                let n = kind.params();
                if a.len() < n {
                    return f64::NAN;
                }
                match stats::Dist::from_args(kind, &a[..n]) {
                    Some(d) => d.eval(op, &a[n..]),
                    None => f64::NAN,
                }
            }
            Factorial => factorial(x),
            Gamma => special::gamma(x),
            Digamma => special::digamma(x),
            Beta => special::beta(x, a[1]),
            Erf => special::erf(x),
            Erfc => special::erfc(x),
            Erfi => special::erfi(x),
            Zeta => special::zeta(x),
            BesselJ => special::bessel_j(x, a[1]),
            BesselY => special::bessel_y(x, a[1]),
            BesselI => special::bessel_i(x, a[1]),
            BesselK => special::bessel_k(x, a[1]),
            AiryAi => special::airy_ai(x),
            AiryBi => special::airy_bi(x),
            Si => special::si(x),
            Ci => special::ci(x),
            Ei => special::ei(x),
            Li => special::li(x),
            LambertW => special::lambert_w(x),
            Polylog => special::polylog(x, a[1]),
            EllipticK => special::elliptic_k(x),
            EllipticE => special::elliptic_e(x),
            EllipticF => special::elliptic_f(x, a[1]),
            EllipticEInc => special::elliptic_e_inc(x, a[1]),
            EllipticPi => special::elliptic_pi(x, a[1]),
            EllipticPiInc => special::elliptic_pi_inc(x, a[1], a[2]),
            StruveH => special::struve_h(x, a[1]),
            StruveL => special::struve_l(x, a[1]),
            JacobiSn => special::jacobi(x, a[1]).0,
            JacobiCn => special::jacobi(x, a[1]).1,
            JacobiDn => special::jacobi(x, a[1]).2,
            GammaRe => special::gamma_complex(special::C::new(x, a[1])).re,
            GammaIm => special::gamma_complex(special::C::new(x, a[1])).im,
            ZetaRe => special::zeta_complex(special::C::new(x, a[1])).re,
            ZetaIm => special::zeta_complex(special::C::new(x, a[1])).im,
            Dirac => special::dirac(x),
            Heaviside => special::heaviside(x),
            Kronecker => special::kronecker(x, a[1]),
            Sinc => special::sinc(x),
            Rect => special::rect(x),
            Tri => special::tri(x),
            FresnelS => special::fresnel(x).0,
            FresnelC => special::fresnel(x).1,
            GammaUpper => special::gamma_upper(x, a[1]),
            GammaLower => special::gamma_lower(x, a[1]),
            Legendre => special::legendre(x, a[1]),
            ChebyshevT => special::chebyshev_t(x, a[1]),
            ChebyshevU => special::chebyshev_u(x, a[1]),
            Hermite => special::hermite(x, a[1]),
            Laguerre => special::laguerre(x, a[1]),
        }
    }
}

/// x^y with Desmos's real-number rules: a negative base with an exponent
/// that is a fraction with an odd denominator gives a real answer, so
/// (-8)^(1/3) is -2 and x^(1/3) graphs for negative x.
pub fn pow(x: f64, y: f64) -> f64 {
    if x >= 0.0 || y.fract() == 0.0 || !y.is_finite() {
        return x.powf(y);
    }
    match small_fraction(y) {
        Some((p, q)) if q % 2 == 1 => {
            let magnitude = (-x).powf(y);
            if p % 2 == 0 {
                magnitude
            } else {
                -magnitude
            }
        }
        _ => f64::NAN,
    }
}

/// The n-th root, real for negative x when n is an odd integer.
fn nth_root(x: f64, n: f64) -> f64 {
    if x < 0.0 && n.fract() == 0.0 && (n as i64) % 2 != 0 {
        -(-x).powf(1.0 / n)
    } else {
        x.powf(1.0 / n)
    }
}

/// Finds p/q equal to `y` with q below 1000, if there is one.
fn small_fraction(y: f64) -> Option<(i64, i64)> {
    for q in 1..1000i64 {
        let p = (y * q as f64).round();
        if (p / q as f64 - y).abs() <= 1e-12 * y.abs().max(1.0) {
            return Some((p as i64, q));
        }
    }
    None
}

fn integer_fold(a: &[f64], f: impl Fn(f64, f64) -> f64) -> f64 {
    if a.iter().any(|v| v.fract() != 0.0 || !v.is_finite()) {
        return f64::NAN;
    }
    a.iter()
        .copied()
        .reduce(f)
        .map(f64::abs)
        .unwrap_or(f64::NAN)
}

fn gcd(mut p: f64, mut q: f64) -> f64 {
    p = p.abs();
    q = q.abs();
    while q > 0.0 {
        (p, q) = (q, p % q);
    }
    p
}

fn choose(n: f64, k: f64) -> f64 {
    if k.fract() != 0.0 {
        return f64::NAN;
    }
    // Any real top with a whole bottom: n(n−1)…(n−k+1)/k!, as in the
    // binomial series (1 + x)^α = Σ C(α, k) x^k.
    if n.fract() != 0.0 || n < 0.0 {
        if k < 0.0 {
            return 0.0;
        }
        return (1..=k as u64).fold(1.0, |acc, i| acc * (n - i as f64 + 1.0) / i as f64);
    }
    if k < 0.0 || k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    (1..=k as u64)
        .fold(1.0, |acc, i| acc * (n - k + i as f64) / i as f64)
        .round()
}

fn permutations(n: f64, k: f64) -> f64 {
    if n.fract() != 0.0 || k.fract() != 0.0 || n < 0.0 {
        return f64::NAN;
    }
    if k < 0.0 || k > n {
        return 0.0;
    }
    (0..k as u64).fold(1.0, |acc, i| acc * (n - i as f64))
}

fn median(a: &[f64]) -> f64 {
    let mut v = a.to_vec();
    v.sort_by(f64::total_cmp);
    let mid = v.len() / 2;
    if v.len() % 2 == 1 {
        v[mid]
    } else {
        (v[mid - 1] + v[mid]) / 2.0
    }
}

/// x! for any real x, through the gamma function, as Desmos allows.
pub fn factorial(x: f64) -> f64 {
    if x.fract() == 0.0 {
        if x < 0.0 {
            return f64::NAN;
        }
        if x <= 170.0 {
            return (1..=x as u64).fold(1.0, |acc, i| acc * i as f64);
        }
        return f64::INFINITY;
    }
    gamma(x + 1.0)
}

/// Lanczos approximation, accurate to about 15 digits.
fn gamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        return PI / ((PI * x).sin() * gamma(1.0 - x));
    }
    let x = x - 1.0;
    let mut a = C[0];
    let t = x + G + 0.5;
    for (i, c) in C.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    (2.0 * PI).sqrt() * t.powf(x + 0.5) * (-t).exp() * a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-10 * (1.0 + b.abs())
    }

    #[test]
    fn negative_bases_with_odd_roots_are_real() {
        assert!(close(pow(-8.0, 1.0 / 3.0), -2.0));
        assert!(close(pow(-8.0, 2.0 / 3.0), 4.0));
        assert!(pow(-8.0, 0.5).is_nan());
        assert!(close(pow(-2.0, 3.0), -8.0));
    }

    #[test]
    fn factorial_and_gamma() {
        assert_eq!(factorial(5.0), 120.0);
        assert!(close(factorial(0.5), 0.886_226_925_452_758));
        assert!(factorial(-1.0).is_nan());
    }

    #[test]
    fn desmos_mod_takes_sign_of_divisor() {
        assert_eq!(Mod.eval(&[-1.0, 3.0]), 2.0);
        assert_eq!(Mod.eval(&[7.0, 3.0]), 1.0);
    }

    #[test]
    fn integer_functions() {
        assert_eq!(Gcd.eval(&[12.0, 18.0]), 6.0);
        assert_eq!(Lcm.eval(&[4.0, 6.0]), 12.0);
        assert_eq!(NCr.eval(&[5.0, 2.0]), 10.0);
        assert_eq!(NPr.eval(&[5.0, 2.0]), 20.0);
        assert!(Gcd.eval(&[1.5, 3.0]).is_nan());
    }

    #[test]
    fn arccot_range_is_zero_to_pi() {
        assert!(close(Arccot.eval(&[-1.0]), 3.0 * PI / 4.0));
    }
}
