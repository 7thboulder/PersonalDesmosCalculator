//! Exact steps for a linear equation with constant coefficients.
//!
//! When every term of the equation is a constant times u, u_t or the top
//! time derivative (each differentiated any number of times in space),
//! plus a forcing f(x, y, t) that doesn't read u, each wave of the grid
//! moves on its own: a sine, cosine or Fourier wave of u is a damped
//! oscillator (second order) or a growing or decaying amount (first
//! order), driven by the same wave of the forcing. So the grid goes to
//! waves, each wave is stepped by its exact solution, and only the
//! forcing, taken as a straight line in time across each step, limits the
//! step. Edges map onto the waves: two free ends onto cosines (u's mirror
//! image past each end), two ends held at 0 onto sines, a period onto
//! Fourier waves. Space derivatives are the waves' exact ones, (ik)^n.

use graph_expr::pdesim::{Field, PdeSim, Side};
use rustfft::num_complex::Complex64 as C;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

/// Longest exact step: the forcing is a straight line across it.
pub const MAX_STEP: f64 = 0.02;
/// Most steps taken before the picture is worked out again.
pub const MAX_BATCH: usize = 50;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// A period: Fourier waves.
    Round,
    /// Two free ends: cosines.
    Even,
    /// Two ends held at 0: sines.
    Odd,
}

struct Axis {
    kind: Kind,
    n: usize,
    /// The transform's length: n round a period, 2(n − 1) for the mirror
    /// images past two ends.
    len: usize,
    forward: Arc<dyn Fft<f64>>,
    inverse: Arc<dyn Fft<f64>>,
    /// Each wave's number, by its place.
    k: Vec<f64>,
}

impl Axis {
    fn new(kind: Kind, n: usize, d: f64, planner: &mut FftPlanner<f64>) -> Axis {
        let len = if kind == Kind::Round { n } else { 2 * (n - 1) };
        let k = (0..n)
            .map(|m| match kind {
                Kind::Round => {
                    let m = if m <= n / 2 {
                        m as f64
                    } else {
                        m as f64 - n as f64
                    };
                    std::f64::consts::TAU * m / (n as f64 * d)
                }
                _ => std::f64::consts::PI * m as f64 / ((n - 1) as f64 * d),
            })
            .collect();
        Axis {
            kind,
            n,
            len,
            forward: planner.plan_fft_forward(len),
            inverse: planner.plan_fft_inverse(len),
            k,
        }
    }

    /// (ik)^b for wave m. An odd derivative of the highest Fourier wave
    /// (which has no sign to tell its direction) is 0.
    fn symbol(&self, b: u8, m: usize) -> C {
        if b == 0 {
            return C::new(1.0, 0.0);
        }
        if b % 2 == 1 && self.kind == Kind::Round && self.n % 2 == 0 && m == self.n / 2 {
            return C::new(0.0, 0.0);
        }
        C::new(0.0, self.k[m]).powu(b as u32)
    }

    /// One line to waves (`inverse` false) or back, in place; `buf` is
    /// scratch of the transform's length.
    fn run(&self, line: &mut [C], buf: &mut [C], scratch: &mut [C], back: bool) {
        let n = self.n;
        let zero = C::new(0.0, 0.0);
        match self.kind {
            Kind::Round => {
                buf[..n].copy_from_slice(line);
            }
            Kind::Even => {
                buf[..n].copy_from_slice(line);
                for j in 1..n - 1 {
                    buf[self.len - j] = line[j];
                }
            }
            Kind::Odd => {
                buf[0] = zero;
                buf[n - 1] = zero;
                for j in 1..n - 1 {
                    buf[j] = line[j];
                    buf[self.len - j] = -line[j];
                }
            }
        }
        if back {
            self.inverse
                .process_with_scratch(&mut buf[..self.len], scratch);
            let scale = 1.0 / self.len as f64;
            for (l, b) in line.iter_mut().zip(buf.iter()) {
                *l = b * scale;
            }
        } else {
            self.forward
                .process_with_scratch(&mut buf[..self.len], scratch);
            line.copy_from_slice(&buf[..n]);
        }
    }
}

/// What the equation is, read as constants: c times each derivative it
/// reads (in the order of `PdeSim::reads`), plus the forcing.
pub struct Linear {
    pub coef: Vec<f64>,
}

