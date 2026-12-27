//! The rows that draw a scene: surfaces, blocks, ropes, pulleys, springs,
//! beams and charges, then each body's forces as arrows (on the body, or
//! in a separate diagram beside the picture), and the motion once solved.
//!
//! Every row is ordinary graph LaTeX (polygons, segments, vectors, points
//! with labels, parametric curves), so the engine draws them as it draws
//! anything else. Points that are only numbers are the scene's handles:
//! dragging one moves the object it belongs to.

use std::collections::HashMap;
use std::fmt::Write;

use super::model::{rope_leaves, tangent_point};
use super::quantity::number;
pub use super::scene::P;
use super::scene::*;
use super::{Diagram, MotionKind, Solution};

/// One row to add to the graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub latex: String,
    pub color: String,
    /// Fill opacity for polygons.
    pub fill: Option<f64>,
    pub width: Option<f64>,
    pub dashed: bool,
    pub label: Option<String>,
    pub point_size: Option<f64>,
    /// A parametric curve's range of t.
    pub domain: Option<[String; 2]>,
    /// The object (and which part of it) a draggable point moves.
    pub handle: Option<(String, String)>,
    /// A slider row: min, max.
    pub slider: Option<[f64; 2]>,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Each body's forces drawn on it.
    pub forces: bool,
    /// Each body's free body diagram again beside the picture.
    pub separate: bool,
    /// Forces at an angle to the axes split into dashed parts.
    pub components: bool,
    /// The motion, driven by this slider (a name such as t_{phys}).
    pub animate: Option<String>,
    /// Points to drag the objects by.
    pub handles: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            forces: true,
            separate: false,
            components: false,
            animate: None,
            handles: true,
        }
    }
}

pub const GRAY: &str = "#7a7a7a";
pub const DARK: &str = "#000000";
pub const BLOCK: &str = "#2d70b3";
pub const BEAM: &str = "#a0632a";

/// The colour each kind of force is drawn in.
pub fn force_color(k: ForceKind) -> &'static str {
    match k {
        ForceKind::Gravity => "#c74440",
        ForceKind::Normal => "#2d70b3",
        ForceKind::Friction => "#fa7e19",
        ForceKind::Tension => "#388c46",
        ForceKind::Spring => "#6042a6",
        ForceKind::Applied => "#000000",
        ForceKind::Electric => "#b4489c",
        ForceKind::Reaction => "#0f8e8e",
    }
}

