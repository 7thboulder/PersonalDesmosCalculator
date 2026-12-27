//! Special functions beyond the ones Desmos has: gamma and its relatives,
//! the error functions, the Riemann zeta function, Bessel and Airy
//! functions, the trigonometric and exponential integrals, Lambert W, the
//! polylogarithm and the complete elliptic integrals. All work on real
//! numbers, and gamma and zeta on complex numbers too.

use std::f64::consts::{FRAC_2_SQRT_PI, FRAC_PI_2, PI};

/// The Euler–Mascheroni constant γ.
pub const EULER: f64 = 0.577_215_664_901_532_9;

fn is_int(x: f64) -> bool {
    x.fract() == 0.0 && x.abs() < 1e15
}

// ---------------------------------------------------------------------------
// Gamma, digamma, beta

/// Γ(x), undefined at 0 and the negative integers.
pub fn gamma(x: f64) -> f64 {
    if x <= 0.0 && is_int(x) {
        return f64::NAN;
    }
    libm::tgamma(x)
}

/// ln|Γ(x)|.
pub fn ln_gamma(x: f64) -> f64 {
    if x <= 0.0 && is_int(x) {
        return f64::NAN;
    }
    libm::lgamma(x)
}

/// The digamma function ψ(x) = Γ'(x)/Γ(x).
pub fn digamma(x: f64) -> f64 {
    if x.is_nan() || (x <= 0.0 && is_int(x)) {
        return f64::NAN;
    }
    if x < 0.0 {
        // ψ(1 - x) - ψ(x) = π cot(πx)
        return digamma(1.0 - x) - PI / (PI * x).tan();
    }
    let mut x = x;
    let mut r = 0.0;
    while x < 10.0 {
        r -= 1.0 / x;
        x += 1.0;
    }
    let f = 1.0 / (x * x);
    r + x.ln()
        - 0.5 / x
        - f * (1.0 / 12.0
            - f * (1.0 / 120.0 - f * (1.0 / 252.0 - f * (1.0 / 240.0 - f * (1.0 / 132.0)))))
}

/// B(a, b) = Γ(a)Γ(b)/Γ(a+b).
pub fn beta(a: f64, b: f64) -> f64 {
    if a > 0.0 && b > 0.0 {
        return (ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)).exp();
    }
    let (ga, gb, gab) = (gamma(a), gamma(b), gamma(a + b));
    if gab.is_nan() && !ga.is_nan() && !gb.is_nan() {
        return 0.0;
    }
    ga * gb / gab
}

// ---------------------------------------------------------------------------
// Error functions

pub fn erf(x: f64) -> f64 {
    libm::erf(x)
}

pub fn erfc(x: f64) -> f64 {
    libm::erfc(x)
}

/// The imaginary error function erfi(x) = -i erf(ix).
pub fn erfi(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 5.0 {
        // 2/√π Σ x^(2n+1) / (n! (2n+1)), every term positive.
        let x2 = x * x;
        let mut term = x;
        let mut sum = x;
        for n in 1..200 {
            term *= x2 / n as f64;
            let t = term / (2 * n + 1) as f64;
            sum += t;
            if t.abs() < 1e-17 * sum.abs() {
                break;
            }
        }
        return FRAC_2_SQRT_PI * sum;
    }
    // e^(x²)/(x√π) Σ (2k-1)!! / (2x²)^k, stopped at its smallest term.
    let x2 = x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..60 {
        let next = term * (2 * k - 1) as f64 / (2.0 * x2);
        if next > term {
            break;
        }
        term = next;
        sum += term;
        if term < 1e-17 {
            break;
        }
    }
    x2.exp() / (x * PI.sqrt()) * sum
}

// ---------------------------------------------------------------------------
// Complex numbers, for complex gamma and zeta

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C {
    pub re: f64,
    pub im: f64,
}

impl C {
    pub const fn new(re: f64, im: f64) -> C {
        C { re, im }
    }
    fn real(re: f64) -> C {
        C { re, im: 0.0 }
    }
    fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: C) -> C {
        C::new(self.re - o.re, self.im - o.im)
    }
    fn mul(self, o: C) -> C {
        C::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
    fn scale(self, k: f64) -> C {
        C::new(self.re * k, self.im * k)
    }
    fn div(self, o: C) -> C {
        // Smith's method, which doesn't overflow for large parts.
        if o.re.abs() >= o.im.abs() {
            let r = o.im / o.re;
            let d = o.re + o.im * r;
            C::new((self.re + self.im * r) / d, (self.im - self.re * r) / d)
        } else {
            let r = o.re / o.im;
            let d = o.re * r + o.im;
            C::new((self.re * r + self.im) / d, (self.im * r - self.re) / d)
        }
    }
    fn exp(self) -> C {
        let m = self.re.exp();
        C::new(m * self.im.cos(), m * self.im.sin())
    }
    fn ln(self) -> C {
        C::new(self.re.hypot(self.im).ln(), self.im.atan2(self.re))
    }
    fn sin(self) -> C {
        C::new(
            self.re.sin() * self.im.cosh(),
            self.re.cos() * self.im.sinh(),
        )
    }
    /// a^self for a real, positive base.
    fn real_pow(self, base: f64) -> C {
        self.scale(base.ln()).exp()
    }
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
}

