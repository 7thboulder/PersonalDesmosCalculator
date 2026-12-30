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
//!
//! Any derivative up to fourth order in space is read, mixed ones such as
//! u_xy or u_xxyy included: y derivatives first, then x differences of
//! those. When the equation reads space derivatives of u_t itself (u_xxt,
//! u_xyt …, or of u_tt in a second-order equation), each stage solves for
//! u_t over the whole grid at once: the equation is linear in u_t, so it
//! is a linear system, solved by BiCGSTAB with a line-by-line
//! preconditioner. How big a step can be comes from what each derivative
//! does to the waves the grid can hold.

use graph_expr::compile::LANES;
use graph_expr::pdesim::{Field, Side, VALUES};
use graph_expr::PdeSim;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Grid points along a line, and along each side in the plane.
pub const POINTS_1D: usize = 321;
pub const POINTS_2D: usize = 121;
/// Points along y in the plane (one more when y has two ends).
pub const POINTS_Y: usize = 128;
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
/// How much finer a GPU simulation's grid is along each axis.
const GPU_FINER: usize = 2;
/// Points along each axis of a simulation stepped by waves (one more
/// between two ends).
const SPECTRAL_1D: usize = 1024;
const SPECTRAL_2D: usize = 400;
/// Most time a simulation spends stepping per frame, in seconds.
const FRAME_BUDGET: f64 = 0.012;
/// Values past this mean the solution has blown up.
const BLOWN_UP: f64 = 1e12;
/// Points per thread worth splitting a grid over.
const PER_THREAD: usize = 2048;
/// The most stages of a Chebyshev step.
const MAX_STAGES: usize = 250;

/// The most iterations solving for the top time derivative may take.
const MAX_SOLVE: usize = 500;
/// In place of how many times to differentiate the edges' values in
/// time: treat them as 0, for an operator acting on a change of u.
const ZERO_EDGES: usize = usize::MAX;
/// How stiff a first-order equation must be, per longest step, before its
/// steps go implicit-explicit: along the real axis (diffusion) and the
/// imaginary one (dispersion).
const IMEX_REAL: f64 = 30.0;
const IMEX_IMAG: f64 = 2.0;
/// ARS(2,2,2)'s γ = 1 - 1/√2 and δ = 1 - 1/(2γ).
const ARS_GAMMA: f64 = 1.0 - std::f64::consts::FRAC_1_SQRT_2;

