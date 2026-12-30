//! Gravity simulations: `gravity(m, P, V)` moves bodies of masses m from
//! the points P with velocities V under their mutual pull, Newton's law
//! F = G m₁ m₂ / r² (G = 1 unless a fourth argument gives it).
//!
//! The whole run is worked out at once with an adaptive Dormand–Prince
//! 5(4) method, tight enough that energy stays put to about one part in
//! 10⁸ over many orbits; playing it back is then only a lookup, so the
//! time slider can go anywhere at once. Close passes take small steps on
//! their own; bodies that hit each other end the run there.

/// A row's bodies and the law they move by.
#[derive(Clone, Debug, PartialEq)]
pub struct NBody {
    pub masses: Vec<f64>,
    /// Positions and velocities, z = 0 in the plane.
    pub pos: Vec<[f64; 3]>,
    pub vel: Vec<[f64; 3]>,
    pub g: f64,
    /// 2 in the plane, 3 when any point is in space.
    pub dims: usize,
}

/// The most steps one run keeps; a run that needs more stops early.
pub const MAX_STEPS: usize = 300_000;
/// How long a run may take to work out, in seconds of computing.
pub const BUDGET: f64 = 0.5;
/// The usual length of a run, as for PDE simulations.
pub const DEFAULT_SPAN: f64 = 10.0;
const TOL: f64 = 1e-11;

/// A worked-out run: the time of each step with every body's position and
/// velocity, and the energy then.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub times: Vec<f64>,
    /// Per step, each body's x, y, z, then vx, vy, vz (6 numbers a body).
    pub states: Vec<f64>,
    pub kinetic: Vec<f64>,
    pub potential: Vec<f64>,
    /// Why the run stopped before its end, if it did.
    pub error: Option<String>,
}

impl NBody {
    pub fn len(&self) -> usize {
        self.masses.len()
    }

    pub fn is_empty(&self) -> bool {
        self.masses.is_empty()
    }

    fn start(&self) -> Vec<f64> {
        let mut s = Vec::with_capacity(self.len() * 6);
        for (p, v) in self.pos.iter().zip(&self.vel) {
            s.extend_from_slice(p);
            s.extend_from_slice(v);
        }
        s
    }

    /// The rates of change of a state: velocities, then accelerations.
    fn rates(&self, s: &[f64], out: &mut [f64]) {
        let n = self.len();
        for i in 0..n {
            out[i * 6..i * 6 + 3].copy_from_slice(&s[i * 6 + 3..i * 6 + 6]);
            out[i * 6 + 3..i * 6 + 6].fill(0.0);
        }
        for i in 0..n {
            for j in i + 1..n {
                let d = [
                    s[j * 6] - s[i * 6],
                    s[j * 6 + 1] - s[i * 6 + 1],
                    s[j * 6 + 2] - s[i * 6 + 2],
                ];
                let r2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                let inv = self.g / (r2 * r2.sqrt());
                for k in 0..3 {
                    out[i * 6 + 3 + k] += self.masses[j] * inv * d[k];
                    out[j * 6 + 3 + k] -= self.masses[i] * inv * d[k];
                }
            }
        }
    }