const LANCZOS_G: f64 = 7.0;
const LANCZOS: [f64; 9] = [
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

/// Γ(z) for complex z.
pub fn gamma_complex(z: C) -> C {
    if z.im == 0.0 {
        return C::real(gamma(z.re));
    }
    if z.re < 0.5 {
        // Γ(z) Γ(1 - z) = π / sin(πz)
        let s = z.scale(PI).sin();
        return C::real(PI).div(s.mul(gamma_complex(C::real(1.0).sub(z))));
    }
    let z = z.sub(C::real(1.0));
    let mut a = C::real(LANCZOS[0]);
    for (i, c) in LANCZOS.iter().enumerate().skip(1) {
        a = a.add(C::real(*c).div(z.add(C::real(i as f64))));
    }
    let t = z.add(C::real(LANCZOS_G + 0.5));
    // √(2π) t^(z + 1/2) e^(-t) a, worked out through logarithms.
    let log = t.ln().mul(z.add(C::real(0.5))).sub(t).add(a.ln());
    log.exp().scale((2.0 * PI).sqrt())
}

// ---------------------------------------------------------------------------
// Riemann zeta

/// The coefficients d_k of Borwein's algorithm for the eta function.
fn borwein(n: usize) -> Vec<f64> {
    let nf = n as f64;
    let mut d = Vec::with_capacity(n + 1);
    let mut term = 1.0;
    let mut sum = 1.0;
    d.push(sum);
    for i in 1..=n {
        let i = i as f64;
        term *= 4.0 * (nf + i - 1.0) * (nf - i + 1.0) / ((2.0 * i) * (2.0 * i - 1.0));
        sum += term;
        d.push(sum);
    }
    d
}

/// ζ(s) for real s.
pub fn zeta(s: f64) -> f64 {
    if s.is_nan() || s == 1.0 {
        return f64::NAN;
    }
    if s == f64::INFINITY {
        return 1.0;
    }
    if s == 0.0 {
        return -0.5;
    }
    if s < 0.0 && is_int(s) && (s as i64) % 2 == 0 {
        return 0.0; // the trivial zeros
    }
    if s < 0.5 {
        // ζ(s) = 2^s π^(s-1) sin(πs/2) Γ(1-s) ζ(1-s)
        let g = gamma(1.0 - s);
        if !g.is_finite() {
            return f64::NAN;
        }
        return 2f64.powf(s) * PI.powf(s - 1.0) * (PI * s / 2.0).sin() * g * zeta(1.0 - s);
    }
    if s > 60.0 {
        return 1.0 + 2f64.powf(-s) + 3f64.powf(-s);
    }
    let n = 40;
    let d = borwein(n);
    let mut eta = 0.0;
    for k in 0..n {
        let t = (d[k] - d[n]) / ((k + 1) as f64).powf(s);
        eta += if k % 2 == 0 { t } else { -t };
    }
    eta = -eta / d[n];
    eta / (1.0 - 2f64.powf(1.0 - s))
}

/// ζ(s) for complex s.
pub fn zeta_complex(s: C) -> C {
    if s.im == 0.0 {
        return C::real(zeta(s.re));
    }
    if s.re < 0.5 {
        let one_minus = C::real(1.0).sub(s);
        let factor = s
            .real_pow(2.0)
            .mul(s.sub(C::real(1.0)).real_pow(PI))
            .mul(s.scale(PI / 2.0).sin())
            .mul(gamma_complex(one_minus));
        return factor.mul(zeta_complex(one_minus));
    }
    // More terms as the imaginary part grows, to keep the error down.
    let n = (40.0 + 0.9 * s.im.abs()).min(380.0) as usize;
    let d = borwein(n);
    let mut eta = C::real(0.0);
    for k in 0..n {
        let t = C::real(-(s.re) * ((k + 1) as f64).ln())
            .add(C::new(0.0, -s.im * ((k + 1) as f64).ln()))
            .exp()
            .scale(d[k] - d[n]);
        eta = if k % 2 == 0 { eta.add(t) } else { eta.sub(t) };
    }
    eta = eta.scale(-1.0 / d[n]);
    let denom = C::real(1.0).sub(C::real(1.0).sub(s).real_pow(2.0));
    eta.div(denom)
}

// ---------------------------------------------------------------------------
// Quadrature, for the Bessel functions of any order

/// Abscissas and weights of 10-point Gauss–Legendre on [-1, 1].
const GL_X: [f64; 5] = [
    0.148_874_338_981_631_2,
    0.433_395_394_129_247_2,
    0.679_409_568_299_024_4,
    0.865_063_366_688_984_5,
    0.973_906_528_517_171_7,
];
const GL_W: [f64; 5] = [
    0.295_524_224_714_752_9,
    0.269_266_719_309_996_4,
    0.219_086_362_515_982,
    0.149_451_349_150_580_6,
    0.066_671_344_308_688_1,
];

/// ∫ f over [a, b], split into `panels` pieces.
fn integrate(f: impl Fn(f64) -> f64, a: f64, b: f64, panels: usize) -> f64 {
    let h = (b - a) / panels as f64;
    let mut sum = 0.0;
    for p in 0..panels {
        let mid = a + (p as f64 + 0.5) * h;
        let half = h / 2.0;
        for (x, w) in GL_X.iter().zip(&GL_W) {
            sum += w * (f(mid - half * x) + f(mid + half * x));
        }
    }
    sum * h / 2.0
}

/// How far an integral of e^(-g(t)) needs to go before g(t) passes 45.
fn tail_end(g: impl Fn(f64) -> f64) -> f64 {
    let mut t = 0.5;
    while g(t) < 45.0 && t < 60.0 {
        t *= 1.25;
    }
    t
}

fn panels_for(width: f64) -> usize {
    (width.abs() * 2.0).clamp(8.0, 2000.0) as usize
}

/// J_ν(x) for x > 0 and any real order, from Bessel's integral.
fn bessel_j_integral(nu: f64, x: f64) -> f64 {
    let first = integrate(
        |t| (nu * t - x * t.sin()).cos(),
        0.0,
        PI,
        panels_for(x + nu) + 4,
    ) / PI;
    let s = (nu * PI).sin();
    if s == 0.0 {
        return first;
    }
    let end = tail_end(|t| x * t.sinh() + nu * t);
    let tail = integrate(
        |t| (-x * t.sinh() - nu * t).exp(),
        0.0,
        end,
        8 * end.ceil() as usize,
    );
    first - s / PI * tail
}

/// The Bessel function of the first kind J_ν(x).
pub fn bessel_j(nu: f64, x: f64) -> f64 {
    if nu.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    if is_int(nu) && nu.abs() < 1e6 {
        return libm::jn(nu as i32, x);
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return if nu > 0.0 { 0.0 } else { f64::NAN };
    }
    bessel_j_integral(nu, x)
}

/// The Bessel function of the second kind Y_ν(x).
pub fn bessel_y(nu: f64, x: f64) -> f64 {
    if nu.is_nan() || x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if is_int(nu) && nu.abs() < 1e6 {
        return libm::yn(nu as i32, x);
    }
    let (s, c) = (nu * PI).sin_cos();
    (bessel_j_integral(nu, x) * c - bessel_j_integral(-nu, x)) / s
}

/// The modified Bessel function of the first kind I_ν(x).
pub fn bessel_i(nu: f64, x: f64) -> f64 {
    if nu.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    let integer = is_int(nu);
    if x < 0.0 {
        if !integer {
            return f64::NAN;
        }
        let v = bessel_i(nu, -x);
        return if (nu as i64) % 2 == 0 { v } else { -v };
    }
    if x == 0.0 {
        return if nu == 0.0 {
            1.0
        } else if nu > 0.0 || integer {
            0.0
        } else {
            f64::NAN
        };
    }
    if x > 700.0 {
        return f64::INFINITY;
    }
    // Scaled by e^(-x) inside, so large x doesn't overflow early.
    let first = integrate(
        |t| (x * (t.cos() - 1.0)).exp() * (nu * t).cos(),
        0.0,
        PI,
        (16.0 + x / 4.0 + nu.abs()).min(600.0) as usize,
    ) / PI
        * x.exp();
    let s = (nu * PI).sin();
    if integer || s == 0.0 {
        return first;
    }
    let end = tail_end(|t| x * t.cosh() + nu * t);
    let tail = integrate(
        |t| (-x * t.cosh() - nu * t).exp(),
        0.0,
        end,
        8 * end.ceil() as usize,
    );
    first - s / PI * tail
}

/// The modified Bessel function of the second kind K_ν(x).
pub fn bessel_k(nu: f64, x: f64) -> f64 {
    if nu.is_nan() || x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::INFINITY;
    }
    let nu = nu.abs();
    // ∫₀^∞ e^(-x cosh t) cosh(νt) dt, with e^(-x) taken out.
    let end = tail_end(|t| x * (t.cosh() - 1.0) - nu * t);
    integrate(
        |t| (-x * (t.cosh() - 1.0)).exp() * (nu * t).cosh(),
        0.0,
        end,
        (8.0 * end.ceil()).max(16.0) as usize,
    ) * (-x).exp()
}

// ---------------------------------------------------------------------------
// Airy functions

const AI0: f64 = 0.355_028_053_887_817_2;
const AIP0: f64 = 0.258_819_403_792_806_8; // -Ai'(0)

/// The Maclaurin series f and g, with Ai = Ai(0) f + Ai'(0) g.
fn airy_series(x: f64) -> (f64, f64) {
    let x3 = x * x * x;
    let (mut f, mut g) = (1.0, x);
    let (mut tf, mut tg) = (1.0, x);
    for k in 1..60 {
        let k = k as f64;
        tf *= x3 / ((3.0 * k) * (3.0 * k - 1.0));
        tg *= x3 / ((3.0 * k + 1.0) * (3.0 * k));
        f += tf;
        g += tg;
        if tf.abs() < 1e-18 && tg.abs() < 1e-18 {
            break;
        }
    }
    (f, g)
}

pub fn airy_ai(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x.abs() <= 2.0 {
        let (f, g) = airy_series(x);
        return AI0 * f - AIP0 * g;
    }
    if x > 0.0 {
        if x > 105.0 {
            return 0.0;
        }
        let zeta = 2.0 / 3.0 * x.powf(1.5);
        (x / 3.0).sqrt() / PI * bessel_k(1.0 / 3.0, zeta)
    } else {
        let y = -x;
        let zeta = 2.0 / 3.0 * y.powf(1.5);
        y.sqrt() / 3.0 * (bessel_j_integral(1.0 / 3.0, zeta) + bessel_j_integral(-1.0 / 3.0, zeta))
    }
}

