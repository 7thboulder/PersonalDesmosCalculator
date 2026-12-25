//! Mouse interaction with a 3D graph, kept free of window code so it is
//! tested on every platform: what a click lands on (a point, a curve or a
//! surface), the trace label that shows its coordinates, and dragging
//! points whose coordinates are sliders. Positions are physical pixels
//! within the graph area; 3D positions are in box coordinates (-1 to 1)
//! unless they say graph units.
// Only the calculator window drives this outside tests.
#![cfg_attr(not(gui), allow(dead_code))]

use crate::engine::Engine;
use graph_core::poi::coordinate_text;
use graph_core::three::Mesh;
use graph_core::View3;

/// How close, in logical pixels, a click has to be to a curve.
const GRAB_PX: f64 = 10.0;
/// Points are a little easier to grab, as in 2D.
const POINT_GRAB_PX: f64 = 14.0;
/// Samples along a curve when looking for the nearest place to a click.
const CURVE_SAMPLES: usize = 1200;
/// How far behind a surface (in box units of depth) a point or curve may
/// be and still count as seen.
const DEPTH_SLACK: f64 = 0.02;

/// What was clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// `engine.surfaces[i]`.
    Surface(usize),
    /// `engine.curves3[i]` at parameter `t`.
    Curve(usize, f64),
    /// `engine.points3[i]`, its `k`th point.
    Point(usize, usize),
}

/// A click that landed on something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub row: u64,
    pub target: Target,
    /// Where, in graph units.
    pub at: [f64; 3],
    pub color: [f32; 4],
}

/// The trace point left showing after a click, until the next click
/// elsewhere or the rows change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trace {
    pub hit: Hit,
    /// The engine's update it was worked out for.
    pub generation: u64,
}

/// Dragging a point made of sliders.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub row: u64,
    /// The slider rows the point's x, y and z set.
    pub sliders: [Option<u64>; 3],
    /// Where the point was picked up, in graph units.
    pub from: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Whether a box point is drawn: inside the box, or in the open world's
/// ball in front of the camera.
fn in_box(view: &View3, b: [f64; 3]) -> bool {
    if view.is_world() {
        view.shows(b) && view.in_front(b)
    } else {
        b.iter().all(|v| v.abs() <= 1.0005)
    }
}

/// Box coordinates to graph units.
fn to_graph(view: &View3, b: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| view.center[i] + b[i] * view.half[i])
}

/// How deep a box point is: its distance along the view from the camera.
fn depth(view: &View3, b: [f64; 3]) -> f64 {
    let (eye, _) = view.ray([view.width_px / 2.0, view.height_px / 2.0]);
    -dot(sub(b, eye), view.toward())
}

/// The nearest place the ray from `eye` along `dir` meets `mesh` inside
/// the box: its distance along the ray (in units of `dir`) and the point.
pub fn ray_mesh(
    view: &View3,
    eye: [f64; 3],
    dir: [f64; 3],
    mesh: &Mesh,
) -> Option<(f64, [f64; 3])> {
    let mut best: Option<(f64, [f64; 3])> = None;
    let corner = |i: u32| mesh.vertices[i as usize].pos.map(f64::from);
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (corner(tri[0]), corner(tri[1]), corner(tri[2]));
        let (e1, e2) = (sub(b, a), sub(c, a));
        let p = cross(dir, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-14 {
            continue;
        }
        let inv = 1.0 / det;
        let s = sub(eye, a);
        let u = dot(s, p) * inv;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(dir, q) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = dot(e2, q) * inv;
        if t <= 0.0 || best.is_some_and(|(bt, _)| bt <= t) {
            continue;
        }
        let at = [0, 1, 2].map(|i| eye[i] + t * dir[i]);
        // The box trims surfaces, so what is outside it isn't there.
        if in_box(view, at) {
            best = Some((t, at));
        }
    }
    best
}

/// The nearest point of the segment `a`-`b` to `p`, as a share of the
/// way from `a`, and its distance.
fn nearest_on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let s = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (a[0] + s * dx, a[1] + s * dy);
    (s, (p[0] - x).hypot(p[1] - y))
}