    /// Kinetic and potential energy of a state.
    pub fn energy(&self, s: &[f64]) -> (f64, f64) {
        let n = self.len();
        let mut k = 0.0;
        let mut u = 0.0;
        for i in 0..n {
            let v = &s[i * 6 + 3..i * 6 + 6];
            k += 0.5 * self.masses[i] * (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
            for j in i + 1..n {
                let r = ((s[j * 6] - s[i * 6]).powi(2)
                    + (s[j * 6 + 1] - s[i * 6 + 1]).powi(2)
                    + (s[j * 6 + 2] - s[i * 6 + 2]).powi(2))
                .sqrt();
                u -= self.g * self.masses[i] * self.masses[j] / r;
            }
        }
        (k, u)
    }

    /// The smallest distance between two bodies in a state.
    fn closest(&self, s: &[f64]) -> f64 {
        let n = self.len();
        let mut best = f64::INFINITY;
        for i in 0..n {
            for j in i + 1..n {
                let r2 = (s[j * 6] - s[i * 6]).powi(2)
                    + (s[j * 6 + 1] - s[i * 6 + 1]).powi(2)
                    + (s[j * 6 + 2] - s[i * 6 + 2]).powi(2);
                best = best.min(r2);
            }
        }
        best.sqrt()
    }

    /// Works out the run from time 0 to `end`.
    pub fn run(&self, end: f64) -> Track {
        let mut track = Track::default();
        let mut s = self.start();
        let dim = s.len();
        if dim == 0 {
            return track;
        }
        let push = |track: &mut Track, t: f64, s: &[f64]| {
            let (k, u) = self.energy(s);
            track.times.push(t);
            track.states.extend_from_slice(s);
            track.kinetic.push(k);
            track.potential.push(u);
        };
        if self.closest(&s) == 0.0 {
            track.error = Some("Two bodies start at the same point".into());
            push(&mut track, 0.0, &s);
            return track;
        }
        push(&mut track, 0.0, &s);
        let started = std::time::Instant::now();
        let mut t = 0.0;
        let mut k: [Vec<f64>; 7] = std::array::from_fn(|_| vec![0.0; dim]);
        let mut tmp = vec![0.0; dim];
        let mut next = vec![0.0; dim];
        self.rates(&s, &mut k[0]);
        // A first step: a small part of the time the fastest body takes to
        // cross the closest gap.
        let speed = (0..self.len())
            .map(|i| (s[i * 6 + 3].powi(2) + s[i * 6 + 4].powi(2) + s[i * 6 + 5].powi(2)).sqrt())
            .fold(0.0, f64::max);
        let mut h = (0.01 * self.closest(&s) / speed.max(1e-9))
            .min(end / 100.0)
            .max(1e-12);
        let scale0 = s.iter().map(|v| v.abs()).fold(0.0, f64::max).max(1e-9);
        // Dormand–Prince 5(4) coefficients.
        const A: [[f64; 6]; 6] = [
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
        const C: [f64; 6] = [1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
        const E: [f64; 7] = [
            71.0 / 57600.0,
            0.0,
            -71.0 / 16695.0,
            71.0 / 1920.0,
            -17253.0 / 339200.0,
            22.0 / 525.0,
            -1.0 / 40.0,
        ];
        let _ = C;
        while t < end {
            if track.times.len() >= MAX_STEPS {
                track.error = Some(format!(
                    "Stopped at t = {} after {MAX_STEPS} steps (bodies passing very close)",
                    short(t)
                ));
                break;
            }
            if track.times.len() % 256 == 0 && started.elapsed().as_secs_f64() > BUDGET {
                track.error = Some(format!(
                    "Stopped at t = {}: this run takes too long to work out",
                    short(t)
                ));
                break;
            }
            h = h.min(end - t);
            for stage in 0..6 {
                for d in 0..dim {
                    let mut acc = 0.0;
                    for (j, a) in A[stage].iter().enumerate().take(stage + 1) {
                        acc += a * k[j][d];
                    }
                    tmp[d] = s[d] + h * acc;
                }
                let (before, after) = k.split_at_mut(stage + 1);
                let _ = before;
                self.rates(&tmp, &mut after[0]);
                if stage == 5 {
                    next.copy_from_slice(&tmp);
                }
            }
            // k[6] holds the rates at the new point (first same as last).
            let mut err: f64 = 0.0;
            for d in 0..dim {
                let mut e = 0.0;
                for (j, c) in E.iter().enumerate() {
                    e += c * k[j][d];
                }
                let sc = TOL * (scale0 + s[d].abs().max(next[d].abs()));
                err = err.max((h * e / sc).abs());
            }
            if !err.is_finite() {
                err = 1e10;
            }
            if err <= 1.0 {
                t += h;
                s.copy_from_slice(&next);
                let (head, tail) = k.split_at_mut(6);
                head[0].copy_from_slice(&tail[0]);
                push(&mut track, t, &s);
            }
            let factor = if err == 0.0 {
                5.0
            } else {
                (0.9 * err.powf(-0.2)).clamp(0.2, 5.0)
            };
            h *= factor;
            if h < 1e-13 * end.max(1.0) {
                track.error = Some(format!("Two bodies collided at t = {}", short(t)));
                break;
            }
        }
        track
    }
}

/// A time as a short decimal, for messages.
fn short(t: f64) -> String {
    let s = format!("{t:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Track {
    pub fn end(&self) -> f64 {
        self.times.last().copied().unwrap_or(0.0)
    }

    fn bodies(&self) -> usize {
        if self.times.is_empty() {
            0
        } else {
            self.states.len() / self.times.len() / 6
        }
    }

    /// The step at or before time `t`.
    fn index(&self, t: f64) -> usize {
        self.times.partition_point(|&s| s <= t).saturating_sub(1)
    }

    /// Body `b`'s position at time `t` (held at the last step past the
    /// run's end), by cubic Hermite interpolation between steps.
    pub fn at(&self, b: usize, t: f64) -> [f64; 3] {
        let n = self.bodies();
        let i = self.index(t);
        let row = |i: usize| &self.states[(i * n + b) * 6..(i * n + b) * 6 + 6];
        let a = row(i);
        if i + 1 >= self.times.len() || t <= self.times[i] {
            return [a[0], a[1], a[2]];
        }
        let c = row(i + 1);
        let h = self.times[i + 1] - self.times[i];
        let s = (t - self.times[i]) / h;
        let (s2, s3) = (s * s, s * s * s);
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        std::array::from_fn(|k| h00 * a[k] + h10 * h * a[k + 3] + h01 * c[k] + h11 * h * c[k + 3])
    }

    /// Body `b`'s path from time `from` to time `t`: where it was at
    /// `from`, every step between, then where it is at `t`.
    pub fn trail(&self, b: usize, from: f64, t: f64) -> Vec<[f64; 3]> {
        let n = self.bodies();
        let last = self.index(t);
        let first = if from > 0.0 { self.index(from) + 1 } else { 0 };
        let mut out: Vec<[f64; 3]> = Vec::new();
        if first > 0 && first <= last {
            out.push(self.at(b, from));
        }
        out.extend(
            (first..=last.min(self.times.len().saturating_sub(1))).map(|i| {
                let r = &self.states[(i * n + b) * 6..];
                [r[0], r[1], r[2]]
            }),
        );
        if !self.times.is_empty() {
            out.push(self.at(b, t));
        }
        out
    }

    /// Kinetic and potential energy at the step at or before `t`.
    pub fn energy_at(&self, t: f64) -> (f64, f64) {
        if self.times.is_empty() {
            return (0.0, 0.0);
        }
        let i = self.index(t);
        (self.kinetic[i], self.potential[i])
    }

    /// The energies at about `count` evenly spaced times: (t, kinetic,
    /// potential) each.
    pub fn energy_samples(&self, count: usize) -> Vec<[f64; 3]> {
        if self.times.is_empty() {
            return Vec::new();
        }
        let end = self.end();
        let count = count.max(2);
        (0..count)
            .map(|j| {
                let t = end * j as f64 / (count - 1) as f64;
                let i = self.index(t);
                [t, self.kinetic[i], self.potential[i]]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(masses: &[f64], pos: &[[f64; 2]], vel: &[[f64; 2]], g: f64) -> NBody {
        NBody {
            masses: masses.to_vec(),
            pos: pos.iter().map(|p| [p[0], p[1], 0.0]).collect(),
            vel: vel.iter().map(|p| [p[0], p[1], 0.0]).collect(),
            g,
            dims: 2,
        }
    }

    #[test]
    fn earth_goes_round_the_sun_in_a_year() {
        // AU, years and solar masses: G = 4π².
        let g = 4.0 * std::f64::consts::PI.powi(2);
        let sys = flat(
            &[1.0, 3e-6],
            &[[0.0, 0.0], [1.0, 0.0]],
            &[[0.0, 0.0], [0.0, 2.0 * std::f64::consts::PI]],
            g,
        );
        let track = sys.run(1.0);
        assert!(track.error.is_none());
        let p = track.at(1, 1.0);
        assert!((p[0] - 1.0).abs() < 1e-4 && p[1].abs() < 1e-3, "{p:?}");
        let e0 = track.kinetic[0] + track.potential[0];
        let e1 = track.kinetic.last().unwrap() + track.potential.last().unwrap();
        assert!(((e1 - e0) / e0).abs() < 1e-8);
    }

    #[test]
    fn figure_eight_returns_and_keeps_its_energy() {
        // Chenciner–Montgomery figure eight, period ≈ 6.3259.
        let v = [0.466_203_685, 0.432_365_73];
        let sys = flat(
            &[1.0, 1.0, 1.0],
            &[
                [-0.970_004_36, 0.243_087_53],
                [0.970_004_36, -0.243_087_53],
                [0.0, 0.0],
            ],
            &[v, v, [-2.0 * v[0], -2.0 * v[1]]],
            1.0,
        );
        let track = sys.run(6.325_9);
        assert!(track.error.is_none());
        let p = track.at(0, 6.325_9);
        assert!(
            (p[0] + 0.970_004_36).abs() < 1e-3 && (p[1] - 0.243_087_53).abs() < 1e-3,
            "{p:?}"
        );
        let e0 = track.kinetic[0] + track.potential[0];
        let e1 = track.kinetic.last().unwrap() + track.potential.last().unwrap();
        assert!(((e1 - e0) / e0).abs() < 1e-8, "{e0} {e1}");
    }

    #[test]
    fn pythagorean_three_body_survives_its_close_passes() {
        let sys = flat(
            &[3.0, 4.0, 5.0],
            &[[1.0, 3.0], [-2.0, -1.0], [1.0, -1.0]],
            &[[0.0, 0.0]; 3],
            1.0,
        );
        let track = sys.run(30.0);
        assert!(track.error.is_none(), "{:?}", track.error);
        let e0 = track.kinetic[0] + track.potential[0];
        let e1 = track.kinetic.last().unwrap() + track.potential.last().unwrap();
        assert!(((e1 - e0) / e0).abs() < 1e-5, "{e0} {e1}");
    }

    #[test]
    fn head_on_bodies_collide() {
        let sys = flat(
            &[1.0, 1.0],
            &[[-1.0, 0.0], [1.0, 0.0]],
            &[[0.0, 0.0]; 2],
            1.0,
        );
        let track = sys.run(10.0);
        assert!(
            track
                .error
                .as_deref()
                .is_some_and(|e| e.contains("collided")),
            "{:?}",
            track.error
        );
    }
}