/// A number as short LaTeX.
pub fn f(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = (v * 1e4).round() / 1e4;
    let s = format!("{r:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_owned();
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

fn pt(p: P) -> String {
    format!("\\left({},{}\\right)", f(p[0]), f(p[1]))
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn scale(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}

fn len(a: P) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

fn unit(a: P) -> P {
    let l = len(a);
    if l < 1e-12 {
        [1.0, 0.0]
    } else {
        scale(a, 1.0 / l)
    }
}

fn perp(a: P) -> P {
    [-a[1], a[0]]
}

/// A label as the graph shows it: F_gA is F_{gA}, mu as μ.
pub fn label_text(name: &str) -> String {
    let greek = [
        ("alpha", "α"),
        ("beta", "β"),
        ("gamma", "γ"),
        ("delta", "δ"),
        ("theta", "θ"),
        ("phi", "φ"),
        ("psi", "ψ"),
        ("omega", "ω"),
        ("mu", "μ"),
        ("epsilon", "ε"),
        ("tau", "τ"),
    ];
    let (base, sub) = match name.split_once('_') {
        Some((b, s)) => (b, Some(s)),
        None => (name, None),
    };
    let base = greek
        .iter()
        .find(|g| g.0 == base)
        .map_or(base.to_owned(), |g| g.1.to_owned());
    match sub {
        Some(s) if s.chars().count() == 1 => format!("{base}_{s}"),
        Some(s) => format!("{base}_{{{s}}}"),
        None => base,
    }
}

/// A value with its unit for a label: 49 N.
fn with_unit(v: f64, unit: &str) -> String {
    let r = if v.abs() >= 100.0 {
        (v * 10.0).round() / 10.0
    } else {
        (v * 100.0).round() / 100.0
    };
    let s = f(r).replace('-', "−");
    if unit.is_empty() {
        s
    } else {
        format!("{s} {unit}")
    }
}

struct Out {
    rows: Vec<Row>,
}

impl Out {
    fn push(&mut self, r: Row) {
        self.rows.push(r);
    }

    fn polygon(&mut self, pts: &[String], color: &str, fill: f64, width: f64) {
        self.push(Row {
            latex: format!("\\operatorname{{polygon}}\\left({}\\right)", pts.join(",")),
            color: color.into(),
            fill: Some(fill),
            width: Some(width),
            ..Row::default()
        });
    }

    fn segment(&mut self, a: &str, b: &str, color: &str, width: f64, dashed: bool) {
        self.push(Row {
            latex: format!("\\operatorname{{segment}}\\left({a},{b}\\right)"),
            color: color.into(),
            width: Some(width),
            dashed,
            ..Row::default()
        });
    }

    fn arrow(&mut self, a: &str, b: &str, color: &str, width: f64, dashed: bool) {
        self.push(Row {
            latex: format!("\\operatorname{{vector}}\\left({a},{b}\\right)"),
            color: color.into(),
            width: Some(width),
            dashed,
            ..Row::default()
        });
    }

    fn label(&mut self, at: &str, text: &str, color: &str) {
        self.push(Row {
            latex: at.into(),
            color: color.into(),
            label: Some(text.into()),
            point_size: Some(1.0),
            ..Row::default()
        });
    }

    fn handle(
        &mut self,
        at: P,
        id: &str,
        part: &str,
        color: &str,
        label: Option<String>,
        size: f64,
    ) {
        self.push(Row {
            latex: pt(at),
            color: color.into(),
            label,
            point_size: Some(size),
            handle: Some((id.into(), part.into())),
            ..Row::default()
        });
    }

    fn curve(&mut self, x: String, y: String, t: [&str; 2], color: &str, width: f64, dashed: bool) {
        self.push(Row {
            latex: format!("\\left({x},{y}\\right)"),
            color: color.into(),
            width: Some(width),
            dashed,
            domain: Some([t[0].into(), t[1].into()]),
            ..Row::default()
        });
    }
}

/// Where each body is at time `t` (the slider), as LaTeX: a point's
/// offset expression.
struct Mover {
    /// Body id → (x offset, y offset) as LaTeX, or none if it stays.
    offsets: HashMap<String, (String, String)>,
}

impl Mover {
    fn at(&self, id: Option<&str>, p: P) -> String {
        match id.and_then(|i| self.offsets.get(i)) {
            Some((dx, dy)) => format!("\\left({}+{dx},{}+{dy}\\right)", f(p[0]), f(p[1])),
            None => pt(p),
        }
    }

    fn moving(&self, id: &str) -> bool {
        self.offsets.contains_key(id)
    }
}

/// How far a body can go along `dir` before it reaches the end of what it
/// is on (or 3 m when nothing stops it).
fn room(scene: &Scene, b: &Body, dir: P) -> f64 {
    let mut best: f64 = 4.0;
    if let Some(s) = b.on.as_ref().and_then(|on| scene.surface(on)) {
        for end in [s.a, s.b] {
            let along = (end[0] - b.at[0]) * dir[0] + (end[1] - b.at[1]) * dir[1];
            if along > 0.0 {
                best = best.min((along - b.size[0] / 2.0).max(0.0));
            }
        }
    }
    // A hanging body stops at a floor under it or a pulley above it.
    if dir[0].abs() < 1e-6 {
        for s in &scene.surfaces {
            if s.kind == SurfaceKind::Floor
                && dir[1] < 0.0
                && s.a[0].min(s.b[0]) <= b.at[0]
                && b.at[0] <= s.a[0].max(s.b[0])
                && s.a[1] < b.at[1]
            {
                best = best.min((b.at[1] - s.a[1] - b.size[1] / 2.0).max(0.0));
            }
        }
        for p in &scene.pulleys {
            if dir[1] > 0.0
                && (p.at[0] - b.at[0]).abs() < p.r * 2.0 + b.size[0]
                && p.at[1] > b.at[1]
            {
                best = best.min((p.at[1] - b.at[1] - p.r - b.size[1] / 2.0 - 0.1).max(0.0));
            }
        }
    }
    best
}

fn movers(scene: &Scene, sol: Option<&Solution>, t: Option<&str>) -> Mover {
    let mut offsets = HashMap::new();
    let (Some(sol), Some(t)) = (sol, t) else {
        return Mover { offsets };
    };
    // Bodies roped together stop together.
    let mut limit = f64::INFINITY;
    for m in &sol.motions {
        if let (MotionKind::Line { dir, a, .. }, Some(b)) = (&m.kind, scene.body(&m.id)) {
            let d = if *a < 0.0 { scale(*dir, -1.0) } else { *dir };
            limit = limit.min(room(scene, b, d));
        }
    }
    for m in &sol.motions {
        let Some(b) = scene.body(&m.id) else { continue };
        match &m.kind {
            MotionKind::Line { dir, v0, a } => {
                if a.abs() < 1e-12 && v0.abs() < 1e-12 {
                    continue;
                }
                let s = format!("{}{t}+{}{t}^{{2}}", f(*v0), f(a / 2.0));
                let s = format!(
                    "\\max\\left(\\min\\left({s},{}\\right),{}\\right)",
                    f(limit),
                    f(-limit)
                );
                offsets.insert(
                    b.id.clone(),
                    (
                        format!("{}\\cdot {s}", f(dir[0])),
                        format!("{}\\cdot {s}", f(dir[1])),
                    ),
                );
            }
            MotionKind::Free { v0, a } => {
                // Until it lands on a floor below (or 3 s).
                let floor = scene
                    .surfaces
                    .iter()
                    .filter(|s| s.kind == SurfaceKind::Floor && s.a[1] < b.at[1])
                    .map(|s| s.a[1])
                    .fold(f64::NEG_INFINITY, f64::max);
                let drop = if floor.is_finite() {
                    b.at[1] - floor - b.size[1].min(b.size[0]) / 2.0
                } else {
                    20.0
                };
                let mut end = 3.0;
                if a[1] < 0.0 {
                    let (qa, qb, qc) = (a[1] / 2.0, v0[1], drop);
                    let disc = qb * qb - 4.0 * qa * qc;
                    if disc >= 0.0 {
                        end = (-qb - disc.sqrt()) / (2.0 * qa);
                    }
                }
                let tc = format!("\\min\\left({t},{}\\right)", f(end.max(0.0)));
                offsets.insert(
                    b.id.clone(),
                    (
                        format!("{}{tc}+{}{tc}^{{2}}", f(v0[0]), f(a[0] / 2.0)),
                        format!("{}{tc}+{}{tc}^{{2}}", f(v0[1]), f(a[1] / 2.0)),
                    ),
                );
            }
            MotionKind::Circle { center, r, v } => {
                let a0 = (b.at[1] - center[1]).atan2(b.at[0] - center[0]);
                let w = v / r.max(1e-9);
                let ang = format!("\\left({}+{}{t}\\right)", f(a0), f(w));
                offsets.insert(
                    b.id.clone(),
                    (
                        format!("{}+{}\\cos{ang}-{}", f(center[0]), f(*r), f(b.at[0])),
                        format!("{}+{}\\sin{ang}-{}", f(center[1]), f(*r), f(b.at[1])),
                    ),
                );
            }
        }
    }
    Mover { offsets }
}

/// The direction a surface runs along, and its angle on the page.
fn surface_angle(s: &Surface) -> f64 {
    let d = sub(s.b, s.a);
    match s.kind {
        SurfaceKind::Ramp => d[1].atan2(d[0]),
        _ => 0.0,
    }
}

fn ngon(c: &str, r: f64, n: usize) -> Vec<String> {
    let _ = c;
    (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            (r * a.cos(), r * a.sin())
        })
        .map(|(x, y)| format!("{}", pt([x, y])))
        .collect()
}

/// A polygon's corners, each moved with the body.
fn corners(mover: &Mover, id: &str, pts: &[P]) -> Vec<String> {
    pts.iter().map(|p| mover.at(Some(id), *p)).collect()
}

/// Draws the scene and, when solved, the forces with their sizes.
pub fn draw(scene: &Scene, sol: Option<&Solution>, opts: &Options) -> Vec<Row> {
    let mut out = Out { rows: Vec::new() };
    let mover = movers(scene, sol, opts.animate.as_deref());
    if let Some(t) = &opts.animate {
        out.push(Row {
            latex: format!("{t}=0"),
            color: GRAY.into(),
            slider: Some([0.0, 3.0]),
            hidden: true,
            ..Row::default()
        });
    }
    // Where the bodies are, for walls' hatching side.
    let mean_x = if scene.bodies.is_empty() {
        0.0
    } else {
        scene.bodies.iter().map(|b| b.at[0]).sum::<f64>() / scene.bodies.len() as f64
    };

    // Electric fields first, behind everything.
    for fe in &scene.fields {
        let ang = number(&fe.angle).unwrap_or(0.0).to_radians();
        let d = [ang.cos(), ang.sin()];
        let n = perp(d);
        for k in -2..=2 {
            let base = add(fe.at, scale(n, k as f64 * 0.8));
            let a = add(base, scale(d, -1.2));
            let b = add(base, scale(d, 1.2));
            out.arrow(&pt(a), &pt(b), "#b4489c", 1.5, false);
        }
        let mag = number(&fe.magnitude).map_or("E".to_owned(), |v| {
            format!("E = {} N/C", with_unit(v, "").trim())
        });
        out.label(&pt(add(fe.at, scale(n, 2.0 * 0.8 + 0.4))), &mag, "#b4489c");
        if opts.handles {
            out.handle(fe.at, &fe.id, "at", "#b4489c", None, 6.0);
        }
    }

    // Surfaces.
    for s in &scene.surfaces {
        match s.kind {
            SurfaceKind::Floor | SurfaceKind::Ceiling => {
                let off = if s.kind == SurfaceKind::Floor {
                    -0.25
                } else {
                    0.25
                };
                out.polygon(
                    &[
                        pt(s.a),
                        pt(s.b),
                        pt(add(s.b, [0.0, off])),
                        pt(add(s.a, [0.0, off])),
                    ],
                    GRAY,
                    0.25,
                    0.0,
                );
                out.segment(&pt(s.a), &pt(s.b), DARK, 3.0, false);
            }
            SurfaceKind::Wall => {
                let side = if mean_x >= (s.a[0] + s.b[0]) / 2.0 {
                    -0.25
                } else {
                    0.25
                };
                out.polygon(
                    &[
                        pt(s.a),
                        pt(s.b),
                        pt(add(s.b, [side, 0.0])),
                        pt(add(s.a, [side, 0.0])),
                    ],
                    GRAY,
                    0.25,
                    0.0,
                );
                out.segment(&pt(s.a), &pt(s.b), DARK, 3.0, false);
            }
            SurfaceKind::Ramp => {
                let corner = [s.b[0], s.a[1]];
                out.polygon(&[pt(s.a), pt(s.b), pt(corner)], GRAY, 0.3, 2.0);
                // The angle at its foot.
                let th = surface_angle(s);
                let (sx, r) = (if s.b[0] >= s.a[0] { 1.0 } else { -1.0 }, 0.7);
                let a = th.abs().min(std::f64::consts::FRAC_PI_2);
                out.curve(
                    format!("{}+{}\\cos\\left({}t\\right)", f(s.a[0]), f(sx * r), f(a)),
                    format!("{}+{}\\sin\\left({}t\\right)", f(s.a[1]), f(r), f(a)),
                    ["0", "1"],
                    DARK,
                    1.5,
                    false,
                );
                let typed = number(&s.angle);
                let text = match typed {
                    Some(d) => format!("{}°", f(d)),
                    None if s.angle.is_empty() => "θ".into(),
                    None => s.angle.0.clone(),
                };
                let mid = [
                    s.a[0] + sx * (r + 0.35) * (a / 2.0).cos(),
                    s.a[1] + (r + 0.35) * (a / 2.0).sin() - 0.15,
                ];
                out.label(&pt(mid), &text, DARK);
                if opts.handles {
                    out.handle(s.a, &s.id, "a", GRAY, None, 6.0);
                    out.handle(s.b, &s.id, "b", GRAY, None, 6.0);
                }
                continue;
            }
        }
        if opts.handles {
            out.handle(s.a, &s.id, "a", GRAY, None, 6.0);
            out.handle(s.b, &s.id, "b", GRAY, None, 6.0);
        }
    }

    // Anchors.
    for a in &scene.anchors {
        out.polygon(
            &[
                pt(add(a.at, [-0.3, 0.0])),
                pt(add(a.at, [0.3, 0.0])),
                pt(add(a.at, [0.3, 0.15])),
                pt(add(a.at, [-0.3, 0.15])),
            ],
            GRAY,
            0.4,
            1.5,
        );
        if opts.handles {
            out.handle(a.at, &a.id, "at", DARK, None, 7.0);
        }
    }

    // Ropes, behind the bodies.
    for r in &scene.ropes {
        let body_of = |n: &Node| match n {
            Node::Body(id) => Some(id.clone()),
            _ => None,
        };
        for k in 0..r.nodes.len().saturating_sub(1) {
            let (na, nb) = (&r.nodes[k], &r.nodes[k + 1]);
            let (Some(mut pa), Some(mut pb)) = (scene.node_at(na), scene.node_at(nb)) else {
                continue;
            };
            // Where the rope touches a pulley.
            if let Node::Pulley(id) = nb {
                if let Some(p) = scene.pulley(id) {
                    let far = r.nodes.get(k + 2).and_then(|n| scene.node_at(n));
                    if let Some(t) = tangent_point(pa, p.at, p.r, far) {
                        pb = t;
                    }
                }
            }
            if let Node::Pulley(id) = na {
                if let Some(p) = scene.pulley(id) {
                    let far = if k >= 1 {
                        r.nodes.get(k - 1).and_then(|n| scene.node_at(n))
                    } else {
                        None
                    };
                    if let Some(t) = tangent_point(pb, p.at, p.r, far) {
                        pa = t;
                    }
                }
            }
            let (ba, bb) = (body_of(na), body_of(nb));
            out.segment(
                &mover.at(ba.as_deref(), pa),
                &mover.at(bb.as_deref(), pb),
                "#5b3a1a",
                2.0,
                false,
            );
        }
        // Over each pulley, an arc between where the rope touches.
        for k in 1..r.nodes.len().saturating_sub(1) {
            let Node::Pulley(id) = &r.nodes[k] else {
                continue;
            };
            let Some(p) = scene.pulley(id) else { continue };
            let (Some(pa), Some(pb)) = (
                scene.node_at(&r.nodes[k - 1]),
                scene.node_at(&r.nodes[k + 1]),
            ) else {
                continue;
            };
            let (Some(ta), Some(tb)) = (
                tangent_point(pa, p.at, p.r, Some(pb)),
                tangent_point(pb, p.at, p.r, Some(pa)),
            ) else {
                continue;
            };
            let a1 = (ta[1] - p.at[1]).atan2(ta[0] - p.at[0]);
            let a2 = (tb[1] - p.at[1]).atan2(tb[0] - p.at[0]);
            // The way round that misses the bodies.
            let mid = unit(sub(scale(add(pa, pb), 0.5), p.at));
            let away = (-mid[1]).atan2(-mid[0]);
            let mut sweep = a2 - a1;
            while sweep <= -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            let through = |sw: f64| {
                let mut x = away - a1;
                while x < 0.0 {
                    x += std::f64::consts::TAU;
                }
                while x >= std::f64::consts::TAU {
                    x -= std::f64::consts::TAU;
                }
                if sw >= 0.0 {
                    x <= sw
                } else {
                    x >= std::f64::consts::TAU + sw
                }
            };
            if !through(sweep) {
                sweep = if sweep > 0.0 {
                    sweep - std::f64::consts::TAU
                } else {
                    sweep + std::f64::consts::TAU
                };
            }
            out.curve(
                format!(
                    "{}+{}\\cos\\left({}+{}t\\right)",
                    f(p.at[0]),
                    f(p.r),
                    f(a1),
                    f(sweep)
                ),
                format!(
                    "{}+{}\\sin\\left({}+{}t\\right)",
                    f(p.at[1]),
                    f(p.r),
                    f(a1),
                    f(sweep)
                ),
                ["0", "1"],
                "#5b3a1a",
                2.0,
                false,
            );
        }
        let _ = rope_leaves;
    }

    // Springs: a zigzag between their ends.
    for s in &scene.springs {
        let body_of = |n: &Node| match n {
            Node::Body(id) => Some(id.clone()),
            _ => None,
        };
        let (Some(a), Some(b)) = (scene.node_at(&s.a), scene.node_at(&s.b)) else {
            continue;
        };
        let pa = mover.at(body_of(&s.a).as_deref(), a);
        let pb = mover.at(body_of(&s.b).as_deref(), b);
        let n = perp(unit(sub(b, a)));
        let zig = "\\left\\{0.15<t<0.85:\\frac{2}{\\pi}\\arcsin\\left(\\sin\\left(20\\pi t\\right)\\right),0\\right\\}";
        // The ends as x and y expressions.
        let (ax, ay) = coords(&pa);
        let (bx, by) = coords(&pb);
        out.curve(
            format!("{ax}+\\left({bx}-{ax}\\right)t+{}{zig}", f(0.18 * n[0])),
            format!("{ay}+\\left({by}-{ay}\\right)t+{}{zig}", f(0.18 * n[1])),
            ["0", "1"],
            "#6042a6",
            2.0,
            false,
        );
    }

    // Pulleys.
    for p in &scene.pulleys {
        let pts: Vec<String> = ngon("", p.r, 24)
            .into_iter()
            .zip(0..)
            .map(|(_, i)| {
                let a = std::f64::consts::TAU * i as f64 / 24.0;
                pt([p.at[0] + p.r * a.cos(), p.at[1] + p.r * a.sin()])
            })
            .collect();
        out.polygon(&pts, GRAY, 0.35, 2.0);
        if opts.handles {
            out.handle(p.at, &p.id, "at", DARK, None, 6.0);
        }
    }

    // Beams and their supports.
    for bm in &scene.beams {
        let u = unit(sub(bm.b, bm.a));
        let n = scale(perp(u), 0.08);
        out.polygon(
            &[
                pt(add(bm.a, n)),
                pt(add(bm.b, n)),
                pt(sub(bm.b, n)),
                pt(sub(bm.a, n)),
            ],
            BEAM,
            0.6,
            1.5,
        );
        if opts.handles {
            out.handle(bm.a, &bm.id, "a", BEAM, None, 7.0);
            out.handle(bm.b, &bm.id, "b", BEAM, None, 7.0);
        }
    }
    for sp in &scene.supports {
        let Some(at) = scene.node_at(&Node::Beam(sp.beam.clone(), sp.at.clone())) else {
            continue;
        };
        let tri = [
            add(at, [0.0, -0.08]),
            add(at, [-0.3, -0.5]),
            add(at, [0.3, -0.5]),
        ];
        out.polygon(
            &tri.iter().map(|p| pt(*p)).collect::<Vec<_>>(),
            GRAY,
            0.5,
            1.5,
        );
        if sp.kind == SupportKind::Hinge {
            out.push(Row {
                latex: pt(at),
                color: DARK.into(),
                point_size: Some(10.0),
                ..Row::default()
            });
        }
    }

    // Bodies.
    for (i, b) in scene.bodies.iter().enumerate() {
        let tag = if scene.bodies.len() > 1 {
            if b.name.is_empty() {
                ((b'A' + i as u8) as char).to_string()
            } else {
                b.name.clone()
            }
        } else {
            String::new()
        };
        let ang =
            b.on.as_ref()
                .and_then(|on| scene.surface(on))
                .map_or(0.0, surface_angle);
        let (u, n) = ([ang.cos(), ang.sin()], [-ang.sin(), ang.cos()]);
        let charged = !b.charge.is_empty();
        let qv = number(&b.charge);
        let color = if charged {
            if qv.is_some_and(|q| q < 0.0) {
                "#2d70b3"
            } else {
                "#c74440"
            }
        } else {
            BLOCK
        };
        match b.shape {
            Shape::Block => {
                let (hw, hh) = (b.size[0] / 2.0, b.size[1] / 2.0);
                let pts = [
                    add(b.at, add(scale(u, -hw), scale(n, -hh))),
                    add(b.at, add(scale(u, hw), scale(n, -hh))),
                    add(b.at, add(scale(u, hw), scale(n, hh))),
                    add(b.at, add(scale(u, -hw), scale(n, hh))),
                ];
                out.polygon(&corners(&mover, &b.id, &pts), color, 0.35, 2.0);
            }
            Shape::Ball => {
                let r = b.size[0] / 2.0;
                let pts: Vec<P> = (0..24)
                    .map(|i| {
                        let a = std::f64::consts::TAU * i as f64 / 24.0;
                        add(b.at, [r * a.cos(), r * a.sin()])
                    })
                    .collect();
                out.polygon(&corners(&mover, &b.id, &pts), color, 0.35, 2.0);
            }
            Shape::Dot => {}
        }
        // Its name (and charge) on it; the point drags it.
        let mut text = if tag.is_empty() {
            String::new()
        } else {
            tag.clone()
        };
        if let Some(m) = number(&b.mass) {
            if b.shape != Shape::Dot || !charged {
                text = if text.is_empty() {
                    format!("{} kg", f(m))
                } else {
                    format!("{text}: {} kg", f(m))
                };
            }
        }
        if charged {
            let qt = match qv {
                Some(q) => format!("q = {} C", with_unit(q, "").trim()),
                None => "q".into(),
            };
            text = if text.is_empty() {
                qt
            } else {
                format!("{text}, {qt}")
            };
        }
        let size = if b.shape == Shape::Dot { 12.0 } else { 5.0 };
        if opts.handles && !mover.moving(&b.id) {
            out.handle(
                b.at,
                &b.id,
                "at",
                color,
                (!text.is_empty()).then_some(text),
                size,
            );
        } else {
            out.push(Row {
                latex: mover.at(Some(&b.id), b.at),
                color: color.into(),
                label: (!text.is_empty()).then_some(text),
                point_size: Some(size),
                ..Row::default()
            });
        }
        // A circle's path.
        if b.state == State::Circle {
            if let Some(c) = b.center {
                let r = len(sub(b.at, c));
                out.curve(
                    format!("{}+{}\\cos\\left(2\\pi t\\right)", f(c[0]), f(r)),
                    format!("{}+{}\\sin\\left(2\\pi t\\right)", f(c[1]), f(r)),
                    ["0", "1"],
                    GRAY,
                    1.5,
                    true,
                );
                out.push(Row {
                    latex: pt(c),
                    color: GRAY.into(),
                    point_size: Some(5.0),
                    handle: opts.handles.then(|| (b.id.clone(), "center".into())),
                    ..Row::default()
                });
            }
        }
    }

    // A projectile's path, once solved.
    if let Some(sol) = sol {
        for m in &sol.motions {
            let (MotionKind::Free { v0, a }, Some(b)) = (&m.kind, scene.body(&m.id)) else {
                continue;
            };
            if len(*v0) < 1e-9 {
                continue;
            }
            let floor = scene
                .surfaces
                .iter()
                .filter(|s| s.kind == SurfaceKind::Floor && s.a[1] < b.at[1])
                .map(|s| s.a[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let drop = if floor.is_finite() {
                b.at[1] - floor
            } else {
                0.0
            };
            let mut end = 3.0;
            if a[1] < 0.0 {
                let (qa, qb, qc) = (a[1] / 2.0, v0[1], drop);
                let disc = qb * qb - 4.0 * qa * qc;
                if disc >= 0.0 {
                    end = (-qb - disc.sqrt()) / (2.0 * qa);
                }
            }
            out.curve(
                format!("{}+{}t+{}t^{{2}}", f(b.at[0]), f(v0[0]), f(a[0] / 2.0)),
                format!("{}+{}t+{}t^{{2}}", f(b.at[1]), f(v0[1]), f(a[1] / 2.0)),
                ["0", &f(end.max(0.0))],
                GRAY,
                1.5,
                true,
            );
        }
    }

    // Forces drawn by hand, to be checked.
    for fc in scene.forces.iter().filter(|x| x.drawn) {
        let Some(b) = scene.body(&fc.on) else {
            continue;
        };
        let ang = number(&fc.angle).unwrap_or(0.0).to_radians();
        let l = number(&fc.magnitude).map_or(1.2, |_| 1.2);
        let tip = add(b.at, [l * ang.cos(), l * ang.sin()]);
        out.arrow(&pt(b.at), &pt(tip), force_color(fc.kind), 2.5, false);
        let name = if fc.name.is_empty() {
            default_label(fc.kind)
        } else {
            fc.name.clone()
        };
        if opts.handles {
            out.handle(
                tip,
                &fc.id,
                "tip",
                force_color(fc.kind),
                Some(label_text(&name)),
                6.0,
            );
        }
    }
    // Forces given by the problem but not yet solved: their arrows.
    if sol.is_none() {
        for fc in scene.forces.iter().filter(|x| !x.drawn) {
            let Some(b) = scene.body(&fc.on) else {
                continue;
            };
            let ang = number(&fc.angle).unwrap_or(0.0).to_radians();
            let tip = add(b.at, [1.4 * ang.cos(), 1.4 * ang.sin()]);
            out.arrow(
                &pt(b.at),
                &pt(tip),
                force_color(ForceKind::Applied),
                2.5,
                false,
            );
            if opts.handles {
                out.handle(
                    tip,
                    &fc.id,
                    "tip",
                    DARK,
                    Some(label_text(if fc.name.is_empty() { "F" } else { &fc.name })),
                    6.0,
                );
            }
        }
    }

    // The solved diagrams: on the bodies, and beside the picture.
    if let Some(sol) = sol {
        if opts.forces && !scene.drawn {
            for d in &sol.diagrams {
                let id = if scene.body(&d.id).is_some() {
                    Some(d.id.as_str())
                } else {
                    None
                };
                arrows(&mut out, d, &mover, id, None, sol, scene, opts);
            }
        }
        if opts.separate {
            let (x0, y0) = extent(scene);
            for (i, d) in sol.diagrams.iter().enumerate() {
                let origin = [x0 + 3.0 + 4.5 * i as f64, y0];
                out.push(Row {
                    latex: pt(origin),
                    color: DARK.into(),
                    point_size: Some(7.0),
                    ..Row::default()
                });
                out.label(
                    &pt(add(origin, [-0.6, 2.6])),
                    &format!("Forces on {}", short(&d.words)),
                    DARK,
                );
                for (k, e) in d.axes.iter().enumerate() {
                    let a = add(origin, scale(*e, -2.0));
                    let b = add(origin, scale(*e, 2.0));
                    out.segment(&pt(a), &pt(b), GRAY, 1.0, true);
                    out.label(
                        &pt(add(b, scale(*e, 0.15))),
                        &axis_label(&d.axis_names[k]),
                        GRAY,
                    );
                }
                arrows(
                    &mut out,
                    d,
                    &Mover {
                        offsets: HashMap::new(),
                    },
                    None,
                    Some(origin),
                    sol,
                    scene,
                    opts,
                );
            }
        }
    }
    out.rows
}

fn coords(p: &str) -> (String, String) {
    // \left(X,Y\right) → X and Y.
    let inner = p.trim_start_matches("\\left(").trim_end_matches("\\right)");
    let mut depth = 0;
    for (i, c) in inner.char_indices() {
        match c {
            '(' | '{' => depth += 1,
            ')' | '}' => depth -= 1,
            ',' if depth == 0 => {
                return (
                    format!("\\left({}\\right)", &inner[..i]),
                    format!("\\left({}\\right)", &inner[i + 1..]),
                )
            }
            _ => {}
        }
    }
    (inner.to_owned(), "0".to_owned())
}

fn axis_label(n: &str) -> String {
    match n {
        "\\parallel" => "along".into(),
        "\\perp" => "across".into(),
        other => other.into(),
    }
}

fn short(words: &str) -> String {
    words.trim_start_matches("the ").to_owned()
}

pub fn default_label(k: ForceKind) -> String {
    match k {
        ForceKind::Gravity => "F_g",
        ForceKind::Normal => "N",
        ForceKind::Friction => "f",
        ForceKind::Tension => "T",
        ForceKind::Spring => "F_s",
        ForceKind::Applied => "F",
        ForceKind::Electric => "F_e",
        ForceKind::Reaction => "R",
    }
    .into()
}

/// The furthest right and the middle height of the picture.
fn extent(scene: &Scene) -> (f64, f64) {
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for b in &scene.bodies {
        xs.push(b.at[0] + b.size[0]);
        ys.push(b.at[1]);
    }
    for s in &scene.surfaces {
        if s.kind != SurfaceKind::Floor || (s.b[0] - s.a[0]).abs() < 15.0 {
            xs.extend([s.a[0], s.b[0]]);
        }
    }
    for p in &scene.pulleys {
        xs.push(p.at[0] + p.r);
    }
    for b in &scene.beams {
        xs.extend([b.a[0], b.b[0]]);
        ys.extend([b.a[1], b.b[1]]);
    }
    let x = xs.into_iter().fold(0.0, f64::max);
    let y = if ys.is_empty() {
        1.0
    } else {
        ys.iter().sum::<f64>() / ys.len() as f64
    };
    (x, y)
}

/// One diagram's arrows, from each force's point (or all from `origin`).
#[allow(clippy::too_many_arguments)]
fn arrows(
    out: &mut Out,
    d: &Diagram,
    mover: &Mover,
    body: Option<&str>,
    origin: Option<P>,
    sol: &Solution,
    scene: &Scene,
    opts: &Options,
) {
    let biggest = d.forces.iter().filter_map(|x| x.value).fold(0.0, f64::max);
    let all_known = d.forces.iter().all(|x| x.value.is_some()) && biggest > 0.0;
    let _ = scene;
    for (i, fc) in d.forces.iter().enumerate() {
        let lng = if all_known {
            0.4 + 1.4 * fc.value.unwrap_or(0.0) / biggest
        } else {
            1.3
        };
        if fc.value.is_some_and(|v| v.abs() < 1e-9) {
            continue;
        }
        let start = origin.unwrap_or(fc.point);
        let tip = add(start, scale(fc.dir, lng));
        let (a, b) = (mover.at(body, start), mover.at(body, tip));
        let color = force_color(fc.kind);
        out.arrow(&a, &b, color, 2.5, false);
        let answer = sol.answers.iter().find(|x| x.key == fc.name);
        let text = match (fc.value, answer) {
            (Some(v), _) => format!("{} = {}", label_text(&fc.name), with_unit(v, "N")),
            _ => label_text(&fc.name),
        };
        // Labels a little past the tip, nudged so neighbours don't touch.
        let nudge = scale(perp(fc.dir), if i % 2 == 0 { 0.12 } else { -0.12 });
        // Labels start at their point and run right: one on an arrow to the
        // left starts about its own length further left (at the usual zoom).
        let back = if fc.dir[0] < -0.5 {
            [-0.16 * text.chars().count() as f64, 0.0]
        } else {
            [0.0, 0.0]
        };
        let at = mover.at(body, add(add(add(tip, scale(fc.dir, 0.15)), nudge), back));
        out.label(&at, &text, color);
        if opts.components {
            for e in &d.axes {
                let c = fc.dir[0] * e[0] + fc.dir[1] * e[1];
                if c.abs() < 0.02 || c.abs() > 0.98 {
                    continue;
                }
                let part = add(start, scale(*e, c * lng));
                out.arrow(
                    &mover.at(body, start),
                    &mover.at(body, part),
                    color,
                    1.5,
                    true,
                );
            }
        }
    }
    if let Some((dir, a)) = d.accel {
        if a.abs() > 1e-9 {
            let dir = if a < 0.0 { scale(dir, -1.0) } else { dir };
            let start = origin.map_or_else(
                || add(d.at, scale(perp(dir), 0.9)),
                |o| add(o, scale(perp(dir), 0.9)),
            );
            let tip = add(start, scale(dir, 1.0));
            out.arrow(
                &mover.at(body, start),
                &mover.at(body, tip),
                GRAY,
                1.5,
                true,
            );
            let mut s = String::new();
            let _ = write!(s, "a = {}", with_unit(a.abs(), "m/s²"));
            out.label(&mover.at(body, add(tip, scale(perp(dir), 0.15))), &s, GRAY);
        }
    }
}