pub fn airy_bi(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x.abs() <= 2.0 {
        let (f, g) = airy_series(x);
        return 3f64.sqrt() * (AI0 * f + AIP0 * g);
    }
    let zeta = 2.0 / 3.0 * x.abs().powf(1.5);
    if x > 0.0 {
        (x / 3.0).sqrt() * (bessel_i(1.0 / 3.0, zeta) + bessel_i(-1.0 / 3.0, zeta))
    } else {
        let y = -x;
        (y / 3.0).sqrt()
            * (bessel_j_integral(-1.0 / 3.0, zeta) - bessel_j_integral(1.0 / 3.0, zeta))
    }
}

// ---------------------------------------------------------------------------
// Trigonometric, exponential and logarithmic integrals

/// (Ci(x), Si(x)) for x > 0.
fn cisi(x: f64) -> (f64, f64) {
    if x > 2.0 {
        // A continued fraction for E₁(ix), as in Numerical Recipes.
        let tiny = 1e-300;
        let mut b = C::new(1.0, x);
        let mut c = C::real(1.0 / tiny);
        let mut d = C::real(1.0).div(b);
        let mut h = d;
        for i in 2..1000 {
            let a = -((i - 1) * (i - 1)) as f64;
            b = b.add(C::real(2.0));
            d = C::real(1.0).div(d.scale(a).add(b));
            c = b.add(C::real(a).div(c));
            let del = c.mul(d);
            h = h.mul(del);
            if (del.re - 1.0).abs() + del.im.abs() < 1e-16 {
                break;
            }
        }
        let h = C::new(x.cos(), -x.sin()).mul(h);
        return (-h.re, FRAC_PI_2 + h.im);
    }
    let x2 = x * x;
    let mut si = x;
    let mut ci = 0.0;
    let mut fact = x; // x^k / k!
    for k in 2..60 {
        fact *= x / k as f64;
        if k % 2 == 1 {
            let t = fact / k as f64;
            if (k / 2) % 2 == 1 {
                si -= t;
            } else {
                si += t;
            }
        } else {
            let t = fact / k as f64;
            if (k / 2) % 2 == 1 {
                ci -= t;
            } else {
                ci += t;
            }
        }
        if fact < 1e-18 * x2.max(1e-300) {
            break;
        }
    }
    (EULER + x.ln() + ci, si)
}

/// The sine integral Si(x).
pub fn si(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return 0.0;
    }
    if x.is_infinite() {
        return FRAC_PI_2.copysign(x);
    }
    let s = cisi(x.abs()).1;
    s.copysign(x)
}

/// The cosine integral Ci(x), for x > 0.
pub fn ci(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return 0.0;
    }
    cisi(x).0
}

/// E₁(x) for x > 0.
fn e1(x: f64) -> f64 {
    if x > 1.0 {
        let tiny = 1e-300;
        let mut b = x + 1.0;
        let mut c = 1.0 / tiny;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..1000 {
            let a = -((i * i) as f64);
            b += 2.0;
            d = 1.0 / (a * d + b);
            c = b + a / c;
            let del = c * d;
            h *= del;
            if (del - 1.0).abs() < 1e-16 {
                break;
            }
        }
        return h * (-x).exp();
    }
    let mut sum = 0.0;
    let mut term = 1.0;
    for k in 1..100 {
        term *= -x / k as f64;
        let t = term / k as f64;
        sum += t;
        if t.abs() < 1e-18 {
            break;
        }
    }
    -EULER - x.ln() - sum
}

/// The exponential integral Ei(x).
pub fn ei(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x < 0.0 {
        return -e1(-x);
    }
    if x > 710.0 {
        return f64::INFINITY;
    }
    if x > 40.0 {
        // e^x/x Σ k!/x^k, stopped at its smallest term.
        let mut term = 1.0;
        let mut sum = 1.0;
        for k in 1..60 {
            let next = term * k as f64 / x;
            if next > term {
                break;
            }
            term = next;
            sum += term;
            if term < 1e-17 {
                break;
            }
        }
        return x.exp() / x * sum;
    }
    let mut sum = 0.0;
    let mut term = 1.0;
    for k in 1..400 {
        term *= x / k as f64;
        let t = term / k as f64;
        sum += t;
        if t < 1e-17 * sum {
            break;
        }
    }
    EULER + x.ln() + sum
}

/// The logarithmic integral li(x) = Ei(ln x).
pub fn li(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return 0.0;
    }
    if x == 1.0 {
        return f64::NEG_INFINITY;
    }
    ei(x.ln())
}

// ---------------------------------------------------------------------------
// Lambert W

/// The principal branch W₀(x), the w ≥ -1 with w e^w = x.
pub fn lambert_w(x: f64) -> f64 {
    let branch = -1.0 / std::f64::consts::E;
    if x.is_nan() || x < branch {
        return f64::NAN;
    }
    if x == branch {
        return -1.0;
    }
    if x == 0.0 {
        return 0.0;
    }
    if x == f64::INFINITY {
        return f64::INFINITY;
    }
    let mut w = if x < -0.3 {
        let p = (2.0 * (std::f64::consts::E * x + 1.0)).sqrt();
        -1.0 + p - p * p / 3.0 + 11.0 / 72.0 * p * p * p
    } else if x < 3.0 {
        (1.0 + x).ln() * 0.8
    } else {
        let l = x.ln();
        l - l.ln()
    };
    for _ in 0..100 {
        let ew = w.exp();
        let f = w * ew - x;
        let wp1 = w + 1.0;
        let denom = ew * wp1 - (w + 2.0) * f / (2.0 * wp1);
        if denom == 0.0 || !denom.is_finite() {
            break;
        }
        let next = w - f / denom;
        if (next - w).abs() <= 1e-15 * (1.0 + next.abs()) {
            w = next;
            break;
        }
        w = next;
    }
    w
}

// ---------------------------------------------------------------------------
// Polylogarithm

fn factorial(n: u32) -> f64 {
    (1..=n).fold(1.0, |a, k| a * k as f64)
}

/// Li_s(x) for real s and real x.
pub fn polylog(s: f64, x: f64) -> f64 {
    if s.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return 0.0;
    }
    if x == 1.0 {
        return if s > 1.0 { zeta(s) } else { f64::INFINITY };
    }
    if x > 1.0 {
        return f64::NAN; // complex
    }
    if x.abs() <= 0.5 {
        let mut sum = 0.0;
        let mut p = 1.0;
        for k in 1..200 {
            p *= x;
            let t = p / (k as f64).powf(s);
            sum += t;
            if t.abs() < 1e-17 * sum.abs().max(1e-300) {
                break;
            }
        }
        return sum;
    }
    if x > 0.5 {
        return polylog_near_one(s, x.ln());
    }
    if x >= -1.0 {
        // Li_s(x) + Li_s(-x) = 2^(1-s) Li_s(x²)
        return 2f64.powf(1.0 - s) * polylog(s, x * x) - polylog(s, -x);
    }
    // x < -1: the inversion formula, for whole-number orders.
    if !is_int(s) || s.abs() > 100.0 {
        return f64::NAN;
    }
    let n = s as i64;
    let mu = (-x).ln();
    let mut sum = 0.0;
    if n >= 0 {
        for k in 0..=(n / 2) {
            let eta = if k == 0 {
                0.5
            } else {
                (1.0 - 2f64.powi(1 - 2 * k as i32)) * zeta(2.0 * k as f64)
            };
            sum += mu.powi((n - 2 * k) as i32) / factorial((n - 2 * k) as u32) * eta;
        }
    }
    let sign = if n % 2 == 0 { 1.0 } else { -1.0 };
    -sign * polylog(s, 1.0 / x) - 2.0 * sum
}

