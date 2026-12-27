//! Mouse interaction with the graph, kept free of window code so it is
//! tested on every platform: points of interest on the selected curve,
//! tracing along a curve, and dragging points whose coordinates are
//! sliders. Positions are physical pixels within the graph area.
// Only the calculator window drives this outside tests.
#![cfg_attr(not(gui), allow(dead_code))]

use crate::engine::{Engine, GraphParametric, GraphPoints};
use graph_core::poi::PARAMETRIC_SAMPLES;
use graph_core::{
    curve_pois, implicit_intersections, implicit_pois, intersections, parametric_intersections,
    parametric_pois, point_text, Axis, Mark, MarkKind, Poi, Viewport,
};
use graph_expr::format::value_latex;
use graph_expr::{Compare, Program};

/// How close, in logical pixels, the mouse has to be to grab something.
const GRAB_PX: f64 = 10.0;
/// Draggable points are a little easier to grab, as in Desmos.
const DRAG_GRAB_PX: f64 = 14.0;
/// A trace point jumps onto a point of interest this close to it.
const SNAP_PX: f64 = 8.0;

/// What the window should do after an event.
#[derive(Debug, PartialEq)]
pub enum Effect {
    /// Nothing changed.
    None,
    Redraw,
    /// The press is on empty paper: move the view with the mouse.
    Pan,
    /// Select this row in the panel.
    Select(u64),
    /// Nothing is selected any more.
    Deselect,
    /// Set slider rows to new values, as `(row, value)`.
    SetSliders(Vec<(u64, f64)>),
    /// Rewrite a differential equation's initial points with this LaTeX.
    SetSeeds(u64, String),
    /// Rewrite a point written with plain numbers to sit here.
    MovePoint(u64, [f64; 2]),
    /// Rewrite a glider's number.
    Glide(u64, f64),
}

/// A curve the mouse can trace, by its place in the engine's lists.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    /// `engine.curves`: y = f(x) or x = g(y).
    Curve(usize),
    /// `engine.parametrics`: parametric and polar curves.
    Parametric(usize),
    /// `engine.regions`: an implicit equation such as x² + y² = 4.
    Implicit(usize),
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Idle,
    Pan,
    /// Following the mouse along a curve.
    Trace {
        target: Target,
    },
    /// Moving a point; the slider rows its x and y set.
    Drag {
        sliders: [Option<u64>; 2],
    },
    /// Moving a differential equation's initial point written as plain
    /// numbers: its row and its place among the row's initial points.
    MoveSeed {
        row: u64,
        index: usize,
    },
    /// Moving a point written with plain numbers, or a glider.
    Move {
        row: u64,
        moves: graph_expr::Move,
    },
}

/// The selected row's points of interest, remembered until the view or the
/// rows change.
struct PoiCache {
    key: (u64, Option<u64>, [u64; 6]),
    pois: Vec<Poi>,
}

pub struct Interaction {
    mode: Mode,
    /// The mouse, when it is over the graph.
    hover: Option<[f64; 2]>,
    /// A point of interest whose label was clicked open.
    pinned: Option<[f64; 2]>,
    /// The trace point and its curve's colour, left showing after release.
    trace: Option<([f64; 2], [f32; 4])>,
    cache: Option<PoiCache>,
    /// The display's DPI scale.
    pub scale: f64,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            mode: Mode::Idle,
            hover: None,
            pinned: None,
            trace: None,
            cache: None,
            scale: 1.0,
        }
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Whether a press can pick up these points: one point made of sliders,
/// or one of a differential equation's initial points.
fn draggable(engine: &Engine, p: &GraphPoints) -> bool {
    let moves = match &p.moves {
        // Points of plain numbers drag in geometry, as there.
        Some(graph_expr::Move::Point) => engine.geometry || engine.physics,
        Some(graph_expr::Move::Glider(_)) => true,
        None => false,
    };
    (p.drag.is_some() || p.seed.is_some() || moves) && p.points.len() == 1
}

/// The world position under the mouse rounded to about a pixel's
/// precision, as Desmos rounds dragged points.
fn dragged_to(vp: &Viewport, at: [f64; 2]) -> [f64; 2] {
    let round = |v: f64, units: f64| {
        let places = ((-units.log10()).ceil()).clamp(0.0, 12.0) as i32;
        let k = 10f64.powi(places);
        (v * k).round() / k
    };
    let [x, y] = vp.to_world(at[0], at[1]);
    let [ux, uy] = vp.local_units(x, y);
    [round(x, ux), round(y, uy)]
}

