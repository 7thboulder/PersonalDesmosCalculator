//! Vector fields in the plane: arrows on a lattice, flow lines (curves
//! that follow the field, traced both ways from a point), flow lines
//! spread evenly over the view, and particles that drift along them.
//!
//! Flow lines are traced in screen space with steps of a few pixels along
//! the unit direction of the field (midpoint rule), so they look the same
//! at any zoom and through places where the field is very strong or weak.

use crate::grid::{grid_spacing, line_indices};
use crate::ode::FIELD_SPACING_LOGICAL;
use crate::Viewport;

/// How a vector field row is drawn, from its row menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VectorStyle {
    pub arrows: bool,
    /// Flow lines through the row's points (and spread over the view when
    /// `streamlines` is on).
    pub flow: bool,
    /// Arrow lengths in proportion to the field's strength, rather than
    /// all the same.
    pub true_length: bool,
    /// Arrows and flow lines colored from blue (weak) to red (strong).
    pub magnitude: bool,
    /// Arrows per unit of screen, 1 for the usual spacing.
    pub density: f64,
    /// Flow lines spread evenly over the view.
    pub streamlines: bool,
    /// Dots drifting along the flow lines, animated.
    pub particles: bool,
}

impl Default for VectorStyle {
    fn default() -> Self {
        VectorStyle {
            arrows: true,
            flow: true,
            true_length: false,
            magnitude: false,
            density: 1.0,
            streamlines: false,
            particles: false,
        }
    }
}

/// One arrow: its shaft and the two strokes of its head, in world
/// coordinates, and the field's strength there as a share of the
/// strongest arrow in view (0 to 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Arrow {
    pub strokes: [[[f64; 2]; 2]; 3],
    pub strength: f64,
}

type Field<'a> = &'a (dyn Fn(f64, f64) -> (f64, f64) + Sync);

/// The lattice spacing in world units for a density.
fn spacing(vp: &Viewport, scale: f64, density: f64) -> f64 {
    let logical = FIELD_SPACING_LOGICAL * scale.max(0.5) / density.clamp(0.25, 4.0);
    grid_spacing(vp.units_per_px, logical).major
}

/// The arrows of the field over the view, on a lattice that lines up with
/// the grid.
pub fn arrows(f: Field, vp: &Viewport, scale: f64, style: &VectorStyle) -> Vec<Arrow> {
    let step = spacing(vp, scale, style.density);
    let (x0, x1) = vp.x_range();
    let (y0, y1) = vp.y_range();
    let ypx = vp.y_units_per_px();
    // Arrow sizes are worked out on screen, so a stretched y axis still
    // shows arrows the way they point.
    let step_px = step / vp.units_per_px;
    let mut samples = Vec::new();
    for i in line_indices(x0, x1, step) {
        for j in line_indices(y0, y1, step) {
            let (x, y) = (i as f64 * step, j as f64 * step);
            let (u, v) = f(x, y);
            let (su, sv) = (u / vp.units_per_px, v / ypx);
            let n = su.hypot(sv);
            if n.is_finite() && n > 0.0 {
                samples.push((x, y, su / n, sv / n, u.hypot(v)));
            }
        }
    }
    let strongest = samples
        .iter()
        .map(|s| s.4)
        .filter(|m| m.is_finite())
        .fold(0.0, f64::max);
    samples
        .into_iter()
        .map(|(x, y, du, dv, m)| {
            let share = if strongest > 0.0 { m / strongest } else { 0.0 };
            let len_px = if style.true_length {
                step_px * 0.9 * share
            } else {
                step_px * 0.6
            };
            // Half the arrow either side of its lattice point.
            let half = len_px / 2.0;
            let (hx, hy) = (du * half * vp.units_per_px, dv * half * ypx);
            let tail = [x - hx, y - hy];
            let tip = [x + hx, y + hy];
            let head_px = (len_px * 0.3).min(step_px * 0.18);
            let back = |side: f64| {
                // 0.87 back along the arrow and 0.5 across.
                let bx = -du * 0.87 - side * dv * 0.5;
                let by = -dv * 0.87 + side * du * 0.5;
                [
                    tip[0] + bx * head_px * vp.units_per_px,
                    tip[1] + by * head_px * ypx,
                ]
            };
            Arrow {
                strokes: [[tail, tip], [tip, back(1.0)], [tip, back(-1.0)]],
                strength: share,
            }
        })
        .collect()
}

