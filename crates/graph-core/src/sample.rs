use crate::Viewport;

/// Deepest bisection of a one-pixel step (1/1024 px), used near steep parts
/// and asymptotes.
const MAX_DEPTH: u32 = 10;
/// Segments steeper than this on screen get bisected.
const MAX_STEP_PX: f64 = 1.0;
/// ...unless their midpoint is this close to the straight line between
/// their ends.
const STRAIGHT_PX: f64 = 0.25;
/// Keeps far-off-screen values from overflowing f32 vertex positions.
const SCREEN_CLAMP_PX: f64 = 1.0e5;
/// A jump bigger than this that survives full refinement is a discontinuity
/// (floor, round, mod, an asymptote), so the line breaks instead of joining.
const JUMP_PX: f64 = 8.0;
/// Points closer than this to the line through their neighbours are dropped.
const SIMPLIFY_PX: f32 = 0.2;

/// Which world variable a curve is a function of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// y = f(x), sampled along screen columns.
    X,
    /// x = f(y), sampled along screen rows.
    Y,
}

/// Samples y = f(x) across the viewport and returns screen-space polylines.
///
/// Starts with one sample per pixel column, bisects wherever the curve moves
/// more than a pixel vertically, and breaks the line at undefined points and
/// at jumps that survive full refinement (for example tan x or floor x), so
/// asymptotes are not joined by false vertical strokes.
pub fn sample_explicit(f: &(dyn Fn(f64) -> f64 + Sync), vp: &Viewport) -> Vec<Vec<[f32; 2]>> {
    sample_curve(f, vp, Axis::X)
}

/// Samples a curve that is a function of x or of y. For `Axis::Y` the same
/// algorithm runs along screen rows instead of columns.
///
/// Expensive curves (an integral, a long sum) are split into strips that
/// are sampled on separate threads and stitched back together.
pub fn sample_curve(
    f: &(dyn Fn(f64) -> f64 + Sync),
    vp: &Viewport,
    axis: Axis,
) -> Vec<Vec<[f32; 2]>> {
    let steps = match axis {
        Axis::X => vp.width_px,
        Axis::Y => vp.height_px,
    };
    let steps = steps.ceil().max(1.0) as usize;
    let strips = strip_count(f, vp, axis, steps);
    let pieces: Vec<Vec<Vec<[f32; 2]>>> = if strips == 1 {
        vec![sample_strip(f, vp, axis, 0, steps)]
    } else {
        let bounds: Vec<usize> = (0..=strips).map(|i| i * steps / strips).collect();
        std::thread::scope(|scope| {
            let jobs: Vec<_> = bounds
                .windows(2)
                .map(|w| {
                    let (from, to) = (w[0], w[1]);
                    scope.spawn(move || sample_strip(f, vp, axis, from, to))
                })
                .collect();
            jobs.into_iter()
                .map(|j| j.join().unwrap_or_default())
                .collect()
        })
    };
    // Each strip's first piece continues the previous strip's last one; an
    // empty first piece means the line broke right at the seam.
    let mut joined: Vec<Vec<[f32; 2]>> = vec![Vec::new()];
    for strip in pieces {
        let mut strip = strip.into_iter();
        if let Some(head) = strip.next() {
            let last = joined.last_mut().expect("never empty");
            let skip = usize::from(!head.is_empty() && last.last() == head.first());
            last.extend_from_slice(&head[skip..]);
        }
        joined.extend(strip);
    }
    joined
        .into_iter()
        .filter(|line| line.len() >= 2)
        .map(|line| simplify(&line, SIMPLIFY_PX))
        .collect()
}

/// How many strips to sample in parallel: one unless a few trial
/// evaluations say the whole curve would take over two milliseconds.
fn strip_count(f: &(dyn Fn(f64) -> f64 + Sync), vp: &Viewport, axis: Axis, steps: usize) -> usize {
    const TRIALS: usize = 8;
    const PARALLEL_ABOVE: std::time::Duration = std::time::Duration::from_millis(2);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    if threads == 1 || steps < 64 {
        return 1;
    }
    let first = vp.to_world(0.5, 0.5);
    // One untimed call so cold caches do not count.
    std::hint::black_box(f(match axis {
        Axis::X => first[0],
        Axis::Y => first[1],
    }));
    let start = std::time::Instant::now();
    for i in 0..TRIALS {
        let px = (i * steps / TRIALS) as f64 + 0.5;
        let t = match axis {
            Axis::X => vp.to_world(px, 0.0)[0],
            Axis::Y => vp.to_world(0.0, px)[1],
        };
        std::hint::black_box(f(t));
    }
    // Refinement roughly doubles the evaluations of a plain column pass.
    let estimate = start.elapsed() * (2 * steps / TRIALS) as u32;
    if estimate < PARALLEL_ABOVE {
        1
    } else {
        threads.min(16)
    }
}