/// The LaTeX of a row's initial points with the one at `index` moved to
/// `to`, as the panel writes them.
fn seeds_latex(engine: &Engine, row: u64, index: usize, to: [f64; 2]) -> String {
    let mut seeds: Vec<(usize, [f64; 2])> = engine
        .points
        .iter()
        .filter(|p| p.row == row)
        .filter_map(|p| Some((p.seed?, p.points[0])))
        .collect();
    seeds.sort_by_key(|s| s.0);
    let point = |p: [f64; 2]| format!("\\left({},{}\\right)", value_latex(p[0]), value_latex(p[1]));
    let all: Vec<String> = seeds
        .iter()
        .map(|&(i, p)| point(if i == index { to } else { p }))
        .collect();
    match &all[..] {
        [one] => one.clone(),
        _ => format!("\\left[{}\\right]", all.join(",")),
    }
}

impl Interaction {
    /// The selected row's points of interest: each of its explicit curves'
    /// own, and where they meet the other drawn curves.
    pub fn pois(&mut self, engine: &Engine, vp: &Viewport) -> &[Poi] {
        let view = [
            vp.center[0].to_bits(),
            vp.center[1].to_bits(),
            vp.units_per_px.to_bits(),
            vp.y_scale.to_bits() ^ u64::from(vp.log[0]) ^ u64::from(vp.log[1]) << 1,
            vp.width_px.to_bits(),
            vp.height_px.to_bits(),
        ];
        let key = (engine.generation, engine.selected, view);
        if self.cache.as_ref().map(|c| c.key) != Some(key) {
            let mut pois = Vec::new();
            if let Some(row) = engine.selected {
                let explicit = |row: u64| {
                    engine
                        .curves
                        .iter()
                        .filter(move |o| o.row != row && o.axis == Axis::X)
                };
                for c in engine.curves.iter().filter(|c| c.row == row) {
                    let f = |t: f64| c.program.eval(t);
                    pois.extend(curve_pois(&f, vp, c.axis == Axis::Y));
                    if c.axis != Axis::X {
                        continue;
                    }
                    for other in explicit(row) {
                        let g = |t: f64| other.program.eval(t);
                        pois.extend(intersections(&f, &g, vp));
                    }
                    for p in engine.parametrics.iter().filter(|p| p.row != row) {
                        let (x, y) = (|t: f64| p.x.eval(t), |t: f64| p.y.eval(t));
                        pois.extend(parametric_intersections(&x, &y, p.domain, &f, vp));
                    }
                    for r in engine.regions.iter().filter(|r| r.row != row) {
                        if r.compare == Compare::Eq {
                            let field = |x: f64, y: f64| r.program.eval2(x, y);
                            pois.extend(implicit_intersections(&field, &f, vp));
                        }
                    }
                }
                for p in engine.parametrics.iter().filter(|p| p.row == row) {
                    let (x, y) = (|t: f64| p.x.eval(t), |t: f64| p.y.eval(t));
                    pois.extend(parametric_pois(&x, &y, p.domain, vp));
                    for other in explicit(row) {
                        let g = |t: f64| other.program.eval(t);
                        pois.extend(parametric_intersections(&x, &y, p.domain, &g, vp));
                    }
                }
                for r in engine.regions.iter().filter(|r| r.row == row) {
                    if r.compare != Compare::Eq {
                        continue;
                    }
                    let field = |x: f64, y: f64| r.program.eval2(x, y);
                    pois.extend(implicit_pois(&field, vp));
                    for other in explicit(row) {
                        let g = |t: f64| other.program.eval(t);
                        pois.extend(implicit_intersections(&field, &g, vp));
                    }
                }
            }
            self.cache = Some(PoiCache {
                key,
                pois: graph_core::poi::dedupe(pois, vp),
            });
        }
        &self.cache.as_ref().expect("filled above").pois
    }