/// The equation's constant coefficients, or `None` unless it is linear
/// in everything it reads with the same coefficients at every point and
/// time tried. `points` are (x, y) to try at; times run over [t0, end].
pub fn linear(spec: &PdeSim, points: &[(f64, f64)], t0: f64, end: f64) -> Option<Linear> {
    let reads = spec.reads.len();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    let eval = |x: f64, y: f64, t: f64, d: &[f64]| {
        let mut v = PdeSim::values(y, t);
        v[2..2 + reads].copy_from_slice(d);
        spec.equation.eval_n(x, &v)
    };
    let (x, y) = *points.first()?;
    let zero = vec![0.0; reads];
    let f0 = eval(x, y, t0, &zero);
    let mut coef = vec![0.0; reads];
    for k in 0..reads {
        let mut d = zero.clone();
        d[k] = 1.0;
        coef[k] = eval(x, y, t0, &d) - f0;
        if !coef[k].is_finite() {
            return None;
        }
    }
    // The top derivative must be there to solve for.
    if coef[0] == 0.0 {
        return None;
    }
    let size = coef.iter().fold(1.0f64, |m, c| m.max(c.abs()));
    for (n, &(x, y)) in points.iter().enumerate() {
        let t = t0 + (end - t0) * (n as f64 * 0.618_034).fract();
        let d: Vec<f64> = (0..reads).map(|_| 3.0 * random()).collect();
        let f = eval(x, y, t, &zero);
        let want = f + coef.iter().zip(&d).map(|(c, v)| c * v).sum::<f64>();
        let got = eval(x, y, t, &d);
        if !f.is_finite() || !(got - want).abs().le(&(1e-9 * (size * 10.0 + f.abs()))) {
            return None;
        }
    }
    Some(Linear { coef })
}

/// How each axis goes to waves, given its two ends, or `None` when the
/// ends don't map onto waves (one free and one held, a held end not at 0,
/// a slope other than 0).
fn kind(low: &Side, high: &Side, zero_at: &dyn Fn(&graph_expr::Program) -> bool) -> Option<Kind> {
    let free = |s: &Side| match s {
        Side::Free => true,
        Side::Slope(p) => zero_at(p),
        _ => false,
    };
    let held = |s: &Side| matches!(s, Side::Fixed(p) if zero_at(p));
    match (low, high) {
        (Side::Periodic, Side::Periodic) => Some(Kind::Round),
        _ if free(low) && free(high) => Some(Kind::Even),
        _ if held(low) && held(high) => Some(Kind::Odd),
        _ => None,
    }
}

/// Whether the edges of `spec` map onto waves, before building anything.
pub fn edges_suit(spec: &PdeSim, t0: f64, end: f64) -> bool {
    if spec.polar {
        return false;
    }
    let [xd, yd] = spec.domain;
    let zero_at = |p: &graph_expr::Program| {
        (0..12).all(|n| {
            let f = n as f64 / 11.0;
            let x = xd[0] + (xd[1] - xd[0]) * (f * 0.73 + 0.13).fract();
            let y = yd[0] + (yd[1] - yd[0]) * f;
            let t = t0 + (end - t0) * f;
            p.eval3(x, y, t) == 0.0
        })
    };
    let x = kind(&spec.sides[0], &spec.sides[1], &zero_at);
    let y = if spec.dims == 2 {
        kind(&spec.sides[2], &spec.sides[3], &zero_at)
    } else {
        Some(Kind::Round)
    };
    let (Some(x), Some(y)) = (x, y) else {
        return false;
    };
    // Odd derivatives turn cosines into sines: only round a period.
    spec.reads.iter().all(|d| {
        (d.x % 2 == 0 || x == Kind::Round) && (d.y % 2 == 0 || y == Kind::Round || spec.dims == 1)
    })
}

pub struct Spectral {
    nx: usize,
    ny: usize,
    axes: Vec<Axis>,
    order: usize,
    /// Each wave's rates: λ (first order), or the two of the oscillator
    /// u'' + p u' + r u = g (second order), and −1/M, which turns the
    /// forcing's wave into g.
    rates: Vec<[C; 2]>,
    drive: Vec<C>,
    /// u and u_t as waves, at time `t`, with the forcing's waves then.
    u: Vec<C>,
    v: Vec<C>,
    f: Vec<C>,
    pub t: f64,
    /// Whether the forcing changes in time.
    varies: bool,
    /// When the forcing is a fixed shape S(x, y) times g(t): S's waves,
    /// and where and how big S is at its biggest, to read g from.
    shape: Option<(Vec<C>, usize, f64)>,
    /// g at time `t`, for such a forcing.
    g: f64,
    /// Each wave's step numbers for a step of the length given, and the
    /// last step's length.
    factors: Option<(f64, Vec<[C; 8]>)>,
    last_h: f64,
}

/// What a step of one wave reads.
struct Ref<'a> {
    rates: &'a [[C; 2]],
    drive: &'a [C],
    order: usize,
}