/// Pixels per step when tracing a flow line.
const STEP_PX: f64 = 2.5;
/// Most steps each way.
const MAX_STEPS: usize = 2500;

/// Traces the flow line through `start` both ways, in world coordinates,
/// from its far end against the flow to its far end along it. It stops
/// where the field vanishes or is undefined, a little past the view's
/// edge, or when it closes up on itself.
pub fn flow_line(f: Field, start: [f64; 2], vp: &Viewport) -> Vec<[f64; 2]> {
    let mut back = trace(f, start, vp, -1.0, &mut |_| true);
    back.reverse();
    let ahead = trace(f, start, vp, 1.0, &mut |_| true);
    if ahead.len() > 1 && closes(&ahead, start, vp) {
        // A closed orbit: one way round is the whole of it.
        return ahead;
    }
    back.pop();
    back.extend(ahead);
    back
}

/// Whether a traced line came back to where it started.
fn closes(line: &[[f64; 2]], start: [f64; 2], vp: &Viewport) -> bool {
    let last = line[line.len() - 1];
    let s = vp.to_screen(start[0], start[1]);
    let l = vp.to_screen(last[0], last[1]);
    line.len() > 20 && (s[0] - l[0]).hypot(s[1] - l[1]) <= STEP_PX * 1.5
}

/// One way along the flow (`dir` 1) or against it (−1), until `keep`
/// says no to a point.
fn trace(
    f: Field,
    start: [f64; 2],
    vp: &Viewport,
    dir: f64,
    keep: &mut dyn FnMut([f64; 2]) -> bool,
) -> Vec<[f64; 2]> {
    let ypx = vp.y_units_per_px();
    let margin = 40.0;
    let inside = |p: [f64; 2]| {
        let s = vp.to_screen(p[0], p[1]);
        s[0] > -margin
            && s[1] > -margin
            && s[0] < vp.width_px + margin
            && s[1] < vp.height_px + margin
    };
    // The unit direction on screen, as a world step of STEP_PX pixels.
    let step = |p: [f64; 2]| -> Option<[f64; 2]> {
        let (u, v) = f(p[0], p[1]);
        let (su, sv) = (u / vp.units_per_px, v / ypx);
        let n = su.hypot(sv);
        (n.is_finite() && n > 1e-300).then(|| {
            [
                dir * su / n * STEP_PX * vp.units_per_px,
                dir * sv / n * STEP_PX * ypx,
            ]
        })
    };
    let mut line = vec![start];
    let mut p = start;
    for i in 0..MAX_STEPS {
        let Some(k1) = step(p) else { break };
        let mid = [p[0] + k1[0] / 2.0, p[1] + k1[1] / 2.0];
        let Some(k2) = step(mid) else { break };
        // A field that turns right round within a step (a sink) stops it.
        if k1[0] * k2[0] + k1[1] * k2[1] < 0.0 {
            break;
        }
        p = [p[0] + k2[0], p[1] + k2[1]];
        if !inside(p) || !keep(p) {
            break;
        }
        line.push(p);
        if i > 20 && closes(&line, start, vp) {
            line.push(start);
            break;
        }
    }
    line
}