    fn near_poi(
        &mut self,
        engine: &Engine,
        vp: &Viewport,
        at: [f64; 2],
        px: f64,
    ) -> Option<[f64; 2]> {
        let reach = px * self.scale;
        self.pois(engine, vp)
            .iter()
            .map(|p| (p.at, dist(vp.to_screen(p.at[0], p.at[1]), at)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    }

    /// The nearest drawn curve within reach of `at`, and the point on it
    /// under the mouse.
    fn near_curve(
        &self,
        engine: &Engine,
        vp: &Viewport,
        at: [f64; 2],
    ) -> Option<(Target, [f64; 2])> {
        let reach = GRAB_PX * self.scale;
        let targets = (0..engine.curves.len())
            .map(Target::Curve)
            .chain((0..engine.parametrics.len()).map(Target::Parametric))
            .chain(
                (0..engine.regions.len())
                    .filter(|&i| engine.regions[i].compare == Compare::Eq)
                    .map(Target::Implicit),
            );
        targets
            .filter_map(|t| {
                let p = target_point(engine, t, vp, at)?;
                let d = dist(vp.to_screen(p[0], p[1]), at);
                (d <= reach).then_some((t, p, d))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(t, p, _)| (t, p))
    }

    /// A mouse press at `at`.
    pub fn press(&mut self, engine: &Engine, vp: &Viewport, at: [f64; 2]) -> Effect {
        self.hover = Some(at);
        // Draggable points come first, then points of interest, then curves.
        let reach = DRAG_GRAB_PX * self.scale;
        let grabbed = engine
            .points
            .iter()
            .filter(|p| draggable(engine, p))
            .map(|p| (p, dist(vp.to_screen(p.points[0][0], p.points[0][1]), at)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = grabbed {
            self.trace = None;
            if let (None, Some(moves)) = (&p.drag, &p.moves) {
                self.mode = Mode::Move {
                    row: p.row,
                    moves: moves.clone(),
                };
                return Effect::Select(p.row);
            }
            let Some(drag) = p.drag.as_ref() else {
                let index = p.seed.expect("draggable");
                self.mode = Mode::MoveSeed { row: p.row, index };
                return Effect::Select(p.row);
            };
            let slider =
                |n: &Option<String>| n.as_ref().and_then(|n| engine.sliders.get(n).copied());
            self.mode = Mode::Drag {
                sliders: [slider(&drag[0]), slider(&drag[1])],
            };
            return Effect::Select(p.row);
        }
        if let Some(poi) = self.near_poi(engine, vp, at, GRAB_PX) {
            self.pinned = Some(poi);
            self.trace = None;
            self.mode = Mode::Pan;
            return Effect::Redraw;
        }
        if let Some((target, p)) = self.near_curve(engine, vp, at) {
            self.mode = Mode::Trace { target };
            self.pinned = None;
            let (row, color) = target_style(engine, target);
            self.trace = Some((p, color));
            return Effect::Select(row);
        }
        self.mode = Mode::Pan;
        let had = self.pinned.take().is_some() | self.trace.take().is_some();
        if engine.selected.is_some() {
            Effect::Deselect
        } else if had {
            Effect::Redraw
        } else {
            Effect::Pan
        }
    }

    /// The mouse moved to `at`, with or without a button held.
    pub fn moved(&mut self, engine: &Engine, vp: &Viewport, at: [f64; 2]) -> Effect {
        let before = self.hover_poi(engine, vp);
        self.hover = Some(at);
        match self.mode.clone() {
            Mode::Pan => Effect::Pan,
            Mode::Trace { target } => {
                let Some(mut p) = target_point(engine, target, vp, at) else {
                    return Effect::None;
                };
                let s = vp.to_screen(p[0], p[1]);
                if let Some(poi) = self.near_poi(engine, vp, s, SNAP_PX) {
                    p = poi;
                }
                self.trace = Some((p, target_style(engine, target).1));
                Effect::Redraw
            }
            Mode::MoveSeed { row, index } => {
                Effect::SetSeeds(row, seeds_latex(engine, row, index, dragged_to(vp, at)))
            }
            Mode::Move { row, moves } => {
                let w = dragged_to(vp, at);
                match moves {
                    graph_expr::Move::Point => Effect::MovePoint(row, w),
                    graph_expr::Move::Glider(g) => {
                        let [x, y] = vp.to_world(at[0], at[1]);
                        match g.param_of([x, y]) {
                            // To about a pixel's precision.
                            Some(t) => {
                                let len = g.length().unwrap_or(1.0).max(1e-12);
                                let step = vp.local_units(x, y)[0] / len;
                                let places = (-step.log10()).ceil().clamp(2.0, 12.0) as i32;
                                let k = 10f64.powi(places);
                                Effect::Glide(row, (t * k).round() / k)
                            }
                            None => Effect::None,
                        }
                    }
                }
            }
            Mode::Drag { sliders } => {
                let w = dragged_to(vp, at);
                let set: Vec<(u64, f64)> = sliders
                    .iter()
                    .zip(w)
                    .filter_map(|(s, v)| s.map(|row| (row, v)))
                    .collect();
                if set.is_empty() {
                    Effect::None
                } else {
                    Effect::SetSliders(set)
                }
            }
            Mode::Idle => {
                if self.hover_poi(engine, vp) != before {
                    Effect::Redraw
                } else {
                    Effect::None
                }
            }
        }
    }

    /// Whether the mouse at `at` is over something a press would grab: a
    /// draggable point, a point of interest or a curve. The window shows a
    /// pointer there, as Desmos does.
    pub fn over_something(&mut self, engine: &Engine, vp: &Viewport, at: [f64; 2]) -> bool {
        if self.mode != Mode::Idle {
            return !matches!(self.mode, Mode::Pan);
        }
        let reach = DRAG_GRAB_PX * self.scale;
        let over_point = engine.points.iter().any(|p| {
            draggable(engine, p) && dist(vp.to_screen(p.points[0][0], p.points[0][1]), at) <= reach
        });
        over_point
            || self.near_poi(engine, vp, at, GRAB_PX).is_some()
            || self.near_curve(engine, vp, at).is_some()
    }

    pub fn release(&mut self) {
        self.mode = Mode::Idle;
    }

    pub fn left(&mut self) -> Effect {
        self.hover = None;
        Effect::Redraw
    }

    /// Whether a press is moving the view.
    #[cfg(test)]
    pub fn panning(&self) -> bool {
        self.mode == Mode::Pan
    }

    /// Forget trace and labels when the selection moves to another row.
    pub fn selection_changed(&mut self) {
        self.pinned = None;
        if !matches!(self.mode, Mode::Trace { .. }) {
            self.trace = None;
        }
    }

    fn hover_poi(&mut self, engine: &Engine, vp: &Viewport) -> Option<[f64; 2]> {
        let at = self.hover?;
        self.near_poi(engine, vp, at, GRAB_PX)
    }

    /// Everything to draw on top of the graph.
    pub fn marks(&mut self, engine: &Engine, vp: &Viewport) -> Vec<Mark> {
        let hot = self.hover_poi(engine, vp);
        let pinned = self.pinned;
        let label = |p: [f64; 2]| Some(point_text(p, vp.local_units(p[0], p[1])));
        let mut marks: Vec<Mark> = self
            .pois(engine, vp)
            .iter()
            .map(|p| {
                let lit = Some(p.at) == hot || Some(p.at) == pinned;
                Mark {
                    at: p.at,
                    color: [0.5, 0.5, 0.5, 1.0],
                    kind: if lit { MarkKind::Hot } else { MarkKind::Poi },
                    label: if lit { label(p.at) } else { None },
                }
            })
            .collect();
        if let Some((p, color)) = self.trace {
            marks.push(Mark {
                at: p,
                color,
                kind: MarkKind::Trace,
                label: label(p),
            });
        }
        marks
    }
}

/// The row a traced curve belongs to, and its colour.
fn target_style(engine: &Engine, target: Target) -> (u64, [f32; 4]) {
    match target {
        Target::Curve(i) => (engine.curves[i].row, engine.curves[i].color),
        Target::Parametric(i) => (engine.parametrics[i].row, engine.parametrics[i].color),
        Target::Implicit(i) => (engine.regions[i].row, engine.regions[i].color),
    }
}

/// The point on a curve the mouse at `at` traces: straight above or below
/// it for y = f(x), level with it for x = g(y), and the nearest point on a
/// parametric or implicit curve.
fn target_point(engine: &Engine, target: Target, vp: &Viewport, at: [f64; 2]) -> Option<[f64; 2]> {
    let w = vp.to_world(at[0], at[1]);
    let p = match target {
        Target::Curve(i) => {
            let c = engine.curves.get(i)?;
            match c.axis {
                Axis::X => [w[0], c.program.eval(w[0])],
                Axis::Y => [c.program.eval(w[1]), w[1]],
            }
        }
        Target::Parametric(i) => parametric_point(engine.parametrics.get(i)?, vp, at)?,
        Target::Implicit(i) => implicit_point(&engine.regions.get(i)?.program, vp, w)?,
    };
    (p[0].is_finite() && p[1].is_finite()).then_some(p)
}

/// The point of a parametric curve nearest the mouse on screen: the nearest
/// of evenly spaced samples, then narrowed down between its neighbours.
fn parametric_point(p: &GraphParametric, vp: &Viewport, at: [f64; 2]) -> Option<[f64; 2]> {
    let (t0, t1) = p.domain;
    if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
        return None;
    }
    let point = |t: f64| [p.x.eval(t), p.y.eval(t)];
    let off = |t: f64| {
        let q = point(t);
        if q[0].is_finite() && q[1].is_finite() {
            dist(vp.to_screen(q[0], q[1]), at)
        } else {
            f64::INFINITY
        }
    };
    let step = (t1 - t0) / PARAMETRIC_SAMPLES as f64;
    let best = (0..=PARAMETRIC_SAMPLES)
        .map(|i| t0 + step * i as f64)
        .min_by(|a, b| off(*a).total_cmp(&off(*b)))?;
    if !off(best).is_finite() {
        return None;
    }
    // Ternary search between the neighbouring samples.
    let (mut lo, mut hi) = ((best - step).max(t0), (best + step).min(t1));
    for _ in 0..40 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if off(a) <= off(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let t = [best, (lo + hi) / 2.0]
        .into_iter()
        .min_by(|a, b| off(*a).total_cmp(&off(*b)))?;
    Some(point(t))
}

/// The point of the implicit curve `program = 0` nearest `w`, by Newton
/// steps along the gradient. None when it does not settle on the curve.
fn implicit_point(program: &Program, vp: &Viewport, w: [f64; 2]) -> Option<[f64; 2]> {
    let f = |p: [f64; 2]| program.eval2(p[0], p[1]);
    // A pixel's worth of world here, which a log axis makes vary.
    let unit = {
        let [ux, uy] = vp.local_units(w[0], w[1]);
        ux.min(uy)
    };
    let h = unit * 1e-3;
    let gradient = |p: [f64; 2]| {
        [
            (f([p[0] + h, p[1]]) - f([p[0] - h, p[1]])) / (2.0 * h),
            (f([p[0], p[1] + h]) - f([p[0], p[1] - h])) / (2.0 * h),
        ]
    };
    let mut p = w;
    for _ in 0..32 {
        let (v, g) = (f(p), gradient(p));
        let g2 = g[0] * g[0] + g[1] * g[1];
        if !(v.is_finite() && g2.is_finite() && g2 > 0.0) {
            return None;
        }
        let k = v / g2;
        p = [p[0] - k * g[0], p[1] - k * g[1]];
        if (k * g2.sqrt()).abs() < unit * 1e-6 {
            break;
        }
    }
    // On the curve to well within a pixel.
    let (v, g) = (f(p), gradient(p));
    let off = v.abs() / (g[0] * g[0] + g[1] * g[1]).sqrt();
    (off < unit * 0.1).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn setup(rows: serde_json::Value) -> (Engine, Viewport) {
        let mut engine = Engine::default();
        engine.update(&rows);
        (engine, Viewport::new(1000.0, 800.0))
    }

    #[test]
    fn selected_curve_shows_labelled_points_of_interest() {
        let (mut engine, vp) = setup(json!([
            {"id": 1, "latex": "y=x^2-4"},
            {"id": 2, "latex": "y=x-2"},
        ]));
        let mut ui = Interaction::default();
        assert!(ui.marks(&engine, &vp).is_empty(), "nothing selected");
        engine.selected = Some(1);
        let marks = ui.marks(&engine, &vp);
        // Zeros at ±2 (one shared with the line), the vertex, and where
        // the curves meet at x = -1.
        let has = |x: f64, y: f64| marks.iter().any(|m| dist(m.at, [x, y]) < 1e-9);
        assert!(
            has(2.0, 0.0) && has(-2.0, 0.0) && has(0.0, -4.0) && has(-1.0, -3.0),
            "{marks:?}"
        );

        // Hovering one lights it up with Desmos's label.
        let at = vp.to_screen(0.0, -4.0);
        assert_eq!(ui.moved(&engine, &vp, [at[0] + 3.0, at[1]]), Effect::Redraw);
        let marks = ui.marks(&engine, &vp);
        let hot: Vec<_> = marks.iter().filter(|m| m.kind == MarkKind::Hot).collect();
        assert_eq!(hot.len(), 1);
        assert_eq!(hot[0].label.as_deref(), Some("(0, \u{2212}4)"));
    }

    #[test]
    fn pressing_a_curve_traces_it_and_empty_paper_pans() {
        let (engine, vp) = setup(json!([{"id": 7, "latex": "y=\\sin\\left(x\\right)"}]));
        let mut ui = Interaction::default();
        let on = vp.to_screen(1.0, 1f64.sin());
        assert_eq!(
            ui.press(&engine, &vp, [on[0], on[1] + 4.0]),
            Effect::Select(7)
        );
        let to = vp.to_screen(2.0, 0.0);
        assert_eq!(ui.moved(&engine, &vp, to), Effect::Redraw);
        let trace = ui
            .marks(&engine, &vp)
            .into_iter()
            .find(|m| m.kind == MarkKind::Trace);
        let trace = trace.expect("a trace point");
        assert!(
            (trace.at[0] - 2.0).abs() < 0.03 && (trace.at[1] - trace.at[0].sin()).abs() < 1e-12
        );
        ui.release();

        let far = vp.to_screen(3.0, 8.0);
        assert_eq!(
            ui.press(&engine, &vp, far),
            Effect::Redraw,
            "clears the trace"
        );
        assert!(ui.panning());
        assert_eq!(ui.moved(&engine, &vp, [far[0] + 5.0, far[1]]), Effect::Pan);
    }

    #[test]
    fn parametric_and_implicit_curves_trace_and_show_points() {
        let (mut engine, vp) = setup(json!([
            {"id": 1, "latex": "\\left(2\\cos t,2\\sin t\\right)", "domain": ["0", "2\\pi"]},
            {"id": 2, "latex": "x^2+\\frac{y^2}{4}=9"},
            {"id": 3, "latex": "y=x"},
        ]));
        let mut ui = Interaction::default();
        let on_circle = |p: [f64; 2]| (p[0].hypot(p[1]) - 2.0).abs() < 1e-6;
        let on_ellipse = |p: [f64; 2]| (p[0] * p[0] + p[1] * p[1] / 4.0 - 9.0).abs() < 1e-6;
        let trace = |ui: &mut Interaction, engine: &Engine| {
            ui.marks(engine, &vp)
                .into_iter()
                .find(|m| m.kind == MarkKind::Trace)
                .expect("a trace point")
                .at
        };

        // Pressing just off the circle traces it, following the mouse.
        let near = vp.to_screen(2.0 * 0.3f64.cos() + 0.02, 2.0 * 0.3f64.sin());
        assert_eq!(ui.press(&engine, &vp, near), Effect::Select(1));
        assert!(on_circle(trace(&mut ui, &engine)));
        let to = vp.to_screen(-1.0, 1.9);
        assert_eq!(ui.moved(&engine, &vp, to), Effect::Redraw);
        let p = trace(&mut ui, &engine);
        assert!(on_circle(p) && p[0] < 0.0 && p[1] > 0.0, "{p:?}");
        ui.release();

        // And the ellipse, an implicit curve.
        let near = vp.to_screen(3.0 + 0.03, 0.4);
        assert_eq!(ui.press(&engine, &vp, near), Effect::Select(2));
        let p = trace(&mut ui, &engine);
        assert!(on_ellipse(p), "{p:?}");
        ui.release();

        // Selected, each shows where it crosses the axes and meets y = x.
        let has = |marks: &[Mark], at: [f64; 2]| marks.iter().any(|m| dist(m.at, at) < 1e-6);
        engine.selected = Some(1);
        ui.selection_changed();
        let marks = ui.marks(&engine, &vp);
        let r = 2f64.sqrt();
        for at in [
            [2.0, 0.0],
            [0.0, 2.0],
            [-2.0, 0.0],
            [0.0, -2.0],
            [r, r],
            [-r, -r],
        ] {
            assert!(has(&marks, at), "{at:?} in {marks:?}");
        }
        engine.selected = Some(2);
        ui.selection_changed();
        let marks = ui.marks(&engine, &vp);
        // x² + x²/4 = 9 where the ellipse meets y = x.
        let m = (36.0f64 / 5.0).sqrt();
        for at in [
            [3.0, 0.0],
            [-3.0, 0.0],
            [0.0, 6.0],
            [0.0, -6.0],
            [m, m],
            [-m, -m],
        ] {
            assert!(has(&marks, at), "{at:?} in {marks:?}");
        }
    }

    #[test]
    fn dragging_a_slider_point_sets_its_sliders() {
        let (engine, vp) = setup(json!([
            {"id": 1, "latex": "a=1"},
            {"id": 2, "latex": "b=2"},
            {"id": 3, "latex": "\\left(a,b\\right)"},
        ]));
        let mut ui = Interaction::default();
        let at = vp.to_screen(1.0, 2.0);
        assert_eq!(ui.press(&engine, &vp, at), Effect::Select(3));
        let to = vp.to_screen(3.004, -1.5);
        assert_eq!(
            ui.moved(&engine, &vp, to),
            Effect::SetSliders(vec![(1, 3.0), (2, -1.5)])
        );
    }

    #[test]
    fn geometry_points_and_gliders_drag() {
        let rows = json!([
            {"id": 1, "latex": "A=\\left(1,2\\right)"},
            {"id": 2, "latex": "s=\\operatorname{segment}\\left(\\left(0,0\\right),\\left(4,0\\right)\\right)"},
            {"id": 3, "latex": "G=\\operatorname{glider}\\left(s,0.25\\right)"},
        ]);
        let mut engine = Engine::default();
        engine.update(&rows);
        let vp = Viewport::new(1000.0, 800.0);
        let mut ui = Interaction::default();
        // Points of plain numbers drag only in geometry.
        let at = vp.to_screen(1.0, 2.0);
        assert_ne!(ui.press(&engine, &vp, at), Effect::Select(1));
        ui.release();
        engine.geometry = true;
        engine.update(&rows);
        assert_eq!(ui.press(&engine, &vp, at), Effect::Select(1));
        assert_eq!(
            ui.moved(&engine, &vp, vp.to_screen(3.0, -1.5)),
            Effect::MovePoint(1, [3.0, -1.5])
        );
        ui.release();
        // A glider follows the mouse along its segment.
        assert_eq!(
            ui.press(&engine, &vp, vp.to_screen(1.0, 0.0)),
            Effect::Select(3)
        );
        assert_eq!(
            ui.moved(&engine, &vp, vp.to_screen(3.0, 1.0)),
            Effect::Glide(3, 0.75)
        );
        // Names are drawn beside points in geometry.
        assert!(engine.names.iter().any(|m| m.label.as_deref() == Some("G")));
    }

    #[test]
    fn dragging_an_initial_point_moves_its_solution() {
        // Plain numbers are rewritten in place; the others stay put.
        let (engine, vp) = setup(json!([
            {"id": 1, "latex": "y'=x-y",
             "seeds": "\\left[\\left(0,1\\right),\\left(2,-3\\right)\\right]"},
        ]));
        assert_eq!(engine.odes.len(), 1);
        assert_eq!(engine.odes[0].starts, vec![vec![0.0, 1.0], vec![2.0, -3.0]]);
        let mut ui = Interaction::default();
        let at = vp.to_screen(2.0, -3.0);
        assert_eq!(ui.press(&engine, &vp, at), Effect::Select(1));
        let to = vp.to_screen(-1.5, 2.004);
        assert_eq!(
            ui.moved(&engine, &vp, to),
            Effect::SetSeeds(
                1,
                "\\left[\\left(0,1\\right),\\left(-1.5,2\\right)\\right]".into()
            )
        );
        ui.release();

        // A point made of sliders drags its sliders, as any point does.
        let (engine, vp) = setup(json!([
            {"id": 1, "latex": "a=1"},
            {"id": 2, "latex": "b=2"},
            {"id": 3, "latex": "y'=y", "seeds": "\\left(a,b\\right)"},
        ]));
        let mut ui = Interaction::default();
        assert_eq!(
            ui.press(&engine, &vp, vp.to_screen(1.0, 2.0)),
            Effect::Select(3)
        );
        assert_eq!(
            ui.moved(&engine, &vp, vp.to_screen(0.0, 0.5)),
            Effect::SetSliders(vec![(1, 0.0), (2, 0.5)])
        );
    }
}