impl Ref<'_> {
    /// What wave `at` is multiplied by in a step of `h`: first order,
    /// e^{λh} on u and h φ₁, h φ₂ on the forcing at the start and its
    /// change; second order, e^{Ah} on (u, u_t) then those two for u and
    /// for u_t.
    fn factors(&self, at: usize, h: f64) -> [C; 8] {
        let d = self.drive[at];
        let zero = C::new(0.0, 0.0);
        if self.order == 1 {
            let z = self.rates[at][0] * h;
            let e = z.exp();
            [
                e,
                h * phi1_of(z, e) * d,
                h * phi2_of(z, e) * d,
                zero,
                zero,
                zero,
                zero,
                zero,
            ]
        } else {
            let [l1, l2] = self.rates[at];
            let [e, a, b] = matrices(l1, l2, h);
            [
                e[0],
                e[1],
                e[2],
                e[3],
                a[1] * d,
                b[1] * d,
                a[3] * d,
                b[3] * d,
            ]
        }
    }
}

/// The forcing over the grid at a time, and at one point of it.
pub struct Forcing<'a> {
    pub grid: &'a dyn Fn(f64) -> Vec<f64>,
    pub at: &'a dyn Fn(usize, f64) -> f64,
}

impl Spectral {
    /// The waves for a grid of `nx` by `ny` points `dx` and `dy` apart
    /// (`ny` 1 for a line), or `None` when the equation's top derivative
    /// vanishes for some wave.
    pub fn new(
        spec: &PdeSim,
        lin: &Linear,
        nx: usize,
        ny: usize,
        dx: f64,
        dy: f64,
    ) -> Option<Spectral> {
        let mut planner = FftPlanner::new();
        // The edges were checked by `edges_suit`.
        let zero_at = |_: &graph_expr::Program| true;
        let x = kind(&spec.sides[0], &spec.sides[1], &zero_at)?;
        let mut axes = vec![Axis::new(x, nx, dx, &mut planner)];
        if spec.dims == 2 {
            let y = kind(&spec.sides[2], &spec.sides[3], &zero_at)?;
            axes.push(Axis::new(y, ny, dy, &mut planner));
        }
        let mut rates = vec![[C::new(0.0, 0.0); 2]; nx * ny];
        let mut drive = vec![C::new(0.0, 0.0); nx * ny];
        let mut most = 0.0f64;
        for j in 0..ny {
            for i in 0..nx {
                let (mut m, mut p, mut r) = (C::new(0.0, 0.0), C::new(0.0, 0.0), C::new(0.0, 0.0));
                for (d, &c) in spec.reads.iter().zip(&lin.coef) {
                    let mut s = axes[0].symbol(d.x, i);
                    if spec.dims == 2 {
                        s *= axes[1].symbol(d.y, j);
                    } else if d.y > 0 {
                        s = C::new(0.0, 0.0);
                    }
                    match d.field {
                        Field::Top => m += c * s,
                        Field::Ut => p += c * s,
                        Field::U => r += c * s,
                    }
                }
                most = most.max(m.norm());
                let at = j * nx + i;
                if m.norm() == 0.0 {
                    return None;
                }
                drive[at] = -1.0 / m;
                rates[at] = if spec.order == 1 {
                    [-r / m, C::new(0.0, 0.0)]
                } else {
                    // u'' = −(p/m) u' − (r/m) u: the roots of z² + (p/m) z + r/m.
                    let (b, c) = (p / m, r / m);
                    let root = (b * b - 4.0 * c).sqrt();
                    [(-b + root) / 2.0, (-b - root) / 2.0]
                };
            }
        }
        if drive
            .iter()
            .any(|d| d.norm() * most > 1e12 || !d.re.is_finite())
        {
            return None;
        }
        Some(Spectral {
            nx,
            ny,
            axes,
            order: spec.order,
            rates,
            drive,
            u: Vec::new(),
            v: Vec::new(),
            f: Vec::new(),
            t: f64::NAN,
            varies: spec.equation.uses_z(),
            shape: None,
            g: 0.0,
            factors: None,
            last_h: f64::NAN,
        })
    }