/// Li_s(e^μ) for small negative μ, from its expansion in powers of μ.
fn polylog_near_one(s: f64, mu: f64) -> f64 {
    let mut sum = 0.0;
    let mut p = 1.0; // μ^k / k!
    let positive_int = is_int(s) && s >= 1.0;
    for k in 0..60u32 {
        if k > 0 {
            p *= mu / k as f64;
        }
        if positive_int && k as f64 == s - 1.0 {
            continue;
        }
        let t = zeta(s - k as f64) * p;
        // ζ is zero at every other term, so the sum always runs its course.
        if t.is_finite() {
            sum += t;
        }
    }
    if positive_int {
        let n = s as u32;
        let harmonic: f64 = (1..n).map(|k| 1.0 / k as f64).sum();
        sum + mu.powi(n as i32 - 1) / factorial(n - 1) * (harmonic - (-mu).ln())
    } else {
        sum + gamma(1.0 - s) * (-mu).powf(s - 1.0)
    }
}

// ---------------------------------------------------------------------------
// Complete elliptic integrals, with modulus k

/// (K(k), E(k)) by the arithmetic–geometric mean.
fn elliptic(k: f64) -> (f64, f64) {
    if k.is_nan() || k.abs() > 1.0 {
        return (f64::NAN, f64::NAN);
    }
    if k.abs() == 1.0 {
        return (f64::INFINITY, 1.0);
    }
    let mut a = 1.0;
    let mut b = (1.0 - k * k).sqrt();
    let mut sum = k * k / 2.0;
    let mut power = 0.5;
    for _ in 0..40 {
        let c = (a - b) / 2.0;
        let (na, nb) = ((a + b) / 2.0, (a * b).sqrt());
        power *= 2.0;
        sum += power * c * c;
        a = na;
        b = nb;
        if c.abs() < 1e-17 {
            break;
        }
    }
    let kk = PI / (2.0 * a);
    (kk, kk * (1.0 - sum))
}

pub fn elliptic_k(k: f64) -> f64 {
    elliptic(k).0
}

pub fn elliptic_e(k: f64) -> f64 {
    elliptic(k).1
}

// ---------------------------------------------------------------------------
// Struve functions

/// 1/Γ(z), which is 0 at the poles of Γ.
fn rgamma(z: f64) -> f64 {
    if z <= 0.0 && is_int(z) {
        0.0
    } else {
        1.0 / gamma(z)
    }
}

/// Σ s^k (x/2)^(2k+ν+1) / (Γ(k+3/2) Γ(k+ν+3/2)), with s = −1 for H and
/// +1 for L. x > 0.
fn struve_series(nu: f64, x: f64, sign: f64) -> f64 {
    let h = x / 2.0;
    let h2 = h * h;
    let direct = |k: usize| {
        let kf = k as f64;
        sign.powi(k as i32) * h.powf(2.0 * kf + nu + 1.0) * rgamma(kf + 1.5) * rgamma(kf + nu + 1.5)
    };
    // Terms with Γ(k+ν+3/2) at or past a pole are worked out one by one;
    // after that each term comes from the one before.
    let mut k = 0usize;
    let mut sum = 0.0;
    while (k as f64) + nu + 1.5 <= 0.0 && k < 400 {
        sum += direct(k);
        k += 1;
    }
    let mut term = direct(k);
    for _ in 0..4000 {
        sum += term;
        let kf = k as f64;
        term *= sign * h2 / ((kf + 1.5) * (kf + nu + 1.5));
        k += 1;
        if !term.is_finite() {
            return term;
        }
        if term.abs() <= 1e-17 * sum.abs() && kf > h {
            break;
        }
    }
    sum
}

/// H_ν(x) for ν > −½, from
/// H_ν(x) = 2(x/2)^ν / (√π Γ(ν+½)) ∫₀^{π/2} sin(x cos θ) sin^{2ν} θ dθ.
fn struve_h_integral(nu: f64, x: f64) -> f64 {
    let c = 2.0 * (x / 2.0).powf(nu) / (PI.sqrt() * gamma(nu + 0.5));
    c * integrate(
        |t| (x * t.cos()).sin() * t.sin().powf(2.0 * nu),
        0.0,
        FRAC_PI_2,
        panels_for(x + nu) + 8,
    )
}

/// (x/2)^ν / (√π Γ(ν+3/2)), the extra term in the Struve recurrence.
fn struve_extra(nu: f64, x: f64) -> f64 {
    (x / 2.0).powf(nu) * rgamma(nu + 1.5) / PI.sqrt()
}

/// f(−x) for an integer order ν, where f(x) has the factor x^(ν+1).
fn struve_negative(nu: f64, x: f64, f: fn(f64, f64) -> f64) -> f64 {
    if !is_int(nu) {
        return f64::NAN;
    }
    let v = f(nu, -x);
    if (nu as i64) % 2 == 0 {
        -v
    } else {
        v
    }
}

/// The Struve function H_ν(x).
pub fn struve_h(nu: f64, x: f64) -> f64 {
    if nu.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    if x < 0.0 {
        return struve_negative(nu, x, struve_h);
    }
    if x == 0.0 {
        return if nu > -1.0 { 0.0 } else { f64::NAN };
    }
    if x.is_infinite() {
        return if nu < 1.0 { 0.0 } else { f64::INFINITY };
    }
    if x <= 12.0 {
        return struve_series(nu, x, -1.0);
    }
    if x >= 40.0 && nu.abs() <= 10.0 {
        // H_ν − Y_ν ~ (1/π) Σ Γ(k+½) (x/2)^(ν−2k−1) / Γ(ν+½−k), whose
        // smallest term, near k = x/2, is about e^(−x).
        let h = x / 2.0;
        let mut sum = 0.0;
        for k in 0..(h.min(80.0) as usize) {
            let kf = k as f64;
            let t = gamma(kf + 0.5) * h.powf(nu - 2.0 * kf - 1.0) * rgamma(nu + 0.5 - kf);
            sum += t;
            if !(t.abs() >= 1e-17 * sum.abs()) {
                break;
            }
        }
        return bessel_y(nu, x) + sum / PI;
    }
    if nu >= 0.0 {
        return struve_h_integral(nu, x);
    }
    // Down from two orders at or above 0:
    // H_{ν−1} = (2ν/x) H_ν − H_{ν+1} + (x/2)^ν/(√π Γ(ν+3/2)).
    let steps = (-nu).ceil();
    let top = nu + steps;
    let (mut hi, mut lo) = (struve_h_integral(top + 1.0, x), struve_h_integral(top, x));
    let mut order = top;
    for _ in 0..steps as usize {
        let next = 2.0 * order / x * lo - hi + struve_extra(order, x);
        hi = lo;
        lo = next;
        order -= 1.0;
    }
    lo
}

/// The modified Struve function L_ν(x).
pub fn struve_l(nu: f64, x: f64) -> f64 {
    if nu.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    if x < 0.0 {
        return struve_negative(nu, x, struve_l);
    }
    if x == 0.0 {
        return if nu > -1.0 { 0.0 } else { f64::NAN };
    }
    if x > 700.0 {
        return f64::INFINITY;
    }
    struve_series(nu, x, 1.0)
}

// ---------------------------------------------------------------------------
// Incomplete elliptic integrals (Carlson's symmetric forms) and the Jacobi
// elliptic functions, all with modulus k

const CARLSON_TOL: f64 = 1e-3;

fn carlson_rf(mut x: f64, mut y: f64, mut z: f64) -> f64 {
    if x.min(y).min(z) < 0.0 {
        return f64::NAN;
    }
    for _ in 0..200 {
        let (sx, sy, sz) = (x.sqrt(), y.sqrt(), z.sqrt());
        let l = sx * (sy + sz) + sy * sz;
        x = (x + l) / 4.0;
        y = (y + l) / 4.0;
        z = (z + l) / 4.0;
        let a = (x + y + z) / 3.0;
        let (dx, dy, dz) = ((a - x) / a, (a - y) / a, (a - z) / a);
        if dx.abs().max(dy.abs()).max(dz.abs()) < CARLSON_TOL {
            let e2 = dx * dy - dz * dz;
            let e3 = dx * dy * dz;
            return (1.0 + (e2 / 24.0 - 0.1 - 3.0 / 44.0 * e3) * e2 + e3 / 14.0) / a.sqrt();
        }
    }
    f64::NAN
}