/// Samples screen columns (or rows) `from..=to` into raw, unsimplified
/// pieces. The first piece is joined to whatever came before `from`.
fn sample_strip(
    f: &dyn Fn(f64) -> f64,
    vp: &Viewport,
    axis: Axis,
    from: usize,
    to: usize,
) -> Vec<Vec<[f32; 2]>> {
    let mut s = Sampler {
        f,
        vp,
        axis,
        pieces: vec![Vec::new()],
    };
    let mut prev = s.eval_at_px(from as f64);
    for i in from + 1..=to {
        let next = s.eval_at_px(i as f64);
        s.segment(prev, next, 0);
        prev = next;
    }
    s.pieces
}

struct Sampler<'a> {
    f: &'a dyn Fn(f64) -> f64,
    vp: &'a Viewport,
    axis: Axis,
    /// Polylines so far; the last one is still being extended.
    pieces: Vec<Vec<[f32; 2]>>,
}

/// One evaluation: `t` is the input (x for `Axis::X`), `v` the output, and
/// `sv` the output's screen coordinate.
#[derive(Clone, Copy)]
struct Sample {
    t: f64,
    v: f64,
    /// Screen coordinate of `v`, meaningful only when `v` is finite.
    sv: f64,
}

impl Sample {
    /// Defined, and somewhere on the paper: a log axis has no place for
    /// 0 or below.
    fn ok(&self) -> bool {
        self.v.is_finite() && self.sv.is_finite()
    }
}

impl Sampler<'_> {
    /// Screen extent along the output direction.
    fn value_extent(&self) -> f64 {
        match self.axis {
            Axis::X => self.vp.height_px,
            Axis::Y => self.vp.width_px,
        }
    }

    fn eval_at_px(&self, px: f64) -> Sample {
        let t = match self.axis {
            Axis::X => self.vp.to_world(px, 0.0)[0],
            Axis::Y => self.vp.to_world(0.0, px)[1],
        };
        self.eval(t)
    }

    fn eval(&self, t: f64) -> Sample {
        let v = (self.f)(t);
        let sv = match self.axis {
            Axis::X => self.vp.to_screen(t, v)[1],
            Axis::Y => self.vp.to_screen(v, t)[0],
        };
        Sample { t, v, sv }
    }

    fn screen(&self, s: Sample) -> [f32; 2] {
        let sv = s.sv.clamp(-SCREEN_CLAMP_PX, SCREEN_CLAMP_PX) as f32;
        match self.axis {
            Axis::X => [self.vp.to_screen(s.t, 0.0)[0] as f32, sv],
            Axis::Y => [sv, self.vp.to_screen(0.0, s.t)[1] as f32],
        }
    }

    fn segment(&mut self, a: Sample, b: Sample, depth: u32) {
        if !a.ok() && !b.ok() {
            return;
        }
        let h = self.value_extent();
        let both_ok = a.ok() && b.ok();
        // Off the same edge of the screen: nothing visible to refine.
        let hidden = both_ok && ((a.sv < 0.0 && b.sv < 0.0) || (a.sv > h && b.sv > h));
        if hidden {
            self.extend(a);
            self.extend(b);
            return;
        }
        let steep = both_ok && (b.sv - a.sv).abs() > MAX_STEP_PX;
        if depth < MAX_DEPTH && (steep || a.ok() != b.ok()) {
            let i = match self.axis {
                Axis::X => 0,
                Axis::Y => 1,
            };
            let mid = self.eval(self.vp.midpoint(i, a.t, b.t));
            // A steep stretch that is straight on screen needs no more
            // points: a fast wave was bisected 64 times a column before.
            // A jump never passes, since the midpoint lands on one side.
            if steep && mid.ok() && (mid.sv - (a.sv + b.sv) / 2.0).abs() <= STRAIGHT_PX {
                self.extend(a);
                self.extend(mid);
                self.extend(b);
                return;
            }
            self.segment(a, mid, depth + 1);
            self.segment(mid, b, depth + 1);
            return;
        }
        if !b.ok() {
            // The curve stops being defined here: end the line at `a`.
            self.extend(a);
            self.flush();
            return;
        }
        if !a.ok() {
            self.flush();
            self.extend(b);
            return;
        }
        if (b.sv - a.sv).abs() > JUMP_PX {
            // Still a huge jump after full refinement: a discontinuity.
            self.extend(a);
            self.flush();
            self.extend(b);
            return;
        }
        self.extend(a);
        self.extend(b);
    }

    fn extend(&mut self, s: Sample) {
        let p = self.screen(s);
        let current = self.pieces.last_mut().expect("never empty");
        if current.last() != Some(&p) {
            current.push(p);
        }
    }

    /// Ends the current line; the next point starts a new one. A break
    /// before anything is drawn leaves the first piece empty, which tells
    /// the stitcher not to join this strip to the one before.
    fn flush(&mut self) {
        if self.pieces.len() == 1 || !self.pieces.last().expect("never empty").is_empty() {
            self.pieces.push(Vec::new());
        }
    }
}