    /// The grid as waves, or back.
    fn transform(&self, data: &mut [C], back: bool) {
        let (nx, ny) = (self.nx, self.ny);
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 16);
        // Along x, row by row.
        let ax = &self.axes[0];
        let rows_each = ny.div_ceil(threads);
        std::thread::scope(|scope| {
            for chunk in data.chunks_mut(rows_each * nx) {
                scope.spawn(move || {
                    let mut buf = vec![C::new(0.0, 0.0); ax.len];
                    let mut scratch = vec![
                        C::new(0.0, 0.0);
                        ax.forward
                            .get_inplace_scratch_len()
                            .max(ax.inverse.get_inplace_scratch_len())
                    ];
                    for row in chunk.chunks_mut(nx) {
                        ax.run(row, &mut buf, &mut scratch, back);
                    }
                });
            }
        });
        if self.axes.len() < 2 {
            return;
        }
        // Along y, column by column.
        let ay = &self.axes[1];
        let cols_each = nx.div_ceil(threads);
        let shared = &*data;
        let done: Vec<(usize, Vec<C>)> = std::thread::scope(|scope| {
            let parts: Vec<_> = (0..nx)
                .step_by(cols_each)
                .map(|c0| {
                    scope.spawn(move || {
                        let mut buf = vec![C::new(0.0, 0.0); ay.len];
                        let mut scratch = vec![
                            C::new(0.0, 0.0);
                            ay.forward
                                .get_inplace_scratch_len()
                                .max(ay.inverse.get_inplace_scratch_len())
                        ];
                        let mut col = vec![C::new(0.0, 0.0); ny];
                        let mut out = Vec::new();
                        for i in c0..(c0 + cols_each).min(nx) {
                            for j in 0..ny {
                                col[j] = shared[j * nx + i];
                            }
                            ay.run(&mut col, &mut buf, &mut scratch, back);
                            out.push((i, col.clone()));
                        }
                        out
                    })
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().expect("a column"))
                .collect()
        });
        for (i, col) in done {
            for j in 0..ny {
                data[j * nx + i] = col[j];
            }
        }
    }

    fn waves(&self, grid: &[f64]) -> Vec<C> {
        let mut d: Vec<C> = grid.iter().map(|&v| C::new(v, 0.0)).collect();
        self.transform(&mut d, false);
        d
    }

    fn grid(&self, waves: &[C]) -> Vec<f64> {
        let mut d = waves.to_vec();
        self.transform(&mut d, true);
        d.iter().map(|c| c.re).collect()
    }

    /// Starts from u and u_t on the grid at time `t`, with the forcing
    /// there.
    pub fn load(&mut self, u: &[f64], v: &[f64], t: f64, forcing: &Forcing) {
        self.u = self.waves(u);
        self.v = if self.order == 2 {
            self.waves(v)
        } else {
            Vec::new()
        };
        self.t = t;
        self.shape = None;
        if self.varies {
            // Is it one shape times a function of time? Tried at a few
            // times: each must be a multiple of the biggest.
            let tries: Vec<Vec<f64>> = [0.0, 0.137, 0.71, 1.93, 3.31, 5.77]
                .iter()
                .map(|dt| (forcing.grid)(t + dt))
                .collect();
            let size = |f: &Vec<f64>| f.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let best = (0..tries.len())
                .max_by(|&a, &b| size(&tries[a]).total_cmp(&size(&tries[b])))
                .expect("tries");
            let s = &tries[best];
            let big = size(s);
            let p = s.iter().position(|v| v.abs() == big).unwrap_or(0);
            let one_shape = big > 0.0
                && tries.iter().all(|f| {
                    let c = f[p] / s[p];
                    f.iter()
                        .zip(s)
                        .all(|(a, b)| (a - c * b).abs() <= 1e-9 * big)
                });
            if one_shape {
                self.shape = Some((self.waves(s), p, s[p]));
                self.g = (forcing.at)(p, t) / s[p];
                return;
            }
        }
        self.f = self.waves(&(forcing.grid)(t));
    }

    /// `count` steps of `h`.
    pub fn advance(&mut self, h: f64, count: usize, forcing: &Forcing) {
        for _ in 0..count {
            if let Some((_, p, sp)) = self.shape {
                let g1 = (forcing.at)(p, self.t + h) / sp;
                self.step(h, None, [self.g, g1]);
                self.g = g1;
            } else if self.varies {
                let f1 = self.waves(&(forcing.grid)(self.t + h));
                self.step(h, Some(&f1), [1.0, 1.0]);
                self.f = f1;
            } else {
                self.step(h, None, [1.0, 1.0]);
            }
            self.t += h;
        }
    }