/// The derivatives of one field the equation reads: where each goes in
/// the values, and how many times it is taken in x and in y.
type Wanted = Vec<(usize, u8, u8)>;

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
    /// The derivatives read of u, of u_t (second order) and of the top
    /// time derivative.
    want_u: Wanted,
    want_v: Wanted,
    want_w: Wanted,
    /// The top time derivative solved for last, to start the next solve
    /// from, and why the last solve failed, if it did.
    last_top: Mutex<Vec<f64>>,
    /// The preconditioner's line solvers last built, and what they were
    /// built from (terms and coefficients averaged over y, as bits), so a
    /// step whose operator hasn't changed reuses them.
    solvers: Mutex<Option<(Vec<u64>, Arc<Vec<Banded>>)>>,
    solve_error: Mutex<Option<String>>,
    /// The GPU's pipeline, for a simulation stepped there.
    gpu: Option<crate::pdegpu::GpuSim>,
    /// The waves, for a simulation stepped exactly by them.
    spectral: Option<crate::pdespectral::Spectral>,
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
        // A linear equation with constant coefficients and edges that map
        // onto waves is stepped exactly, wave by wave, on a fine grid.
        if let Some(sim) = Sim::spectral(&spec) {
            return sim;
        }
        // On a GPU, a plane stepped explicitly gets twice the points
        // along each axis; one that turns out stiff there (so it wouldn't
        // be stepped explicitly) goes back to the CPU's grid.
        if crate::pdegpu::suits(&spec) && crate::pdegpu::available() {
            let mut fine = Sim::build(spec.clone(), GPU_FINER);
            if fine.explicit() {
                let grid = crate::pdegpu::Grid {
                    nx: fine.nx,
                    ny: fine.ny,
                    x0: fine.xs[0],
                    dx: fine.dx,
                    y0: fine.ys[0],
                    dy: fine.dy,
                };
                fine.gpu = crate::pdegpu::GpuSim::new(&fine.spec, &grid);
                if fine.gpu.is_some() {
                    return fine;
                }
            }
        }
        Sim::build(spec, 1)
    }

    /// The simulation stepped exactly by waves, if it can be.
    fn spectral(spec: &PdeSim) -> Option<Sim> {
        let end = spec.t0 + DEFAULT_SPAN;
        if !crate::pdespectral::edges_suit(spec, spec.t0, end) {
            return None;
        }
        let round = |k: usize| matches!(spec.sides[k], Side::Periodic);
        let (nx, ny) = if spec.dims == 2 {
            let n = |k| SPECTRAL_2D + usize::from(!round(k));
            (n(0), n(2))
        } else {
            (SPECTRAL_1D + usize::from(!round(0)), 1)
        };
        let [xd, yd] = spec.domain;
        let points: Vec<(f64, f64)> = (0..24)
            .map(|n| {
                let f = n as f64 / 23.0;
                (
                    xd[0] + (xd[1] - xd[0]) * f,
                    if spec.dims == 2 {
                        yd[0] + (yd[1] - yd[0]) * (f * 0.618_034 + 0.31).fract()
                    } else {
                        0.0
                    },
                )
            })
            .collect();
        let lin = crate::pdespectral::linear(spec, &points, spec.t0, end)?;
        let mut sim = Sim::build_sized(spec.clone(), nx, ny);
        let (dx, dy) = (sim.dx, sim.dy);
        sim.spectral = Some(crate::pdespectral::Spectral::new(
            spec, &lin, nx, ny, dx, dy,
        )?);
        Some(sim)
    }

    /// The equation's forcing over the grid at time `t`: what it comes to
    /// with u and every derivative 0.
    fn forcing(&self, t: f64) -> Vec<f64> {
        let nx = self.nx;
        self.each_block(|idx0, count| {
            let mut xs = [0.0; LANES];
            let mut vals = [[0.0; LANES]; VALUES];
            for l in 0..LANES {
                let idx = idx0 + l.min(count - 1);
                xs[l] = self.xs[idx % nx];
                vals[0][l] = self.ys[idx / nx];
                vals[1][l] = t;
            }
            let f = self.spec.equation.eval_lanes(&xs, &vals);
            std::array::from_fn(|l| if f[l].is_finite() { f[l] } else { 0.0 })
        })
    }

    /// Whether steps now would be explicit Runge–Kutta ones, at the
    /// longest step.
    fn explicit(&self) -> bool {
        let plan = self.plan_step();
        let rk4 = 2.0 / (plan.real + plan.imag).max(1e-9);
        self.spec.order == 2
            || (plan.real * MAX_DT <= IMEX_REAL
                && plan.imag * MAX_DT <= IMEX_IMAG
                && MAX_DT.min(if plan.imag > 0.0 {
                    1.0 / plan.imag
                } else {
                    MAX_DT
                }) <= rk4)
    }

    /// A simulation on a grid `finer` times as fine along each axis.
    fn build(spec: PdeSim, finer: usize) -> Sim {
        let (nx, ny) = match (spec.dims, spec.polar) {
            (2, true) => (POLAR_RINGS, POLAR_ANGLES),
            // Along y a length the preconditioner's transform takes:
            // a power of two round a period, one more between two ends.
            (2, false) if matches!(spec.sides[2], Side::Periodic) => {
                ((POINTS_2D - 1) * finer + 1, POINTS_Y * finer)
            }
            (2, false) => ((POINTS_2D - 1) * finer + 1, POINTS_Y * finer + 1),
            _ => (POINTS_1D, 1),
        };
        Sim::build_sized(spec, nx, ny)
    }

    /// A simulation on a grid of `nx` by `ny` points.
    fn build_sized(spec: PdeSim, nx: usize, ny: usize) -> Sim {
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
        let wanted = |field: Field| -> Wanted {
            spec.reads
                .iter()
                .enumerate()
                .filter(|(_, d)| d.field == field)
                .map(|(k, d)| (2 + k, d.x, d.y))
                .collect()
        };
        let (want_u, want_v, want_w) = (wanted(Field::U), wanted(Field::Ut), wanted(Field::Top));
        let mut sim = Sim {
            want_u,
            want_v,
            want_w,
            last_top: Mutex::new(Vec::new()),
            solvers: Mutex::new(None),
            gpu: None,
            spectral: None,
            solve_error: Mutex::new(None),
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
            // Starting from rest, the colors follow the biggest u so far,
            // so a small forced motion still shows.
            sim.scale = 1e-12;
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
        // Fewer saved states for finer grids, so they take about as much
        // memory as the usual grid's.
        let usual = (POINTS_2D * (POINTS_Y + 1)) as f64;
        let n = if self.spec.dims == 2 {
            (CHECKPOINTS_2D * (usual / (self.nx * self.ny) as f64).min(1.0)).max(10.0)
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
        if let Some(mut waves) = self.spectral.take() {
            // Exact steps, as many as reach `most` (or a batch of them).
            let wanted = (most / crate::pdespectral::MAX_STEP).ceil().max(1.0) as usize;
            let (count, h) = if wanted <= crate::pdespectral::MAX_BATCH {
                (wanted, most / wanted as f64)
            } else {
                (crate::pdespectral::MAX_BATCH, crate::pdespectral::MAX_STEP)
            };
            let grid = |t: f64| self.forcing(t);
            let at = |idx: usize, t: f64| {
                let mut vals = PdeSim::values(self.ys[idx / self.nx], t);
                vals[2..].fill(0.0);
                let f = self.spec.equation.eval_n(self.xs[idx % self.nx], &vals);
                if f.is_finite() {
                    f
                } else {
                    0.0
                }
            };
            let forcing = crate::pdespectral::Forcing {
                grid: &grid,
                at: &at,
            };
            if (waves.t - self.t).abs() > 1e-12 || waves.t.is_nan() {
                waves.load(&self.u, &self.v, self.t, &forcing);
            }
            waves.advance(h, count, &forcing);
            let t = waves.t;
            let u = waves.u_grid();
            // u_t is worked out only when a saved state wants it.
            let last = self.checkpoints.last().map_or(f64::NEG_INFINITY, |c| c.0);
            let v = (self.every > 0.0 && t >= last + self.every - 1e-12).then(|| waves.v_grid());
            self.spectral = Some(waves);
            self.u = u;
            if let Some(v) = v {
                self.v = v;
            }
            self.t = t;
            self.after_step();
            return;
        }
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
        if self.spec.order == 1
            && (plan.real * MAX_DT > IMEX_REAL || plan.imag * MAX_DT > IMEX_IMAG)
        {
            // Stiff: the stiff parts implicitly, at full steps.
            self.imex(dt);
            self.t += dt;
            self.after_step();
            return;
        }
        if self.spec.order == 1 && plan.imag > 0.0 {
            dt = dt.min(1.0 / plan.imag);
        }
        if let Some(gpu) = &self.gpu {
            if self.spec.order == 2 || dt <= rk4 {
                // A batch of steps on the GPU, as many as reach `most`.
                let dt = dt.min(rk4);
                let wanted = (most / dt).ceil().max(1.0) as usize;
                let (count, dt) = if wanted <= crate::pdegpu::MAX_BATCH {
                    (wanted, most / wanted as f64)
                } else {
                    (crate::pdegpu::MAX_BATCH, dt)
                };
                let (u, v) = gpu.steps(&self.u, &self.v, self.t, dt, count);
                self.u = u;
                self.v = v;
                self.t += dt * count as f64;
                self.after_step();
                return;
            }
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
        self.after_step();
    }

    /// Holds the edges after a step and checks it: a failed solve or a
    /// blow-up stops it; otherwise the color scale and saved states.
    fn after_step(&mut self) {
        self.hold_edges();
        if let Some(m) = self.solve_error.lock().map_or(None, |mut e| e.take()) {
            self.error = Some(m);
            return;
        }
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

    /// How fast the fastest modes grow or turn: from how the equation
    /// moves with each derivative at points across the grid, and how each
    /// derivative scales each wave the grid can hold.
    fn plan_step(&self) -> Plan {
        let t = self.t;
        let ud = self.grids(&self.u, t, 0, &self.want_u);
        let vd = self.grids(&self.v, t, 1, &self.want_v);
        let (nx, ny) = (self.nx, self.ny);
        let tops: Vec<usize> = self.want_w.iter().map(|w| w.0).collect();
        let (dx, dy) = (self.dx, self.dy);
        let polar = !self.modes.is_empty();
        let two = self.spec.dims == 2;
        let mut real = 0.0f64;
        let mut imag = 0.0f64;
        let samples = 48.min(nx * ny);
        // Waves across the grid: from the longest to the shortest.
        const STEPS: usize = 8;
        for k in 0..samples {
            let idx = (k * 7919) % (nx * ny);
            let (i, j) = (idx % nx, idx / nx);
            let mut vals = self.fill(&ud, &vd, i, j, t);
            for &k in &tops {
                vals[k] = 0.0;
            }
            let x = self.xs[i];
            let f0 = self.spec.equation.eval_n(x, &vals);
            // How the equation moves with one value.
            let mut moves = |slot: usize, exact: bool| -> f64 {
                let base = vals[slot];
                let c = if exact {
                    vals[slot] = base + 1.0;
                    let c = self.spec.equation.eval_n(x, &vals) - f0;
                    vals[slot] = base;
                    c
                } else {
                    let d = 1e-4 * (1.0 + base.abs());
                    vals[slot] = base + d;
                    let up = self.spec.equation.eval_n(x, &vals);
                    vals[slot] = base - d;
                    let down = self.spec.equation.eval_n(x, &vals);
                    vals[slot] = base;
                    (up - down) / (2.0 * d)
                };
                if c.is_finite() {
                    c
                } else {
                    0.0
                }
            };
            let gu: Vec<f64> = self.want_u.iter().map(|w| moves(w.0, false)).collect();
            let gv: Vec<f64> = self.want_v.iter().map(|w| moves(w.0, false)).collect();
            let gw: Vec<f64> = self.want_w.iter().map(|w| moves(w.0, true)).collect();
            let ring = if polar {
                let [lo, hi] = self.spec.domain[1];
                (self.modes[i], std::f64::consts::TAU / (hi - lo))
            } else {
                (0, 0.0)
            };
            let along_y = |b: u8, m: usize| -> C {
                if polar {
                    let n = (ring.0 * m) as f64 / STEPS as f64;
                    C::i_pow(b, (n.round() * ring.1).max(0.0))
                } else {
                    stencil(b, std::f64::consts::PI * m as f64 / STEPS as f64, dy)
                }
            };
            let sum = |g: &[f64], want: &Wanted, mx: usize, my: usize, odd_x: Option<bool>| {
                let mut z = C(0.0, 0.0);
                for (c, &(_, a, b)) in g.iter().zip(want) {
                    if odd_x.is_some_and(|odd| (a % 2 == 1) != odd) {
                        continue;
                    }
                    let sx = stencil(a, std::f64::consts::PI * mx as f64 / STEPS as f64, dx);
                    let sy = if two { along_y(b, my) } else { C(1.0, 0.0) };
                    z = z.add(sx.mul(sy).scale(*c));
                }
                z
            };
            // The largest sizes along each axis over all the waves.
            let (mut even_re, mut even_im, mut odd_most) = (0.0f64, 0.0f64, 0.0f64);
            let (mut all_re, mut all_im) = (0.0f64, 0.0f64);
            for mx in 0..=STEPS {
                for my in 0..=if two { STEPS } else { 0 } {
                    let w = sum(&gw, &self.want_w, mx, my, None);
                    if w.abs() < 1e-12 {
                        continue;
                    }
                    if self.spec.order == 2 {
                        let omega2 = sum(&gu, &self.want_u, mx, my, None).div(w).abs();
                        imag = imag.max(omega2.sqrt());
                        if !gv.is_empty() {
                            real = real.max(sum(&gv, &self.want_v, mx, my, None).div(w).abs());
                        }
                        continue;
                    }
                    // Rates: -(u's part) / (the top's part).
                    let even = sum(&gu, &self.want_u, mx, my, Some(false)).div(w);
                    let odd = sum(&gu, &self.want_u, mx, my, Some(true)).div(w);
                    let all = even.add(odd);
                    even_re = even_re.max(even.0.abs());
                    even_im = even_im.max(even.1.abs());
                    odd_most = odd_most.max(odd.abs());
                    all_re = all_re.max(all.0.abs());
                    all_im = all_im.max(all.1.abs());
                }
            }
            if self.spec.order == 1 {
                if self.spec.polar && odd_most <= even_re {
                    // In polar form u_r/r beside u_rr is part of spreading
                    // out, not something carried along.
                    real = real.max(even_re + odd_most);
                    imag = imag.max(even_im);
                } else {
                    real = real.max(all_re);
                    imag = imag.max(all_im);
                }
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

    /// The values the equation reads at grid point (i, j): y, t, then
    /// u's and u_t's derivatives; the top ones left at 0.
    fn fill(&self, ud: &Grids, vd: &Grids, i: usize, j: usize, t: f64) -> [f64; VALUES] {
        let mut vals = PdeSim::values(self.ys[j], t);
        for &(slot, a, b) in &self.want_u {
            vals[slot] = ud.at(a, b, i, j);
        }
        for &(slot, a, b) in &self.want_v {
            vals[slot] = vd.at(a, b, i, j);
        }
        vals
    }

    /// What the derivatives `wanted` of `field` are worked out from: the
    /// field with its ghost points, with the edges as they are at time `t`
    /// (or their `dt`-th rate of change in time, for u_t's or a top time
    /// derivative's field), and its y derivatives.
    fn grids(&self, field: &[f64], t: f64, dt: usize, wanted: &Wanted) -> Grids {
        let (nx, ny) = (self.nx, self.ny);
        let w = nx + 2 * PAD;
        let two = self.spec.dims == 2;
        let p = if wanted.is_empty() {
            Vec::new()
        } else {
            self.padded(field, t, dt)
        };
        let mut along_y: Vec<Vec<f64>> = vec![Vec::new(); graph_expr::pdesim::MAX_SPACE_ORDER + 1];
        for &(_, _, b) in wanted {
            let b = b as usize;
            if !along_y[b].is_empty() || b == 0 {
                continue;
            }
            along_y[b] = if self.fft.is_some() {
                self.spectral_y(&p, b)
            } else {
                let mut out = vec![0.0; p.len()];
                for r in PAD..PAD + ny {
                    for c in 0..w {
                        out[r * w + c] = difference(&p, r * w + c, w, b, self.dy);
                    }
                }
                out
            };
        }
        Grids {
            p,
            along_y,
            w,
            row0: if two { PAD } else { 0 },
            dx: self.dx,
        }
    }

    /// `field` with ghost points round it, PAD deep, for the edges at
    /// time `t`: their values, or their `dt`-th rate of change in time.
    fn padded(&self, field: &[f64], t: f64, dt: usize) -> Vec<f64> {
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
                dt,
                |s| (if s == 0 { x0 } else { x1 }, y, t),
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
                    dt,
                    |s| (x, if s == 0 { y0 } else { y1 }, t),
                );
                for k in 0..PAD {
                    p[(PAD - 1 - k) * w + i] = lo[k];
                    p[(PAD + ny + k) * w + i] = hi[k];
                }
            }
        }
        p
    }

    /// The `b`-th θ derivative of a polar simulation's padded grid, from
    /// each column's Fourier series cut to the waves its ring can hold.
    fn spectral_y(&self, p: &[f64], b: usize) -> Vec<f64> {
        let fft = self.fft.as_ref().expect("polar");
        let (nx, ny) = (self.nx, self.ny);
        let w = nx + 2 * PAD;
        let [lo, hi] = self.spec.domain[1];
        let k1 = std::f64::consts::TAU / (hi - lo);
        let center = matches!(self.spec.sides[0], Side::Center);
        let modes = |c: usize| -> usize {
            if c < PAD {
                // A ghost past the center mirrors ring PAD-1-c; past an
                // inner edge, the first ring.
                self.modes[if center { (PAD - 1 - c).min(nx - 1) } else { 0 }]
            } else if c >= PAD + nx {
                self.modes[nx - 1]
            } else {
                self.modes[c - PAD]
            }
        };
        let column = |c: usize| -> Vec<f64> {
            let m = modes(c) as isize;
            let mut re: Vec<f64> = (0..ny).map(|j| p[(PAD + j) * w + c]).collect();
            let mut im = vec![0.0; ny];
            fft.run(&mut re, &mut im, false);
            for f in 0..ny {
                let n = if f < ny / 2 {
                    f as isize
                } else {
                    f as isize - ny as isize
                };
                if n == 0 || n.abs() > m {
                    re[f] = 0.0;
                    im[f] = 0.0;
                    continue;
                }
                let z = C(re[f], im[f]).mul(C::i_pow(b as u8, n as f64 * k1));
                re[f] = z.0;
                im[f] = z.1;
            }
            fft.run(&mut re, &mut im, true);
            re
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let each = w.div_ceil(threads.clamp(1, 16));
        let cols: Vec<Vec<f64>> = std::thread::scope(|scope| {
            let parts: Vec<_> = (0..w)
                .step_by(each)
                .map(|c0| {
                    let column = &column;
                    scope.spawn(move || (c0..(c0 + each).min(w)).map(column).collect::<Vec<_>>())
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().expect("a column's waves"))
                .collect()
        });
        let mut out = vec![0.0; p.len()];
        for (c, col) in cols.iter().enumerate() {
            for (j, v) in col.iter().enumerate() {
                out[(PAD + j) * w + c] = *v;
            }
        }
        out
    }

    /// `f` at every grid point, worked out on every core for big grids.
    fn each_point<T: Send + Clone + Default>(
        &self,
        f: impl Fn(usize, usize, usize) -> T + Sync,
    ) -> Vec<T> {
        let (nx, ny) = (self.nx, self.ny);
        let total = nx * ny;
        let mut out = vec![T::default(); total];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let parts = (total / PER_THREAD).clamp(1, threads);
        let rows_each = ny.div_ceil(parts);
        std::thread::scope(|scope| {
            for (k, chunk) in out.chunks_mut(rows_each * nx).enumerate() {
                let f = &f;
                let mut run = move || {
                    for (n, slot) in chunk.iter_mut().enumerate() {
                        let idx = k * rows_each * nx + n;
                        *slot = f(idx, idx % nx, idx / nx);
                    }
                };
                if parts <= 1 {
                    run();
                } else {
                    scope.spawn(run);
                }
            }
        });
        out
    }

    /// Like [`each_point`](Self::each_point), [`LANES`] points at a time:
    /// `f` gets the first point's index and how many follow it (the
    /// lanes past that are ignored).
    fn each_block<T: Send + Clone + Default + Copy>(
        &self,
        f: impl Fn(usize, usize) -> [T; LANES] + Sync,
    ) -> Vec<T> {
        let (nx, ny) = (self.nx, self.ny);
        let total = nx * ny;
        let mut out = vec![T::default(); total];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let parts = (total / PER_THREAD).clamp(1, threads);
        let each = total.div_ceil(parts).div_ceil(LANES) * LANES;
        std::thread::scope(|scope| {
            for (k, chunk) in out.chunks_mut(each).enumerate() {
                let f = &f;
                let mut run = move || {
                    for (b, block) in chunk.chunks_mut(LANES).enumerate() {
                        let got = f(k * each + b * LANES, block.len());
                        block.copy_from_slice(&got[..block.len()]);
                    }
                };
                if parts <= 1 {
                    run();
                } else {
                    scope.spawn(run);
                }
            }
        });
        out
    }

    /// The values the equation reads at `count` points from index `idx0`,
    /// lane by lane (spare lanes repeat the last point), with x at each.
    fn fill_lanes(
        &self,
        ud: &Grids,
        vd: &Grids,
        idx0: usize,
        count: usize,
        t: f64,
    ) -> ([f64; LANES], [[f64; LANES]; VALUES]) {
        let mut xs = [0.0; LANES];
        let mut vals = [[0.0; LANES]; VALUES];
        for l in 0..LANES {
            let idx = idx0 + l.min(count - 1);
            let (i, j) = (idx % self.nx, idx / self.nx);
            xs[l] = self.xs[i];
            vals[0][l] = self.ys[j];
            vals[1][l] = t;
            for &(slot, a, b) in &self.want_u {
                vals[slot][l] = ud.at(a, b, i, j);
            }
            for &(slot, a, b) in &self.want_v {
                vals[slot][l] = vd.at(a, b, i, j);
            }
        }
        (xs, vals)
    }

    /// The equation as c₀ + Σ cₖ·(top derivative k) at a block of points:
    /// c₀ (returned) and each cₖ into `out[k]`.
    fn affine_lanes(
        &self,
        xs: &[f64; LANES],
        vals: &mut [[f64; LANES]; VALUES],
        tops: &[usize],
        out: &mut [[f64; LANES]],
    ) -> [f64; LANES] {
        for &k in tops {
            vals[k] = [0.0; LANES];
        }
        let f0 = self.spec.equation.eval_lanes(xs, vals);
        for (q, &k) in tops.iter().enumerate() {
            vals[k] = [1.0; LANES];
            let f1 = self.spec.equation.eval_lanes(xs, vals);
            out[q] = std::array::from_fn(|l| f1[l] - f0[l]);
            vals[k] = [0.0; LANES];
        }
        f0
    }

    /// The rates of change of u (and u_t) at time `t`.
    fn rates(&self, u: &[f64], v: &[f64], t: f64, du: &mut [f64], dv: &mut [f64]) {
        let second = self.spec.order == 2;
        let ud = self.grids(u, t, 0, &self.want_u);
        let vd = if second {
            self.grids(v, t, 1, &self.want_v)
        } else {
            Grids::default()
        };
        let held = self.held();
        let nx = self.nx;
        let w: Vec<f64> = if self.spec.implicit() {
            self.solve_top(&ud, &vd, t)
        } else {
            self.each_block(|idx0, count| {
                let (xs, mut vals) = self.fill_lanes(&ud, &vd, idx0, count, t);
                let w = self.spec.top_lanes(&xs, &mut vals);
                std::array::from_fn(|l| {
                    let idx = idx0 + l;
                    if l >= count || held(idx % nx, idx / nx) {
                        0.0
                    } else if w[l].is_finite() {
                        w[l]
                    } else {
                        f64::NAN
                    }
                })
            })
        };
        for idx in 0..u.len() {
            let held = held(idx % nx, idx / nx);
            if second {
                du[idx] = if held { 0.0 } else { v[idx] };
                dv[idx] = w[idx];
            } else {
                du[idx] = w[idx];
                dv[idx] = 0.0;
            }
        }
    }

    /// The top time derivative over the whole grid, for an equation that
    /// reads its space derivatives too: the equation is c₀ + Σ cₖ Dₖw = 0
    /// at each point, a linear system for w, solved by BiCGSTAB.
    fn solve_top(&self, ud: &Grids, vd: &Grids, t: f64) -> Vec<f64> {
        let (nx, ny) = (self.nx, self.ny);
        let n = nx * ny;
        let held = self.held();
        let tops: Vec<usize> = self.want_w.iter().map(|w| w.0).collect();
        let kk = tops.len();
        let parts: Vec<(f64, [f64; graph_expr::compile::MAX_EXTRA])> =
            self.each_block(|idx0, count| {
                let (xs, mut vals) = self.fill_lanes(ud, vd, idx0, count, t);
                let mut c = [[0.0; LANES]; graph_expr::compile::MAX_EXTRA];
                let c0 = self.affine_lanes(&xs, &mut vals, &tops, &mut c[..kk]);
                std::array::from_fn(|l| {
                    let idx = idx0 + l;
                    let mut one = [0.0; graph_expr::compile::MAX_EXTRA];
                    if l >= count || held(idx % nx, idx / nx) {
                        return (0.0, one);
                    }
                    for k in 0..kk {
                        one[k] = c[k][l];
                    }
                    (c0[l], one)
                })
            });
        let dt = self.spec.order;
        // The equation's left side for a field w, with the edges' own
        // part taken out (it goes to the right side).
        let apply_raw = |w: &[f64]| -> Vec<f64> {
            let d = self.grids(w, t, dt, &self.want_w);
            self.each_point(|idx, i, j| {
                if held(i, j) {
                    return w[idx];
                }
                let c = &parts[idx].1;
                self.want_w
                    .iter()
                    .enumerate()
                    .map(|(k, &(_, a, b))| c[k] * d.at(a, b, i, j))
                    .sum()
            })
        };
        let edges = apply_raw(&vec![0.0; n]);
        let apply = |w: &[f64]| -> Vec<f64> {
            let mut out = apply_raw(w);
            for (o, e) in out.iter_mut().zip(&edges) {
                *o -= e;
            }
            out
        };
        let b: Vec<f64> = (0..n)
            .map(|idx| {
                if held(idx % nx, idx / nx) {
                    0.0
                } else {
                    -parts[idx].0 - edges[idx]
                }
            })
            .collect();
        let terms: Vec<(u8, u8)> = self.want_w.iter().map(|w| (w.1, w.2)).collect();
        let coef: Vec<[f64; graph_expr::compile::MAX_EXTRA]> = parts.iter().map(|p| p.1).collect();
        let precondition = self.line_preconditioner(&terms, &coef);
        let start = {
            let last = self.last_top.lock().unwrap_or_else(|e| e.into_inner());
            if last.len() == n {
                last.clone()
            } else {
                vec![0.0; n]
            }
        };
        match bicgstab(&apply, &b, &precondition, start) {
            Ok(w) => {
                *self.last_top.lock().unwrap_or_else(|e| e.into_inner()) = w.clone();
                w
            }
            Err(()) => {
                let d = if self.spec.order == 2 { "_tt" } else { "_t" };
                *self.solve_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!(
                    "The simulation couldn't work out {}{d} from this equation near t = {}",
                    self.spec.plain,
                    short(t)
                ));
                vec![0.0; n]
            }
        }
    }

    /// One implicit-explicit step of `dt` (ARS(2,2,2)), for a stiff
    /// first-order equation. At the step's start the equation is taken
    /// apart as M w + R u + n(u) = 0, where w is the top time derivative,
    /// M and R are the linear parts reading w and u (each derivative with
    /// its coefficient at each point, frozen for the step) and n is the
    /// rest. M and R go implicitly, n explicitly; G(u) = R u + n(u) is the
    /// equation with w = 0. With Δ the change of u, each stage solves
    /// (M + γ dt R) Δ = right side.
    fn imex(&mut self, dt: f64) {
        match self.imex_change(dt) {
            Some(d) if d.iter().all(|v| v.is_finite()) => {
                for (u, d) in self.u.iter_mut().zip(&d) {
                    *u += d;
                }
            }
            _ => {
                self.solve_error
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_or_insert_with(|| {
                        format!(
                            "The simulation couldn't take an implicit step near t = {}",
                            short(self.t)
                        )
                    });
            }
        }
    }

    /// The change of u over one implicit-explicit step, as [`imex`](Self::imex) takes it.
    fn imex_change(&self, dt: f64) -> Option<Vec<f64>> {
        const E: usize = graph_expr::compile::MAX_EXTRA;
        let t = self.t;
        let (nx, ny) = (self.nx, self.ny);
        let n = nx * ny;
        let gamma = ARS_GAMMA;
        let delta = 1.0 - 1.0 / (2.0 * gamma);
        let tops: Vec<usize> = self.want_w.iter().map(|w| w.0).collect();
        // The operator's terms: every derivative of w or of u read.
        let mut terms: Vec<(u8, u8)> = self
            .want_w
            .iter()
            .chain(&self.want_u)
            .map(|w| (w.1, w.2))
            .collect();
        terms.sort();
        terms.dedup();
        let place = |a: u8, b: u8| terms.iter().position(|t| *t == (a, b)).expect("a term");
        let m_at: Vec<usize> = self.want_w.iter().map(|w| place(w.1, w.2)).collect();
        let r_at: Vec<usize> = self.want_u.iter().map(|w| place(w.1, w.2)).collect();
        let held = self.held();
        // G, and each point's M and R coefficients, at the step's start.
        let ud = self.grids(&self.u, t, 0, &self.want_u);
        let none = Grids::default();
        let nx = self.nx;
        let frozen: Vec<(f64, [f64; E], [f64; E])> = self.each_block(|idx0, count| {
            let (xs, mut vals) = self.fill_lanes(&ud, &none, idx0, count, t);
            let mut mc = [[0.0; LANES]; E];
            let g = self.affine_lanes(&xs, &mut vals, &tops, &mut mc[..tops.len()]);
            let mut rc = [[0.0; LANES]; E];
            for (q, &(k, _, _)) in self.want_u.iter().enumerate() {
                let base = vals[k];
                let d: [f64; LANES] = std::array::from_fn(|l| 1e-4 * (1.0 + base[l].abs()));
                vals[k] = std::array::from_fn(|l| base[l] + d[l]);
                let up = self.spec.equation.eval_lanes(&xs, &vals);
                vals[k] = std::array::from_fn(|l| base[l] - d[l]);
                let down = self.spec.equation.eval_lanes(&xs, &vals);
                vals[k] = base;
                rc[q] = std::array::from_fn(|l| (up[l] - down[l]) / (2.0 * d[l]));
            }
            std::array::from_fn(|l| {
                let idx = idx0 + l;
                let (mut m, mut r) = ([0.0; E], [0.0; E]);
                if l >= count || held(idx % nx, idx / nx) {
                    return (0.0, m, r);
                }
                for q in 0..tops.len() {
                    m[m_at[q]] += mc[q][l];
                }
                for q in 0..self.want_u.len() {
                    if rc[q][l].is_finite() {
                        r[r_at[q]] += rc[q][l];
                    }
                }
                (g[l], m, r)
            })
        });
        let wanted: Wanted = terms.iter().map(|&(a, b)| (0, a, b)).collect();
        let coef: Vec<[f64; E]> = frozen
            .iter()
            .map(|(_, m, r)| {
                let mut c = [0.0; E];
                for k in 0..terms.len() {
                    c[k] = m[k] + gamma * dt * r[k];
                }
                c
            })
            .collect();
        // Σ c_k D_k on a change of u (edges' values 0); held points stay.
        let operator = |c: &[[f64; E]], d: &[f64], keep: bool| -> Vec<f64> {
            let g = self.grids(d, t, ZERO_EDGES, &wanted);
            self.each_point(|idx, i, j| {
                if held(i, j) {
                    return if keep { d[idx] } else { 0.0 };
                }
                terms
                    .iter()
                    .enumerate()
                    .map(|(k, &(a, b))| c[idx][k] * g.at(a, b, i, j))
                    .sum()
            })
        };
        let apply = |d: &[f64]| operator(&coef, d, true);
        let precondition = self.line_preconditioner(&terms, &coef);
        let solve = |rhs: &[f64], start: Vec<f64>| -> Option<Vec<f64>> {
            bicgstab(&apply, rhs, &precondition, start).ok()
        };
        let start = {
            let last = self.last_top.lock().unwrap_or_else(|e| e.into_inner());
            if last.len() == n {
                last.iter().map(|w| w * gamma * dt).collect()
            } else {
                vec![0.0; n]
            }
        };
        let rhs1: Vec<f64> = frozen.iter().map(|f| -gamma * dt * f.0).collect();
        let d1 = solve(&rhs1, start)?;
        let u1: Vec<f64> = self.u.iter().zip(&d1).map(|(u, d)| u + d).collect();
        // G at the first stage.
        let t1 = t + gamma * dt;
        let ud1 = self.grids(&u1, t1, 0, &self.want_u);
        let g1: Vec<f64> = self.each_block(|idx0, count| {
            let (xs, mut vals) = self.fill_lanes(&ud1, &none, idx0, count, t1);
            for &k in &tops {
                vals[k] = [0.0; LANES];
            }
            let g = self.spec.equation.eval_lanes(&xs, &vals);
            std::array::from_fn(|l| {
                let idx = idx0 + l;
                if l >= count || held(idx % nx, idx / nx) {
                    0.0
                } else {
                    g[l]
                }
            })
        });
        let r_only: Vec<[f64; E]> = frozen.iter().map(|f| f.2).collect();
        let rd1 = operator(&r_only, &d1, false);
        let rhs2: Vec<f64> = (0..n)
            .map(|idx| {
                -dt * (delta * frozen[idx].0 + (1.0 - delta) * g1[idx])
                    + dt * (gamma - delta) * rd1[idx]
            })
            .collect();
        let d2 = solve(&rhs2, d1.clone())?;
        *self.last_top.lock().unwrap_or_else(|e| e.into_inner()) =
            d2.iter().map(|d| d / dt).collect();
        Some(d2)
    }

    /// An approximate inverse of a linear operator Σ cₖ Dₖ (each `terms`
    /// entry a derivative a times in x and b in y, `coef` its coefficient
    /// at each point), for the solver. Along y it goes to waves: round a
    /// period (or θ) by the Fourier transform, between two held ends by
    /// the sine transform and between free ends by the cosine one, where
    /// even y derivatives are exactly a number times each wave. Then for
    /// each wave it solves exactly along x, with the coefficients averaged
    /// over y and the ghost points folded in. When nothing varies with y
    /// (θ in polar form, whose coefficients depend only on r) and y has
    /// no odd derivatives, that is the operator's exact inverse.
    fn line_preconditioner(
        &self,
        terms: &[(u8, u8)],
        coef: &[[f64; graph_expr::compile::MAX_EXTRA]],
    ) -> impl Fn(&[f64]) -> Vec<f64> + '_ {
        let (nx, ny) = (self.nx, self.ny);
        let n = nx * ny;
        let held = self.held();
        let two = self.spec.dims == 2;
        let sides = &self.spec.sides;
        // How y goes to waves, and the transform's length.
        #[derive(Clone, Copy, PartialEq)]
        enum Kind {
            Round,
            Odd,
            Even,
        }
        let kind = if !two || matches!(sides[2], Side::Periodic) {
            Kind::Round
        } else if matches!(sides[2], Side::Fixed(_)) && matches!(sides[3], Side::Fixed(_)) {
            Kind::Odd
        } else {
            Kind::Even
        };
        let len = if !two {
            1
        } else if kind == Kind::Round {
            ny
        } else {
            2 * (ny - 1)
        };
        let fft = (two && len.is_power_of_two()).then(|| Fft::new(len));
        // Coefficients averaged over y, ring by ring.
        let kk = terms.len();
        let mut mean = vec![[0.0f64; graph_expr::compile::MAX_EXTRA]; nx];
        for i in 0..nx {
            let mut count = 0usize;
            for j in 0..ny {
                if held(i, j) {
                    continue;
                }
                count += 1;
                for k in 0..kk {
                    mean[i][k] += coef[j * nx + i][k];
                }
            }
            if count > 0 {
                for k in 0..kk {
                    mean[i][k] /= count as f64;
                }
            }
        }
        // A wave's number under an even y derivative b times.
        let [lo, hi] = self.spec.domain[1];
        let k1 = std::f64::consts::TAU / (hi - lo);
        let polar = self.fft.is_some();
        let wave = |b: u8, f: usize, i: usize| -> f64 {
            if b == 0 {
                return 1.0;
            }
            if b % 2 == 1 || !two {
                return 0.0;
            }
            if polar {
                let m = if f <= len / 2 { f } else { len - f };
                if m > self.modes[i] {
                    return 0.0;
                }
                return C::i_pow(b, m as f64 * k1).0;
            }
            stencil(b, std::f64::consts::TAU * f as f64 / len as f64, self.dy).0
        };
        let held_x = |i: usize| {
            (i == 0 && matches!(sides[0], Side::Fixed(_)))
                || (i == nx - 1 && matches!(sides[1], Side::Fixed(_)))
        };
        // The bands along x for wave f.
        let solver = |f: usize| -> Banded {
            let opposite = if polar {
                let m = if f <= len / 2 { f } else { len - f };
                if m % 2 == 0 {
                    1.0
                } else {
                    -1.0
                }
            } else {
                1.0
            };
            let mut bands = vec![[0.0f64; 5]; nx];
            for i in 0..nx {
                if held_x(i) {
                    bands[i][2] = 1.0;
                    continue;
                }
                let mut row = [0.0f64; 5];
                for (k, &(a, b)) in terms.iter().enumerate() {
                    let c = mean[i][k] * wave(b, f, i);
                    if c == 0.0 {
                        continue;
                    }
                    let w = weights(a, self.dx);
                    for m in 0..5 {
                        row[m] += c * w[m];
                    }
                }
                // Ghost points folded onto the points they copy.
                for m in 0..5 {
                    let at = i as isize + m as isize - 2;
                    if (0..nx as isize).contains(&at) || row[m] == 0.0 {
                        if (0..nx as isize).contains(&at) {
                            bands[i][m] += row[m];
                        }
                        continue;
                    }
                    let (copy, sign) = if at < 0 {
                        let k = (-at) as usize;
                        match sides[0] {
                            Side::Fixed(_) => (k, -1.0),
                            Side::Center => (k - 1, opposite),
                            Side::Periodic => continue,
                            _ => (k, 1.0),
                        }
                    } else {
                        let k = at as usize - (nx - 1);
                        match sides[1] {
                            Side::Fixed(_) => (nx - 1 - k, -1.0),
                            Side::Periodic => continue,
                            _ => (nx - 1 - k, 1.0),
                        }
                    };
                    let off = copy as isize - i as isize + 2;
                    if (0..5).contains(&off) {
                        bands[i][off as usize] += sign * row[m];
                    }
                }
            }
            Banded::new(&bands)
        };
        let waves = if two { len } else { 1 };
        let key: Vec<u64> = terms
            .iter()
            .map(|&(a, b)| (a as u64) << 8 | b as u64)
            .chain(
                mean.iter()
                    .flat_map(|m| m[..kk].iter().map(|v| v.to_bits())),
            )
            .collect();
        let solvers = {
            let mut cache = self.solvers.lock().unwrap_or_else(|e| e.into_inner());
            match &*cache {
                Some((k, s)) if *k == key => s.clone(),
                _ => {
                    let built = Arc::new((0..waves).map(solver).collect::<Vec<Banded>>());
                    *cache = Some((key, built.clone()));
                    built
                }
            }
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        move |r: &[f64]| -> Vec<f64> {
            if !two || fft.is_none() {
                let mut out = r.to_vec();
                for j in 0..ny {
                    solvers[0].solve(&mut out[j * nx..(j + 1) * nx]);
                }
                for (idx, o) in out.iter_mut().enumerate() {
                    if held(idx % nx, idx / nx) {
                        *o = r[idx];
                    }
                }
                return out;
            }
            let fft = fft.as_ref().expect("a transform");
            // Each x position's column, extended and transformed: waves
            // by x position.
            let extend = |i: usize| -> (Vec<f64>, Vec<f64>) {
                let mut re = vec![0.0; len];
                match kind {
                    Kind::Round => {
                        for j in 0..ny {
                            re[j] = r[j * nx + i];
                        }
                    }
                    Kind::Even => {
                        for j in 0..ny {
                            re[j] = r[j * nx + i];
                        }
                        for j in 1..ny - 1 {
                            re[len - j] = r[j * nx + i];
                        }
                    }
                    Kind::Odd => {
                        for j in 1..ny - 1 {
                            re[j] = r[j * nx + i];
                            re[len - j] = -r[j * nx + i];
                        }
                    }
                }
                let mut im = vec![0.0; len];
                fft.run(&mut re, &mut im, false);
                (re, im)
            };
            let parallel = |count: usize, work: &(dyn Fn(usize) -> (Vec<f64>, Vec<f64>) + Sync)| {
                let each = count.div_ceil(threads.clamp(1, 16));
                std::thread::scope(|scope| {
                    let parts: Vec<_> = (0..count)
                        .step_by(each)
                        .map(|c0| {
                            scope.spawn(move || {
                                (c0..(c0 + each).min(count)).map(work).collect::<Vec<_>>()
                            })
                        })
                        .collect();
                    parts
                        .into_iter()
                        .flat_map(|p| p.join().expect("a line"))
                        .collect::<Vec<_>>()
                })
            };
            let columns = parallel(nx, &extend);
            // Each wave's line along x, solved.
            let solve_wave = |f: usize| -> (Vec<f64>, Vec<f64>) {
                let mut re: Vec<f64> = (0..nx).map(|i| columns[i].0[f]).collect();
                let mut im: Vec<f64> = (0..nx).map(|i| columns[i].1[f]).collect();
                solvers[f].solve(&mut re);
                solvers[f].solve(&mut im);
                (re, im)
            };
            let lines = parallel(len, &solve_wave);
            // Back to columns, then to points.
            let back = |i: usize| -> (Vec<f64>, Vec<f64>) {
                let mut re: Vec<f64> = (0..len).map(|f| lines[f].0[i]).collect();
                let mut im: Vec<f64> = (0..len).map(|f| lines[f].1[i]).collect();
                fft.run(&mut re, &mut im, true);
                (re, im)
            };
            let out_cols = parallel(nx, &back);
            let mut out = vec![0.0; n];
            for j in 0..ny {
                for i in 0..nx {
                    let idx = j * nx + i;
                    out[idx] = if held(i, j) { r[idx] } else { out_cols[i].0[j] };
                }
            }
            out
        }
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

/// A field with its ghost points, and its y derivatives by how many
/// times (empty when not needed), for working out its derivatives.
#[derive(Default)]
struct Grids {
    p: Vec<f64>,
    along_y: Vec<Vec<f64>>,
    /// The padded grid's width, and the row grid row 0 is in.
    w: usize,
    row0: usize,
    dx: f64,
}

impl Grids {
    /// The derivative `a` times in x and `b` in y at grid point (i, j).
    fn at(&self, a: u8, b: u8, i: usize, j: usize) -> f64 {
        let g = if b == 0 {
            &self.p
        } else {
            &self.along_y[b as usize]
        };
        difference(
            g,
            (self.row0 + j) * self.w + PAD + i,
            1,
            a as usize,
            self.dx,
        )
    }
}

/// A complex number, for the waves a step must keep up with.
#[derive(Clone, Copy, Debug)]
struct C(f64, f64);

impl C {
    fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1)
    }
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn scale(self, k: f64) -> C {
        C(self.0 * k, self.1 * k)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C(
            (self.0 * o.0 + self.1 * o.1) / d,
            (self.1 * o.0 - self.0 * o.1) / d,
        )
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    /// (i k)^b.
    fn i_pow(b: u8, k: f64) -> C {
        let m = k.powi(b as i32);
        match b % 4 {
            0 => C(m, 0.0),
            1 => C(0.0, m),
            2 => C(-m, 0.0),
            _ => C(0.0, -m),
        }
    }
}

/// What the `a`-th central difference does to a wave turning `theta` per
/// grid step `h`.
fn stencil(a: u8, theta: f64, h: f64) -> C {
    let (s1, c1, s2, c2) = (
        theta.sin(),
        theta.cos(),
        (2.0 * theta).sin(),
        (2.0 * theta).cos(),
    );
    match a {
        0 => C(1.0, 0.0),
        1 => C(0.0, s1 / h),
        2 => C(-(2.0 - 2.0 * c1) / (h * h), 0.0),
        3 => C(0.0, (s2 - 2.0 * s1) / h.powi(3)),
        _ => C((2.0 * c2 - 8.0 * c1 + 6.0) / h.powi(4), 0.0),
    }
}

/// The `a`-th central difference of `g` at `c`, neighbours `stride` apart.
fn difference(g: &[f64], c: usize, stride: usize, a: usize, h: f64) -> f64 {
    let at = |k: isize| g[(c as isize + k * stride as isize) as usize];
    match a {
        0 => at(0),
        1 => (at(1) - at(-1)) / (2.0 * h),
        2 => (at(1) - 2.0 * at(0) + at(-1)) / (h * h),
        3 => (at(2) - 2.0 * at(1) + 2.0 * at(-1) - at(-2)) / (2.0 * h.powi(3)),
        _ => (at(2) - 4.0 * at(1) + 6.0 * at(0) - 4.0 * at(-1) + at(-2)) / h.powi(4),
    }
}

/// The weights of the `a`-th central difference on the points two back
/// to two on, `h` apart, as [`difference`] takes it.
fn weights(a: u8, h: f64) -> [f64; 5] {
    match a {
        0 => [0.0, 0.0, 1.0, 0.0, 0.0],
        1 => [0.0, -0.5 / h, 0.0, 0.5 / h, 0.0],
        2 => {
            let k = 1.0 / (h * h);
            [0.0, k, -2.0 * k, k, 0.0]
        }
        3 => {
            let k = 1.0 / h.powi(3);
            [-0.5 * k, k, 0.0, -k, 0.5 * k]
        }
        _ => {
            let k = 1.0 / h.powi(4);
            [k, -4.0 * k, 6.0 * k, -4.0 * k, k]
        }
    }
}

/// A five-band system (offsets -2..=2 on each row, the parts past either
/// end left out), eliminated once so each solve is quick. A row that
/// can't be pivoted on is left as it is.
struct Banded {
    /// Each row's diagonal and the two entries right of it, after
    /// elimination, and the multipliers that cleared the two left of it.
    upper: Vec<[f64; 3]>,
    lower: Vec<[f64; 2]>,
}

impl Banded {
    fn new(bands: &[[f64; 5]]) -> Banded {
        let n = bands.len();
        let mut m: Vec<[f64; 5]> = bands.to_vec();
        let mut lower = vec![[0.0; 2]; n];
        for i in 0..n {
            let p = m[i][2];
            if !(p.abs() > 1e-300 && p.is_finite()) {
                continue;
            }
            for d in 1..=2 {
                let r = i + d;
                if r >= n {
                    break;
                }
                // Row r's entry in column i sits at offset -d.
                let f = m[r][2 - d] / p;
                lower[r][d - 1] = f;
                if f == 0.0 {
                    continue;
                }
                for c in 0..=2 {
                    // Column i + c: row i's offset c, row r's c - d.
                    m[r][2 + c - d] -= f * m[i][2 + c];
                }
            }
        }
        Banded {
            upper: m.iter().map(|r| [r[2], r[3], r[4]]).collect(),
            lower,
        }
    }

    /// Solves for `x` in place.
    fn solve(&self, x: &mut [f64]) {
        let n = x.len();
        let ok = |p: f64| p.abs() > 1e-300 && p.is_finite();
        for r in 0..n {
            if r >= 1 && ok(self.upper[r - 1][0]) {
                x[r] -= self.lower[r][0] * x[r - 1];
            }
            if r >= 2 && ok(self.upper[r - 2][0]) {
                x[r] -= self.lower[r][1] * x[r - 2];
            }
        }
        for i in (0..n).rev() {
            let [p, a, b] = self.upper[i];
            if !ok(p) {
                continue;
            }
            let mut v = x[i];
            if i + 1 < n {
                v -= a * x[i + 1];
            }
            if i + 2 < n {
                v -= b * x[i + 2];
            }
            x[i] = v / p;
        }
    }
}

/// Solves `apply(x) = b` by BiCGSTAB, preconditioned by `scaled` (an
/// easy approximate inverse), from `x`. Fails when it doesn't settle.
fn bicgstab(
    apply: &dyn Fn(&[f64]) -> Vec<f64>,
    b: &[f64],
    scaled: &dyn Fn(&[f64]) -> Vec<f64>,
    mut x: Vec<f64>,
) -> Result<Vec<f64>, ()> {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let norm_b = dot(b, b).sqrt();
    if norm_b == 0.0 {
        return Ok(vec![0.0; b.len()]);
    }
    let tol = 1e-7 * norm_b;
    let ax = apply(&x);
    let mut r: Vec<f64> = b.iter().zip(&ax).map(|(b, a)| b - a).collect();
    if dot(&r, &r).sqrt() < tol {
        return Ok(x);
    }
    let shadow = r.clone();
    let (mut rho, mut alpha, mut omega) = (1.0, 1.0, 1.0);
    let mut v = vec![0.0; b.len()];
    let mut p = vec![0.0; b.len()];
    for _ in 0..MAX_SOLVE {
        let rho_next = dot(&shadow, &r);
        if rho_next == 0.0 || !rho_next.is_finite() {
            break;
        }
        let beta = (rho_next / rho) * (alpha / omega);
        rho = rho_next;
        for k in 0..p.len() {
            p[k] = r[k] + beta * (p[k] - omega * v[k]);
        }
        let y = scaled(&p);
        v = apply(&y);
        alpha = rho / dot(&shadow, &v);
        let s: Vec<f64> = r.iter().zip(&v).map(|(r, v)| r - alpha * v).collect();
        if dot(&s, &s).sqrt() < tol {
            for k in 0..x.len() {
                x[k] += alpha * y[k];
            }
            return Ok(x);
        }
        let z = scaled(&s);
        let tz = apply(&z);
        omega = dot(&tz, &s) / dot(&tz, &tz);
        for k in 0..x.len() {
            x[k] += alpha * y[k] + omega * z[k];
            r[k] = s[k] - omega * tz[k];
        }
        let res = dot(&r, &r).sqrt();
        if !res.is_finite() {
            return Err(());
        }
        if res < tol {
            return Ok(x);
        }
    }
    // Close enough for a picture, if not to the last digit.
    let ax = apply(&x);
    let res = b
        .iter()
        .zip(&ax)
        .map(|(b, a)| (b - a).powi(2))
        .sum::<f64>()
        .sqrt();
    if res < 1e-5 * norm_b {
        Ok(x)
    } else {
        Err(())
    }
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
    dt: usize,
    at: impl Fn(usize) -> (f64, f64, f64),
) -> ([f64; PAD], [f64; PAD]) {
    let n = line.len();
    let mut lo = [0.0; PAD];
    let mut hi = [0.0; PAD];
    let value = |side: &Side, which: usize| -> f64 {
        let (x, y, t) = at(which);
        let v = match side {
            Side::Fixed(p) | Side::Slope(p) => match dt {
                ZERO_EDGES => 0.0,
                0 => p.eval3(x, y, t),
                1 => (p.eval3(x, y, t + 1e-4) - p.eval3(x, y, t - 1e-4)) / 2e-4,
                _ => {
                    (p.eval3(x, y, t + 1e-3) - 2.0 * p.eval3(x, y, t) + p.eval3(x, y, t - 1e-3))
                        / 1e-6
                }
            },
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
    fn kdv_soliton_keeps_its_shape_and_speed() {
        // 2 sech²(x − 4t) solves u_t + 6uu_x + u_xxx = 0; the dispersion
        // makes this stiff, so it goes by implicit-explicit steps.
        let mut s = sim_of(&[
            "u_{t}+6uu_{x}+u_{xxx}=0",
            "u\\left(x,0\\right)=2\\operatorname{sech}^{2}\\left(x\\right)",
            "u\\left(-10,t\\right)=u\\left(10,t\\right)",
        ]);
        s.run_for(1.0);
        let (mut best, mut at) = (f64::MIN, 0.0);
        for k in 0..=2000 {
            let x = -10.0 + 20.0 * k as f64 / 2000.0;
            let u = s.sample(x, 0.0);
            if u > best {
                (best, at) = (u, x);
            }
        }
        assert!((best - 2.0).abs() < 0.05, "peak {best}");
        assert!((at - 4.0).abs() < 0.05, "peak at {at}");
    }

    #[test]
    fn unit_square_heat_decays_at_its_rate() {
        // cos(πx/2) cos(πy/2) decays as e^{-π²t/2} with the edges at 0.
        let mut s = sim_of(&[
            "u_{t}=\\nabla^{2}u",
            "u\\left(x,y,0\\right)=\\cos\\left(\\frac{\\pi x}{2}\\right)\\cos\\left(\\frac{\\pi y}{2}\\right)",
            "u\\left(-1,y,t\\right)=0",
            "u\\left(1,y,t\\right)=0",
            "u\\left(x,-1,t\\right)=0",
            "u\\left(x,1,t\\right)=0",
        ]);
        s.run_for(0.2);
        let exact = (-std::f64::consts::PI.powi(2) / 2.0 * 0.2).exp();
        let mid = s.sample(0.0, 0.0);
        assert!((mid - exact).abs() < 2e-3, "{mid} vs {exact}");
    }

    #[test]
    fn plate_mode_rings_at_its_frequency() {
        // sin x sin y on a plate held at 0 round [0, π]² rings as cos 2t
        // under u_tt = −∇⁴u, stepped exactly by waves.
        let mut s = sim_of(&[
            "u_{tt}=-\\left(u_{xxxx}+2u_{xxyy}+u_{yyyy}\\right)",
            "u\\left(x,y,0\\right)=\\sin\\left(x\\right)\\sin\\left(y\\right)",
            "u\\left(0,y,t\\right)=0",
            "u\\left(\\pi,y,t\\right)=0",
            "u\\left(x,0,t\\right)=0",
            "u\\left(x,\\pi,t\\right)=0",
        ]);
        assert!(s.spectral.is_some());
        s.run_for(1.3);
        let half = std::f64::consts::FRAC_PI_2;
        let exact = (2.0f64 * 1.3).cos();
        let mid = s.sample(half, half);
        assert!((mid - exact).abs() < 1e-6, "{mid} vs {exact}");
    }

    #[test]
    fn forced_damped_motion_matches_its_formula() {
        // A uniform push F sin ωt on u_tt = 0.01u_xx − b u_t + F sin ωt,
        // from rest: u'' + b u' = F sin ωt everywhere.
        let mut s = sim_of(&[
            "u_{tt}=0.01u_{xx}-0.5u_{t}+\\sin\\left(3t\\right)",
            "u\\left(x,0\\right)=0",
        ]);
        assert!(s.spectral.is_some());
        let (b, w, f) = (0.5f64, 3.0f64, 1.0f64);
        let a = -f / (w * w + b * b);
        let bb = b * a / w;
        let c2 = a * w / b;
        let c1 = -bb - c2;
        for t in [0.7, 2.0] {
            s.run_for(t - s.t);
            let exact = c1 + c2 * (-b * t).exp() + a * (w * t).sin() + bb * (w * t).cos();
            let got = s.sample(0.3, 0.0);
            assert!((got - exact).abs() < 2e-4, "t = {t}: {got} vs {exact}");
        }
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
            // Each term from the last: times -(x/2)² / (k (k+1)).
            let mut term = x / 2.0;
            let mut sum = term;
            for k in 1..30 {
                term *= -(x / 2.0).powi(2) / (k * (k + 1)) as f64;
                sum += term;
            }
            sum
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
    fn mixed_space_derivatives_decay_a_wave() {
        // sin(x + y): u_xy = -u and u_xxyy = u, so u_t = u_xy - u_xxyy
        // decays it as e^{-2t}.
        let mut s = sim_of(&[
            "u_{t}=u_{xy}-u_{xxyy}",
            "u\\left(x,y,0\\right)=\\sin\\left(x+y\\right)",
            "u\\left(-\\pi,y,t\\right)=u\\left(\\pi,y,t\\right)",
            "u\\left(x,-\\pi,t\\right)=u\\left(x,\\pi,t\\right)",
        ]);
        s.run_for(0.3);
        let exact = (-0.6f64).exp() * (0.4f64 + 0.3).sin();
        let got = s.sample(0.4, 0.3);
        assert!((got - exact).abs() < 3e-3, "{got} vs {exact}");
    }

    #[test]
    fn sobolev_equation_solves_for_u_t_each_step() {
        // u_t - u_xxt = u_xx: sin x decays at 1/(1+1) = 1/2.
        let mut s = sim_of(&[
            "u_{t}-u_{xxt}=u_{xx}",
            "u\\left(x,0\\right)=\\sin\\left(x\\right)",
            "u\\left(0,t\\right)=0",
            "u\\left(\\pi,t\\right)=0",
        ]);
        s.run_for(1.0);
        let exact = (-0.5f64).exp();
        let got = s.sample(std::f64::consts::FRAC_PI_2, 0.0);
        assert!((got - exact).abs() < 2e-3, "{got} vs {exact}");
        assert!(s.error.is_none());
    }

    #[test]
    fn bbm_wave_travels_without_trouble() {
        // BBM: u_t + u_x + u u_x - u_{xxt} = 0 keeps its total.
        let mut s = sim_of(&[
            "u_{t}+u_{x}+uu_{x}-u_{xxt}=0",
            "u\\left(x,0\\right)=e^{-x^{2}}",
            "u\\left(-10,t\\right)=u\\left(10,t\\right)",
        ]);
        let total = |s: &Sim| s.u.iter().sum::<f64>() * s.dx;
        let before = total(&s);
        s.run_for(2.0);
        assert!(s.error.is_none(), "{:?}", s.error);
        assert!(
            (total(&s) - before).abs() < 1e-6,
            "{} vs {before}",
            total(&s)
        );
        // The bump has moved right.
        assert!(s.sample(1.5, 0.0) > s.sample(-1.5, 0.0));
    }

    #[test]
    fn plane_sobolev_equation() {
        // u_t - ∇²u_t = ∇²u: sin x sin y decays at 2/(1+2).
        let mut s = sim_of(&[
            "u_{t}-u_{xxt}-u_{yyt}=\\nabla^{2}u",
            "u\\left(x,y,0\\right)=\\sin\\left(x\\right)\\sin\\left(y\\right)",
            "u\\left(-\\pi,y,t\\right)=u\\left(\\pi,y,t\\right)",
            "u\\left(x,-\\pi,t\\right)=u\\left(x,\\pi,t\\right)",
        ]);
        s.run_for(0.2);
        let exact = (-0.4f64 / 3.0).exp() * 1f64.sin() * 0.5f64.sin();
        let got = s.sample(1.0, 0.5);
        assert!((got - exact).abs() < 2e-3, "{got} vs {exact}");
    }

    #[test]
    fn damped_string_with_u_xxt() {
        // u_tt = u_xx + 0.2u_xxt on [0, π]: sin x rings at ω = √0.99,
        // dying as e^{-0.1t}.
        let mut s = sim_of(&[
            "u_{tt}=u_{xx}+0.2u_{xxt}",
            "u\\left(x,0\\right)=\\sin\\left(x\\right)",
            "u_{t}\\left(x,0\\right)=0",
            "u\\left(0,t\\right)=0",
            "u\\left(\\pi,t\\right)=0",
        ]);
        s.run_for(2.0);
        let w = 0.99f64.sqrt();
        let exact = (-0.2f64).exp() * ((2.0 * w).cos() + 0.1 / w * (2.0 * w).sin());
        let got = s.sample(std::f64::consts::FRAC_PI_2, 0.0);
        assert!((got - exact).abs() < 3e-3, "{got} vs {exact}");
    }

    #[test]
    fn polar_mixed_derivative_u_r_theta() {
        // u = r² sin θ (= r y): u_rθ = 2r cos θ, so a short step moves u
        // by about t·2r cos θ.
        let mut s = sim_of(&[
            "u_{t}=u_{r\\theta}",
            "u\\left(r,\\theta,0\\right)=r^{2}\\sin\\theta",
            "u_{r}\\left(1,\\theta,t\\right)=2\\sin\\theta",
        ]);
        let before = s.sample(0.5, 0.0);
        s.run_for(0.01);
        let moved = s.sample(0.5, 0.0) - before;
        assert!((moved - 0.01).abs() < 1e-3, "{moved}");
    }

    /// The GPU's steps agree with the CPU's on the same fine grid, edges
    /// and all. Runs only with GRAPHCALC_SIM_GPU=1 and an adapter.
    #[test]
    fn gpu_steps_match_the_cpu() {
        if !crate::pdegpu::available() {
            eprintln!("no GPU here (set GRAPHCALC_SIM_GPU=1 to use one)");
            return;
        }
        for latex in [
            &[
                "u_{tt}=u_{xx}+u_{yy}-0.1u_{t}",
                "u(x,y,0)=e^{-4((x-1)^2+y^2)}",
                "u(-5,y,t)=0.2\\sin(3t)",
                "u_{y}(x,5,t)=0",
            ][..],
            &[
                "u_{t}=-u_{x}-0.5u_{y}+0.02u_{xy}+0.05u_{xx}",
                "u(x,y,0)=e^{-(x^2+y^2)}",
            ][..],
        ] {
            let gpu = sim_of(latex);
            assert!(gpu.gpu.is_some(), "{latex:?} goes to the GPU");
            let mut cpu = Sim::build(gpu.spec.clone(), GPU_FINER);
            let mut gpu = gpu;
            assert_eq!((cpu.nx, cpu.ny), (gpu.nx, gpu.ny));
            cpu.run_for(1.0);
            gpu.run_for(1.0);
            let scale = cpu.u.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let most = cpu
                .u
                .iter()
                .zip(&gpu.u)
                .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
            assert!(
                most < 2e-3 * scale.max(1e-3),
                "{latex:?}: off by {most} of {scale}"
            );
        }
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
                "plate",
                &[
                    "u_{tt}=-D\\left(u_{xxxx}+2u_{xxyy}+u_{yyyy}\\right)-bu_t+F\\sin \\left(\\omega t\\right)e^{-\\frac{x^2+y^2}{0.01}}",
                    "D=1",
                    "b=0.1",
                    "F=10",
                    "\\omega=5",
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
                "bbm",
                &[
                    "u_{t}+u_{x}+uu_{x}-u_{xxt}=0",
                    "u\\left(x,0\\right)=e^{-x^{2}}",
                    "u\\left(-10,t\\right)=u\\left(10,t\\right)",
                ],
            ),
            (
                "plane sobolev",
                &[
                    "u_{t}-u_{xxt}-u_{yyt}=\\nabla^{2}u",
                    "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
                ],
            ),
            (
                "plane u_xxyy",
                &["u_{t}=-u_{xxyy}", "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}"],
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
                "{name} ({}x{}{}): {:.0} ms per simulated second, max |u| {:.3}, error {:?}",
                s.nx,
                s.ny,
                if s.gpu.is_some() {
                    " on the GPU"
                } else if s.spectral.is_some() {
                    " by waves"
                } else {
                    ""
                },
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
