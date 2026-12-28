//! Live simulations of PDE rows: u on a grid over the region, stepped
//! forward in time by the method of lines. Space derivatives are central
//! differences; edges are ghost points mirrored to hold a value or a slope,
//! or wrapped round when the ends are joined. Time steps are classical
//! Runge–Kutta, or Runge–Kutta–Chebyshev (many cheap stages, stable far
//! along the negative real axis) when diffusion makes the grid stiff, so
//! the heat equation on a fine grid still runs in real time. Big grids are
//! worked out on every core.
//!
//! Polar simulations run on a grid of rings: r across, θ round. The rings
//! sit half a step off the center, and the ghost points past the center
//! are the points straight across it. Derivatives in θ are taken from
//! each ring's Fourier series, keeping only the waves a ring of its size
//! can hold (about 2r/Δr of them), so the tiny rings by the center don't
//! force tiny time steps.

use graph_expr::pdesim::{Side, SPACE_KEYS, VALUES};
use graph_expr::PdeSim;
use std::time::Instant;

/// Grid points along a line, and along each side in the plane.
pub const POINTS_1D: usize = 321;
pub const POINTS_2D: usize = 121;
/// Rings of a polar simulation in r and θ, from the center out: about
/// as fine along a radius as the plane's grid is.
pub const POLAR_RINGS: usize = 81;
/// Points round each ring of a polar simulation: a power of two for the
/// Fourier transform, and even, so every point has one straight across
/// the center.
pub const POLAR_ANGLES: usize = 128;
/// Ghost points past each edge, for the fourth derivative.
const PAD: usize = 2;
/// The longest step, so smooth solutions stay accurate.
const MAX_DT: f64 = 0.01;
/// Most time a simulation spends stepping per frame, in seconds.
const FRAME_BUDGET: f64 = 0.012;
/// Values past this mean the solution has blown up.
const BLOWN_UP: f64 = 1e12;
/// Points per thread worth splitting a grid over.
const PER_THREAD: usize = 2048;
/// The most stages of a Chebyshev step.
const MAX_STAGES: usize = 250;

/// Where each extra value lives in the values the equation reads.
const U: usize = 2;
const UT: usize = 3;

pub struct Sim {
    pub spec: PdeSim,
    pub nx: usize,
    pub ny: usize,
    pub dx: f64,
    pub dy: f64,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    /// u at each point, row by row (x fastest).
    pub u: Vec<f64>,
    /// u_t, for a second-order equation.
    v: Vec<f64>,
    pub t: f64,
    /// Set when the solution blows up; it stops there.
    pub error: Option<String>,
    /// Bumped whenever u changes, so drawings know to redo it.
    pub generation: u64,
    /// The size of u that colors are scaled to: the start's, growing if
    /// u grows past it.
    pub scale: f64,
    /// The step size and stages worked out last, and how many steps ago.
    plan: Option<Plan>,
    since_plan: u32,
    /// The wall clock at the last frame, while playing.
    last_wall: Option<f64>,
    /// Whether the last frame ran out of time before reaching real time.
    pub slowed: bool,
    /// What it restarts over when it changes.
    pub key: u64,
    /// Where the time slider ends; playing stops there.
    pub end: f64,
    /// For a polar simulation in r and θ: how many waves round each ring
    /// its θ derivatives keep, and the transform round a ring.
    modes: Vec<usize>,
    fft: Option<Fft>,
    /// Saved states to go back to when the time slider moves back: time,
    /// u and u_t, oldest first, about one per `every` of time.
    checkpoints: Vec<(f64, Vec<f64>, Vec<f64>)>,
    every: f64,
    /// A time the slider asked for that stepping is still working toward,
    /// with what to show until it gets there.
    target: Option<f64>,
    frozen: Option<Vec<f64>>,
}

/// Default end of the time slider, past the start.
pub const DEFAULT_SPAN: f64 = 10.0;
/// Saved states along the slider: lines are small, planes are not.
const CHECKPOINTS_1D: f64 = 200.0;
const CHECKPOINTS_2D: f64 = 40.0;

#[derive(Clone, Copy, Debug)]
struct Plan {
    /// Real-axis (diffusion) and imaginary-axis (waves, transport) size of
    /// the fastest mode, per unit time.
    real: f64,
    imag: f64,
}

