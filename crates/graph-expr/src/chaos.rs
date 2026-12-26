//! The numbers behind the chaos tools: Poincaré sections of differential
//! equations, Lyapunov exponents of maps, and orbits of maps.
//!
//! Everything here works on plain functions, so the analysis (which
//! compiles the rows) and the engine (which redraws for each view) share
//! it.

use std::time::{Duration, Instant};

/// A differential equation as a flow: d/ds of the state `z` at `s` into
/// `out`, false where it is undefined.
pub type Flow<'a> = dyn Fn(f64, &[f64], &mut [f64]) -> bool + Sync + 'a;

/// Where a Poincaré section samples a solution.
pub enum Cut<'a> {
    /// Every period of the independent variable, for a forced equation:
    /// the stroboscopic map s = s₀ + T, s₀ + 2T, …
    Every(f64),
    /// Where `g` of the quantities (the independent variable, then the
    /// state) goes from negative to zero or positive: one side of a
    /// surface such as z = 27, crossed one way.
    Where(&'a (dyn Fn(&[f64]) -> f64 + Sync)),
}

/// The most points a section collects from one start.
pub const MAX_SECTION_POINTS: usize = 100_000;
/// A section's points from one start when the row doesn't say.
pub const SECTION_POINTS: usize = 2000;
/// Steps one start may take, so a solution that never crosses the
/// surface can't hang the graph.
const MAX_SECTION_STEPS: usize = 3_000_000;
/// And how long it may take.
const SECTION_TIME: Duration = Duration::from_millis(1500);