/// Flow lines spread over the view: started from a coarse lattice, each
/// traced until it runs close to one already drawn, so they neither bunch
/// up nor leave big gaps.
pub fn streamlines(f: Field, vp: &Viewport, scale: f64, density: f64) -> Vec<Vec<[f64; 2]>> {
    // Lines keep about two arrow spacings apart on screen.
    let gap_px = (FIELD_SPACING_LOGICAL * scale.max(0.5) * 1.6 / density.clamp(0.25, 4.0)).max(8.0);
    let cell = gap_px / 2.0;
    let cols = (vp.width_px / cell).ceil() as usize + 1;
    let rows = (vp.height_px / cell).ceil() as usize + 1;
    // Which line, if any, has passed through each cell.
    let mut owner: Vec<usize> = vec![usize::MAX; cols * rows];
    let cell_of = |p: [f64; 2]| -> Option<usize> {
        let s = vp.to_screen(p[0], p[1]);
        let (c, r) = ((s[0] / cell).floor(), (s[1] / cell).floor());
        (c >= 0.0 && r >= 0.0 && (c as usize) < cols && (r as usize) < rows)
            .then(|| r as usize * cols + c as usize)
    };
    let mut lines = Vec::new();
    let seeds_x = (vp.width_px / gap_px).ceil() as usize;
    let seeds_y = (vp.height_px / gap_px).ceil() as usize;
    for j in 0..seeds_y {
        for i in 0..seeds_x {
            let s = vp.to_world((i as f64 + 0.5) * gap_px, (j as f64 + 0.5) * gap_px);
            if cell_of(s).is_none_or(|c| owner[c] != usize::MAX) {
                continue;
            }
            let id = lines.len();
            // A line may cross its own cells, but stops at another's (or
            // at its own from more than a few cells back, near a sink).
            let stop = |p: [f64; 2], owner: &mut Vec<usize>| match cell_of(p) {
                None => true,
                Some(c) if owner[c] == usize::MAX || owner[c] == id => {
                    owner[c] = id;
                    true
                }
                Some(_) => false,
            };
            let mut back = trace(f, s, vp, -1.0, &mut |p| stop(p, &mut owner));
            let ahead = trace(f, s, vp, 1.0, &mut |p| stop(p, &mut owner));
            if let Some(c) = cell_of(s) {
                owner[c] = id;
            }
            back.reverse();
            back.pop();
            back.extend(ahead);
            if back.len() >= 4 {
                lines.push(back);
            } else {
                lines.push(Vec::new());
            }
        }
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// Where the particles on `line` are at `time` seconds: one every
/// `gap_px` pixels along it, moving at `speed_px` pixels a second, as
/// short dashes (a start and an end each).
pub fn particles(
    line: &[[f64; 2]],
    vp: &Viewport,
    time: f64,
    gap_px: f64,
    speed_px: f64,
) -> Vec<[[f64; 2]; 2]> {
    if line.len() < 2 {
        return Vec::new();
    }
    let screen: Vec<[f64; 2]> = line.iter().map(|p| vp.to_screen(p[0], p[1])).collect();
    let mut along = vec![0.0];
    for w in screen.windows(2) {
        let d = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        along.push(along[along.len() - 1] + d);
    }
    let total = along[along.len() - 1];
    let at = |s: f64| -> [f64; 2] {
        let k = along.partition_point(|&a| a < s).clamp(1, along.len() - 1);
        let (a0, a1) = (along[k - 1], along[k]);
        let t = if a1 > a0 { (s - a0) / (a1 - a0) } else { 0.0 };
        let (p, q) = (line[k - 1], line[k]);
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
    };
    let dash = 4.0;
    let offset = (time * speed_px).rem_euclid(gap_px);
    let mut out = Vec::new();
    let mut s = offset;
    while s + dash <= total {
        out.push([at(s), at(s + dash)]);
        s += gap_px;
    }
    out
}

/// The color for a strength from 0 (weak, blue) to 1 (strong, red),
/// through green and yellow.
pub fn strength_color(t: f64, alpha: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0) as f32;
    // Four stops: blue, teal, yellow, red.
    const STOPS: [[f32; 3]; 4] = [
        [0.18, 0.35, 0.85],
        [0.15, 0.65, 0.55],
        [0.93, 0.75, 0.15],
        [0.85, 0.2, 0.15],
    ];
    let x = t * 3.0;
    let i = (x.floor() as usize).min(2);
    let f = x - i as f32;
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    [
        a[0] + (b[0] - a[0]) * f,
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
        alpha,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> Viewport {
        Viewport::new(600.0, 600.0)
    }

    #[test]
    fn rotation_flow_line_closes_into_a_circle() {
        let f = |x: f64, y: f64| (-y, x);
        let line = flow_line(&f, [2.0, 0.0], &view());
        assert!(line.len() > 50);
        for p in &line {
            assert!((p[0].hypot(p[1]) - 2.0).abs() < 0.02, "{p:?}");
        }
        let last = line[line.len() - 1];
        assert!((last[0] - 2.0).abs() < 1e-9 && last[1].abs() < 1e-9);
    }

    #[test]
    fn flow_lines_go_both_ways() {
        let f = |_: f64, _: f64| (1.0, 0.0);
        let line = flow_line(&f, [0.0, 1.0], &view());
        let (lo, hi) = view().x_range();
        assert!(line[0][0] < lo && line[line.len() - 1][0] > hi);
        assert!(line.iter().all(|p| (p[1] - 1.0).abs() < 1e-12));
    }

    #[test]
    fn arrows_point_along_the_field() {
        let f = |x: f64, y: f64| (x, y);
        let style = VectorStyle {
            true_length: true,
            ..Default::default()
        };
        let a = arrows(&f, &view(), 1.0, &style);
        assert!(!a.is_empty());
        for arrow in &a {
            let [tail, tip] = arrow.strokes[0];
            let mid = [(tail[0] + tip[0]) / 2.0, (tail[1] + tip[1]) / 2.0];
            let d = [tip[0] - tail[0], tip[1] - tail[1]];
            // Outward: the shaft points away from the origin.
            assert!(d[0] * mid[0] + d[1] * mid[1] >= -1e-12);
            assert!((0.0..=1.0).contains(&arrow.strength));
        }
        assert!(a.iter().any(|a| a.strength == 1.0));
    }

    #[test]
    fn streamlines_cover_the_view_without_piling_up() {
        let f = |x: f64, y: f64| (-y, x);
        let lines = streamlines(&f, &view(), 1.0, 1.0);
        assert!(lines.len() > 5, "{}", lines.len());
        assert!(lines.len() < 200, "{}", lines.len());
    }

    #[test]
    fn particles_move_along_with_time() {
        let line: Vec<[f64; 2]> = (0..100).map(|i| [i as f64 * 0.1 - 5.0, 0.0]).collect();
        let a = particles(&line, &view(), 0.0, 40.0, 30.0);
        let b = particles(&line, &view(), 0.5, 40.0, 30.0);
        assert!(!a.is_empty());
        assert!(b[0][0][0] > a[0][0][0]);
    }
}

/// A field in space, giving (P, Q, R) at (x, y, z).
pub type Field3<'a> = &'a (dyn Fn(f64, f64, f64) -> [f64; 3] + Sync);

/// One arrow in space, in graph units: its shaft from `tail` to `head`,
/// four short strokes back from the head, and the field's strength as a
/// share of the strongest arrow (0 to 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Arrow3 {
    pub tail: [f64; 3],
    pub head: [f64; 3],
    pub wings: [[f64; 3]; 4],
    pub strength: f64,
}

/// Lattice points across the box per side for a density.
fn lattice_3d(density: f64) -> usize {
    (6.0 * density.clamp(0.25, 3.0)).round().max(2.0) as usize
}

/// The field at a box point, in box units per box unit.
fn box_dir(f: Field3, view: &crate::three::View3, b: [f64; 3]) -> Option<[f64; 3]> {
    let p = [0, 1, 2].map(|k| view.center[k] + b[k] * view.half[k]);
    let v = f(p[0], p[1], p[2]);
    let d = [0, 1, 2].map(|k| v[k] / view.half[k]);
    d.iter().all(|c| c.is_finite()).then_some(d)
}

fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The arrows of a field in space on a lattice through the box.
pub fn arrows_3d(f: Field3, view: &crate::three::View3, style: &VectorStyle) -> Vec<Arrow3> {
    let n = lattice_3d(style.density);
    let spacing = 2.0 / n as f64;
    let mut found = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let b = [i, j, k].map(|q| -1.0 + spacing * (q as f64 + 0.5));
                if let Some(d) = box_dir(f, view, b) {
                    found.push((b, d, norm3(d)));
                }
            }
        }
    }
    let strongest = found.iter().map(|(_, _, m)| *m).fold(0.0, f64::max);
    let to_world = |b: [f64; 3]| [0, 1, 2].map(|q| view.center[q] + b[q] * view.half[q]);
    found
        .into_iter()
        .filter(|(_, _, m)| *m > 0.0)
        .map(|(b, d, m)| {
            let share = if strongest > 0.0 { m / strongest } else { 0.0 };
            let len = 0.8
                * spacing
                * if style.true_length {
                    share.max(0.08)
                } else {
                    1.0
                };
            let u = d.map(|c| c / m);
            let tail = [0, 1, 2].map(|q| b[q] - u[q] * len / 2.0);
            let head = [0, 1, 2].map(|q| b[q] + u[q] * len / 2.0);
            // Two directions across the shaft for the head's strokes.
            let pick = if u[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let mut p1 = [
                u[1] * pick[2] - u[2] * pick[1],
                u[2] * pick[0] - u[0] * pick[2],
                u[0] * pick[1] - u[1] * pick[0],
            ];
            let l1 = norm3(p1);
            p1 = p1.map(|c| c / l1);
            let p2 = [
                u[1] * p1[2] - u[2] * p1[1],
                u[2] * p1[0] - u[0] * p1[2],
                u[0] * p1[1] - u[1] * p1[0],
            ];
            let head_len = len * 0.3;
            let wing = |s: f64, p: [f64; 3]| {
                to_world([0, 1, 2].map(|q| head[q] - u[q] * head_len + s * p[q] * head_len * 0.5))
            };
            Arrow3 {
                tail: to_world(tail),
                head: to_world(head),
                wings: [wing(1.0, p1), wing(-1.0, p1), wing(1.0, p2), wing(-1.0, p2)],
                strength: share,
            }
        })
        .collect()
}