/// Starting intervals across a parametric domain, before refinement.
const PARAMETRIC_STEPS: usize = 1024;
/// Deepest bisection of one starting interval.
const PARAMETRIC_DEPTH: u32 = 14;
/// How far, in pixels, a curve may bow away from a straight segment before
/// the segment is split.
const PARAMETRIC_BOW_PX: f64 = 0.25;

/// Samples a parametric curve (x(t), y(t)) for t across `domain` and returns
/// screen-space polylines.
///
/// Splits each interval until its midpoint lies within a quarter pixel of
/// the straight segment, breaks the line where the curve is undefined, and
/// breaks it at jumps that survive full refinement, as the explicit sampler
/// does.
pub fn sample_parametric(
    fx: &dyn Fn(f64) -> f64,
    fy: &dyn Fn(f64) -> f64,
    domain: (f64, f64),
    vp: &Viewport,
) -> Vec<Vec<[f32; 2]>> {
    let mut p = Parametric {
        fx,
        fy,
        vp,
        lines: Vec::new(),
        current: Vec::new(),
    };
    let (t0, t1) = domain;
    if !(t0.is_finite() && t1.is_finite()) {
        return Vec::new();
    }
    let step = (t1 - t0) / PARAMETRIC_STEPS as f64;
    let mut prev = p.eval(t0);
    for i in 1..=PARAMETRIC_STEPS {
        let next = p.eval(t0 + step * i as f64);
        p.segment(prev, next, 0);
        prev = next;
    }
    p.flush();
    p.lines
}

struct Parametric<'a> {
    fx: &'a dyn Fn(f64) -> f64,
    fy: &'a dyn Fn(f64) -> f64,
    vp: &'a Viewport,
    lines: Vec<Vec<[f32; 2]>>,
    current: Vec<[f32; 2]>,
}

/// One evaluation of a parametric curve, in screen pixels.
#[derive(Clone, Copy)]
struct Point {
    t: f64,
    s: [f64; 2],
    ok: bool,
}