/// What is under graph-area pixel `px`: the nearest point or curve within
/// reach, unless a surface hides it, or else the surface the click lands
/// on. `scale` is the display's DPI scale.
pub fn pick(engine: &Engine, view: &View3, px: [f64; 2], scale: f64) -> Option<Hit> {
    let mut clipped = *view;
    clipped.set_clip(engine.grid.clip_box);
    let view = &clipped;
    let (eye, dir) = view.ray(px);
    // The nearest surface along the ray.
    let mut surface: Option<(usize, f64, [f64; 3])> = None;
    for (i, (_, mesh)) in engine.surface_meshes().enumerate() {
        if let Some((t, at)) = ray_mesh(view, eye, dir, mesh) {
            if surface.is_none_or(|(_, best, _)| t < best) {
                surface = Some((i, t, at));
            }
        }
    }
    // `dir` isn't of unit length: depth is measured along the view.
    let surface_depth = surface.map(|(_, _, at)| depth(view, at));
    let seen = |b: [f64; 3]| surface_depth.is_none_or(|d| depth(view, b) <= d + DEPTH_SLACK);

    // Points first: they are the easiest to miss.
    let mut best: Option<(f64, Hit)> = None;
    for (i, p) in engine.points3.iter().enumerate() {
        for (k, q) in p.points.iter().enumerate() {
            let b = view.to_box(*q);
            if !in_box(view, b) || !seen(b) {
                continue;
            }
            let at = view.project(b);
            let d = (at[0] - px[0]).hypot(at[1] - px[1]);
            if d <= POINT_GRAB_PX * scale && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((
                    d,
                    Hit {
                        row: p.row,
                        target: Target::Point(i, k),
                        at: *q,
                        color: p.color,
                    },
                ));
            }
        }
    }
    if let Some((_, hit)) = best {
        return Some(hit);
    }
    for (i, c) in engine.curves3.iter().enumerate() {
        let (lo, hi) = c.domain;
        if !(lo.is_finite() && hi.is_finite()) {
            continue;
        }
        let point = |t: f64| [c.x.eval(t), c.y.eval(t), c.z.eval(t)];
        let mut last: Option<(f64, [f64; 2])> = None;
        for k in 0..=CURVE_SAMPLES {
            let t = lo + (hi - lo) * k as f64 / CURVE_SAMPLES as f64;
            let b = view.to_box(point(t));
            if !(b.iter().all(|v| v.is_finite()) && in_box(view, b)) {
                last = None;
                continue;
            }
            let at = view.project(b);
            if let Some((t0, a)) = last {
                let (s, d) = nearest_on_segment(px, a, at);
                if d <= GRAB_PX * scale && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    let t = t0 + (t - t0) * s;
                    let g = point(t);
                    if seen(view.to_box(g)) {
                        best = Some((
                            d,
                            Hit {
                                row: c.row,
                                target: Target::Curve(i, t),
                                at: g,
                                color: c.color,
                            },
                        ));
                    }
                }
            }
            last = Some((t, at));
        }
    }
    if let Some((_, hit)) = best {
        return Some(hit);
    }
    let (i, _, at) = surface?;
    let s = &engine.surfaces[i];
    Some(Hit {
        row: s.row,
        target: Target::Surface(i),
        at: to_graph(view, at),
        color: s.color,
    })
}

/// The draggable point under `px`, as `pick` would find it.
pub fn grab(engine: &Engine, view: &View3, px: [f64; 2], scale: f64) -> Option<Drag> {
    let mut clipped = *view;
    clipped.set_clip(engine.grid.clip_box);
    let view = &clipped;
    let mut best: Option<(f64, Drag)> = None;
    for p in &engine.points3 {
        let (Some(drag), [q]) = (&p.drag, p.points.as_slice()) else {
            continue;
        };
        let b = view.to_box(*q);
        if !in_box(view, b) {
            continue;
        }
        let at = view.project(b);
        let d = (at[0] - px[0]).hypot(at[1] - px[1]);
        if d > POINT_GRAB_PX * scale || best.as_ref().is_some_and(|(bd, _)| *bd <= d) {
            continue;
        }
        let slider = |n: &Option<String>| n.as_ref().and_then(|n| engine.sliders.get(n).copied());
        let sliders = [slider(&drag[0]), slider(&drag[1]), slider(&drag[2])];
        if sliders.iter().all(Option::is_none) {
            continue;
        }
        best = Some((
            d,
            Drag {
                row: p.row,
                sliders,
                from: *q,
            },
        ));
    }
    best.map(|(_, d)| d)
}