fn mix(a: u64, b: u64) -> u64 {
    (a ^ b
        .wrapping_add(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(a << 6)
        .wrapping_add(a >> 2))
    .wrapping_mul(0x0000_0100_0000_01b3)
}

/// What a simulation restarts over: everything but the equation's
/// numbers and the values held at its edges, which sliders move live.
pub fn reset_key(s: &PdeSim) -> u64 {
    let mut k = mix(s.dims as u64 + 8 * s.polar as u64, s.order as u64);
    k = mix(k, s.start.fingerprint());
    k = mix(k, s.velocity.as_ref().map_or(1, |v| v.fingerprint()));
    k = mix(k, s.t0.to_bits());
    for side in &s.sides {
        k = mix(k, side.kind() as u64);
    }
    for v in s.domain.iter().flatten() {
        k = mix(k, v.to_bits());
    }
    k
}

/// Grid coordinates along an axis: joined ends don't repeat a point.
fn axis(lo: f64, hi: f64, n: usize, periodic: bool) -> (Vec<f64>, f64) {
    let d = if periodic {
        (hi - lo) / n as f64
    } else {
        (hi - lo) / (n - 1) as f64
    };
    ((0..n).map(|i| lo + i as f64 * d).collect(), d)
}

impl Sim {
    pub fn new(spec: PdeSim) -> Sim {
        let (nx, ny) = match (spec.dims, spec.polar) {
            (2, true) => (POLAR_RINGS, POLAR_ANGLES),
            (2, false) => (POINTS_2D, POINTS_2D),
            _ => (POINTS_1D, 1),
        };
        let [xd, yd] = spec.domain;
        let (xs, dx) = if matches!(spec.sides[0], Side::Center) {
            // Rings half a step off the center, the last on the edge.
            let d = (xd[1] - xd[0]) / (nx as f64 - 0.5);
            ((0..nx).map(|i| xd[0] + (i as f64 + 0.5) * d).collect(), d)
        } else {
            axis(xd[0], xd[1], nx, matches!(spec.sides[0], Side::Periodic))
        };
        let (ys, dy) = if spec.dims == 2 {
            axis(yd[0], yd[1], ny, matches!(spec.sides[2], Side::Periodic))
        } else {
            (vec![0.0], 1.0)
        };
        let mut u = Vec::with_capacity(nx * ny);
        let mut v = Vec::with_capacity(nx * ny);
        for &y in &ys {
            for &x in &xs {
                let at = |p: &graph_expr::Program| {
                    let value = p.eval2(x, y);
                    if value.is_finite() {
                        value
                    } else {
                        0.0
                    }
                };
                u.push(at(&spec.start));
                v.push(spec.velocity.as_ref().map_or(0.0, at));
            }
        }
        let key = reset_key(&spec);
        let t = spec.t0;
        let (modes, fft) = if spec.polar && spec.dims == 2 {
            let most = ny / 2 - 1;
            let modes = xs
                .iter()
                .map(|r| ((MODES_PER_STEP * r / dx).floor() as usize).clamp(1, most))
                .collect();
            (modes, Some(Fft::new(ny)))
        } else {
            (Vec::new(), None)
        };
        let mut sim = Sim {
            spec,
            nx,
            ny,
            dx,
            dy,
            xs,
            ys,
            u,
            v,
            t,
            error: None,
            generation: 0,
            scale: 0.0,
            plan: None,
            since_plan: 0,
            last_wall: None,
            slowed: false,
            key,
            end: t + DEFAULT_SPAN,
            modes,
            fft,
            checkpoints: Vec::new(),
            every: 0.0,
            target: None,
            frozen: None,
        };
        sim.hold_edges();
        sim.set_end(t + DEFAULT_SPAN);
        sim.checkpoints.push((sim.t, sim.u.clone(), sim.v.clone()));
        sim.scale = sim.u.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if sim.scale == 0.0 {
            sim.scale = 1.0;
        }
        sim
    }

    /// Takes a new equation or edge values (a slider moved): works out
    /// the same time again from the start under them, showing the old
    /// picture until it gets there.
    pub fn retune(&mut self, spec: PdeSim) {
        let (at, end, shown) = (self.t, self.end, self.shown().to_vec());
        let mut fresh = Sim::new(spec);
        fresh.set_end(end);
        fresh.scale = fresh.scale.max(self.scale);
        if at > fresh.t + 1e-12 {
            fresh.target = Some(at);
            fresh.frozen = Some(shown);
        }
        fresh.generation = self.generation + 1;
        *self = fresh;
    }

    /// Sets where the time slider ends, which spaces the saved states.
    pub fn set_end(&mut self, end: f64) {
        let t0 = self.spec.t0;
        self.end = if end > t0 { end } else { t0 + DEFAULT_SPAN };
        let n = if self.spec.dims == 2 {
            CHECKPOINTS_2D
        } else {
            CHECKPOINTS_1D
        };
        self.every = (self.end - t0) / n;
    }

    /// Goes to time `t`: back to the nearest saved state before it, then
    /// forward over the next frames, showing the current picture until
    /// it gets there.
    pub fn seek(&mut self, t: f64) {
        let t = t.max(self.spec.t0);
        if (t - self.t).abs() < 1e-12 && self.target.is_none() {
            return;
        }
        let shown = self.frozen.take().unwrap_or_else(|| self.u.clone());
        if t < self.t {
            let at = self
                .checkpoints
                .iter()
                .rposition(|(ct, _, _)| *ct <= t + 1e-12)
                .unwrap_or(0);
            let (ct, u, v) = self.checkpoints[at].clone();
            self.checkpoints.truncate(at + 1);
            self.t = ct;
            self.u = u;
            self.v = v;
            self.plan = None;
            self.error = None;
        }
        if t > self.t + 1e-12 {
            self.target = Some(t);
            self.frozen = Some(shown);
        } else {
            self.target = None;
        }
        self.generation += 1;
    }

    /// Whether playing has reached the slider's end.
    pub fn ended(&self) -> bool {
        self.target.is_none() && self.t >= self.end - 1e-9
    }

    /// The time the picture shows: the one asked for once it is reached.
    pub fn shown_t(&self) -> f64 {
        self.target.unwrap_or(self.t)
    }

    fn shown(&self) -> &[f64] {
        self.frozen.as_deref().unwrap_or(&self.u)
    }

    /// u at grid point (i, j).
    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.shown()[j * self.nx + i]
    }

    /// u at (x, y) between grid points, or NaN outside the region. For a
    /// polar simulation x is r and y is θ, which may be any angle.
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        let center = matches!(self.spec.sides[0], Side::Center);
        let y = if self.spec.polar {
            let [lo, hi] = self.spec.domain[1];
            lo + (y - lo).rem_euclid(hi - lo)
        } else {
            y
        };
        let mut fx = (x - self.xs[0]) / self.dx;
        if center && x >= 0.0 && fx < 0.0 {
            // Inside the first ring: its value.
            fx = 0.0;
        }
        let last_x = if matches!(self.spec.sides[0], Side::Periodic) {
            self.nx as f64
        } else {
            (self.nx - 1) as f64
        };
        if !(fx >= -1e-9 && fx <= last_x + 1e-9) {
            return f64::NAN;
        }
        let i = (fx.floor() as usize).min(self.nx - 1);
        let a = fx - i as f64;
        let i1 = if i + 1 >= self.nx {
            if last_x as usize == self.nx {
                0
            } else {
                i
            }
        } else {
            i + 1
        };
        if self.spec.dims == 1 {
            return self.at(i, 0) * (1.0 - a) + self.at(i1, 0) * a;
        }
        let fy = (y - self.ys[0]) / self.dy;
        let last_y = if matches!(self.spec.sides[2], Side::Periodic) {
            self.ny as f64
        } else {
            (self.ny - 1) as f64
        };
        if !(fy >= -1e-9 && fy <= last_y + 1e-9) {
            return f64::NAN;
        }
        let j = (fy.floor() as usize).min(self.ny - 1);
        let b = fy - j as f64;
        let j1 = if j + 1 >= self.ny {
            if last_y as usize == self.ny {
                0
            } else {
                j
            }
        } else {
            j + 1
        };
        let row = |j: usize| self.at(i, j) * (1.0 - a) + self.at(i1, j) * a;
        row(j) * (1.0 - b) + row(j1) * b
    }

    /// Whether it is drawn over the plane (a color map, or a surface in
    /// 3D): in the plane, and every polar simulation, which is a disk.
    pub fn on_plane(&self) -> bool {
        self.spec.dims == 2 || self.spec.polar
    }

    /// The radii and angles of a polar simulation's picture, from the
    /// center (or inner edge) out and all the way round, with u at each,
    /// one ring of angle after another (radii fastest).
    pub fn polar_grid(&self) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let center = matches!(self.spec.sides[0], Side::Center);
        let [lo, hi] = self.spec.domain[1];
        let mut rs = Vec::with_capacity(self.nx + 1);
        if center {
            rs.push(self.spec.domain[0][0]);
        }
        rs.extend(&self.xs);
        let angles = if self.spec.dims == 2 { self.ny } else { 96 };
        let thetas: Vec<f64> = (0..=angles)
            .map(|j| lo + (hi - lo) * j as f64 / angles as f64)
            .collect();
        let mut values = Vec::with_capacity(rs.len() * thetas.len());
        // The center's value: the first ring's average.
        let middle = if center {
            (0..self.ny).map(|j| self.at(0, j)).sum::<f64>() / self.ny as f64
        } else {
            0.0
        };
        for j in 0..thetas.len() {
            let jj = if self.spec.dims == 2 { j % self.ny } else { 0 };
            if center {
                values.push(middle);
            }
            for i in 0..self.nx {
                values.push(self.at(i, jj));
            }
        }
        (rs, thetas, values)
    }

    /// The curve u against x, for a simulation on a line.
    pub fn line(&self) -> Vec<[f64; 2]> {
        let u = self.shown();
        let mut out: Vec<[f64; 2]> = self.xs.iter().zip(u).map(|(x, u)| [*x, *u]).collect();
        if matches!(self.spec.sides[0], Side::Periodic) {
            out.push([self.spec.domain[0][1], u[0]]);
        }
        out
    }

    /// Steps toward a time the slider asked for, or else, playing, toward
    /// the wall clock `now` (seconds) at `speed` times real time, up to
    /// the slider's end. Stopped, it only forgets the clock.
    pub fn advance(&mut self, now: f64, playing: bool, speed: f64) {
        let started = Instant::now();
        if let Some(target) = self.target {
            self.last_wall = None;
            self.slowed = false;
            while self.t < target - 1e-12 && self.error.is_none() {
                if started.elapsed().as_secs_f64() > FRAME_BUDGET {
                    return;
                }
                self.step(target - self.t);
            }
            self.target = None;
            self.frozen = None;
            self.generation += 1;
            return;
        }
        if !playing || self.error.is_some() || self.ended() {
            self.last_wall = None;
            self.slowed = false;
            return;
        }
        let wall = self.last_wall.map_or(0.0, |w| (now - w).clamp(0.0, 0.1));
        self.last_wall = Some(now);
        let goal = (self.t + wall * speed.max(0.0)).min(self.end);
        self.slowed = false;
        let mut stepped = false;
        while self.t < goal - 1e-12 {
            if started.elapsed().as_secs_f64() > FRAME_BUDGET {
                self.slowed = true;
                break;
            }
            self.step(goal - self.t);
            stepped = true;
            if self.error.is_some() {
                break;
            }
        }
        if stepped {
            self.generation += 1;
        }
    }

    /// Whether the picture will change without anything else happening:
    /// playing, or catching up with the time slider.
    pub fn busy(&self, playing: bool) -> bool {
        self.target.is_some() || (playing && self.error.is_none() && !self.ended())
    }

    /// Runs `duration` of simulated time at once, as a test does.
    pub fn run_for(&mut self, duration: f64) {
        let goal = self.t + duration;
        while self.t < goal - 1e-12 && self.error.is_none() {
            self.step(goal - self.t);
        }
        self.generation += 1;
    }

    /// One step of at most `most` in time.
    fn step(&mut self, most: f64) {
        if self.plan.is_none() || self.since_plan >= 20 {
            self.plan = Some(self.plan_step());
            self.since_plan = 0;
        }
        self.since_plan += 1;
        let plan = self.plan.expect("planned");
        let total = plan.real + plan.imag;
        // Classical Runge–Kutta is stable to about 2.8 along both axes.
        let rk4 = 2.0 / total.max(1e-9);
        let mut dt = most.min(MAX_DT);
        if self.spec.order == 1 && plan.imag > 0.0 {
            dt = dt.min(1.0 / plan.imag);
        }
        if dt <= rk4 || self.spec.order == 2 {
            let dt = dt.min(rk4);
            self.rk4(dt);
            self.t += dt;
        } else {
            // Chebyshev stages: stable to about 0.65 s² along the real axis.
            let mut s = ((plan.real * dt / 0.6).sqrt().ceil() as usize).max(2);
            if s > MAX_STAGES {
                s = MAX_STAGES;
                dt = 0.6 * (s * s) as f64 / plan.real;
            }
            if s as f64 >= 4.0 * dt / rk4 {
                let dt = rk4;
                self.rk4(dt);
                self.t += dt;
            } else {
                self.rkc(dt, s);
                self.t += dt;
            }
        }
        self.hold_edges();
        let big = self
            .u
            .iter()
            .chain(&self.v)
            .any(|v| !v.is_finite() || v.abs() > BLOWN_UP);
        if big {
            self.error = Some(format!("The solution blew up near t = {}", short(self.t)));
        } else {
            let m = self.u.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            if m > self.scale {
                self.scale = m;
            }
            let last = self.checkpoints.last().map_or(f64::NEG_INFINITY, |c| c.0);
            if self.every > 0.0 && self.t >= last + self.every - 1e-12 {
                self.checkpoints
                    .push((self.t, self.u.clone(), self.v.clone()));
            }
        }
    }

    /// How fast the fastest modes grow or turn, from how the equation's
    /// answer moves with each derivative at points across the grid.
    fn plan_step(&self) -> Plan {
        let padded = self.padded(&self.u, self.t);
        let ang = self.angular(&self.u);
        let (nx, ny) = (self.nx, self.ny);
        let (dx, dy) = (self.dx, self.dy);
        let mut real = 0.0f64;
        let mut imag = 0.0f64;
        let samples = 48.min(nx * ny);
        for k in 0..samples {
            let idx = (k * 7919) % (nx * ny);
            let (i, j) = (idx % nx, idx / nx);
            let mut vals = self.values_at(&padded, ang.as_ref(), i, j, self.t);
            if self.spec.order == 2 {
                vals[UT] = self.v[idx];
            }
            let mut sens = |slot: usize| -> f64 {
                let base = vals[slot];
                let d = 1e-4 * (1.0 + base.abs());
                vals[slot] = base + d;
                let up = self.spec.top(self.xs[i], &mut vals);
                vals[slot] = base - d;
                let down = self.spec.top(self.xs[i], &mut vals);
                vals[slot] = base;
                let c = (up - down) / (2.0 * d);
                if c.is_finite() {
                    c.abs()
                } else {
                    0.0
                }
            };
            let c = |sens: &mut dyn FnMut(usize) -> f64, key: &str| -> f64 {
                let at = SPACE_KEYS
                    .iter()
                    .position(|(k, _)| *k == key)
                    .expect("a key");
                if key.is_empty() || self.spec.needs[at] {
                    sens(U + slot_of(at))
                } else {
                    0.0
                }
            };
            let cu = c(&mut sens, "");
            let polar = !self.modes.is_empty();
            // A ring's fastest wave round, for θ derivatives.
            let k = if polar {
                let [lo, hi] = self.spec.domain[1];
                self.modes[i] as f64 * std::f64::consts::TAU / (hi - lo)
            } else {
                0.0
            };
            let cxx = 4.0 * c(&mut sens, "xx") / (dx * dx);
            let cx = c(&mut sens, "x") / dx;
            // In polar form u_r/r beside u_rr is part of spreading out,
            // not something carried along: it counts with diffusion.
            let (spread, carried) = if self.spec.polar && cx <= cxx {
                (cx, 0.0)
            } else {
                (0.0, cx)
            };
            let diffusive = cu
                + cxx
                + spread
                + 16.0 * c(&mut sens, "xxxx") / dx.powi(4)
                + if polar {
                    k * k * c(&mut sens, "yy") + k.powi(4) * c(&mut sens, "yyyy")
                } else if self.spec.dims == 2 {
                    4.0 * c(&mut sens, "yy") / (dy * dy)
                        + 16.0 * c(&mut sens, "yyyy") / dy.powi(4)
                        + 2.0 * c(&mut sens, "xy") / (dx * dy)
                } else {
                    0.0
                };
            let transport = carried
                + 3.0 * c(&mut sens, "xxx") / dx.powi(3)
                + if polar {
                    k * c(&mut sens, "y") + k.powi(3) * c(&mut sens, "yyy")
                } else if self.spec.dims == 2 {
                    c(&mut sens, "y") / dy + 3.0 * c(&mut sens, "yyy") / dy.powi(3)
                } else {
                    0.0
                };
            if self.spec.order == 2 {
                // u_tt = -ω² u turns at ω; damping u_t adds its own rate.
                let omega = (diffusive + transport).sqrt();
                imag = imag.max(omega);
                real = real.max(sens(UT));
            } else {
                real = real.max(diffusive);
                imag = imag.max(transport);
            }
        }
        if !(real.is_finite() && imag.is_finite()) {
            return Plan {
                real: 1e6,
                imag: 0.0,
            };
        }
        Plan { real, imag }
    }

    /// The values the equation reads at grid point (i, j): y, t, u and
    /// its space derivatives, from the padded grid.
    fn values_at(
        &self,
        p: &[f64],
        ang: Option<&Angular>,
        i: usize,
        j: usize,
        t: f64,
    ) -> [f64; VALUES] {
        let w = self.nx + 2 * PAD;
        let two = self.spec.dims == 2;
        let (ci, cj) = (i + PAD, if two { j + PAD } else { 0 });
        let g =
            |di: isize, dj: isize| p[(cj as isize + dj) as usize * w + (ci as isize + di) as usize];
        let (dx, dy) = (self.dx, self.dy);
        let n = &self.spec.needs;
        let mut v = PdeSim::values(self.ys[j], t);
        let c = g(0, 0);
        v[U] = c;
        // SPACE_KEYS order: x, xx, y, yy, xy, xxx, xxxx, yyy, yyyy.
        if n[0] {
            v[U + slot_of(0)] = (g(1, 0) - g(-1, 0)) / (2.0 * dx);
        }
        if n[1] {
            v[U + slot_of(1)] = (g(1, 0) - 2.0 * c + g(-1, 0)) / (dx * dx);
        }
        if n[5] {
            v[U + slot_of(5)] =
                (g(2, 0) - 2.0 * g(1, 0) + 2.0 * g(-1, 0) - g(-2, 0)) / (2.0 * dx.powi(3));
        }
        if n[6] {
            v[U + slot_of(6)] =
                (g(2, 0) - 4.0 * g(1, 0) + 6.0 * c - 4.0 * g(-1, 0) + g(-2, 0)) / dx.powi(4);
        }
        if let Some(ang) = ang {
            // θ derivatives, from the ring's waves.
            let idx = j * self.nx + i;
            for (q, at) in [2, 3, 7, 8].into_iter().enumerate() {
                if n[at] {
                    v[U + slot_of(at)] = ang.d[q][idx];
                }
            }
        } else if two {
            if n[2] {
                v[U + slot_of(2)] = (g(0, 1) - g(0, -1)) / (2.0 * dy);
            }
            if n[3] {
                v[U + slot_of(3)] = (g(0, 1) - 2.0 * c + g(0, -1)) / (dy * dy);
            }
            if n[4] {
                v[U + slot_of(4)] = (g(1, 1) - g(1, -1) - g(-1, 1) + g(-1, -1)) / (4.0 * dx * dy);
            }
            if n[7] {
                v[U + slot_of(7)] =
                    (g(0, 2) - 2.0 * g(0, 1) + 2.0 * g(0, -1) - g(0, -2)) / (2.0 * dy.powi(3));
            }
            if n[8] {
                v[U + slot_of(8)] =
                    (g(0, 2) - 4.0 * g(0, 1) + 6.0 * c - 4.0 * g(0, -1) + g(0, -2)) / dy.powi(4);
            }
        }
        v
    }

    /// `field` with ghost points round it, PAD deep, for the edges at
    /// time `t`.
    fn padded(&self, field: &[f64], t: f64) -> Vec<f64> {
        let (nx, ny) = (self.nx, self.ny);
        let two = self.spec.dims == 2;
        let w = nx + 2 * PAD;
        let mut p = vec![0.0; w * if two { ny + 2 * PAD } else { 1 }];
        let row0 = if two { PAD } else { 0 };
        for j in 0..ny {
            let at = (row0 + j) * w;
            p[at + PAD..at + PAD + nx].copy_from_slice(&field[j * nx..(j + 1) * nx]);
        }
        // Along x, for each row of the grid.
        let (x0, x1) = (self.xs[0], self.spec.domain[0][1]);
        for j in 0..ny {
            let at = (row0 + j) * w;
            let y = self.ys[j];
            let line: Vec<f64> = p[at + PAD..at + PAD + nx].to_vec();
            let (lo, hi) = ghosts(
                &line,
                &self.spec.sides[0],
                &self.spec.sides[1],
                self.dx,
                |s| edge_value(s, if s == 0 { x0 } else { x1 }, y, t),
            );
            for k in 0..PAD {
                p[at + PAD - 1 - k] = lo[k];
                p[at + PAD + nx + k] = hi[k];
            }
            if two && matches!(self.spec.sides[0], Side::Center) {
                // Across the center: the same radius at the opposite angle.
                let opposite = (j + ny / 2) % ny;
                for k in 0..PAD {
                    p[at + PAD - 1 - k] = field[opposite * nx + k.min(nx - 1)];
                }
            }
        }
        if two {
            let (y0, y1) = (self.ys[0], self.spec.domain[1][1]);
            for i in 0..w {
                let col: Vec<f64> = (0..ny).map(|j| p[(PAD + j) * w + i]).collect();
                let x = if i < PAD {
                    x0
                } else if i >= PAD + nx {
                    x1
                } else {
                    self.xs[i - PAD]
                };
                let (lo, hi) = ghosts(
                    &col,
                    &self.spec.sides[2],
                    &self.spec.sides[3],
                    self.dy,
                    |s| edge_value(s, x, if s == 0 { y0 } else { y1 }, t),
                );
                for k in 0..PAD {
                    p[(PAD - 1 - k) * w + i] = lo[k];
                    p[(PAD + ny + k) * w + i] = hi[k];
                }
            }
        }
        p
    }

    /// The rates of change of u (and u_t) at time `t`.
    fn rates(&self, u: &[f64], v: &[f64], t: f64, du: &mut [f64], dv: &mut [f64]) {
        let p = self.padded(u, t);
        let ang = self.angular(u);
        let ang = ang.as_ref();
        let nx = self.nx;
        let second = self.spec.order == 2;
        let held = self.held();
        let work = |j0: usize, du: &mut [f64], dv: &mut [f64]| {
            for (r, (du, dv)) in du.chunks_mut(nx).zip(dv.chunks_mut(nx)).enumerate() {
                let j = j0 + r;
                for i in 0..nx {
                    let idx = j * nx + i;
                    if held(i, j) {
                        du[i] = 0.0;
                        dv[i] = 0.0;
                        continue;
                    }
                    let mut vals = self.values_at(&p, ang, i, j, t);
                    if second {
                        vals[UT] = v[idx];
                    }
                    let w = self.spec.top(self.xs[i], &mut vals);
                    let w = if w.is_finite() { w } else { f64::NAN };
                    if second {
                        du[i] = v[idx];
                        dv[i] = w;
                    } else {
                        du[i] = w;
                        dv[i] = 0.0;
                    }
                }
            }
        };
        let total = nx * self.ny;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let parts = (total / PER_THREAD).clamp(1, threads);
        if parts <= 1 {
            work(0, du, dv);
            return;
        }
        let rows_each = self.ny.div_ceil(parts);
        std::thread::scope(|scope| {
            for (k, (du, dv)) in du
                .chunks_mut(rows_each * nx)
                .zip(dv.chunks_mut(rows_each * nx))
                .enumerate()
            {
                let work = &work;
                scope.spawn(move || work(k * rows_each, du, dv));
            }
        });
    }

    /// A polar simulation's θ derivatives at every grid point, from each
    /// ring's Fourier series cut to the waves that ring can hold. None
    /// when nothing reads them.
    fn angular(&self, field: &[f64]) -> Option<Angular> {
        let fft = self.fft.as_ref()?;
        let n = &self.spec.needs;
        let want = [n[2], n[3], n[7], n[8]];
        if !want.iter().any(|w| *w) {
            return None;
        }
        let (nx, ny) = (self.nx, self.ny);
        let [lo, hi] = self.spec.domain[1];
        let k1 = std::f64::consts::TAU / (hi - lo);
        // One ring's derivatives, each round the ring in order.
        let ring = |i: usize| -> [Vec<f64>; 4] {
            let m = self.modes[i] as isize;
            let mut re: Vec<f64> = (0..ny).map(|j| field[j * nx + i]).collect();
            let mut im = vec![0.0; ny];
            fft.run(&mut re, &mut im, false);
            std::array::from_fn(|q| {
                if !want[q] {
                    return Vec::new();
                }
                let p = q as i32 + 1;
                let (mut dr, mut di) = (vec![0.0; ny], vec![0.0; ny]);
                for w in 0..ny {
                    let f = if w < ny / 2 {
                        w as isize
                    } else {
                        w as isize - ny as isize
                    };
                    if f == 0 || f.abs() > m {
                        continue;
                    }
                    // Times (i k)^p.
                    let k = (f as f64 * k1).powi(p);
                    let (a, b) = (re[w] * k, im[w] * k);
                    let (a, b) = match p % 4 {
                        1 => (-b, a),
                        2 => (-a, -b),
                        3 => (b, -a),
                        _ => (a, b),
                    };
                    dr[w] = a;
                    di[w] = b;
                }
                fft.run(&mut dr, &mut di, true);
                dr
            })
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let each = nx.div_ceil(threads.clamp(1, 16));
        let rings: Vec<[Vec<f64>; 4]> = std::thread::scope(|scope| {
            let parts: Vec<_> = (0..nx)
                .step_by(each)
                .map(|i0| {
                    let ring = &ring;
                    scope.spawn(move || (i0..(i0 + each).min(nx)).map(ring).collect::<Vec<_>>())
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().expect("a ring's waves"))
                .collect()
        });
        let mut d: [Vec<f64>; 4] = std::array::from_fn(|q| {
            if want[q] {
                vec![0.0; nx * ny]
            } else {
                Vec::new()
            }
        });
        for (i, ring) in rings.iter().enumerate() {
            for q in 0..4 {
                for (j, v) in ring[q].iter().enumerate() {
                    d[q][j * nx + i] = *v;
                }
            }
        }
        Some(Angular { d })
    }

    /// Whether grid point (i, j) is on an edge held at a value.
    fn held(&self) -> impl Fn(usize, usize) -> bool + Sync + '_ {
        let s = &self.spec.sides;
        let fixed = |k: usize| matches!(s[k], Side::Fixed(_));
        let two = self.spec.dims == 2;
        let (nx, ny) = (self.nx, self.ny);
        move |i, j| {
            (i == 0 && fixed(0))
                || (i == nx - 1 && fixed(1))
                || (two && j == 0 && fixed(2))
                || (two && j == ny - 1 && fixed(3))
        }
    }

    /// Sets the points on held edges to their values at the current time
    /// (and u_t to how fast those change).
    fn hold_edges(&mut self) {
        let (nx, ny) = (self.nx, self.ny);
        let two = self.spec.dims == 2;
        let t = self.t;
        let h = 1e-5;
        for j in 0..ny {
            for i in 0..nx {
                let side = if i == 0 {
                    Some(0)
                } else if i == nx - 1 {
                    Some(1)
                } else if two && j == 0 {
                    Some(2)
                } else if two && j == ny - 1 {
                    Some(3)
                } else {
                    None
                };
                // Corners take x's edge, then y's.
                let side = side
                    .filter(|&k| matches!(self.spec.sides[k], Side::Fixed(_)))
                    .or(
                        if two && j == 0 && matches!(self.spec.sides[2], Side::Fixed(_)) {
                            Some(2)
                        } else if two && j == ny - 1 && matches!(self.spec.sides[3], Side::Fixed(_))
                        {
                            Some(3)
                        } else {
                            None
                        },
                    );
                let Some(k) = side else { continue };
                let Side::Fixed(p) = &self.spec.sides[k] else {
                    continue;
                };
                let x = if k == 1 {
                    self.spec.domain[0][1]
                } else {
                    self.xs[i]
                };
                let y = if k == 3 {
                    self.spec.domain[1][1]
                } else {
                    self.ys[j]
                };
                let x = if k == 0 { self.xs[0] } else { x };
                let value = p.eval3(x, y, t);
                if value.is_finite() {
                    self.u[j * nx + i] = value;
                    if self.spec.order == 2 {
                        let rate = (p.eval3(x, y, t + h) - p.eval3(x, y, t - h)) / (2.0 * h);
                        self.v[j * nx + i] = if rate.is_finite() { rate } else { 0.0 };
                    }
                }
            }
        }
    }

    fn rk4(&mut self, dt: f64) {
        let n = self.u.len();
        let (u0, v0) = (self.u.clone(), self.v.clone());
        let t = self.t;
        let mut ku = [vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]];
        let mut kv = [vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]];
        let mut us = u0.clone();
        let mut vs = v0.clone();
        for stage in 0..4 {
            let (a, at) = match stage {
                0 => (0.0, t),
                1 | 2 => (0.5 * dt, t + 0.5 * dt),
                _ => (dt, t + dt),
            };
            if stage > 0 {
                for i in 0..n {
                    us[i] = u0[i] + a * ku[stage - 1][i];
                    vs[i] = v0[i] + a * kv[stage - 1][i];
                }
            }
            self.rates(&us, &vs, at, &mut ku[stage], &mut kv[stage]);
        }
        for i in 0..n {
            self.u[i] = u0[i] + dt / 6.0 * (ku[0][i] + 2.0 * ku[1][i] + 2.0 * ku[2][i] + ku[3][i]);
            self.v[i] = v0[i] + dt / 6.0 * (kv[0][i] + 2.0 * kv[1][i] + 2.0 * kv[2][i] + kv[3][i]);
        }
    }

    /// A second-order Runge–Kutta–Chebyshev step (Sommeijer, Shampine and
    /// Verwer) of `s` stages, for a first-order equation.
    fn rkc(&mut self, dt: f64, s: usize) {
        let n = self.u.len();
        let eps = 2.0 / 13.0;
        let w0 = 1.0 + eps / (s * s) as f64;
        // Chebyshev polynomials and their derivatives at w0.
        let mut tc = vec![0.0; s + 1];
        let mut d1 = vec![0.0; s + 1];
        let mut d2 = vec![0.0; s + 1];
        tc[0] = 1.0;
        tc[1] = w0;
        d1[1] = 1.0;
        for j in 2..=s {
            tc[j] = 2.0 * w0 * tc[j - 1] - tc[j - 2];
            d1[j] = 2.0 * tc[j - 1] + 2.0 * w0 * d1[j - 1] - d1[j - 2];
            d2[j] = 4.0 * d1[j - 1] + 2.0 * w0 * d2[j - 1] - d2[j - 2];
        }
        let w1 = d1[s] / d2[s];
        let mut b = vec![0.0; s + 1];
        for j in 2..=s {
            b[j] = d2[j] / (d1[j] * d1[j]);
        }
        b[0] = b[2];
        b[1] = b[2];
        let a = |j: usize, b: &[f64]| 1.0 - b[j] * tc[j];
        let mut c = vec![0.0; s + 1];
        for j in 2..=s {
            c[j] = w1 * d2[j] / d1[j];
        }
        c[1] = c[2] / d1[2];

        let t = self.t;
        let y0 = self.u.clone();
        let zeros = vec![0.0; n];
        let mut scratch = vec![0.0; n];
        let mut f0 = vec![0.0; n];
        self.rates(&y0, &zeros, t, &mut f0, &mut scratch);
        let mu1 = b[1] * w1;
        let mut prev2 = y0.clone();
        let mut prev: Vec<f64> = (0..n).map(|i| y0[i] + mu1 * dt * f0[i]).collect();
        let mut f = vec![0.0; n];
        for j in 2..=s {
            let mu = 2.0 * b[j] * w0 / b[j - 1];
            let nu = -b[j] / b[j - 2];
            let mut_ = 2.0 * b[j] * w1 / b[j - 1];
            let gamma = -a(j - 1, &b) * mut_;
            self.rates(&prev, &zeros, t + c[j - 1] * dt, &mut f, &mut scratch);
            let next: Vec<f64> = (0..n)
                .map(|i| {
                    (1.0 - mu - nu) * y0[i]
                        + mu * prev[i]
                        + nu * prev2[i]
                        + mut_ * dt * f[i]
                        + gamma * dt * f0[i]
                })
                .collect();
            prev2 = std::mem::replace(&mut prev, next);
        }
        self.u = prev;
    }
}