/// R_C(x, y), the Cauchy principal value when y < 0.
fn carlson_rc(x: f64, y: f64) -> f64 {
    if y < 0.0 {
        return (x / (x - y)).sqrt() * carlson_rc(x - y, -y);
    }
    if y == 0.0 || x < 0.0 {
        return f64::NAN;
    }
    let d = y - x;
    if d.abs() < 1e-12 * y {
        // Close to x = y: the series 1/√y (1 + (y−x)/(6y)…) is accurate.
        let t = d / y;
        return (1.0 + t / 6.0 + 3.0 * t * t / 40.0) / y.sqrt();
    }
    if x < y {
        (x / y).sqrt().acos() / d.sqrt()
    } else {
        ((x.sqrt() + (x - y).sqrt()) / y.sqrt()).ln() / (x - y).sqrt()
    }
}

/// R_J(x, y, z, p) for p > 0.
fn carlson_rj_pos(mut x: f64, mut y: f64, mut z: f64, mut p: f64) -> f64 {
    let mut sum = 0.0;
    let mut fac = 1.0;
    for _ in 0..200 {
        let (sx, sy, sz) = (x.sqrt(), y.sqrt(), z.sqrt());
        let l = sx * (sy + sz) + sy * sz;
        let alpha = (p * (sx + sy + sz) + sx * sy * sz).powi(2);
        let beta = p * (p + l).powi(2);
        sum += fac * carlson_rc(alpha, beta);
        fac /= 4.0;
        x = (x + l) / 4.0;
        y = (y + l) / 4.0;
        z = (z + l) / 4.0;
        p = (p + l) / 4.0;
        let a = (x + y + z + 2.0 * p) / 5.0;
        let (dx, dy, dz, dp) = ((a - x) / a, (a - y) / a, (a - z) / a, (a - p) / a);
        if dx.abs().max(dy.abs()).max(dz.abs()).max(dp.abs()) < CARLSON_TOL {
            let ea = dx * (dy + dz) + dy * dz;
            let eb = dx * dy * dz;
            let ec = dp * dp;
            let ed = ea - 3.0 * ec;
            let ee = eb + 2.0 * dp * (ea - ec);
            let (c1, c2, c3, c4) = (3.0 / 14.0, 1.0 / 3.0, 3.0 / 22.0, 3.0 / 26.0);
            let (c5, c6, c7, c8) = (0.75 * c3, 1.5 * c4, 0.5 * c2, 2.0 * c3);
            return 3.0 * sum
                + fac
                    * (1.0
                        + ed * (-c1 + c5 * ed - c6 * ee)
                        + eb * (c7 + dp * (-c8 + dp * c4))
                        + dp * ea * (c2 - dp * c3)
                        - c2 * dp * ec)
                    / (a * a.sqrt());
        }
    }
    f64::NAN
}

/// R_J(x, y, z, p) with x ≤ y ≤ z, the Cauchy principal value when p < 0.
fn carlson_rj(x: f64, y: f64, z: f64, p: f64) -> f64 {
    if p > 0.0 {
        return carlson_rj_pos(x, y, z, p);
    }
    if p == 0.0 {
        return f64::INFINITY;
    }
    let q = -p;
    let pp = y + (z - y) * (y - x) / (y + q);
    ((pp - y) * carlson_rj_pos(x, y, z, pp) - 3.0 * carlson_rf(x, y, z)
        + 3.0 * (x * y * z / (x * z + pp * q)).sqrt() * carlson_rc(x * z + pp * q, pp * q))
        / (y + q)
}

/// Splits φ into mπ + θ with |θ| ≤ π/2.
fn reduce_amplitude(phi: f64) -> (f64, f64) {
    let m = (phi / PI).round();
    (m, phi - m * PI)
}

/// (sin θ, cos² θ, 1 − k² sin² θ) for an incomplete integral.
fn amplitude_parts(theta: f64, k: f64) -> (f64, f64, f64) {
    let s = theta.sin();
    let c = theta.cos();
    (s, c * c, 1.0 - k * k * s * s)
}

/// F(φ, k) = ∫₀^φ dθ/√(1 − k² sin² θ).
pub fn elliptic_f(phi: f64, k: f64) -> f64 {
    if phi.is_nan() || k.is_nan() {
        return f64::NAN;
    }
    let (m, theta) = reduce_amplitude(phi);
    let (s, c2, d) = amplitude_parts(theta, k);
    let part = s * carlson_rf(c2, d, 1.0);
    if m == 0.0 {
        part
    } else {
        part + 2.0 * m * elliptic_k(k)
    }
}

/// E(φ, k) = ∫₀^φ √(1 − k² sin² θ) dθ.
pub fn elliptic_e_inc(phi: f64, k: f64) -> f64 {
    if phi.is_nan() || k.is_nan() {
        return f64::NAN;
    }
    let (m, theta) = reduce_amplitude(phi);
    let (s, c2, d) = amplitude_parts(theta, k);
    let part = s * carlson_rf(c2, d, 1.0) - k * k * s * s * s / 3.0 * carlson_rj(c2, d, 1.0, 1.0);
    if m == 0.0 {
        part
    } else {
        part + 2.0 * m * elliptic_e(k)
    }
}

/// Π(n, φ, k) = ∫₀^φ dθ / ((1 − n sin² θ) √(1 − k² sin² θ)), the
/// principal value where 1 − n sin² θ crosses 0.
pub fn elliptic_pi_inc(n: f64, phi: f64, k: f64) -> f64 {
    if n.is_nan() || phi.is_nan() || k.is_nan() {
        return f64::NAN;
    }
    let (m, theta) = reduce_amplitude(phi);
    let (s, c2, d) = amplitude_parts(theta, k);
    let p = 1.0 - n * s * s;
    let part = s * carlson_rf(c2, d, 1.0) + n * s * s * s / 3.0 * carlson_rj(c2, d, 1.0, p);
    if m == 0.0 {
        part
    } else {
        part + 2.0 * m * elliptic_pi(n, k)
    }
}

/// The complete Π(n, k) = Π(n, π/2, k).
pub fn elliptic_pi(n: f64, k: f64) -> f64 {
    if n == 1.0 {
        return f64::INFINITY;
    }
    if n.is_nan() || k.is_nan() || k.abs() >= 1.0 {
        return if k.abs() == 1.0 {
            f64::INFINITY
        } else {
            f64::NAN
        };
    }
    let d = 1.0 - k * k;
    carlson_rf(0.0, d, 1.0) + n / 3.0 * carlson_rj(0.0, d, 1.0, 1.0 - n)
}

/// The Jacobi elliptic functions (sn, cn, dn, am) of u with modulus k.
pub fn jacobi(u: f64, k: f64) -> (f64, f64, f64, f64) {
    if u.is_nan() || k.is_nan() {
        return (f64::NAN, f64::NAN, f64::NAN, f64::NAN);
    }
    let k = k.abs();
    if k == 0.0 {
        return (u.sin(), u.cos(), 1.0, u);
    }
    if k == 1.0 {
        let am = 2.0 * u.exp().atan() - FRAC_PI_2;
        return (u.tanh(), 1.0 / u.cosh(), 1.0 / u.cosh(), am);
    }
    if k > 1.0 {
        // Reciprocal modulus: sn(u,k) = sn(ku,1/k)/k, cn ↔ dn.
        let (s, c, d, _) = jacobi(k * u, 1.0 / k);
        let sn = s / k;
        return (sn, d, c, sn.asin());
    }
    // Descending Landen (the AGM), Abramowitz & Stegun 16.4.
    let mut a = vec![1.0];
    let mut c = vec![k];
    let mut b = (1.0 - k * k).sqrt();
    for _ in 0..40 {
        let (an, bn) = (a[a.len() - 1], b);
        let cn = (an - bn) / 2.0;
        a.push((an + bn) / 2.0);
        c.push(cn);
        b = (an * bn).sqrt();
        if cn.abs() < 1e-16 {
            break;
        }
    }
    let n = a.len() - 1;
    let mut phi = 2f64.powi(n as i32) * a[n] * u;
    let mut prev = phi;
    for i in (1..=n).rev() {
        prev = phi;
        phi = (phi + (c[i] / a[i] * phi.sin()).asin()) / 2.0;
    }
    let (sn, cn) = phi.sin_cos();
    let dn = if n >= 1 { cn / (prev - phi).cos() } else { 1.0 };
    (sn, cn, dn, phi)
}