impl Parametric<'_> {
    fn eval(&self, t: f64) -> Point {
        let (x, y) = ((self.fx)(t), (self.fy)(t));
        let s = self.vp.to_screen(x, y);
        // Off the paper when a log axis gets 0 or below.
        let ok = x.is_finite() && y.is_finite() && s[0].is_finite() && s[1].is_finite();
        Point {
            t,
            s: if ok { s } else { [0.0; 2] },
            ok,
        }
    }

    /// Whether both ends lie beyond the same edge of the screen, so nothing
    /// between them can be visible unless the curve swings back, which the
    /// starting intervals are fine enough to catch.
    fn hidden(&self, a: Point, b: Point) -> bool {
        let (w, h) = (self.vp.width_px, self.vp.height_px);
        (a.s[0] < 0.0 && b.s[0] < 0.0)
            || (a.s[0] > w && b.s[0] > w)
            || (a.s[1] < 0.0 && b.s[1] < 0.0)
            || (a.s[1] > h && b.s[1] > h)
    }

    fn segment(&mut self, a: Point, b: Point, depth: u32) {
        if !a.ok && !b.ok {
            return;
        }
        if a.ok && b.ok && self.hidden(a, b) {
            self.extend(a);
            self.extend(b);
            return;
        }
        let mid = self.eval((a.t + b.t) / 2.0);
        let len = dist(a.s, b.s);
        let fine = a.ok
            && b.ok
            && mid.ok
            && len < 32.0
            && dist(mid.s, [(a.s[0] + b.s[0]) / 2.0, (a.s[1] + b.s[1]) / 2.0]) < PARAMETRIC_BOW_PX;
        if !fine && depth < PARAMETRIC_DEPTH {
            self.segment(a, mid, depth + 1);
            self.segment(mid, b, depth + 1);
            return;
        }
        if !b.ok {
            self.extend(a);
            self.flush();
            return;
        }
        if !a.ok {
            self.flush();
            self.extend(b);
            return;
        }
        if !fine && len > JUMP_PX {
            // Still a long segment after full refinement: a discontinuity.
            self.extend(a);
            self.flush();
            self.extend(b);
            return;
        }
        self.extend(a);
        self.extend(b);
    }

    fn extend(&mut self, p: Point) {
        let c = |v: f64| v.clamp(-SCREEN_CLAMP_PX, SCREEN_CLAMP_PX) as f32;
        let q = [c(p.s[0]), c(p.s[1])];
        if self.current.last() != Some(&q) {
            self.current.push(q);
        }
    }

    fn flush(&mut self) {
        if self.current.len() >= 2 {
            self.lines.push(simplify(&self.current, SIMPLIFY_PX));
        }
        self.current.clear();
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Ramer-Douglas-Peucker: keeps only the points needed to stay within
/// `tolerance` pixels of the sampled line. Smooth curves sampled once per
/// pixel shrink to a small fraction of their points.
pub(crate) fn simplify(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    // Douglas-Peucker rescans a whole stretch for every point it keeps, so a
    // fast wave with thousands of kept points cost more than sampling it.
    // Runs of at most CHUNK points (sharing their end points) bound that.
    const CHUNK: usize = 256;
    if points.len() <= CHUNK {
        return simplify_run(points, tolerance);
    }
    let mut out = Vec::with_capacity(points.len() / 2);
    let mut start = 0;
    while start + 1 < points.len() {
        let end = (start + CHUNK).min(points.len() - 1);
        let run = simplify_run(&points[start..=end], tolerance);
        let skip = usize::from(!out.is_empty());
        out.extend_from_slice(&run[skip..]);
        start = end;
    }
    out
}

fn simplify_run(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    let n = points.len();
    if n <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((first, last)) = stack.pop() {
        if last <= first + 1 {
            continue;
        }
        let (a, b) = (points[first], points[last]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        let mut worst = (0.0f32, first);
        for (i, p) in points.iter().enumerate().take(last).skip(first + 1) {
            let d = if len <= f32::EPSILON {
                ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt()
            } else {
                ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / len
            };
            if d > worst.0 {
                worst = (d, i);
            }
        }
        if worst.0 > tolerance {
            keep[worst.1] = true;
            stack.push((first, worst.1));
            stack.push((worst.1, last));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

#[cfg(test)]
mod parametric_tests {
    use super::*;

    #[test]
    fn slow_curves_sampled_in_strips_match_fast_ones() {
        let vp = Viewport::new(800.0, 600.0);
        let fast = |x: f64| (x * 0.7).tan().max(-2.0) + (x.abs() - 3.0).sqrt();
        let slow = |x: f64| {
            // Long enough that the sampler splits the curve into strips.
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_micros(20) {}
            fast(x)
        };
        assert!(
            strip_count(&slow, &vp, Axis::X, 800) > 1
                || std::thread::available_parallelism().map_or(1, |n| n.get()) == 1
        );
        assert_eq!(
            sample_curve(&fast, &vp, Axis::X),
            sample_curve(&slow, &vp, Axis::X)
        );
    }

    #[test]
    fn circle_is_one_smooth_closed_line() {
        let vp = Viewport::new(800.0, 600.0);
        let tau = std::f64::consts::TAU;
        let lines = sample_parametric(&|t| 3.0 * t.cos(), &|t| 3.0 * t.sin(), (0.0, tau), &vp);
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        let (first, last) = (line[0], line[line.len() - 1]);
        assert!((first[0] - last[0]).abs() < 0.01 && (first[1] - last[1]).abs() < 0.01);
        // Every vertex sits on the circle's radius in pixels.
        let centre = vp.to_screen(0.0, 0.0);
        let radius = 3.0 / vp.units_per_px;
        for p in line {
            let r = dist([p[0] as f64, p[1] as f64], centre);
            assert!((r - radius).abs() < 0.5, "{r} vs {radius}");
        }
    }

    #[test]
    fn breaks_where_undefined_and_at_jumps() {
        let vp = Viewport::new(800.0, 600.0);
        // (t, sqrt(t)) is undefined for t < 0.
        let lines = sample_parametric(&|t| t, &|t| t.sqrt(), (-5.0, 5.0), &vp);
        assert_eq!(lines.len(), 1);
        // (t, floor(t)) is a staircase of separate steps.
        let lines = sample_parametric(&|t| t, &|t: f64| t.floor(), (-3.0, 3.0), &vp);
        assert_eq!(lines.len(), 6);
    }

    #[test]
    fn a_spiral_runs_unbroken_off_screen() {
        // r = θ for θ up to 12π leaves the view after about a turn and a half.
        let vp = Viewport::new(800.0, 800.0);
        let lines = sample_parametric(
            &|t: f64| t * t.cos(),
            &|t: f64| t * t.sin(),
            (0.0, 12.0 * std::f64::consts::PI),
            &vp,
        );
        assert_eq!(lines.len(), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_is_one_continuous_line() {
        let vp = Viewport::new(1000.0, 600.0);
        let lines = sample_explicit(&f64::sin, &vp);
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert!(line.first().unwrap()[0] <= 0.5);
        assert!(line.last().unwrap()[0] >= 999.5);
        // y = 1 sits 50 px above the centre line at this zoom.
        let top = line.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        assert!((top - 250.0).abs() < 0.5, "top = {top}");
    }

    #[test]
    fn tangent_breaks_at_asymptotes() {
        let vp = Viewport::new(1000.0, 600.0);
        let lines = sample_explicit(&f64::tan, &vp);
        // tan has asymptotes at ±π/2, ±3π/2, ±5π/2 inside [-10, 10]: 7 branches.
        assert_eq!(lines.len(), 7);
    }

    #[test]
    fn x_as_function_of_y_runs_down_the_rows() {
        let vp = Viewport::new(1000.0, 600.0);
        // x = y^2: at y = 2 (row 200), x = 4 (column 700).
        let lines = sample_curve(&|y| y * y, &vp, Axis::Y);
        assert_eq!(lines.len(), 1);
        let w = lines[0]
            .windows(2)
            .find(|w| w[0][1] <= 200.0 && w[1][1] >= 200.0)
            .expect("a segment crossing row 200");
        let t = (200.0 - w[0][1]) / (w[1][1] - w[0][1]);
        let x = w[0][0] + t * (w[1][0] - w[0][0]);
        assert!((x - 700.0).abs() < 0.5, "got {x}");
    }

    #[test]
    fn floor_steps_are_not_joined() {
        let vp = Viewport::new(1000.0, 600.0);
        let lines = sample_explicit(&f64::floor, &vp);
        // Every step on screen is its own flat piece, with no vertical risers.
        assert!(lines.len() >= 13);
        for line in &lines {
            for w in line.windows(2) {
                let on_screen = w.iter().all(|p| (0.0..=600.0).contains(&p[1]));
                assert!(!on_screen || (w[0][1] - w[1][1]).abs() < 1.0, "riser {w:?}");
            }
        }
    }

    #[test]
    fn simplification_keeps_curves_accurate() {
        let vp = Viewport::new(1000.0, 600.0);
        let lines = sample_explicit(&f64::sin, &vp);
        assert!(lines[0].len() < 300, "{} points", lines[0].len());
        for w in lines[0].windows(2) {
            // The midpoint of every kept segment is within tolerance of sin.
            let mx = (w[0][0] + w[1][0]) / 2.0;
            let my = (w[0][1] + w[1][1]) / 2.0;
            let x = vp.to_world(mx as f64, 0.0)[0];
            let exact = vp.to_screen(x, x.sin())[1] as f32;
            assert!((my - exact).abs() < 0.5, "at {mx}: {my} vs {exact}");
        }
    }

    #[test]
    fn sqrt_starts_at_origin() {
        let vp = Viewport::new(1000.0, 600.0);
        let lines = sample_explicit(&f64::sqrt, &vp);
        assert_eq!(lines.len(), 1);
        let start = lines[0][0];
        // Bisection homes in on x = 0 (screen x 500) from the undefined side.
        assert!((start[0] - 500.0).abs() < 0.01, "start = {start:?}");
    }
}