/// Waves round a ring its θ derivatives keep, per grid step of radius:
/// the fastest then turns about as fast as the grid's fastest wave along
/// r, so rings by the center don't force smaller steps.
const MODES_PER_STEP: f64 = 1.5;

/// A Fourier transform of a power-of-two length, done in place.
struct Fft {
    n: usize,
    /// e^{-2πik/n} for k below n/2.
    turns: Vec<(f64, f64)>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two());
        let turns = (0..n / 2)
            .map(|k| {
                let a = -std::f64::consts::TAU * k as f64 / n as f64;
                (a.cos(), a.sin())
            })
            .collect();
        Fft { n, turns }
    }

    /// Transforms (re, im); `inverse` goes back, divided by n.
    fn run(&self, re: &mut [f64], im: &mut [f64], inverse: bool) {
        let n = self.n;
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sign = if inverse { -1.0 } else { 1.0 };
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (c, s) = self.turns[k * step];
                    let s = s * sign;
                    let (a, b) = (start + k, start + k + len / 2);
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
        if inverse {
            let scale = 1.0 / n as f64;
            for v in re.iter_mut().chain(im.iter_mut()) {
                *v *= scale;
            }
        }
    }
}

/// A polar simulation's θ derivatives at each grid point: u_θ, u_θθ,
/// u_θθθ and u_θθθθ (each empty when the equation doesn't read it).
struct Angular {
    d: [Vec<f64>; 4],
}