/// Where a dragged point goes for the mouse at `px`, in graph units, with
/// each coordinate rounded to about a pixel as Desmos rounds dragged
/// points. A point moves across the plane at its height, or up and down
/// (`vertical`, or when only its z is a slider) along the line through it.
/// None when the camera looks along the way it would move.
pub fn drag_to(view: &View3, drag: &Drag, px: [f64; 2], vertical: bool) -> Option<[f64; 3]> {
    let (eye, dir) = view.ray(px);
    let from = view.to_box(drag.from);
    let only_z = drag.sliders[0].is_none() && drag.sliders[1].is_none();
    let mut b = from;
    if vertical || only_z {
        if drag.sliders[2].is_none() {
            return None;
        }
        // The plane through the point's vertical line, facing the camera.
        let t3 = view.toward();
        let n = [t3[0], t3[1], 0.0];
        let len = (n[0] * n[0] + n[1] * n[1]).sqrt();
        if len < 0.05 {
            return None;
        }
        let n = n.map(|v| v / len);
        let along = dot(dir, n);
        if along.abs() < 1e-9 {
            return None;
        }
        let t = dot(sub(from, eye), n) / along;
        b[2] = (eye[2] + t * dir[2]).clamp(-1.0, 1.0);
    } else {
        // The horizontal plane through the point.
        if dir[2].abs() < 1e-9 {
            return None;
        }
        let t = (from[2] - eye[2]) / dir[2];
        if t <= 0.0 {
            return None;
        }
        b[0] = (eye[0] + t * dir[0]).clamp(-1.0, 1.0);
        b[1] = (eye[1] + t * dir[1]).clamp(-1.0, 1.0);
    }
    let g = to_graph(view, b);
    let units = units_per_px(view);
    let round = |v: f64, u: f64| {
        let places = (-u.log10()).ceil().clamp(0.0, 12.0) as i32;
        let k = 10f64.powi(places);
        (v * k).round() / k
    };
    Some([0, 1, 2].map(|i| round(g[i], units[i])))
}

/// Graph units per pixel along each axis, at the depth of the box's centre.
pub fn units_per_px(view: &View3) -> [f64; 3] {
    let a = view.project([0.0; 3]);
    let b = view.project([1.0, 0.0, 0.0]);
    let c = view.project([0.0, 0.0, 1.0]);
    // A unit of the box across the screen, whichever way it is turned.
    let px = (b[0] - a[0])
        .hypot(b[1] - a[1])
        .max((c[0] - a[0]).hypot(c[1] - a[1]))
        .max(1.0);
    view.half.map(|h| h / px)
}

/// The slider values a drag to `to` sets: the free coordinates only.
pub fn slider_values(drag: &Drag, to: [f64; 3]) -> Vec<(u64, f64)> {
    (0..3)
        .filter_map(|i| drag.sliders[i].map(|row| (row, to[i])))
        .collect()
}

/// The trace label: `(x, y, z)` with as many places as a pixel needs.
pub fn trace_text(view: &View3, at: [f64; 3]) -> String {
    let u = units_per_px(view);
    let c: Vec<String> = (0..3)
        .map(|i| coordinate_text(at[i], u[i]).replace('-', "\u{2212}"))
        .collect();
    format!("({}, {}, {})", c[0], c[1], c[2])
}

/// Keeps a trace point on what it was put on after the rows change: a
/// curve's point at the same t, a point where it now is. Gone when its
/// row no longer draws it.
pub fn follow(engine: &Engine, trace: &mut Option<Trace>) {
    let Some(t) = trace else { return };
    if t.generation == engine.generation {
        return;
    }
    let hit = &mut t.hit;
    let kept = match hit.target {
        Target::Surface(i) => match engine.surfaces.get(i) {
            Some(s) if s.row == hit.row => {
                // On z = f(x, y) it stays over the same x and y.
                if let crate::engine::Shape::Explicit(f) = &s.shape {
                    hit.at[2] = f.eval2(hit.at[0], hit.at[1]);
                }
                hit.at[2].is_finite()
            }
            _ => false,
        },
        Target::Curve(i, p) => match engine.curves3.get(i) {
            Some(c) if c.row == hit.row => {
                hit.at = [c.x.eval(p), c.y.eval(p), c.z.eval(p)];
                hit.at.iter().all(|v| v.is_finite())
            }
            _ => false,
        },
        Target::Point(i, k) => match engine
            .points3
            .get(i)
            .and_then(|p| Some((p.row, *p.points.get(k)?)))
        {
            Some((row, at)) if row == hit.row => {
                hit.at = at;
                true
            }
            _ => false,
        },
    };
    if kept {
        t.generation = engine.generation;
    } else {
        *trace = None;
    }
}

/// Where the trace point shows on screen, while it is inside the box.
pub fn trace_px(view: &View3, trace: &Trace) -> Option<[f64; 2]> {
    let b = view.to_box(trace.hit.at);
    in_box(view, b).then(|| view.project(b))
}