/// Flow lines of a field in space from a lattice of starts, each traced
/// both ways (midpoint rule along the unit direction, in box units) until
/// it leaves the box, stalls or closes.
pub fn streamlines_3d(f: Field3, view: &crate::three::View3, density: f64) -> Vec<Vec<[f64; 3]>> {
    let n = (3.0 * density.clamp(0.25, 3.0)).round().max(2.0) as usize;
    let step = 0.02;
    let inside = |b: [f64; 3]| b.iter().all(|v| v.abs() <= 1.0);
    let unit = |b: [f64; 3]| {
        let d = box_dir(f, view, b)?;
        let m = norm3(d);
        (m > 1e-12).then(|| d.map(|c| c / m))
    };
    let trace = |start: [f64; 3], sign: f64| {
        let mut line = vec![start];
        let mut b = start;
        for _ in 0..400 {
            let Some(u) = unit(b) else { break };
            let mid = [0, 1, 2].map(|q| b[q] + sign * u[q] * step / 2.0);
            let Some(u2) = unit(mid) else { break };
            let next = [0, 1, 2].map(|q| b[q] + sign * u2[q] * step);
            if !inside(next) {
                break;
            }
            b = next;
            line.push(b);
            if line.len() > 20 && norm3([0, 1, 2].map(|q| b[q] - start[q])) < step * 0.8 {
                break; // Back where it started.
            }
        }
        line
    };
    let mut lines = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let s = [i, j, k].map(|q| -1.0 + 2.0 * (q as f64 + 0.5) / n as f64);
                let mut back = trace(s, -1.0);
                back.reverse();
                back.pop();
                back.extend(trace(s, 1.0));
                if back.len() > 2 {
                    lines.push(
                        back.into_iter()
                            .map(|b| [0, 1, 2].map(|q| view.center[q] + b[q] * view.half[q]))
                            .collect(),
                    );
                }
            }
        }
    }
    lines
}