// ---------------------------------------------------------------------------
// Delta, steps and boxes

/// The Dirac delta's value as a function: 0 away from 0 and infinite at 0.
/// Its weight shows only in integrals and on the graph, which treat it as
/// an impulse.
pub fn dirac(x: f64) -> f64 {
    if x.is_nan() {
        f64::NAN
    } else if x == 0.0 {
        f64::INFINITY
    } else {
        0.0
    }
}

/// The Heaviside step: 0 for x < 0, 1 for x > 0 and ½ at 0.
pub fn heaviside(x: f64) -> f64 {
    if x.is_nan() {
        f64::NAN
    } else if x > 0.0 {
        1.0
    } else if x < 0.0 {
        0.0
    } else {
        0.5
    }
}

/// The Kronecker delta: 1 when m = n and 0 otherwise.
pub fn kronecker(m: f64, n: f64) -> f64 {
    if m.is_nan() || n.is_nan() {
        f64::NAN
    } else if m == n {
        1.0
    } else {
        0.0
    }
}

/// sinc x = sin(x)/x, 1 at 0.
pub fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-8 {
        1.0 - x * x / 6.0
    } else {
        crate::builtins::sin(x) / x
    }
}

/// The box: 1 for |x| < ½, ½ at x = ±½, 0 outside.
pub fn rect(x: f64) -> f64 {
    heaviside(x + 0.5) - heaviside(x - 0.5)
}

/// The triangle max(1 − |x|, 0).
pub fn tri(x: f64) -> f64 {
    if x.is_nan() {
        f64::NAN
    } else {
        (1.0 - x.abs()).max(0.0)
    }
}

// ---------------------------------------------------------------------------
// Fresnel integrals

/// (S(x), C(x)): ∫₀ˣ sin(πt²/2) dt and ∫₀ˣ cos(πt²/2) dt.
pub fn fresnel(x: f64) -> (f64, f64) {
    if x.is_nan() {
        return (f64::NAN, f64::NAN);
    }
    if x.is_infinite() {
        return (0.5f64.copysign(x), 0.5f64.copysign(x));
    }
    let ax = x.abs();
    let (s, c) = if ax < 1e-150 {
        (0.0, ax)
    } else if ax <= 1.5 {
        // The power series, adding the sine and cosine terms in turn.
        let fact = FRAC_PI_2 * ax * ax;
        let (mut sum, mut sums, mut sumc) = (0.0, 0.0, ax);
        let (mut sign, mut odd, mut term, mut n) = (1.0, true, ax, 3.0);
        for k in 1..200 {
            term *= fact / k as f64;
            sum += sign * term / n;
            let test = sum.abs() * 1e-17;
            if odd {
                sign = -sign;
                sums = sum;
                sum = sumc;
            } else {
                sumc = sum;
                sum = sums;
            }
            if term < test {
                break;
            }
            odd = !odd;
            n += 2.0;
        }
        (sums, sumc)
    } else {
        // A continued fraction for the complementary error function.
        let pix2 = PI * ax * ax;
        let cmul = |a: (f64, f64), b: (f64, f64)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let cinv = |a: (f64, f64)| {
            let m = a.0 * a.0 + a.1 * a.1;
            (a.0 / m, -a.1 / m)
        };
        let mut b = (1.0, -pix2);
        let mut cc = (1e300, 0.0);
        let mut d = cinv(b);
        let mut h = d;
        let mut n = -1.0;
        for _ in 2..400 {
            n += 2.0;
            let a = -n * (n + 1.0);
            b.0 += 4.0;
            d = cinv((a * d.0 + b.0, a * d.1 + b.1));
            let ic = cinv(cc);
            cc = (b.0 + a * ic.0, b.1 + a * ic.1);
            let del = cmul(cc, d);
            h = cmul(h, del);
            if (del.0 - 1.0).abs() + del.1.abs() < 1e-16 {
                break;
            }
        }
        h = cmul(h, (ax, -ax));
        let e = cmul(((0.5 * pix2).cos(), (0.5 * pix2).sin()), h);
        let cs = cmul((0.5, 0.5), (1.0 - e.0, -e.1));
        (cs.1, cs.0)
    };
    if x < 0.0 {
        (-s, -c)
    } else {
        (s, c)
    }
}

// ---------------------------------------------------------------------------
// Incomplete gamma functions

/// (γ(s, x), Γ(s, x)) for s > 0 and x ≥ 0.
fn incomplete_gamma(s: f64, x: f64) -> (f64, f64) {
    if x == 0.0 {
        return (0.0, gamma(s));
    }
    let scale = (-x + s * x.ln()).exp();
    if x < s + 1.0 {
        let (mut ap, mut del) = (s, 1.0 / s);
        let mut sum = del;
        for _ in 0..10_000 {
            ap += 1.0;
            del *= x / ap;
            sum += del;
            if del.abs() < sum.abs() * 1e-17 {
                break;
            }
        }
        let lower = sum * scale;
        (lower, gamma(s) - lower)
    } else {
        let tiny = 1e-300;
        let mut b = x + 1.0 - s;
        let mut c = 1.0 / tiny;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..10_000 {
            let an = -(i as f64) * (i as f64 - s);
            b += 2.0;
            d = an * d + b;
            if d.abs() < tiny {
                d = tiny;
            }
            c = b + an / c;
            if c.abs() < tiny {
                c = tiny;
            }
            d = 1.0 / d;
            let del = d * c;
            h *= del;
            if (del - 1.0).abs() < 1e-16 {
                break;
            }
        }
        let upper = scale * h;
        (gamma(s) - upper, upper)
    }
}

/// The upper incomplete gamma function Γ(s, x) = ∫ₓ^∞ t^{s−1} e^{−t} dt,
/// for x > 0 (x ≥ 0 when s > 0) and any real s.
pub fn gamma_upper(s: f64, x: f64) -> f64 {
    if s.is_nan() || x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return 0.0;
    }
    if s > 0.0 {
        return incomplete_gamma(s, x).1;
    }
    if x == 0.0 {
        return f64::INFINITY;
    }
    // Down from s + k > 0: Γ(s, x) = (Γ(s + 1, x) − xˢe^{−x}) / s, with
    // Γ(0, x) = E₁(x).
    let k = (-s).floor() as i64 + 1;
    if k > 1000 {
        return f64::NAN;
    }
    let top = s + k as f64;
    let mut value = if top == 1.0 && is_int(s) {
        // s a whole number ≤ 0: start from Γ(0, x) = E₁(x).
        e1(x)
    } else {
        incomplete_gamma(top, x).1
    };
    let mut a = if is_int(s) { 0.0 } else { top };
    let steps = if is_int(s) { -s as i64 } else { k };
    for _ in 0..steps {
        a -= 1.0;
        value = (value - x.powf(a) * (-x).exp()) / a;
    }
    value
}

/// The lower incomplete gamma function γ(s, x) = ∫₀ˣ t^{s−1} e^{−t} dt,
/// for s > 0 and x ≥ 0.
pub fn gamma_lower(s: f64, x: f64) -> f64 {
    if s.is_nan() || x.is_nan() || x < 0.0 || s <= 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return gamma(s);
    }
    incomplete_gamma(s, x).0
}

// ---------------------------------------------------------------------------
// Orthogonal polynomials

/// The degree n as a whole number, when it is one that can be reached by
/// stepping up a recurrence.
fn degree(n: f64) -> Option<u32> {
    (n >= 0.0 && n.fract() == 0.0 && n <= 100_000.0).then_some(n as u32)
}

/// Steps p_{k+1} = step(k, p_k, p_{k−1}) up from p₀ and p₁.
fn recur(n: u32, p0: f64, p1: f64, step: impl Fn(f64, f64, f64) -> f64) -> f64 {
    if n == 0 {
        return p0;
    }
    let (mut a, mut b) = (p0, p1);
    for k in 1..n {
        (a, b) = (b, step(k as f64, b, a));
    }
    b
}