/// A number typed into the wrench menu's range fields, such as `-2\pi`.
pub fn constant(latex: &str) -> Option<f64> {
    if latex.trim().is_empty() {
        return None;
    }
    let row = graph_expr::RowInput {
        id: 1,
        latex: format!("\\left({latex}\\right)"),
        ..Default::default()
    };
    graph_expr::analyze(&[row])
        .first()
        .and_then(graph_expr::RowAnalysis::number)
        .filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn engine(rows: &[&str]) -> Engine {
        let mut e = Engine::default();
        e.mode = graph_expr::Mode::ThreeD;
        let rows: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, l)| json!({"id": i as u64 + 1, "latex": l}))
            .collect();
        e.update(&json!(rows));
        e
    }

    fn draw(e: &mut Engine, view: &View3) {
        let mut text = graph_core::TextAtlas::empty();
        e.with_frame_3d(view, 1.0, &mut text, &[], |_, _, _| ());
    }

    #[test]
    fn range_fields_take_expressions() {
        assert_eq!(constant("-3"), Some(-3.0));
        assert_eq!(constant("2\\pi"), Some(std::f64::consts::TAU));
        assert_eq!(constant(""), None);
        assert_eq!(constant("a"), None);
    }

    #[test]
    fn clicking_a_surface_finds_where() {
        let mut e = engine(&["z=2"]);
        let view = View3::new(800.0, 600.0);
        draw(&mut e, &view);
        let hit = pick(&e, &view, [400.0, 300.0], 1.0).expect("the plane is under the middle");
        assert_eq!((hit.row, hit.target), (1, Target::Surface(0)));
        assert!((hit.at[2] - 2.0).abs() < 1e-6, "{:?}", hit.at);
        // Outside the box there's nothing.
        assert_eq!(pick(&e, &view, [5.0, 5.0], 1.0), None);
        let label = trace_text(&view, hit.at);
        assert!(label.ends_with(", 2)"), "{label}");
    }

    #[test]
    fn points_and_curves_win_over_surfaces_they_sit_on() {
        let mut e = engine(&["z=0", "(1,2,0)", "(t,t,0)"]);
        let view = View3::new(800.0, 600.0);
        draw(&mut e, &view);
        let at = view.project(view.to_box([1.0, 2.0, 0.0]));
        let hit = pick(&e, &view, [at[0] + 5.0, at[1]], 1.0).unwrap();
        assert_eq!((hit.row, hit.target), (2, Target::Point(0, 0)));
        // t runs from 0 to 1, as in Desmos 3D.
        let on = view.project(view.to_box([0.5, 0.5, 0.0]));
        let hit = pick(&e, &view, [on[0], on[1] + 3.0], 1.0).unwrap();
        assert_eq!(hit.row, 3);
        assert!((hit.at[0] - 0.5).abs() < 0.2 && hit.at[0] == hit.at[1]);
    }

    #[test]
    fn a_surface_in_front_hides_a_point_behind_it() {
        // From above, the plane z = 3 hides the point under it.
        let mut e = engine(&["z=3", "(0,0,-2)"]);
        let mut view = View3::new(800.0, 600.0);
        view.pitch = 1.2;
        draw(&mut e, &view);
        let at = view.project(view.to_box([0.0, 0.0, -2.0]));
        let hit = pick(&e, &view, at, 1.0).unwrap();
        assert_eq!(hit.row, 1);
    }

    #[test]
    fn dragging_a_slider_point_moves_its_sliders() {
        let e = engine(&["a=1", "b=2", "c=3", "(a,b,c)"]);
        let view = View3::new(800.0, 600.0);
        let at = view.project(view.to_box([1.0, 2.0, 3.0]));
        let drag = grab(&e, &view, at, 1.0).expect("the point is made of sliders");
        assert_eq!(drag.sliders, [Some(1), Some(2), Some(3)]);
        // Dropped where it was picked up, it stays put.
        let same = drag_to(&view, &drag, at, false).unwrap();
        assert!(
            (0..3).all(|i| (same[i] - [1.0, 2.0, 3.0][i]).abs() < 0.05),
            "{same:?}"
        );
        // Across: z stays; up and down: x and y stay.
        let across = drag_to(&view, &drag, [at[0] + 40.0, at[1]], false).unwrap();
        assert_eq!(across[2], 3.0);
        assert!(across[1] > 2.2, "dragging right moves along y: {across:?}");
        let up = drag_to(&view, &drag, [at[0], at[1] - 40.0], true).unwrap();
        assert_eq!((up[0], up[1]), (1.0, 2.0));
        assert!(up[2] > 3.5, "{up:?}");
        let set = slider_values(&drag, up);
        assert_eq!(set.len(), 3);
        // A point of plain numbers can't be dragged.
        let fixed = engine(&["(1,2,3)"]);
        assert_eq!(grab(&fixed, &view, at, 1.0), None);
        // A flat point (a, b) drags across the floor.
        let flat = engine(&["a=1", "b=2", "(a,b)"]);
        let at = view.project(view.to_box([1.0, 2.0, 0.0]));
        let drag = grab(&flat, &view, at, 1.0).unwrap();
        assert_eq!(drag.sliders, [Some(1), Some(2), None]);
    }
}