// Dormand-Prince 5(4) coefficients.
const C: [f64; 7] = [0.0, 1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
const A: [[f64; 6]; 7] = [
    [0.0; 6],
    [1.0 / 5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
    [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
    [
        19372.0 / 6561.0,
        -25360.0 / 2187.0,
        64448.0 / 6561.0,
        -212.0 / 729.0,
        0.0,
        0.0,
    ],
    [
        9017.0 / 3168.0,
        -355.0 / 33.0,
        46732.0 / 5247.0,
        49.0 / 176.0,
        -5103.0 / 18656.0,
        0.0,
    ],
    [
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
    ],
];
/// Fifth-order weights minus fourth-order ones: the error estimate.
const E: [f64; 7] = [
    71.0 / 57600.0,
    0.0,
    -71.0 / 16695.0,
    71.0 / 1920.0,
    -17253.0 / 339200.0,
    22.0 / 525.0,
    -1.0 / 40.0,
];

/// An adaptive Dormand-Prince integrator of a flow, one accepted step at a
/// time, keeping the derivative at each end for interpolating between.
pub struct Stepper<'a> {
    flow: &'a Flow<'a>,
    pub s: f64,
    pub z: Vec<f64>,
    /// d/ds of the state at `s`.
    pub dz: Vec<f64>,
    h: f64,
    dir: f64,
    k: [Vec<f64>; 7],
    tmp: Vec<f64>,
    /// Relative and absolute tolerance per step.
    tol: f64,
}

/// One accepted step: where it started, its length, and the state and
/// slope at each end.
pub struct Span {
    pub s0: f64,
    pub h: f64,
    pub z0: Vec<f64>,
    pub d0: Vec<f64>,
    pub z1: Vec<f64>,
    pub d1: Vec<f64>,
}

impl Span {
    /// The state a share `theta` (0 to 1) of the way along, by cubic
    /// Hermite interpolation: as accurate as the step for drawing and for
    /// finding crossings.
    pub fn at(&self, theta: f64, out: &mut [f64]) {
        let t = theta;
        let (t2, t3) = (t * t, t * t * t);
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        for i in 0..out.len() {
            out[i] = h00 * self.z0[i]
                + h10 * self.h * self.d0[i]
                + h01 * self.z1[i]
                + h11 * self.h * self.d1[i];
        }
    }
}

impl<'a> Stepper<'a> {
    /// Starts at (s, z), going forward (`dir` 1) or back (-1). None where
    /// the flow is undefined at the start.
    pub fn new(flow: &'a Flow<'a>, s: f64, z: &[f64], dir: f64, tol: f64) -> Option<Self> {
        let n = z.len();
        let mut dz = vec![0.0; n];
        if !flow(s, z, &mut dz) || !dz.iter().all(|v| v.is_finite()) {
            return None;
        }
        let scale = z.iter().map(|v| v.abs()).fold(1.0, f64::max);
        let speed = dz.iter().map(|v| v.abs()).fold(0.0, f64::max);
        let h = if speed > 0.0 {
            (0.01 * scale / speed).min(0.1)
        } else {
            0.1
        };
        Some(Self {
            flow,
            s,
            z: z.to_vec(),
            dz,
            h,
            dir: dir.signum(),
            k: std::array::from_fn(|_| vec![0.0; n]),
            tmp: vec![0.0; n],
            tol,
        })
    }

    /// Takes one accepted step, no longer than `limit` (so a step can end
    /// exactly on a sampling time). None once the solution stops being
    /// defined or the step size collapses.
    pub fn advance(&mut self, limit: f64) -> Option<Span> {
        let n = self.z.len();
        for _ in 0..60 {
            let h = self.h.min(limit);
            if !(h > 0.0) || h < 1e-14 * self.s.abs().max(1.0) {
                return None;
            }
            let hs = h * self.dir;
            self.k[0].copy_from_slice(&self.dz);
            let mut ok = true;
            for st in 1..7 {
                for i in 0..n {
                    let dy: f64 = (0..st).map(|j| A[st][j] * self.k[j][i]).sum();
                    self.tmp[i] = self.z[i] + hs * dy;
                }
                let (_, tail) = self.k.split_at_mut(st);
                if !(self.flow)(self.s + C[st] * hs, &self.tmp, &mut tail[0])
                    || !tail[0].iter().all(|v| v.is_finite())
                {
                    ok = false;
                    break;
                }
            }
            let err = if ok {
                (0..n)
                    .map(|i| {
                        let e = (hs * (0..7).map(|j| E[j] * self.k[j][i]).sum::<f64>()).abs();
                        let size = self.z[i].abs().max(self.tmp[i].abs()).max(1.0);
                        e / size
                    })
                    .fold(0.0, f64::max)
            } else {
                f64::INFINITY
            };
            if err <= self.tol {
                let span = Span {
                    s0: self.s,
                    h: hs,
                    z0: self.z.clone(),
                    d0: self.dz.clone(),
                    z1: self.tmp.clone(),
                    d1: self.k[6].clone(),
                };
                self.s += hs;
                self.z.copy_from_slice(&self.tmp);
                self.dz.copy_from_slice(&self.k[6]);
                let grow = if err == 0.0 {
                    5.0
                } else {
                    (0.9 * (self.tol / err).powf(0.2)).clamp(0.2, 5.0)
                };
                // A step cut short by the limit leaves the next one alone.
                if h >= self.h {
                    self.h = h * grow;
                }
                return Some(span);
            }
            self.h = h * if err.is_finite() {
                (0.9 * (self.tol / err).powf(0.2)).clamp(0.1, 0.5)
            } else {
                0.25
            };
        }
        None
    }
}

/// The Poincaré section of the solution from state `z0` at `s0`: the
/// quantities (s, then the state) each time the solution meets the cut,
/// up to `points` of them.
pub fn section(flow: &Flow, s0: f64, z0: &[f64], cut: &Cut, points: usize) -> Vec<Vec<f64>> {
    let points = points.min(MAX_SECTION_POINTS);
    let mut out = Vec::new();
    let Some(mut stepper) = Stepper::new(flow, s0, z0, 1.0, 1e-9) else {
        return out;
    };
    let started = Instant::now();
    let n = z0.len();
    let mut q = vec![0.0; n + 1];
    let quantities = |s: f64, z: &[f64], q: &mut [f64]| {
        q[0] = s;
        q[1..].copy_from_slice(z);
    };
    let mut steps = 0;
    match *cut {
        Cut::Every(period) => {
            if !(period.is_finite() && period > 0.0) {
                return out;
            }
            let mut k = 1.0;
            while out.len() < points && steps < MAX_SECTION_STEPS {
                let target = s0 + k * period;
                let span = stepper.advance(target - stepper.s);
                let Some(_) = span else { break };
                steps += 1;
                if stepper.s >= target - 1e-12 * target.abs().max(1.0) {
                    quantities(target, &stepper.z, &mut q);
                    out.push(q.clone());
                    k += 1.0;
                }
                if steps % 4096 == 0 && started.elapsed() > SECTION_TIME {
                    break;
                }
            }
        }
        Cut::Where(g) => {
            quantities(stepper.s, &stepper.z, &mut q);
            let mut before = g(&q);
            let mut z = vec![0.0; n];
            while out.len() < points && steps < MAX_SECTION_STEPS {
                let Some(span) = stepper.advance(f64::INFINITY) else {
                    break;
                };
                steps += 1;
                quantities(stepper.s, &stepper.z, &mut q);
                let after = g(&q);
                if before < 0.0 && after >= 0.0 {
                    // The crossing, by regula falsi (Illinois) along the
                    // step's interpolant.
                    let value = |theta: f64, z: &mut [f64], q: &mut [f64]| {
                        span.at(theta, z);
                        quantities(span.s0 + theta * span.h, z, q);
                        g(q)
                    };
                    let (mut a, mut b) = (0.0, 1.0);
                    let (mut ga, mut gb) = (before, after);
                    let mut side = 0;
                    let mut theta = 1.0;
                    for _ in 0..60 {
                        theta = (a * gb - b * ga) / (gb - ga);
                        if !theta.is_finite() {
                            theta = 0.5 * (a + b);
                        }
                        let gt = value(theta, &mut z, &mut q);
                        if gt.abs() < 1e-13 || (b - a) < 1e-13 {
                            break;
                        }
                        if gt < 0.0 {
                            a = theta;
                            ga = gt;
                            if side == -1 {
                                gb *= 0.5;
                            }
                            side = -1;
                        } else {
                            b = theta;
                            gb = gt;
                            if side == 1 {
                                ga *= 0.5;
                            }
                            side = 1;
                        }
                    }
                    value(theta, &mut z, &mut q);
                    if q.iter().all(|v| v.is_finite()) {
                        out.push(q.clone());
                    }
                    quantities(stepper.s, &stepper.z, &mut q);
                }
                before = after;
                if steps % 4096 == 0 && started.elapsed() > SECTION_TIME {
                    break;
                }
            }
        }
    }
    out
}

/// The solution from `z0` at `s0` over `s0` to `s1`, as states (s, then
/// the state) about evenly spread in s, at most `max_points`.
pub fn trajectory(flow: &Flow, s0: f64, s1: f64, z0: &[f64], max_points: usize) -> Vec<Vec<f64>> {
    let mut out = Vec::new();
    if !(s0.is_finite() && s1.is_finite()) || s0 == s1 {
        return out;
    }
    let dir = (s1 - s0).signum();
    let Some(mut stepper) = Stepper::new(flow, s0, z0, dir, 1e-8) else {
        return out;
    };
    let started = Instant::now();
    let n = z0.len();
    let push = |s: f64, z: &[f64], out: &mut Vec<Vec<f64>>| {
        let mut q = Vec::with_capacity(n + 1);
        q.push(s);
        q.extend_from_slice(z);
        out.push(q);
    };
    push(s0, z0, &mut out);
    // Each accepted step is drawn with a few points in between, so a
    // long step still bends smoothly.
    const BETWEEN: usize = 4;
    let mut z = vec![0.0; n];
    let mut steps = 0;
    while (s1 - stepper.s) * dir > 0.0 && out.len() < max_points {
        let Some(span) = stepper.advance((s1 - stepper.s).abs()) else {
            break;
        };
        steps += 1;
        for i in 1..=BETWEEN {
            let theta = i as f64 / BETWEEN as f64;
            span.at(theta, &mut z);
            if !z.iter().all(|v| v.is_finite()) || z.iter().any(|v| v.abs() > 1e12) {
                return out;
            }
            push(span.s0 + theta * span.h, &z, &mut out);
        }
        if steps % 4096 == 0 && started.elapsed() > SECTION_TIME {
            break;
        }
    }
    out
}

/// Iterations a Lyapunov exponent skips before it starts averaging, so the
/// orbit has settled onto where it stays.
pub const LYAPUNOV_SETTLE: usize = 300;
/// Iterations it averages over.
pub const LYAPUNOV_STEPS: usize = 1000;

/// The Lyapunov exponent of x → f(x) from `x`: the average of ln|f′(x)|
/// along the orbit. Positive means nearby orbits pull apart (chaos),
/// negative that they settle together. NaN when the orbit escapes or f
/// is undefined on it.
pub fn lyapunov(f: &dyn Fn(f64) -> f64, mut x: f64, settle: usize, steps: usize) -> f64 {
    for _ in 0..settle {
        x = f(x);
        if !x.is_finite() || x.abs() > 1e100 {
            return f64::NAN;
        }
    }
    let mut sum = 0.0;
    for _ in 0..steps {
        let d = derivative(f, x);
        if !d.is_finite() {
            return f64::NAN;
        }
        // A superstable orbit has f′ = 0 somewhere: -∞, held to a depth
        // that still draws.
        sum += d.abs().ln().max(-40.0);
        x = f(x);
        if !x.is_finite() || x.abs() > 1e100 {
            return f64::NAN;
        }
    }
    sum / steps.max(1) as f64
}

/// f′(x) by a central difference.
fn derivative(f: &dyn Fn(f64) -> f64, x: f64) -> f64 {
    let h = 1e-7 * x.abs().max(1.0);
    (f(x + h) - f(x - h)) / (2.0 * h)
}

/// The most points an orbit has.
pub const MAX_ORBIT: usize = 1_000_000;
/// An orbit's points when the row doesn't say.
pub const ORBIT_POINTS: usize = 2000;

/// The orbit of the map p → f(p) on the plane from `p`: `n` points after
/// the start, which comes first. Stops where f is undefined or the orbit
/// runs off to infinity.
pub fn orbit2(f: &dyn Fn(f64, f64) -> [f64; 2], p: [f64; 2], n: usize) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(n.min(MAX_ORBIT) + 1);
    let mut p = p;
    if !(p[0].is_finite() && p[1].is_finite()) {
        return out;
    }
    out.push(p);
    for _ in 0..n.min(MAX_ORBIT) {
        p = f(p[0], p[1]);
        if !(p[0].is_finite() && p[1].is_finite()) || p[0].abs().max(p[1].abs()) > 1e100 {
            break;
        }
        out.push(p);
    }
    out
}

/// The orbit of x → f(x) as points (n, xₙ), from (0, x).
pub fn orbit1(f: &dyn Fn(f64) -> f64, x: f64, n: usize) -> Vec<[f64; 2]> {
    let mut out = Vec::with_capacity(n.min(MAX_ORBIT) + 1);
    let mut x = x;
    if !x.is_finite() {
        return out;
    }
    out.push([0.0, x]);
    for k in 1..=n.min(MAX_ORBIT) {
        x = f(x);
        if !x.is_finite() || x.abs() > 1e100 {
            break;
        }
        out.push([k as f64, x]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroboscopic_section_of_a_linear_oscillator_is_one_point() {
        // y'' = -y in x: after each period 2π the state is back where it
        // started.
        let flow = |_s: f64, z: &[f64], out: &mut [f64]| {
            out[0] = z[1];
            out[1] = -z[0];
            true
        };
        let pts = section(
            &flow,
            0.0,
            &[1.0, 0.0],
            &Cut::Every(std::f64::consts::TAU),
            50,
        );
        assert_eq!(pts.len(), 50);
        for q in &pts {
            assert!((q[1] - 1.0).abs() < 1e-6 && q[2].abs() < 1e-6, "{q:?}");
        }
        assert!((pts[49][0] - 50.0 * std::f64::consts::TAU).abs() < 1e-9);
    }

    #[test]
    fn crossings_of_a_circle_land_on_the_cut() {
        // x' = -y, y' = x: the circle crosses y = 0 upward at x = r.
        let flow = |_s: f64, z: &[f64], out: &mut [f64]| {
            out[0] = -z[1];
            out[1] = z[0];
            true
        };
        let g = |q: &[f64]| q[2];
        let pts = section(&flow, 0.0, &[0.0, -2.0], &Cut::Where(&g), 10);
        assert_eq!(pts.len(), 10);
        for q in &pts {
            assert!(q[2].abs() < 1e-9 && (q[1] - 2.0).abs() < 1e-7, "{q:?}");
        }
        // About a period apart.
        assert!(((pts[1][0] - pts[0][0]) - std::f64::consts::TAU).abs() < 1e-6);
    }

    #[test]
    fn lorenz_section_stays_on_the_attractor() {
        let flow = |_s: f64, z: &[f64], out: &mut [f64]| {
            out[0] = 10.0 * (z[1] - z[0]);
            out[1] = z[0] * (28.0 - z[2]) - z[1];
            out[2] = z[0] * z[1] - 8.0 / 3.0 * z[2];
            true
        };
        let g = |q: &[f64]| q[3] - 27.0;
        let pts = section(&flow, 0.0, &[1.0, 1.0, 1.0], &Cut::Where(&g), 500);
        assert_eq!(pts.len(), 500);
        for q in &pts[20..] {
            assert!((q[3] - 27.0).abs() < 1e-8);
            assert!(q[1].abs() < 25.0 && q[2].abs() < 30.0, "{q:?}");
        }
    }

    #[test]
    fn logistic_map_lyapunov_exponents() {
        // r = 4: exactly ln 2. r = 2.5: settles on a fixed point with
        // f′ = 2 - r, so ln 0.5.
        let at = |r: f64| lyapunov(&|x| r * x * (1.0 - x), 0.3, 500, 20000);
        assert!((at(4.0) - 2f64.ln()).abs() < 0.02, "{}", at(4.0));
        assert!((at(2.5) - 0.5f64.ln()).abs() < 1e-6, "{}", at(2.5));
        assert!(at(3.2) < 0.0);
        assert!(at(3.9) > 0.0);
        // Escapes: undefined.
        assert!(at(4.5).is_nan());
    }

    #[test]
    fn henon_orbit_stays_bounded() {
        let f = |x: f64, y: f64| [1.0 - 1.4 * x * x + y, 0.3 * x];
        let pts = orbit2(&f, [0.0, 0.0], 5000);
        assert_eq!(pts.len(), 5001);
        assert!(pts.iter().all(|p| p[0].abs() < 1.5 && p[1].abs() < 0.5));
        let escapes = orbit2(&f, [10.0, 10.0], 5000);
        assert!(escapes.len() < 20);
        let series = orbit1(&|x| 0.5 * x, 8.0, 3);
        assert_eq!(series, vec![[0.0, 8.0], [1.0, 4.0], [2.0, 2.0], [3.0, 1.0]]);
    }

    #[test]
    fn trajectories_reach_their_end() {
        let flow = |_s: f64, z: &[f64], out: &mut [f64]| {
            out[0] = z[0];
            true
        };
        let pts = trajectory(&flow, 0.0, 2.0, &[1.0], 100_000);
        let last = pts.last().unwrap();
        assert!((last[0] - 2.0).abs() < 1e-12);
        assert!((last[1] - 2f64.exp()).abs() < 1e-6);
    }
}