/// Where the derivative at `SPACE_KEYS[at]` is in the values, after u.
fn slot_of(at: usize) -> usize {
    match SPACE_KEYS[at].1 {
        graph_expr::compile::Arg::Extra(k) => k as usize,
        _ => 0,
    }
}

/// Where edge `_side` (0 low, 1 high) is read: at (x, y) and time t.
fn edge_value(_side: usize, x: f64, y: f64, t: f64) -> (f64, f64, f64) {
    (x, y, t)
}

/// A time as a short number: 1.25, not 1.2500000000000002.
pub fn short(t: f64) -> String {
    let s = format!("{t:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_owned()
    }
}

/// Ghost points below and above a line of values, nearest first.
fn ghosts(
    line: &[f64],
    low: &Side,
    high: &Side,
    d: f64,
    at: impl Fn(usize) -> (f64, f64, f64),
) -> ([f64; PAD], [f64; PAD]) {
    let n = line.len();
    let mut lo = [0.0; PAD];
    let mut hi = [0.0; PAD];
    let value = |side: &Side, which: usize| -> f64 {
        let (x, y, t) = at(which);
        let v = match side {
            Side::Fixed(p) | Side::Slope(p) => p.eval3(x, y, t),
            _ => 0.0,
        };
        if v.is_finite() {
            v
        } else {
            0.0
        }
    };
    let (g0, g1) = (value(low, 0), value(high, 1));
    for k in 1..=PAD {
        let inner = |i: usize| line[i.min(n - 1)];
        lo[k - 1] = match low {
            Side::Periodic => line[(n - k % n) % n],
            Side::Fixed(_) => 2.0 * g0 - inner(k),
            Side::Slope(_) => inner(k) - 2.0 * k as f64 * d * g0,
            Side::Free => inner(k),
            // Past the center: a radial line carries on to the other
            // side, which for u(r) is the same values again. (In r and θ
            // the caller takes them from the opposite angle.)
            Side::Center => line[(k - 1).min(n - 1)],
        };
        let back = |i: usize| line[n - 1 - i.min(n - 1)];
        hi[k - 1] = match high {
            Side::Periodic => line[(k - 1) % n],
            Side::Fixed(_) => 2.0 * g1 - back(k),
            Side::Slope(_) => back(k) + 2.0 * k as f64 * d * g1,
            Side::Free | Side::Center => back(k),
        };
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_expr::{analyze, RowInput};

    fn sim_of(latex: &[&str]) -> Sim {
        let inputs: Vec<RowInput> = latex
            .iter()
            .enumerate()
            .map(|(i, l)| RowInput {
                id: i as u64 + 1,
                latex: (*l).to_owned(),
                ..Default::default()
            })
            .collect();
        let out = analyze(&inputs);
        Sim::new(
            out[0]
                .pde
                .clone()
                .unwrap_or_else(|| panic!("{:?}", out[0].error)),
        )
    }

    #[test]
    fn heat_decays_like_the_exact_answer() {
        // u = e^{-kt} sin x for u_t = k u_xx with ends held at 0.
        let mut s = sim_of(&[
            "u_{t}=2u_{xx}",
            "u\\left(x,0\\right)=\\sin\\left(x\\right)",
            "u\\left(0,t\\right)=0",
            "u\\left(\\pi,t\\right)=0",
        ]);
        s.run_for(0.5);
        let exact = (-2.0f64 * 0.5).exp();
        let mid = s.sample(std::f64::consts::FRAC_PI_2, 0.0);
        assert!((mid - exact).abs() < 2e-3, "{mid} vs {exact}");
        assert!(s.at(0, 0).abs() < 1e-12);
    }

    #[test]
    fn wave_moves_at_its_speed() {
        // d'Alembert: a bump splits in two halves moving at c = 2.
        let mut s = sim_of(&[
            "u_{tt}=4u_{xx}",
            "u\\left(x,0\\right)=e^{-x^{2}}",
            "u_{t}\\left(x,0\\right)=0",
        ]);
        s.run_for(2.0);
        let exact = 0.5 * (-((4.0f64 - 4.0).powi(2))).exp() + 0.5 * (-(8.0f64).powi(2)).exp();
        let at = s.sample(4.0, 0.0);
        assert!((at - exact).abs() < 0.02, "{at} vs {exact}");
        assert!(s.sample(0.0, 0.0).abs() < 0.02);
    }

    #[test]
    fn advection_around_a_ring() {
        // u_t + u_x = 0 on a ring of length 2π: after 2π it is back.
        let mut s = sim_of(&[
            "u_{t}+u_{x}=0",
            "u\\left(x,0\\right)=\\sin\\left(x\\right)",
            "u\\left(-\\pi,t\\right)=u\\left(\\pi,t\\right)",
        ]);
        s.run_for(1.0);
        let at = s.sample(1.0, 0.0);
        assert!((at - 0.0f64.sin()).abs() < 1e-3, "{at}");
    }

    #[test]
    fn plane_heat_spreads_and_keeps_its_total() {
        let mut s = sim_of(&[
            "u_{t}=\\nabla^{2}u",
            "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
        ]);
        let total = |s: &Sim| s.u.iter().sum::<f64>() * s.dx * s.dy;
        let before = total(&s);
        s.run_for(0.5);
        // Heat kernel: the peak of e^{-r²} after t is 1/(1+4t).
        let peak = s.sample(0.0, 0.0);
        assert!((peak - 1.0 / 3.0).abs() < 5e-3, "{peak}");
        assert!((total(&s) - before).abs() < 1e-3 * before);
    }

    #[test]
    fn a_held_slope_feeds_heat_in() {
        let mut s = sim_of(&[
            "u_{t}=u_{xx}",
            "u_{x}\\left(0,t\\right)=-1",
            "u\\left(1,t\\right)=0",
        ]);
        s.run_for(3.0);
        // Steady state: u = 1 - x.
        assert!(
            (s.sample(0.0, 0.0) - 1.0).abs() < 0.02,
            "{}",
            s.sample(0.0, 0.0)
        );
    }

    #[test]
    fn seeking_back_and_forth_matches_running_straight() {
        let rows = [
            "u_{t}=u_{xx}",
            "u\\left(x,0\\right)=\\sin\\left(x\\right)",
            "u\\left(0,t\\right)=0",
            "u\\left(\\pi,t\\right)=0",
        ];
        let mut straight = sim_of(&rows);
        straight.run_for(0.7);
        let mut s = sim_of(&rows);
        s.seek(2.0);
        while s.target.is_some() {
            s.advance(0.0, false, 1.0);
        }
        assert!((s.t - 2.0).abs() < 1e-9);
        s.seek(0.7);
        assert!((s.shown_t() - 0.7).abs() < 1e-9);
        while s.target.is_some() {
            s.advance(0.0, false, 1.0);
        }
        let mid = std::f64::consts::FRAC_PI_2;
        assert!((s.sample(mid, 0.0) - straight.sample(mid, 0.0)).abs() < 1e-6);
        assert!((s.sample(mid, 0.0) - (-0.7f64).exp()).abs() < 2e-3);
    }

    #[test]
    fn playing_stops_at_the_end() {
        let mut s = sim_of(&["u_{t}=-u", "u\\left(x,0\\right)=1"]);
        s.set_end(0.5);
        for k in 0..100 {
            s.advance(k as f64 * 0.05, true, 1.0);
        }
        assert!(s.ended());
        assert!((s.t - 0.5).abs() < 1e-9);
    }

    /// The first zeros of J0 and J1.
    const J0_ZERO: f64 = 2.404_825_557_695_773;
    const J1_ZERO: f64 = 3.831_705_970_207_512;

    #[test]
    fn radial_heat_decays_like_its_bessel_mode() {
        // u = e^{-z²t} J0(z r) on the unit disk, held at 0 on the edge.
        let mut s = sim_of(&[
            "u_{t}=u_{rr}+\\frac{1}{r}u_{r}",
            "u\\left(r,0\\right)=J_{0}\\left(2.404825557695773r\\right)",
            "u\\left(1,t\\right)=0",
        ]);
        assert!(s.spec.polar && s.on_plane());
        s.run_for(0.2);
        let decay = (-J0_ZERO * J0_ZERO * 0.2).exp();
        let center = s.sample(0.0, 0.0);
        assert!((center - decay).abs() < 2e-3, "{center} vs {decay}");
        // Any angle reads the same.
        assert!((s.sample(0.0, 2.0) - center).abs() < 1e-12);
    }

    #[test]
    fn polar_heat_keeps_its_angular_shape() {
        // u = e^{-z²t} J1(z r) cos θ: a mode that is 0 at the center.
        let mut s = sim_of(&[
            "u_{t}=\\nabla^{2}u",
            "u\\left(r,\\theta,0\\right)=J_{1}\\left(3.831705970207512r\\right)\\cos\\theta",
            "u\\left(1,\\theta,t\\right)=0",
        ]);
        let j1 = |x: f64| {
            // J1 by its series, plenty for x < 4.
            (0..30).fold(0.0, |sum, k| {
                let k = k as f64;
                let term = (-1f64).powf(k) * (x / 2.0).powf(2.0 * k + 1.0)
                    / ((1..=k as u64).product::<u64>() as f64
                        * (1..=k as u64 + 1).product::<u64>() as f64);
                sum + term
            })
        };
        s.run_for(0.05);
        let decay = (-J1_ZERO * J1_ZERO * 0.05).exp();
        for (r, a) in [(0.3f64, 0.0f64), (0.5, 2.0), (0.8, 4.0)] {
            let exact = decay * j1(J1_ZERO * r) * a.cos();
            let got = s.sample(r, a);
            assert!((got - exact).abs() < 3e-3, "r {r} θ {a}: {got} vs {exact}");
        }
    }

    #[test]
    fn drum_rings_at_its_frequency() {
        // u_tt = ∇²u on the unit drum: u = cos(z t) J0(z r).
        let mut s = sim_of(&[
            "u_{tt}=\\nabla^{2}u",
            "u\\left(r,\\theta,0\\right)=J_{0}\\left(2.404825557695773r\\right)",
            "u_{t}\\left(r,\\theta,0\\right)=0",
            "u\\left(1,\\theta,t\\right)=0",
        ]);
        s.run_for(1.0);
        let exact = J0_ZERO.cos();
        let got = s.sample(0.0, 0.0);
        assert!((got - exact).abs() < 5e-3, "{got} vs {exact}");
    }

    #[test]
    fn a_bump_rides_round_the_center() {
        // u_t + u_θ = 0 turns everything by t: after π a bump at (0.5, 0)
        // is at (-0.5, 0).
        let mut s = sim_of(&[
            "u_{t}+u_{\\theta}=0",
            "u\\left(r,\\theta,0\\right)=e^{-20\\left(\\left(x-0.5\\right)^{2}+y^{2}\\right)}",
            "u\\left(1,\\theta,t\\right)=0",
        ]);
        s.run_for(std::f64::consts::PI);
        let there = s.sample(0.5, std::f64::consts::PI);
        let gone = s.sample(0.5, 0.0);
        assert!((there - 1.0).abs() < 0.03, "{there}");
        assert!(gone.abs() < 0.03, "{gone}");
    }

    #[test]
    fn heat_through_the_center_matches_the_plane() {
        // A bump off the center spreads as it would on an x, y grid: the
        // heat kernel's peak after t is 1/(1+4t/w) for e^{-|p|²/w}.
        let mut s = sim_of(&[
            "u_{t}=\\nabla^{2}u",
            "u\\left(r,\\theta,0\\right)=e^{-\\frac{\\left(x-0.3\\right)^{2}+y^{2}}{0.1}}",
            "u\\left(3,\\theta,t\\right)=0",
        ]);
        s.run_for(0.05);
        let peak = 1.0 / (1.0 + 4.0 * 0.05 / 0.1);
        let exact_center = peak * (-0.09f64 / (0.1 + 4.0 * 0.05)).exp();
        let got = s.sample(0.3, 0.0);
        assert!((got - peak).abs() < 0.01, "{got} vs {peak}");
        let middle = s.sample(0.0, 0.0);
        assert!(
            (middle - exact_center).abs() < 0.02,
            "{middle} vs {exact_center}"
        );
    }

    #[test]
    fn blowing_up_stops_with_a_message() {
        let mut s = sim_of(&["u_{t}=u^{2}", "u\\left(x,0\\right)=1"]);
        s.run_for(2.0);
        assert!(s.error.as_deref().unwrap_or("").contains("blew up"));
    }
}

#[cfg(test)]
mod speed {
    use super::*;
    use graph_expr::{analyze, RowInput};

    /// How long a second of each kind of simulation takes to work out:
    /// `cargo test --release -p app sim_speeds -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn sim_speeds() {
        let cases: &[(&str, &[&str])] = &[
            (
                "heat on [0,pi]",
                &[
                    "u_{t}=2u_{xx}",
                    "u\\left(x,0\\right)=\\sin\\left(x\\right)",
                    "u\\left(0,t\\right)=0",
                    "u\\left(\\pi,t\\right)=0",
                ],
            ),
            (
                "wave",
                &["u_{tt}=4u_{xx}", "u\\left(x,0\\right)=e^{-x^{2}}"],
            ),
            (
                "burgers",
                &[
                    "u_{t}+uu_{x}=0.05u_{xx}",
                    "u\\left(x,0\\right)=\\sin\\left(x\\right)",
                    "u\\left(-\\pi,t\\right)=u\\left(\\pi,t\\right)",
                ],
            ),
            (
                "kdv",
                &[
                    "u_{t}+6uu_{x}+u_{xxx}=0",
                    "u\\left(x,0\\right)=2\\operatorname{sech}^{2}\\left(x\\right)",
                    "u\\left(-10,t\\right)=u\\left(10,t\\right)",
                ],
            ),
            (
                "beam",
                &["u_{tt}=-u_{xxxx}", "u\\left(x,0\\right)=e^{-x^{2}}"],
            ),
            (
                "plane heat",
                &[
                    "u_{t}=\\nabla^{2}u",
                    "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
                ],
            ),
            (
                "plane wave",
                &[
                    "u_{tt}=\\nabla^{2}u",
                    "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
                ],
            ),
            (
                "plane heat on the unit square",
                &[
                    "u_{t}=\\nabla^{2}u",
                    "u\\left(x,y,0\\right)=\\left(1-x^{2}\\right)\\left(1-y^{2}\\right)",
                    "u\\left(-1,y,t\\right)=0",
                    "u\\left(1,y,t\\right)=0",
                    "u\\left(x,-1,t\\right)=0",
                    "u\\left(x,1,t\\right)=0",
                ],
            ),
            (
                "radial heat",
                &[
                    "u_{t}=\\nabla^{2}u",
                    "u\\left(r,0\\right)=1-r^{2}",
                    "u\\left(1,t\\right)=0",
                ],
            ),
            (
                "polar heat",
                &[
                    "u_{t}=\\nabla^{2}u",
                    "u\\left(r,\\theta,0\\right)=\\left(1-r^{2}\\right)\\cos\\theta",
                    "u\\left(1,\\theta,t\\right)=0",
                ],
            ),
            (
                "polar drum",
                &[
                    "u_{tt}=\\nabla^{2}u",
                    "u\\left(r,\\theta,0\\right)=\\left(1-r^{2}\\right)r\\cos\\theta",
                    "u\\left(1,\\theta,t\\right)=0",
                ],
            ),
            (
                "reaction diffusion",
                &[
                    "u_{t}=0.1\\nabla^{2}u+u-u^{3}",
                    "u\\left(x,y,0\\right)=\\sin\\left(xy\\right)",
                ],
            ),
        ];
        for (name, latex) in cases {
            let inputs: Vec<RowInput> = latex
                .iter()
                .enumerate()
                .map(|(i, l)| RowInput {
                    id: i as u64 + 1,
                    latex: (*l).to_owned(),
                    ..Default::default()
                })
                .collect();
            let out = analyze(&inputs);
            let Some(spec) = out[0].pde.clone() else {
                println!("{name}: not simulated: {:?}", out[0].error);
                continue;
            };
            let mut s = Sim::new(spec);
            let start = Instant::now();
            s.run_for(1.0);
            println!(
                "{name}: {:.0} ms per simulated second, max |u| {:.3}, error {:?}",
                start.elapsed().as_secs_f64() * 1000.0,
                s.u.iter().fold(0.0f64, |m, v| m.max(v.abs())),
                s.error
            );
        }
    }
}