    /// One step of `h`: the forcing's waves at its start are `self.f`
    /// and at its end `f1` (the same when `None`), or, for a fixed shape,
    /// its waves times `g` at each end.
    fn step(&mut self, h: f64, f1: Option<&[C]>, g: [f64; 2]) {
        let n = self.u.len();
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 16);
        let each = n.div_ceil(threads);
        // A step as long as the one before keeps each wave's numbers
        // for the steps after it (catching up with the time slider takes
        // many such).
        if self.factors.as_ref().is_some_and(|f| f.0 != h) {
            self.factors = None;
        }
        if self.factors.is_none() && self.last_h == h {
            let mut all = vec![[C::new(0.0, 0.0); 8]; n];
            let me = &*self;
            std::thread::scope(|scope| {
                for (k, part) in all.chunks_mut(each).enumerate() {
                    scope.spawn(move || {
                        for (q, f) in part.iter_mut().enumerate() {
                            *f = me.factors_at(k * each + q, h);
                        }
                    });
                }
            });
            self.factors = Some((h, all));
        }
        self.last_h = h;
        let (f0, f1) = match &self.shape {
            Some((s, _, _)) => (&s[..], &s[..]),
            None => (&self.f[..], f1.unwrap_or(&self.f[..])),
        };
        let kept = self.factors.as_ref().map(|f| &f.1[..]);
        let order = self.order;
        let me = Ref {
            rates: &self.rates,
            drive: &self.drive,
            order,
        };
        let v_chunks: Vec<&mut [C]> = if order == 2 {
            self.v.chunks_mut(each).collect()
        } else {
            Vec::new()
        };
        let mut v_iter = v_chunks.into_iter();
        std::thread::scope(|scope| {
            for (k, uc) in self.u.chunks_mut(each).enumerate() {
                let vc = v_iter.next();
                let me = &me;
                scope.spawn(move || {
                    let mut vc = vc;
                    for (q, u) in uc.iter_mut().enumerate() {
                        let at = k * each + q;
                        let c = match kept {
                            Some(k) => k[at],
                            None => me.factors(at, h),
                        };
                        let p0 = f0[at] * g[0];
                        let dp = f1[at] * g[1] - p0;
                        if order == 1 {
                            *u = c[0] * *u + c[1] * p0 + c[2] * dp;
                        } else {
                            let v = &mut vc.as_mut().expect("u_t")[q];
                            let (u0, v0) = (*u, *v);
                            *u = c[0] * u0 + c[1] * v0 + c[4] * p0 + c[5] * dp;
                            *v = c[2] * u0 + c[3] * v0 + c[6] * p0 + c[7] * dp;
                        }
                    }
                });
            }
        });
    }

    fn factors_at(&self, at: usize, h: f64) -> [C; 8] {
        Ref {
            rates: &self.rates,
            drive: &self.drive,
            order: self.order,
        }
        .factors(at, h)
    }

    /// u on the grid now.
    pub fn u_grid(&self) -> Vec<f64> {
        self.grid(&self.u)
    }

    /// u_t on the grid now.
    pub fn v_grid(&self) -> Vec<f64> {
        if self.order == 2 {
            self.grid(&self.v)
        } else {
            vec![0.0; self.nx * self.ny]
        }
    }
}

/// e^{Ah}, h φ₁(Ah) and h φ₂(Ah) for the oscillator's matrix
/// A = [[0, 1], [−l1 l2, l1 + l2]] (eigenvalues l1 and l2), each as
/// [a11, a12, a21, a22]: by its eigenvalues, f(A) = f(l1) I +
/// f[l1, l2] (A − l1 I), with the divided difference f[l1, l2] taken a
/// little apart when the two are (nearly) the same. Two exponentials in
/// all, shared by the three.
fn matrices(l1: C, l2: C, h: f64) -> [[C; 4]; 3] {
    let three = |l: C| {
        let z = l * h;
        let e = z.exp();
        [e, h * phi1_of(z, e), h * phi2_of(z, e)]
    };
    let at1 = three(l1);
    let gap = l2 - l1;
    let tiny = 1e-6 * (1.0 / h + l1.norm());
    let (other, gap) = if gap.norm() < tiny {
        (l1 + tiny, C::new(tiny, 0.0))
    } else {
        (l2, gap)
    };
    let at2 = three(other);
    let r = l1 * l2;
    std::array::from_fn(|k| {
        let (a, d) = (at1[k], (at2[k] - at1[k]) / gap);
        [a - d * l1, d, -d * r, a + d * l2]
    })
}

/// φ₁ and φ₂ of z, given e^z.
fn phi1_of(z: C, e: C) -> C {
    if z.norm() < 1e-4 {
        1.0 + z / 2.0 + z * z / 6.0
    } else {
        (e - 1.0) / z
    }
}

fn phi2_of(z: C, e: C) -> C {
    if z.norm() < 1e-3 {
        0.5 + z / 6.0 + z * z / 24.0
    } else {
        (e - 1.0 - z) / (z * z)
    }
}