/// The Legendre polynomial Pₙ(x).
pub fn legendre(n: f64, x: f64) -> f64 {
    let Some(n) = degree(n) else { return f64::NAN };
    recur(n, 1.0, x, |k, p, q| {
        ((2.0 * k + 1.0) * x * p - k * q) / (k + 1.0)
    })
}

/// The Chebyshev polynomial of the first kind Tₙ(x).
pub fn chebyshev_t(n: f64, x: f64) -> f64 {
    let Some(n) = degree(n) else { return f64::NAN };
    recur(n, 1.0, x, |_, p, q| 2.0 * x * p - q)
}

/// The Chebyshev polynomial of the second kind Uₙ(x).
pub fn chebyshev_u(n: f64, x: f64) -> f64 {
    let Some(n) = degree(n) else { return f64::NAN };
    recur(n, 1.0, 2.0 * x, |_, p, q| 2.0 * x * p - q)
}

/// The (physicists') Hermite polynomial Hₙ(x).
pub fn hermite(n: f64, x: f64) -> f64 {
    let Some(n) = degree(n) else { return f64::NAN };
    recur(n, 1.0, 2.0 * x, |k, p, q| 2.0 * x * p - 2.0 * k * q)
}

/// The Laguerre polynomial Lₙ(x).
pub fn laguerre(n: f64, x: f64) -> f64 {
    let Some(n) = degree(n) else { return f64::NAN };
    recur(n, 1.0, 1.0 - x, |k, p, q| {
        ((2.0 * k + 1.0 - x) * p - k * q) / (k + 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * (1.0 + b.abs())
    }

    macro_rules! check {
        ($got:expr, $want:expr) => {
            check!($got, $want, 1e-11)
        };
        ($got:expr, $want:expr, $tol:expr) => {{
            let (g, w) = ($got, $want);
            assert!(close(g, w, $tol), "{} = {g}, want {w}", stringify!($got));
        }};
    }

    #[test]
    fn delta_step_and_boxes() {
        assert_eq!(dirac(0.3), 0.0);
        assert_eq!(dirac(0.0), f64::INFINITY);
        assert_eq!(heaviside(-1.0), 0.0);
        assert_eq!(heaviside(0.0), 0.5);
        assert_eq!(heaviside(2.0), 1.0);
        assert_eq!(kronecker(2.0, 2.0), 1.0);
        assert_eq!(kronecker(2.0, 3.0), 0.0);
        assert_eq!(rect(0.2), 1.0);
        assert_eq!(rect(0.5), 0.5);
        assert_eq!(rect(0.7), 0.0);
        assert_eq!(tri(0.25), 0.75);
        assert!((sinc(PI / 2.0) - 2.0 / PI).abs() < 1e-15);
        assert_eq!(sinc(0.0), 1.0);
    }

    #[test]
    fn fresnel_integrals() {
        // Values from DLMF / mpmath.
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        let (s, c) = fresnel(1.0);
        assert!(close(s, 0.438_259_147_390_354_8), "{s}");
        assert!(close(c, 0.779_893_400_376_822_8), "{c}");
        let (s, c) = fresnel(2.5);
        assert!(close(s, 0.619_181_755_819_593), "{s}");
        assert!(close(c, 0.457_413_009_641_777), "{c}");
        let (s, c) = fresnel(-1.5);
        assert!(close(s, -0.697_504_960_082_093_5), "{s}");
        assert!(close(c, -0.445_261_176_039_821_1), "{c}");
        let (s, _) = fresnel(1e4);
        assert!((s - 0.5).abs() < 1e-4);
    }

    #[test]
    fn incomplete_gamma_functions() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12 * (1.0 + b.abs());
        // Γ(1, x) = e^{−x}, γ(1, x) = 1 − e^{−x}.
        assert!(close(gamma_upper(1.0, 2.0), (-2.0f64).exp()));
        assert!(close(gamma_lower(1.0, 0.5), 1.0 - (-0.5f64).exp()));
        // Γ(½, x) = √π erfc(√x).
        assert!(close(gamma_upper(0.5, 3.0), PI.sqrt() * erfc(3f64.sqrt())));
        assert!(close(gamma_lower(0.5, 0.2), PI.sqrt() * erf(0.2f64.sqrt())));
        // Γ(0, x) = E₁(x), Γ(−1, x) = e^{−x}/x − E₁(x).
        assert!(close(gamma_upper(0.0, 1.0), 0.219_383_934_395_520_3));
        assert!(close(
            gamma_upper(-1.0, 1.0),
            (-1.0f64).exp() - 0.219_383_934_395_520_3
        ));
        // Γ(−½, 1) = 2e^{−1} − 2√π erfc(1).
        let want = 2.0 * (-1.0f64).exp() - 2.0 * PI.sqrt() * erfc(1.0);
        assert!(
            close(gamma_upper(-0.5, 1.0), want),
            "{}",
            gamma_upper(-0.5, 1.0)
        );
        assert!(close(gamma_upper(3.0, 0.0), 2.0));
        assert!(close(gamma_lower(4.0, 10.0) + gamma_upper(4.0, 10.0), 6.0));
    }

    #[test]
    fn orthogonal_polynomials() {
        let x: f64 = 0.3;
        assert!((legendre(3.0, x) - 0.5 * (5.0 * x.powi(3) - 3.0 * x)).abs() < 1e-15);
        assert!((chebyshev_t(4.0, x) - (8.0 * x.powi(4) - 8.0 * x * x + 1.0)).abs() < 1e-15);
        assert!((chebyshev_t(7.0, x) - (7.0 * x.acos()).cos()).abs() < 1e-13);
        assert!((chebyshev_u(2.0, x) - (4.0 * x * x - 1.0)).abs() < 1e-15);
        assert!((hermite(3.0, x) - (8.0 * x.powi(3) - 12.0 * x)).abs() < 1e-14);
        assert!((laguerre(2.0, x) - 0.5 * (x * x - 4.0 * x + 2.0)).abs() < 1e-15);
        assert_eq!(legendre(0.0, x), 1.0);
        assert!(legendre(1.5, x).is_nan());
    }

    #[test]
    fn gamma_family() {
        check!(gamma(0.5), PI.sqrt());
        check!(gamma(5.0), 24.0);
        check!(gamma(-1.5), 2.363_271_801_207_355);
        assert!(gamma(-2.0).is_nan());
        check!(digamma(1.0), -EULER);
        check!(digamma(0.5), -EULER - 2.0 * 2f64.ln());
        check!(digamma(-0.5), 0.036_489_973_978_576_52);
        check!(beta(2.0, 3.0), 1.0 / 12.0);
        let g = gamma_complex(C::new(1.0, 1.0));
        check!(g.re, 0.498_015_668_118_356);
        check!(g.im, -0.154_949_828_301_810_7);
        let g = gamma_complex(C::new(-0.5, 2.0));
        check!(g.re, -0.039_038_849_162_115_52, 1e-9);
        check!(g.im, -0.035_167_876_062_686_94, 1e-9);
    }

    #[test]
    fn error_functions() {
        check!(erf(1.0), 0.842_700_792_949_714_9);
        check!(erfc(2.0), 0.004_677_734_981_047_266);
        check!(erfi(1.0), 1.650_425_758_797_543);
        check!(erfi(6.0), 4.112_751_455_828_239e14, 1e-9);
        check!(erfi(-0.3), -0.348_949_338_758_936_2);
    }

    #[test]
    fn zeta_values() {
        check!(zeta(2.0), PI * PI / 6.0);
        check!(zeta(3.0), 1.202_056_903_159_594_3);
        check!(zeta(0.0), -0.5);
        check!(zeta(-1.0), -1.0 / 12.0);
        check!(zeta(0.5), -1.460_354_508_809_586_8);
        check!(zeta(-2.5), 0.008_516_928_777_850_33, 1e-9);
        assert_eq!(zeta(-4.0), 0.0);
        // The first nontrivial zero.
        let z = zeta_complex(C::new(0.5, 14.134_725_141_734_693));
        assert!(z.abs() < 1e-9, "{z:?}");
        let z = zeta_complex(C::new(2.0, 1.0));
        check!(z.re, 1.150_355_703_254_903, 1e-10);
        check!(z.im, -0.437_530_865_919_607_9, 1e-10);
        let z = zeta_complex(C::new(-1.0, 3.0));
        check!(z.re, 0.274_124_084_675_719_3, 1e-9);
        check!(z.im, 0.058_777_533_260_970_82, 1e-9);
    }

    #[test]
    fn bessel_functions() {
        check!(bessel_j(0.0, 1.0), 0.765_197_686_557_966_6);
        check!(bessel_j(2.0, 10.0), 0.254_630_313_685_120_9);
        check!(
            bessel_j(0.5, 2.0),
            (2.0 / (PI * 2.0)).sqrt() * 2f64.sin(),
            1e-10
        );
        check!(bessel_j(1.5, 30.0), -0.027_267_945_711_177_69, 1e-9);
        check!(
            bessel_j(-0.5, 2.0),
            (2.0 / (PI * 2.0)).sqrt() * 2f64.cos(),
            1e-10
        );
        check!(bessel_y(0.0, 1.0), 0.088_256_964_215_676_96);
        check!(
            bessel_y(0.5, 2.0),
            -(2.0 / (PI * 2.0)).sqrt() * 2f64.cos(),
            1e-10
        );
        check!(bessel_i(0.0, 1.0), 1.266_065_877_752_008_4);
        check!(bessel_i(1.0, 20.0), 4.245_497_338_512_777e7, 1e-10);
        check!(
            bessel_i(0.5, 2.0),
            (2.0 / (PI * 2.0)).sqrt() * 2f64.sinh(),
            1e-10
        );
        check!(bessel_k(0.0, 1.0), 0.421_024_438_240_708_3);
        check!(bessel_k(0.5, 2.0), (PI / 4.0).sqrt() * (-2f64).exp(), 1e-10);
        check!(bessel_k(1.0, 0.01), 99.973_894_118_296_25, 1e-10);
    }

    #[test]
    fn airy_functions() {
        check!(airy_ai(0.0), AI0);
        check!(airy_ai(1.0), 0.135_292_416_312_881_4);
        check!(airy_ai(3.0), 0.006_591_139_357_460_72, 1e-9);
        check!(airy_ai(-5.0), 0.350_761_009_024_114, 1e-9);
        check!(airy_bi(1.0), 1.207_423_594_952_871);
        check!(airy_bi(3.0), 14.037_328_963_730_23, 1e-9);
        check!(airy_bi(-5.0), -0.138_369_134_901_600_5, 1e-9);
    }

    #[test]
    fn integrals() {
        check!(si(1.0), 0.946_083_070_367_183);
        check!(si(10.0), 1.658_347_594_218_874);
        check!(si(-3.0), -1.848_652_527_999_468);
        check!(ci(1.0), 0.337_403_922_900_968_1);
        check!(ci(10.0), -0.045_456_433_004_455_37);
        check!(ei(1.0), 1.895_117_816_355_937);
        check!(ei(-1.0), -0.219_383_934_395_520_3);
        check!(ei(50.0), 1.058_563_689_713_169e20, 1e-10);
        check!(li(10.0), 6.165_599_504_787_298);
    }

    #[test]
    fn lambert_w_values() {
        check!(lambert_w(1.0), 0.567_143_290_409_783_8);
        check!(lambert_w(-0.2), -0.259_171_101_819_073_8);
        check!(lambert_w(100.0), 3.385_630_140_290_05);
        check!(lambert_w(-0.36), -0.806_084_315_970_817_6, 1e-9);
        assert!(lambert_w(-1.0).is_nan());
    }

    #[test]
    fn polylog_values() {
        check!(polylog(2.0, 0.5), PI * PI / 12.0 - 2f64.ln().powi(2) / 2.0);
        check!(polylog(2.0, 0.9), 1.299_714_723_004_959, 1e-10);
        check!(polylog(2.0, -1.0), -PI * PI / 12.0, 1e-10);
        check!(polylog(3.0, 0.75), 0.844_425_808_862_204_5, 1e-10);
        check!(polylog(1.0, 0.8), -(0.2f64).ln(), 1e-10);
        check!(polylog(2.0, -3.0), -1.939_375_420_766_708, 1e-10);
        check!(polylog(0.5, 0.7), 1.579_938_318_100_295, 1e-9);
        check!(polylog(2.0, 1.0), PI * PI / 6.0);
    }

    #[test]
    fn elliptic_integrals() {
        check!(elliptic_k(0.0), FRAC_PI_2);
        check!(elliptic_k(0.5), 1.685_750_354_812_596);
        check!(elliptic_e(0.5), 1.467_462_209_339_427);
        check!(elliptic_e(1.0), 1.0);
    }
    fn mp_h0_45() -> f64 {
        0.041_200_620_266_198_054
    }

    #[test]
    fn struve_and_incomplete_elliptic() {
        check!(struve_h(0.0, 1.0), 0.568_656_627_048_287_95, 1e-12);
        check!(struve_h(1.0, 1.0), 0.198_457_336_201_944_4, 1e-12);
        check!(struve_h(0.0, 20.0), 0.094_393_698_081_323_45, 1e-9);
        check!(struve_h(2.5, 15.0), 5.718_654_009_530_938, 1e-9);
        check!(struve_h(-0.3, 4.0), -0.152_947_136_205_514_94, 1e-11);
        check!(struve_h(-0.3, 25.0), -0.064_823_297_629_724_45, 1e-8);
        check!(struve_h(0.0, -2.0), -0.790_858_849_508_095_9, 1e-11);
        check!(struve_h(-1.5, 30.0), 0.027_267_945_711_177_69, 1e-8);
        check!(struve_h(3.0, 100.0), 424.649_025_037_222_5, 1e-9);
        check!(struve_h(0.0, 45.0), mp_h0_45(), 1e-9);
        check!(struve_h(0.5, 60.0), 0.201_111_137_607_888_47, 1e-9);
        check!(struve_h(-1.5, 50.0), 0.109_476_872_988_318_04, 1e-9);
        check!(struve_l(0.0, 1.0), 0.710_243_185_937_890_9, 1e-12);
        check!(struve_l(1.0, 30.0), 768_532_038_938.321_1, 1e-10);
        check!(struve_l(0.5, 3.0), 4.177_098_891_899_722, 1e-12);
        check!(struve_l(-2.0, 5.0), 17.487_306_859_921_317, 1e-11);
        check!(elliptic_f(1.2, 0.7), 1.337_004_129_557_111_5, 1e-13);
        check!(elliptic_e_inc(1.2, 0.7), 1.085_291_433_844_699_4, 1e-13);
        check!(
            elliptic_pi_inc(0.4, 1.2, 0.7),
            1.610_008_279_495_957_6,
            1e-13
        );
        check!(elliptic_pi(0.4, 0.7), 2.434_250_291_530_788, 1e-13);
        check!(
            elliptic_pi_inc(2.0, 0.5, 0.5),
            0.620_369_692_388_485_5,
            1e-12
        );
        check!(elliptic_f(4.0, 0.3), 4.082_894_148_315_344, 1e-13);
        check!(elliptic_f(FRAC_PI_2, 0.7), elliptic_k(0.7), 1e-14);
        let (sn, cn, dn, _) = jacobi(1.3, 0.6);
        check!(sn, 0.934_159_410_259_483_6, 1e-13);
        check!(cn, 0.356_855_988_073_135_5, 1e-13);
        check!(dn, 0.828_157_370_697_451, 1e-13);
        check!(jacobi(0.4, 1.5).0, 0.368_242_975_283_095_05, 1e-13);
        // am is the inverse of F.
        check!(elliptic_f(jacobi(2.1, 0.8).3, 0.8), 2.1, 1e-13);
    }
}