#[cfg(test)]
mod in_engine {
    use crate::engine::Engine;
    use serde_json::json;

    fn rows(k: f64, playing: bool) -> serde_json::Value {
        json!([
            {"id": 1, "latex": "u_{t}=ku_{xx}", "sim": {"playing": playing, "speed": 1}},
            {"id": 2, "latex": format!("k={k}")},
            {"id": 3, "latex": "u\\left(x,0\\right)=\\sin\\left(x\\right)"},
            {"id": 4, "latex": "u\\left(0,t\\right)=0"},
            {"id": 5, "latex": "u\\left(\\pi,t\\right)=0"},
        ])
    }

    fn settle(engine: &Engine) {
        for _ in 0..1000 {
            if !engine.animating() {
                return;
            }
            engine.advance_sims();
        }
        panic!("never settled");
    }

    fn mid(engine: &Engine) -> f64 {
        let sim = engine.sims[0].sim.lock().unwrap();
        sim.sample(std::f64::consts::FRAC_PI_2, 0.0)
    }

    #[test]
    fn waits_for_play_then_a_slider_recomputes_the_same_moment() {
        let mut engine = Engine::default();
        engine.update(&rows(1.0, false));
        assert!(!engine.animating(), "it must wait for Play");
        engine.seek_sim(1, 0.5);
        settle(&engine);
        assert!((mid(&engine) - (-0.5f64).exp()).abs() < 2e-3);
        // Moving k shows t = 0.5 under the new k.
        engine.update(&rows(2.0, false));
        settle(&engine);
        assert!(
            (mid(&engine) - (-1.0f64).exp()).abs() < 2e-3,
            "{}",
            mid(&engine)
        );
        // Pressing Play alone keeps where it is.
        engine.update(&rows(2.0, true));
        assert!((engine.sims[0].sim.lock().unwrap().shown_t() - 0.5).abs() < 1e-9);
        assert!(engine.animating());
    }
}
