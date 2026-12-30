//! Glue between the panel and the graph: takes the rows the panel sends,
//! analyzes them with graph-expr, keeps the curves to draw and builds the
//! reply the panel shows (errors, values, slider offers). Kept free of
//! window code so it is tested on every platform.

use crate::deep;
use graph_core::grid::{grid_spacing, line_indices, GridSettings};
use graph_core::scene::VectorDraw;
use graph_core::scene::{DEFAULT_CURVE_WIDTH, DEFAULT_POINT_SIZE, MAJOR_SPACING_LOGICAL};
use graph_core::three::{self, Mesh, View3};
use graph_core::vector::{self, VectorStyle};
use graph_core::{
    Axis, Curve, Equation, Field, Implicit, LineStyle, Mark, Parametric, Plot, PointStyle, Points,
    Polygon, SlopeField, TextAtlas, Vertex, Viewport,
};
use graph_expr::format::{exact_latex, matrix_entry_latex, result_latex, value_latex};
use graph_expr::{
    analyze_angles, wgsl, Cache, ColumnInput, Compare, Fractal, Ink, Interval, Mode, NewValue, Ode,
    Program, RowAnalysis, RowInput, RowKind, Stroke,
};
use graph_render::{Frame3, Shading, Test};
use serde_json::{json, Value};
use std::collections::HashMap;
mod fields;
mod fractals;
mod frame3d;
mod plot;
mod rows_json;
use fields::*;
use rows_json::*;

// The renderer reserves room for exactly the numbers the WGSL reads.
const _: () = assert!(wgsl::MAX_CONSTANTS == graph_render::MAX_CONSTANTS);

/// Combines two hashes into one.
fn mix(a: u64, b: u64) -> u64 {
    (a ^ b.wrapping_mul(0x9e37_79b9_7f4a_7c15)).rotate_left(23)
}

/// The normal helper's shading: Desmos's blue.
const NORMAL_SHADE: &str = "#2d70b3";

/// How much of the colour Desmos lays down inside an inequality.
const SHADE_OPACITY: f32 = 0.4;
/// And inside a polygon, unless the row says otherwise.
const POLYGON_FILL: f64 = 0.4;

/// One curve ready to draw.
pub struct GraphCurve {
    /// The panel row it came from.
    pub row: u64,
    pub program: Program,
    pub axis: Axis,
    /// The Dirac deltas in it, drawn as arrows.
    pub spikes: Vec<graph_expr::Spike>,
    /// Changes when the curve does, so its drawn lines can be kept.
    pub key: u64,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
}

/// The arrows a curve's Dirac deltas draw in view `[x0, x1, y0, y1]`:
/// for each impulse a shaft from the curve, as long as its weight, and
/// two strokes of head. Derivatives of δ have no arrow.
fn spike_arrows(c: &GraphCurve, view: [f64; 4], vp: &Viewport, scale: f32) -> Vec<Vec<[f64; 2]>> {
    let [x0, x1, y0, y1] = view;
    let across = c.axis == Axis::Y;
    let (lo, hi) = if across { (y0, y1) } else { (x0, x1) };
    // World units per pixel along and across the curve's variable.
    let px = (x1 - x0) / vp.width_px.max(1.0) * scale as f64;
    let py = (y1 - y0) / vp.height_px.max(1.0) * scale as f64;
    let (along, up) = if across { (py, px) } else { (px, py) };
    let mut out = Vec::new();
    for s in c.spikes.iter().filter(|s| s.order == 0) {
        let found = graph_expr::compile::impulses(
            &mut |which, t| {
                if which == 0 {
                    s.at.eval(t)
                } else {
                    s.weight.eval(t)
                }
            },
            lo,
            hi,
            0,
        );
        for (r, w) in found.into_iter().flatten() {
            let base = c.program.eval(r);
            if !base.is_finite() || !w.is_finite() || w == 0.0 {
                continue;
            }
            let tip = base + w;
            let head = (10.0 * up).min(0.4 * w.abs());
            let back = tip - head * w.signum();
            let wing = 5.0 * along;
            let pt = |t: f64, v: f64| if across { [v, t] } else { [t, v] };
            out.push(vec![pt(r, base), pt(r, tip)]);
            out.push(vec![pt(r - wing, back), pt(r, tip), pt(r + wing, back)]);
        }
    }
    out
}

/// One parametric or polar curve ready to draw.
pub struct GraphParametric {
    /// The panel row it came from.
    pub row: u64,
    pub x: Program,
    pub y: Program,
    pub domain: (f64, f64),
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
    /// As [`GraphCurve::key`].
    pub key: u64,
}

/// A row's points ready to draw.
pub struct GraphPoints {
    pub row: u64,
    pub points: Vec<[f64; 2]>,
    pub color: [f32; 4],
    pub size: f32,
    pub style: PointStyle,
    pub dots: bool,
    /// Joins the points in order: width and pattern.
    pub line: Option<(f32, LineStyle)>,
    /// The slider variables dragging the point moves, for `(a, b)`.
    pub drag: Option<[Option<String>; 2]>,
    /// For a differential equation's initial point written as plain
    /// numbers: its place among the row's initial points, which dragging
    /// it rewrites.
    pub seed: Option<usize>,
    /// For a point written with plain numbers or a glider: how dragging
    /// moves it (the row is rewritten).
    pub moves: Option<graph_expr::Move>,
}

impl GraphPoints {
    /// Points styled by a row or table column's settings.
    fn styled(row: u64, points: Vec<[f64; 2]>, style: &Value) -> GraphPoints {
        GraphPoints {
            row,
            points,
            color: style_color(style),
            size: point_size(style),
            style: point_style(style),
            dots: style["dots"].as_bool().unwrap_or(true),
            line: style["connect"]
                .as_bool()
                .unwrap_or(false)
                .then(|| (style_width(style), style_line(style))),
            drag: None,
            seed: None,
            moves: None,
        }
    }
}

/// A differential equation ready to draw: its slope or direction field
/// and the solutions from each start.
pub struct GraphOde {
    pub ode: Ode,
    /// Every quantity at each start: x, y, then y' to y⁽ⁿ⁻¹⁾ for an
    /// equation of order n, or a system's t, x and y.
    pub starts: Vec<Vec<f64>>,
    /// Which quantities go across and up.
    pub axes: [usize; 2],
    pub autonomous: bool,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
    /// For a vector field row like `(y, -x)`: how its arrows and flow
    /// lines look, from the row's field menu.
    pub vector: Option<VectorStyle>,
}

/// A number over the plane, such as div F, colored blue where it is
/// negative and red where it is positive.
pub struct GraphHeat {
    pub program: Program,
    pub shader: Option<wgsl::Shader>,
    pub opacity: f32,
}

/// A PDE row's live simulation, with how the row asks it to run and look.
pub struct GraphSim {
    pub row: u64,
    pub sim: std::sync::Mutex<crate::pdesim::Sim>,
    pub playing: bool,
    /// Times real time.
    pub speed: f64,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
    pub opacity: f32,
}

/// A `gravity(m, P, V)` row's bodies being played back.
pub struct GraphOrbit {
    pub row: u64,
    pub sim: std::sync::Mutex<crate::orbits::OrbitSim>,
    pub playing: bool,
    pub speed: f64,
    /// Each body's color and dot size.
    pub colors: Vec<[f32; 4]>,
    pub sizes: Vec<f32>,
    pub width: f32,
    pub style: LineStyle,
    /// How far back the trails reach, in time; None for the whole run.
    pub trail: Option<f64>,
}

/// One polygon ready to draw.
/// A segment, line, circle, angle mark or other geometric object, drawn
/// for the current view (lines reach its edges).
pub struct GraphGeo {
    pub row: u64,
    pub geo: graph_expr::geometry::Geo,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
}

/// What a geometry tool's click landed on; see `Engine::geometry_hit`.
#[derive(Clone, Debug, PartialEq)]
pub struct GeoHit {
    pub at: [f64; 2],
    pub point: Option<u64>,
    pub object: Option<u64>,
    /// How far along the object, as `glider` takes it.
    pub t: Option<f64>,
}

/// A name as text: `A_1` as A₁ and `theta` as θ.
/// The ids of the rows that read a label's ${...} parts.
const LABEL_PROBE_ID: u64 = u64::MAX - 1_000_000;
/// The most points of one row that get a label.
const MAX_LABELS: usize = 200;

/// Every ${...} in the labels shown, once each.
fn label_expressions(rows: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        if !row["showLabel"].as_bool().unwrap_or(false) {
            continue;
        }
        for e in label_parts(row["label"].as_str().unwrap_or("")) {
            if !out.contains(&e) {
                out.push(e);
            }
        }
    }
    out
}

/// The expressions inside ${...} in a label, in order.
fn label_parts(label: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = label;
    while let Some(at) = rest.find("${") {
        let after = &rest[at + 2..];
        let Some(end) = after.find('}') else { break };
        out.push(after[..end].trim().to_owned());
        rest = &after[end + 1..];
    }
    out
}

/// A label with each ${...} replaced by its value.
fn fill_label(label: &str, values: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = label;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[at..]);
            return out;
        };
        let key = after[..end].trim();
        out.push_str(values.get(key).map_or("undefined", String::as_str));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// A number as a label shows it: at most four decimals, and a real minus.
fn label_number(v: f64) -> String {
    if !v.is_finite() {
        return "undefined".into();
    }
    let s = if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let s = if s == "-0" { "0".to_owned() } else { s };
    s.replace('-', "\u{2212}")
}

/// What a label's ${...} comes to.
fn label_value(r: &RowAnalysis) -> String {
    match &r.value {
        Some(graph_expr::Value::Number(v)) => label_number(*v),
        Some(graph_expr::Value::Point(x, y)) => {
            format!("({}, {})", label_number(*x), label_number(*y))
        }
        Some(graph_expr::Value::Numbers(xs)) => format!(
            "[{}]",
            xs.iter()
                .map(|x| label_number(*x))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => "undefined".into(),
    }
}

fn point_name(name: &str) -> String {
    let (base, sub) = name.split_once('_').unwrap_or((name, ""));
    let base: String = match graph_expr::lexer::greek_char(base) {
        Some(g) => g.to_string(),
        None => base.to_owned(),
    };
    let sub: String = sub
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_u32(0x2080 + d).unwrap_or(c),
            None => c,
        })
        .collect();
    base + &sub
}

/// Whether `p` is inside a polygon, by counting crossings.
fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = poly.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

pub struct GraphPolygon {
    /// The row that drew it, or None for a matrix picture's shading.
    pub row: Option<u64>,
    pub points: Vec<[f64; 2]>,
    pub color: [f32; 4],
    pub fill: f32,
    pub width: f32,
    pub style: LineStyle,
}

/// One implicit equation or inequality ready to draw: its boundary is
/// traced on the CPU, and the shading, when it has any, on the GPU.
pub struct GraphRegion {
    /// The panel row it came from.
    pub row: u64,
    pub program: Program,
    pub compare: Compare,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
    /// Dashed only because the inequality is strict (< or >): the GPU dashes
    /// it itself, so it needn't be traced on the CPU.
    pub strict_dash: bool,
    /// The relation as WGSL, when the GPU can evaluate it.
    pub shader: Option<wgsl::Shader>,
    /// As [`GraphCurve::key`].
    pub key: u64,
}

impl GraphRegion {
    /// Whether the GPU draws this boundary. It can when it has the relation
    /// as a shader and the line is solid; a dashed or dotted boundary has
    /// to be traced on the CPU, which gives a path to run the pattern along.
    fn boundary_on_gpu(&self) -> bool {
        self.shader.is_some() && (self.style == LineStyle::Solid || self.strict_dash)
    }
}

/// A complex function `f(z)` ready to draw: as domain coloring on the GPU,
/// or as the image of the view's grid lines under f.
pub struct GraphComplex {
    pub re: Program,
    pub im: Program,
    /// The function as WGSL, when the GPU can evaluate it. Without it the
    /// grid is drawn instead.
    pub shader: Option<wgsl::Shader>,
    /// The row's Grid choice in its style menu.
    pub grid: bool,
    /// How opaque the coloring is.
    pub opacity: f32,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
    /// As [`GraphCurve::key`].
    pub key: u64,
}

impl GraphComplex {
    fn colors(&self) -> bool {
        !self.grid && self.shader.is_some()
    }
}

/// How much of a row's opacity its complex coloring gets, so the grid
/// shows faintly through it.
const COLORING_OPACITY: f32 = 0.88;

/// How much of the faded lines a warped grid's horizontal lines get, so
/// they read apart from the vertical ones.
const GRID_IM_ALPHA: f32 = 0.45;

/// One grid line of the view, carried through a complex function.
struct GridLine<'a> {
    of: &'a GraphComplex,
    /// A line of constant real part (x = `at`), or else of imaginary part.
    vertical: bool,
    at: f64,
    /// The other coordinate's range along the line.
    domain: (f64, f64),
    key: u64,
}

/// How opaque a shaded solid is by default, as a share of its row's
/// opacity. Its row's Fill slider changes it.
const SOLID_OPACITY: f32 = 0.4;
/// How opaque surfaces are with "Translucent surfaces" on.
const TRANSLUCENT: f32 = 0.55;
/// How much wider the selected row's 3D curves and points are drawn.
const SELECTED_WIDTH: f32 = 1.6;

/// What a surface in a 3D graph is.
pub enum Shape {
    /// `z = f(x, y)`.
    Explicit(Program),
    /// `f(x, y, z) = 0`.
    Implicit(Program),
    /// The translucent solid where `f(x, y, z) < 0`, or `> 0` when
    /// `above`.
    Solid { program: Program, above: bool },
    /// A polygon's fill, by its corners.
    Polygon(Vec<[f64; 3]>),
    /// A shaded box: its low and high end on each axis.
    Box([[f64; 2]; 3]),
    /// `(x(u, v), y(u, v), z(u, v))`.
    Parametric {
        x: Program,
        y: Program,
        z: Program,
        u: (f64, f64),
        v: (f64, f64),
    },
    /// Flat pieces filled without outlines, such as a solid's slices.
    Facets(Vec<Vec<[f64; 3]>>),
    /// A number over space shown on the plane where coordinate `axis` is
    /// `at`, blue below 0 and red above.
    Slice {
        program: Program,
        axis: usize,
        at: f64,
    },
}

/// One surface ready to draw in a 3D graph.
pub struct GraphSurface {
    /// The row it belongs to.
    pub row: u64,
    pub shape: Shape,
    pub color: [f32; 4],
    /// As [`GraphCurve::key`].
    pub key: u64,
}

/// A vector field in space: arrows on a lattice through the box, and
/// flow lines when the row asks for them.
pub struct GraphField3 {
    pub f: [Program; 3],
    pub style: VectorStyle,
    pub color: [f32; 4],
    pub width: f32,
}

/// A row's points in a 3D graph.
pub struct GraphPoints3 {
    pub row: u64,
    pub points: Vec<[f64; 3]>,
    /// The slider variables dragging the point moves, for `(a, b, c)`.
    pub drag: Option<[Option<String>; 3]>,
    pub color: [f32; 4],
    pub size: f32,
}

/// A line through points in space, such as a system's trajectory.
pub struct GraphPath3 {
    pub row: u64,
    pub points: Vec<[f64; 3]>,
    pub color: [f32; 4],
    pub width: f32,
}

/// `lyapunov(f)`: the Lyapunov exponent of x → f(r, x) for each r across
/// the view, worked out for the view as it is drawn.
pub struct GraphLyapunov {
    pub row: u64,
    pub program: graph_expr::Program,
    pub start: f64,
    pub color: [f32; 4],
    pub width: f32,
    pub style: LineStyle,
}

/// How big a section's or an orbit's dots are when the row doesn't say:
/// thousands of them, so far smaller than a point's.
const CLOUD_DOT: f32 = 2.5;

/// A polygon's outline in a 3D graph (its fill is a surface).
pub struct GraphPolygon3 {
    pub row: u64,
    pub corners: Vec<[f64; 3]>,
    pub color: [f32; 4],
    pub width: f32,
}

/// A curve in a 3D graph, traced by t.
pub struct GraphCurve3 {
    pub row: u64,
    pub x: Program,
    pub y: Program,
    pub z: Program,
    pub domain: (f64, f64),
    pub color: [f32; 4],
    pub width: f32,
}

/// One fractal row ready to draw.
pub struct GraphFractal {
    pub fractal: Fractal,
    /// A bifurcation diagram's function as WGSL.
    pub shader: Option<wgsl::Shader>,
    /// A recurrence's step and start as WGSL.
    pub formula: Option<wgsl::RecurrenceShader>,
    /// The same, for following a reference orbit when zoomed in deep.
    pub perturb: Option<wgsl::PerturbShader>,
    /// `mandelbrot()` and `julia(c)` as typed recurrences, which extreme
    /// zoom draws them as.
    pub twin: Option<graph_expr::Recurrence>,
    pub color: [f32; 4],
    pub style: FractalStyle,
}

/// How a fractal row's colours are chosen in its style menu.
#[derive(Clone, Debug, PartialEq)]
pub struct FractalStyle {
    /// None keeps the row's own colour, as `mandelbrot()` draws it.
    pub palette: Option<graph_render::Palette>,
    /// Set in the menu; otherwise more as the view zooms in.
    pub iterations: Option<u32>,
    pub bailout: f64,
    /// Colour by how fast points settle rather than escape.
    pub converge: bool,
    /// 3D fractals: colour by how near each orbit comes to the origin (the
    /// orbit trap) rather than by escape time.
    pub trap: bool,
}

/// The gradient a fractal gets until its row picks another.
pub const DEFAULT_GRADIENT: [(&str, f32); 5] = [
    ("#000764", 0.0),
    ("#206bcb", 0.16),
    ("#edffff", 0.42),
    ("#ffaa00", 0.6425),
    ("#000200", 0.8575),
];
/// Iterations for one pass through the gradient, until the row says.
pub const DEFAULT_CYCLE: f64 = 20.0;
pub const DEFAULT_BAILOUT: f64 = 256.0;

impl FractalStyle {
    /// The row's `fractal` settings. `formula` rows always get a gradient
    /// (the default one until chosen); `settles` is the guess at whether
    /// a formula's points settle rather than escape, for when the row
    /// hasn't chosen.
    pub fn read(row: &Value, formula: bool, settles: bool) -> FractalStyle {
        let s = &row["fractal"];
        let rgb = |hex: &str| {
            let c = parse_color(hex, 1.0);
            [c[0], c[1], c[2]]
        };
        let mut stops: Vec<([f32; 3], f32)> = s["stops"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|stop| {
                        let at = stop["at"].as_f64()?.clamp(0.0, 1.0) as f32;
                        Some((rgb(stop["color"].as_str()?), at))
                    })
                    .collect()
            })
            .unwrap_or_default();
        stops.sort_by(|a, b| a.1.total_cmp(&b.1));
        stops.truncate(graph_render::MAX_STOPS);
        if stops.is_empty() && formula {
            stops = DEFAULT_GRADIENT
                .iter()
                .map(|(c, at)| (rgb(c), *at))
                .collect();
        }
        let converge = match s["mode"].as_str() {
            Some("converge") => true,
            Some("escape") => false,
            _ => settles,
        };
        let palette = (!stops.is_empty()).then(|| graph_render::Palette {
            stops,
            interior: parse_color(s["interior"].as_str().unwrap_or("#000000"), 1.0),
            cycle: s["cycle"].as_f64().unwrap_or(DEFAULT_CYCLE).max(0.0) as f32,
            offset: s["offset"].as_f64().unwrap_or(0.0) as f32,
            scale: match s["scale"].as_str() {
                Some("log") => graph_render::Scale::Log,
                Some("sqrt") => graph_render::Scale::Sqrt,
                _ => graph_render::Scale::Linear,
            },
            smooth: s["smooth"].as_bool().unwrap_or(true),
            // Settling points are told apart by which root they reach.
            by_root: converge && s["byRoot"].as_bool().unwrap_or(true),
        });
        FractalStyle {
            palette,
            iterations: s["iterations"]
                .as_f64()
                .filter(|n| *n >= 1.0)
                .map(|n| n.min(100_000.0) as u32),
            bailout: s["bailout"]
                .as_f64()
                .filter(|b| *b > 0.0)
                .unwrap_or(DEFAULT_BAILOUT),
            converge,
            trap: s["color3"].as_str() != Some("escape"),
        }
    }
}

/// Whether a 3D fractal hides the box point `b` from the camera: a ray
/// marched from the camera toward it, by the fractals' distance estimates.
/// Each estimate spends one of `budget`; once it runs out, nothing more
/// counts as hidden.
fn fractal_hides(
    view: &View3,
    fractals: &[(&graph_expr::Recurrence3, &graph_render::Fractal3)],
    b: [f64; 3],
    budget: &std::cell::Cell<u32>,
) -> bool {
    let (axes, _, eye_distance) = view.camera();
    let eye = axes[2].map(|v| v * eye_distance);
    let to = [b[0] - eye[0], b[1] - eye[1], b[2] - eye[2]];
    let length = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
    let dir = to.map(|v| v / length);
    // Stop short of the number's own spot, which may sit on the surface.
    fractal_march(view, fractals, eye, dir, length - 0.03, 24, budget).is_some()
}

/// How far along the ray from `eye` (box coordinates, `dir` of length 1)
/// the first 3D fractal surface is, within `end`: marched by the fractals'
/// distance estimates until within a pixel. Each estimate spends one of
/// `budget`; once it runs out the ray counts as clear.
fn fractal_march(
    view: &View3,
    fractals: &[(&graph_expr::Recurrence3, &graph_render::Fractal3)],
    eye: [f64; 3],
    dir: [f64; 3],
    end: f64,
    iterations: u32,
    budget: &std::cell::Cell<u32>,
) -> Option<f64> {
    march_ray(view, fractals, eye, dir, end, iterations, 1.5, budget).hit
}

/// What a march along one ray found: where it met the surface, and the
/// nearest it came to it (`t`, distance in box units) on the way.
struct March {
    hit: Option<f64>,
    closest: Option<(f64, f64)>,
}

/// The 3D fractals' distance estimate at box point `b`, in box units.
fn fractal_gap(
    view: &View3,
    fractals: &[(&graph_expr::Recurrence3, &graph_render::Fractal3)],
    b: [f64; 3],
    iterations: u32,
    h: f64,
) -> f64 {
    let largest = view.half.iter().fold(0.0f64, |a, &v| a.max(v));
    let p = [0, 1, 2].map(|i| view.center[i] + b[i] * view.half[i]);
    fractals
        .iter()
        .map(|(r, f)| {
            r.distance(
                p,
                f.iterations.min(iterations),
                f.bailout as f64,
                (h * largest).max(1e-12),
            ) / largest
        })
        .fold(f64::INFINITY, f64::min)
}

#[allow(clippy::too_many_arguments)]
fn march_ray(
    view: &View3,
    fractals: &[(&graph_expr::Recurrence3, &graph_render::Fractal3)],
    eye: [f64; 3],
    dir: [f64; 3],
    end: f64,
    iterations: u32,
    pixels: f64,
    budget: &std::cell::Cell<u32>,
) -> March {
    let (_, focal, _) = view.camera();
    let mut found = March {
        hit: None,
        closest: None,
    };
    // Where the ray enters and leaves the box (or the open world).
    let r = view.reach;
    let (mut t, mut out) = (0.06f64, end);
    for i in 0..3 {
        if dir[i].abs() > 1e-12 {
            let a = (-r - eye[i]) / dir[i];
            let c = (r - eye[i]) / dir[i];
            t = t.max(a.min(c));
            out = out.min(a.max(c));
        } else if eye[i].abs() > r {
            return found;
        }
    }
    // As the GPU does: a camera inside the set (zoomed in close in the
    // open world) looks on through the solid part to where space opens.
    if view.is_world() {
        let start = t;
        let mut inside = 0;
        while t < out && budget.get() >= fractals.len() as u32 {
            budget.set(budget.get() - fractals.len() as u32);
            let b = [0, 1, 2].map(|i| eye[i] + dir[i] * t);
            let eps = t / focal * pixels;
            if fractal_gap(view, fractals, b, iterations, eps) >= eps {
                break;
            }
            inside += 1;
            if inside >= 96 {
                t = start;
                break;
            }
            t += (t * 0.04).max(0.005);
        }
    }
    for _ in 0..240 {
        if t >= out || budget.get() < fractals.len() as u32 {
            return found;
        }
        budget.set(budget.get() - fractals.len() as u32);
        let b = [0, 1, 2].map(|i| eye[i] + dir[i] * t);
        let eps = t / focal * pixels;
        let nearest = fractal_gap(view, fractals, b, iterations, eps);
        if found.closest.is_none_or(|(_, d)| nearest < d) {
            found.closest = Some((t, nearest));
        }
        if nearest < eps {
            found.hit = Some(t);
            return found;
        }
        // As the GPU does: short steps in the open world, where rays start
        // far from the set and its distance estimate runs high there.
        t += (nearest * 0.9).min(if view.is_world() { 0.5 } else { f64::INFINITY });
    }
    found
}

/// The surface point nearest box point `b`, by a few steps down the
/// distance estimate's slope, if one lies within the box and near `b`.
fn settle_on_surface(
    view: &View3,
    fractals: &[(&graph_expr::Recurrence3, &graph_render::Fractal3)],
    mut b: [f64; 3],
    iterations: u32,
    budget: &std::cell::Cell<u32>,
) -> Option<[f64; 3]> {
    let (_, focal, eye) = view.camera();
    // Within half a pixel at the box's middle.
    let close = eye / focal * 0.5;
    let start = b;
    for _ in 0..12 {
        let cost = 7 * fractals.len() as u32;
        if budget.get() < cost {
            return None;
        }
        budget.set(budget.get() - cost);
        let d = fractal_gap(view, fractals, b, iterations, close);
        if d < close {
            let moved = (0..3)
                .map(|i| (b[i] - start[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            let inside = b.iter().all(|v| v.abs() <= view.reach);
            return (inside && moved < 0.5).then_some(b);
        }
        let step = (d * 0.25).max(close);
        let slope = [0, 1, 2].map(|i| {
            let (mut up, mut down) = (b, b);
            up[i] += step;
            down[i] -= step;
            fractal_gap(view, fractals, up, iterations, close)
                - fractal_gap(view, fractals, down, iterations, close)
        });
        let size = slope.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !(size > 0.0) || !d.is_finite() {
            return None;
        }
        b = [0, 1, 2].map(|i| b[i] - slope[i] / size * d * 0.9);
    }
    None
}

/// A gradient from the row's colour, for `mandelbrot()` and `julia()`
/// rows without one of their own when extreme zoom draws them: dark far
/// out, the colour itself near the set, and the set solid.
fn row_color_palette(color: [f32; 4]) -> graph_render::Palette {
    let mix = |t: f32, to: f32| [0, 1, 2].map(|i| color[i] + (to - color[i]) * t);
    graph_render::Palette {
        stops: vec![
            (mix(0.85, 1.0), 0.0),
            (color[..3].try_into().unwrap_or([0.0; 3]), 0.5),
            (mix(0.6, 0.0), 1.0),
        ],
        interior: color,
        cycle: DEFAULT_CYCLE as f32,
        offset: 0.0,
        scale: graph_render::Scale::Linear,
        smooth: true,
        by_root: false,
    }
}

/// Whether most points settle under a recurrence rather than escape, from
/// a coarse look over the plane around 0: Newton's method settles, the
/// Mandelbrot set escapes.
pub fn mostly_settles(r: &graph_expr::Recurrence) -> bool {
    let (mut settled, mut escaped) = (0, 0);
    for i in 0..9 {
        for j in 0..9 {
            let p = [-2.0 + 0.5 * i as f64 + 0.01, -2.0 + 0.5 * j as f64 + 0.013];
            let mut z = r.first(p);
            let mut prev = [0.0, 0.0];
            for n in 0..60 {
                let next = r.next(z, p, prev, n as f64);
                let moved = (next[0] - z[0]).powi(2) + (next[1] - z[1]).powi(2);
                prev = z;
                z = next;
                if !(z[0].is_finite() && z[1].is_finite()) || z[0].hypot(z[1]) > DEFAULT_BAILOUT {
                    escaped += 1;
                    break;
                }
                if moved < 1e-10 {
                    settled += 1;
                    break;
                }
            }
        }
    }
    settled > escaped
}

/// A region's field, in the form graph-core traces.
struct RegionField<'a>(&'a Program);

impl Field for RegionField<'_> {
    fn value(&self, x: f64, y: f64) -> f64 {
        self.0.eval2(x, y)
    }

    fn range(&self, x: (f64, f64), y: (f64, f64)) -> Option<(f64, f64)> {
        let bound = self
            .0
            .eval_interval(Interval::new(x.0, x.1), Interval::new(y.0, y.1));
        (!bound.is_empty()).then_some((bound.lo, bound.hi))
    }
}

impl Engine {
    /// The smallest box round every flat point and polygon drawn, for Zoom
    /// Fit: x from, x to, y from, y to.
    pub fn data_bounds(&self) -> Option<[f64; 4]> {
        let mut b = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        let mut any = false;
        let mut add = |p: &[f64; 2]| {
            if p[0].is_finite() && p[1].is_finite() {
                b = [
                    b[0].min(p[0]),
                    b[1].max(p[0]),
                    b[2].min(p[1]),
                    b[3].max(p[1]),
                ];
                any = true;
            }
        };
        self.points
            .iter()
            .flat_map(|g| &g.points)
            .for_each(&mut add);
        self.polygons
            .iter()
            .flat_map(|g| &g.points)
            .for_each(&mut add);
        any.then_some(b)
    }
}

#[derive(Default)]
pub struct Engine {
    pub curves: Vec<GraphCurve>,
    pub parametrics: Vec<GraphParametric>,
    pub regions: Vec<GraphRegion>,
    pub complex: Vec<GraphComplex>,
    pub points: Vec<GraphPoints>,
    pub polygons: Vec<GraphPolygon>,
    pub geos: Vec<GraphGeo>,
    /// In geometry, the names of points defined by rows, drawn beside them.
    pub names: Vec<graph_core::scene::Mark>,
    pub odes: Vec<GraphOde>,
    pub heats: Vec<GraphHeat>,
    pub fields3: Vec<GraphField3>,
    pub surfaces: Vec<GraphSurface>,
    pub points3: Vec<GraphPoints3>,
    pub curves3: Vec<GraphCurve3>,
    pub polygons3: Vec<GraphPolygon3>,
    pub paths3: Vec<GraphPath3>,
    pub lyapunovs: Vec<GraphLyapunov>,
    pub fractals: Vec<GraphFractal>,
    /// Flat or 3D, as the panel last said.
    pub mode: Mode,
    /// A geometry graph (a flat one with geometry's tools): points written
    /// with plain numbers can be dragged, and points show their names.
    pub geometry: bool,
    /// A physics graph: flat, with the physics tools; its scene's handle
    /// points (plain numbers) drag as in geometry.
    pub physics: bool,
    /// Surface meshes for the current view, by surface and range.
    /// The bool is true for a draft mesh (see `mesh_draft`).
    meshes: Vec<(u64, Mesh, bool)>,
    /// The 3D points' and curves' lines, by rows and range. They are in box
    /// coordinates, so turning the box keeps them.
    lines3: Option<(u64, Vec<three::LineVertex>)>,
    /// The LaTeX of every row, in order, as last received.
    pub latex: Vec<String>,
    /// The row selected in the panel, whose curves show points of interest.
    pub selected: Option<u64>,
    /// The row defining each slider variable.
    pub sliders: HashMap<String, u64>,
    /// Bumped on every update, so cached work knows the rows changed.
    pub generation: u64,
    /// Variable values from the last update, reused where unchanged.
    cache: Cache,
    /// The wrench menu's settings: the grid, the axes and degree mode.
    pub grid: GridSettings,
    /// Whether `cache` holds values worked out in degrees.
    cache_degrees: bool,
    /// The random seed `cache` was worked out with.
    cache_seed: u64,
    /// The wrench menu's axis steps and normal curve, worked out.
    pub axes: crate::axes::Resolved,
    /// Evenly spread flow lines of vector fields, by field and view.
    streamlines: std::sync::Mutex<Vec<(u64, std::sync::Arc<Vec<Vec<[f64; 2]>>>)>>,
    /// The x and y ranges last plotted, which heat maps scale their
    /// colors to.
    last_view: std::sync::Mutex<Option<[f64; 4]>>,
    /// Extreme zoom's centre with all its digits, while the view is that
    /// deep: `fractals` then takes its origin as an offset from it.
    pub anchor: Option<deep::Anchor>,
    /// The view is moving: fractals draw one sample per pixel, quickly,
    /// and smooth again once it stops.
    pub fractal_draft: bool,
    /// The graph is changing frame after frame (a slider dragged or
    /// playing, a zoom): equations in space and solids are meshed on a
    /// coarser grid, an eighth of the work, and again in full once it stops.
    pub mesh_draft: bool,
    /// The last reference orbit worked out with more digits than f64,
    /// kept while it stays in view, as it is slow to work out.
    deep_orbit: std::sync::Mutex<Option<deep::CachedOrbit>>,
    /// Live simulations of PDE rows, kept across updates so a slider
    /// moved mid-run carries on from where it got to.
    pub sims: Vec<GraphSim>,
    /// `gravity(m, P, V)` rows, kept across updates like `sims`.
    pub orbits: Vec<GraphOrbit>,
}

impl Engine {
    /// Takes the panel's `rows` array, re-analyzes everything and returns the
    /// per-row results for the panel as a JSON array.
    pub fn update(&mut self, rows: &Value) -> Value {
        let rows: &[Value] = rows.as_array().map_or(&[], Vec::as_slice);
        let inputs: Vec<RowInput> = rows
            .iter()
            .map(|r| RowInput {
                id: r["id"].as_u64().unwrap_or(0),
                latex: r["latex"].as_str().unwrap_or("").to_owned(),
                domain: match (r["domain"][0].as_str(), r["domain"][1].as_str()) {
                    (Some(lo), Some(hi)) => Some([lo.to_owned(), hi.to_owned()]),
                    _ => None,
                },
                table: r["table"].as_array().map(|columns| {
                    columns
                        .iter()
                        .map(|c| ColumnInput {
                            header: c["header"].as_str().unwrap_or("").to_owned(),
                            cells: c["cells"]
                                .as_array()
                                .map_or(&[][..], Vec::as_slice)
                                .iter()
                                .map(|cell| cell.as_str().unwrap_or("").to_owned())
                                .collect(),
                        })
                        .collect()
                }),
                matrix: r["matrix"].as_array().map(|grid| {
                    grid.iter()
                        .map(|cells| {
                            cells
                                .as_array()
                                .map_or(&[][..], Vec::as_slice)
                                .iter()
                                .map(|c| c.as_str().unwrap_or("").to_owned())
                                .collect()
                        })
                        .collect()
                }),
                transform: r["transform"].as_f64(),
                stats: stat_options(&r["stats"]),
                tool: tool_options(&r["tool"]),
                seeds: r["seeds"].as_str().map(str::to_owned),
                axes: crate::solve::ode_axes(&r["axes"]),
                start: crate::solve::ode_start(&r["start"]),
                section: section_input(&r["section"]),
                derivs: r["derivs"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .map(|d| d.as_str().unwrap_or("").to_owned())
                    .collect(),
            })
            .collect();
        // Rows that carry on the row above with =, < or > are steps of
        // working: they draw nothing, and are checked instead.
        let step_rows: Vec<bool> = inputs.iter().map(|r| is_step(&r.latex)).collect();
        let checks = check_rows(&inputs, &step_rows);
        let mut inputs = inputs;
        for (input, step) in inputs.iter_mut().zip(&step_rows) {
            if *step {
                input.latex.clear();
            }
        }
        // Values worked out in radians mean nothing in degrees.
        graph_expr::set_random_seed(self.grid.random_seed);
        if self.cache_seed != self.grid.random_seed {
            self.cache = Cache::default();
            self.cache_seed = self.grid.random_seed;
        }
        if self.cache_degrees != self.grid.degrees {
            self.cache = Cache::default();
            self.cache_degrees = self.grid.degrees;
        }
        // The wrench menu's steps may name variables, so they are read as
        // rows after the panel's.
        let panel_rows = inputs.len();
        let mut inputs = inputs;
        if self.mode == Mode::Flat {
            inputs.extend(crate::axes::probes(&self.grid.axes));
        }
        // ${...} in point labels are read the same way.
        let label_exprs = label_expressions(rows);
        let probes_at = inputs.len();
        inputs.extend(label_exprs.iter().enumerate().map(|(i, e)| RowInput {
            id: LABEL_PROBE_ID + i as u64,
            latex: format!("\\left({e}\\right)"),
            ..Default::default()
        }));
        let mut results = analyze_angles(&inputs, &mut self.cache, self.mode, self.grid.degrees);
        let label_values: HashMap<String, String> = label_exprs
            .iter()
            .zip(&results[probes_at..])
            .map(|(e, r)| (e.clone(), label_value(r)))
            .collect();
        self.axes = crate::axes::resolve(&self.grid.axes, &results[panel_rows..probes_at]);
        results.truncate(panel_rows);
        inputs.truncate(panel_rows);

        self.latex = inputs.iter().map(|r| r.latex.clone()).collect();
        self.generation += 1;
        self.sliders = results
            .iter()
            .filter_map(|r| match (&r.kind, r.slider) {
                (RowKind::Variable(name), Some(_)) => Some((name.clone(), r.id)),
                _ => None,
            })
            .collect();
        // A row whose color is a name, as `c` for c = rgb(255, 0, 0), takes
        // that row's color.
        let named_colors: HashMap<String, String> = results
            .iter()
            .filter_map(|r| match (&r.kind, r.colors.first()) {
                (RowKind::Variable(name), Some(c)) => {
                    Some((name.clone(), graph_expr::colors::hex(*c)))
                }
                _ => None,
            })
            .collect();
        let recolored: Vec<Value>;
        let rows: &[Value] = if named_colors.is_empty()
            || rows
                .iter()
                .all(|r| r["colorLatex"].as_str().is_none_or(str::is_empty))
        {
            rows
        } else {
            recolored = rows
                .iter()
                .map(|r| {
                    let named = r["colorLatex"]
                        .as_str()
                        .and_then(|l| graph_expr::parse(l).ok())
                        .and_then(|s| match s {
                            graph_expr::ast::Statement::Expr(graph_expr::ast::Expr::Var(n)) => {
                                named_colors.get(&n).cloned()
                            }
                            _ => None,
                        });
                    match named {
                        Some(hex) => {
                            let mut r = r.clone();
                            r["color"] = Value::String(hex);
                            r
                        }
                        None => r.clone(),
                    }
                })
                .collect();
            &recolored
        };
        self.curves.clear();
        self.parametrics.clear();
        self.regions.clear();
        self.complex.clear();
        self.points.clear();
        self.polygons.clear();
        self.geos.clear();
        self.names.clear();
        self.odes.clear();
        self.heats.clear();
        self.fields3.clear();
        self.surfaces.clear();
        self.points3.clear();
        self.curves3.clear();
        self.polygons3.clear();
        self.paths3.clear();
        self.lyapunovs.clear();
        self.fractals.clear();
        let mut old_sims: Vec<GraphSim> = std::mem::take(&mut self.sims);
        for (row, result) in rows.iter().zip(&results) {
            if let Some(spec) = &result.pde {
                if !(row["hidden"].as_bool().unwrap_or(false)
                    || row["folderHidden"].as_bool().unwrap_or(false))
                {
                    let sim = match old_sims.iter().position(|g| g.row == result.id) {
                        Some(i) => {
                            let old = old_sims.swap_remove(i);
                            let mut sim = old.sim.into_inner().unwrap_or_else(|e| e.into_inner());
                            if sim.key == crate::pdesim::reset_key(spec) {
                                if sim.spec != *spec {
                                    sim.retune(spec.clone());
                                }
                                sim
                            } else {
                                crate::pdesim::Sim::new(spec.clone())
                            }
                        }
                        None => crate::pdesim::Sim::new(spec.clone()),
                    };
                    let settings = &row["sim"];
                    let mut sim = sim;
                    let end = settings["end"]
                        .as_f64()
                        .unwrap_or(spec.t0 + crate::pdesim::DEFAULT_SPAN);
                    if end != sim.end {
                        sim.set_end(end);
                    }
                    self.sims.push(GraphSim {
                        row: result.id,
                        sim: std::sync::Mutex::new(sim),
                        // Nothing runs until Play is pressed.
                        playing: settings["playing"].as_bool().unwrap_or(false),
                        speed: settings["speed"].as_f64().unwrap_or(1.0).clamp(0.0, 1000.0),
                        color: style_color(row),
                        width: style_width(row),
                        style: style_line(row),
                        opacity: row["opacity"]
                            .as_f64()
                            .map_or(1.0, |o| o.clamp(0.0, 1.0) as f32),
                    });
                }
            }
        }
        let mut old_orbits: Vec<GraphOrbit> = std::mem::take(&mut self.orbits);
        for (row, result) in rows.iter().zip(&results) {
            let Some(spec) = &result.orbit else { continue };
            if row["hidden"].as_bool().unwrap_or(false)
                || row["folderHidden"].as_bool().unwrap_or(false)
            {
                continue;
            }
            let settings = &row["sim"];
            let end = settings["end"]
                .as_f64()
                .filter(|e| *e > 0.0)
                .unwrap_or(graph_expr::nbody::DEFAULT_SPAN);
            let sim = match old_orbits.iter().position(|g| g.row == result.id) {
                Some(i) => {
                    let mut sim = old_orbits
                        .swap_remove(i)
                        .sim
                        .into_inner()
                        .unwrap_or_else(|e| e.into_inner());
                    sim.update(spec, end);
                    sim
                }
                None => crate::orbits::OrbitSim::new(spec.clone(), end),
            };
            let opacity = row["opacity"].as_f64().unwrap_or(1.0);
            self.orbits.push(GraphOrbit {
                row: result.id,
                sim: std::sync::Mutex::new(sim),
                playing: settings["playing"].as_bool().unwrap_or(false),
                speed: settings["speed"].as_f64().unwrap_or(1.0).clamp(0.0, 1000.0),
                colors: crate::orbits::body_colors(
                    row["color"].as_str().unwrap_or("#c74440"),
                    spec.len(),
                )
                .iter()
                .map(|c| parse_color(c, opacity))
                .collect(),
                sizes: crate::orbits::body_sizes(&spec.masses),
                trail: settings["trail"].as_f64().filter(|l| *l > 0.0),
                width: style_width(row),
                style: style_line(row),
            });
        }
        for (row, result) in rows.iter().zip(&results) {
            if row["hidden"].as_bool().unwrap_or(false)
                || row["folderHidden"].as_bool().unwrap_or(false)
            {
                continue;
            }
            let (color, width, style) = (style_color(row), style_width(row), style_line(row));
            for curve in &result.curves {
                self.curves.push(GraphCurve {
                    row: result.id,
                    program: curve.program.clone(),
                    axis: match curve.axis {
                        graph_expr::Axis::X => Axis::X,
                        graph_expr::Axis::Y => Axis::Y,
                    },
                    spikes: curve.spikes.clone(),
                    key: mix(curve.program.fingerprint(), curve.axis as u64),
                    color,
                    width,
                    style,
                });
            }
            // With a section on, the dots replace the solution curves.
            let starts: Vec<Vec<f64>> = match &result.section {
                Some(_) => Vec::new(),
                None => result.seeds.iter().map(|s| s.state.clone()).collect(),
            };
            let flat = self.mode == Mode::Flat;
            let cloud_size = row["pointSize"]
                .as_f64()
                .map_or(CLOUD_DOT, |s| s.clamp(1.0, 40.0) as f32);
            if let Some(section) = &result.section {
                if flat {
                    let [a, b] = result.ode_axes;
                    let points: Vec<[f64; 2]> = section
                        .points
                        .iter()
                        .filter_map(|q| Some([*q.get(a)?, *q.get(b)?]))
                        .collect();
                    let mut dots = GraphPoints::styled(result.id, points, row);
                    dots.size = cloud_size;
                    dots.dots = true;
                    dots.line = None;
                    self.points.push(dots);
                } else {
                    let points: Vec<[f64; 3]> = section
                        .points
                        .iter()
                        .filter(|q| q.len() == 4)
                        .map(|q| [q[1], q[2], q[3]])
                        .collect();
                    self.points3.push(GraphPoints3 {
                        row: result.id,
                        points,
                        drag: None,
                        color,
                        size: cloud_size,
                    });
                }
            }
            for path in &result.paths3 {
                self.paths3.push(GraphPath3 {
                    row: result.id,
                    points: path.clone(),
                    color,
                    width,
                });
            }
            if !result.cloud.is_empty() {
                let mut dots = GraphPoints::styled(result.id, result.cloud.clone(), row);
                dots.size = cloud_size;
                dots.dots = true;
                dots.line = None;
                self.points.push(dots);
            }
            if let Some(l) = &result.lyapunov {
                self.lyapunovs.push(GraphLyapunov {
                    row: result.id,
                    program: l.program.clone(),
                    start: l.start,
                    color,
                    width,
                    style,
                });
            }
            for ode in result.odes.iter().filter(|_| flat) {
                self.odes.push(GraphOde {
                    ode: ode.clone(),
                    starts: starts.clone(),
                    axes: result.ode_axes,
                    autonomous: result.ode_autonomous,
                    color,
                    width,
                    style,
                    vector: result.vector_field.then(|| vector_style(&row["field"])),
                });
            }
            // Each initial point is a dot of its own, so it can be dragged.
            // (In space, the starts are the row's 3D points.)
            for (i, seed) in result.seeds.iter().enumerate().filter(|_| flat) {
                let mut dot = GraphPoints::styled(result.id, vec![seed.at], row);
                dot.dots = true;
                dot.line = None;
                dot.drag = seed.drag.clone();
                dot.seed = result.seeds_fixed.then_some(i);
                self.points.push(dot);
            }
            let solid_fill = row["fillOpacity"]
                .as_f64()
                .map_or(SOLID_OPACITY, |f| f.clamp(0.0, 1.0) as f32);
            for p in &result.parametrics {
                self.parametrics.push(GraphParametric {
                    row: result.id,
                    x: p.x.clone(),
                    y: p.y.clone(),
                    domain: p.domain,
                    color,
                    width,
                    style,
                    key: mix(
                        mix(p.x.fingerprint(), p.y.fingerprint()),
                        mix(p.domain.0.to_bits(), p.domain.1.to_bits()),
                    ),
                });
            }
            for region in &result.regions {
                self.regions.push(GraphRegion {
                    row: result.id,
                    shader: wgsl::body(&region.program),
                    program: region.program.clone(),
                    key: region.program.fingerprint(),
                    compare: region.compare,
                    color,
                    width,
                    // As in Desmos, < and > draw their boundary dashed: the
                    // line itself isn't part of the region.
                    style: if region.compare.is_strict() && style == LineStyle::Solid {
                        LineStyle::Dashed
                    } else {
                        style
                    },
                    strict_dash: region.compare.is_strict() && style == LineStyle::Solid,
                });
            }
            for f in &result.fields3 {
                self.fields3.push(GraphField3 {
                    f: f.clone(),
                    style: vector_style(&row["field"]),
                    color,
                    width,
                });
            }
            if !result.facets3.is_empty() {
                let fill = row["fillOpacity"]
                    .as_f64()
                    .unwrap_or(POLYGON_FILL)
                    .clamp(0.0, 1.0) as f32;
                let key = result
                    .facets3
                    .iter()
                    .flatten()
                    .flatten()
                    .fold(7, |k, c| mix(k, c.to_bits()));
                self.surfaces.push(GraphSurface {
                    row: result.id,
                    shape: Shape::Facets(result.facets3.clone()),
                    key,
                    color: [color[0], color[1], color[2], color[3] * fill],
                });
            }
            for program in &result.slices {
                let slice = &row["slice"];
                let axis = match slice["axis"].as_str() {
                    Some("x") => 0,
                    Some("y") => 1,
                    _ => 2,
                };
                let at = slice["at"].as_f64().unwrap_or(0.0);
                let opacity = row["opacity"]
                    .as_f64()
                    .map_or(1.0, |o| o.clamp(0.0, 1.0) as f32);
                self.surfaces.push(GraphSurface {
                    row: result.id,
                    shape: Shape::Slice {
                        program: program.clone(),
                        axis,
                        at,
                    },
                    key: mix(mix(program.fingerprint(), axis as u64), at.to_bits()),
                    color: [1.0, 1.0, 1.0, opacity * 0.8],
                });
            }
            for program in &result.heat {
                self.heats.push(GraphHeat {
                    shader: wgsl::body(program),
                    program: program.clone(),
                    opacity: row["opacity"]
                        .as_f64()
                        .map_or(1.0, |o| o.clamp(0.0, 1.0) as f32),
                });
            }
            for c in &result.complex {
                self.complex.push(GraphComplex {
                    shader: wgsl::complex_body(&c.re, &c.im),
                    re: c.re.clone(),
                    im: c.im.clone(),
                    grid: row["complex"].as_str() == Some("grid"),
                    opacity: row["opacity"]
                        .as_f64()
                        .map_or(1.0, |o| o.clamp(0.0, 1.0) as f32),
                    key: mix(c.re.fingerprint(), c.im.fingerprint()),
                    color,
                    width,
                    style,
                });
            }
            for surface in &result.surfaces {
                self.surfaces.push(GraphSurface {
                    row: result.id,
                    shape: Shape::Explicit(surface.program.clone()),
                    key: surface.program.fingerprint(),
                    color,
                });
            }
            for surface in &result.implicits3 {
                let program = surface.program.clone();
                self.surfaces.push(match surface.shade {
                    None => GraphSurface {
                        row: result.id,
                        shape: Shape::Implicit(program),
                        key: mix(surface.program.fingerprint(), 1),
                        color,
                    },
                    Some(compare) => {
                        let above = matches!(compare, Compare::Gt | Compare::Ge);
                        GraphSurface {
                            row: result.id,
                            shape: Shape::Solid { program, above },
                            key: mix(surface.program.fingerprint(), 3 + above as u64),
                            color: [color[0], color[1], color[2], color[3] * solid_fill],
                        }
                    }
                });
            }
            // A solid of revolution is see-through, more so with its
            // slices showing inside.
            let surface_color = match (result.tool, row["tool"]["slices"].as_u64()) {
                (Some("revolve"), Some(n)) if n > 0 => {
                    [color[0], color[1], color[2], color[3] * 0.25]
                }
                (Some("revolve"), _) => [color[0], color[1], color[2], color[3] * 0.6],
                _ => color,
            };
            for s in &result.param_surfaces {
                let bits = [s.u.0, s.u.1, s.v.0, s.v.1]
                    .iter()
                    .fold(2, |k, b| mix(k, b.to_bits()));
                self.surfaces.push(GraphSurface {
                    row: result.id,
                    shape: Shape::Parametric {
                        x: s.x.clone(),
                        y: s.y.clone(),
                        z: s.z.clone(),
                        u: s.u,
                        v: s.v,
                    },
                    key: mix(
                        mix(s.x.fingerprint(), s.y.fingerprint()),
                        mix(s.z.fingerprint(), bits),
                    ),
                    color: surface_color,
                });
            }
            if !result.points3.is_empty() {
                self.points3.push(GraphPoints3 {
                    row: result.id,
                    points: result.points3.clone(),
                    drag: result.drag3.clone(),
                    color,
                    size: point_size(row),
                });
            }
            for c in &result.curves3 {
                self.curves3.push(GraphCurve3 {
                    row: result.id,
                    x: c.x.clone(),
                    y: c.y.clone(),
                    z: c.z.clone(),
                    domain: c.domain,
                    color,
                    width,
                });
            }
            for b in &result.boxes3 {
                self.surfaces.push(GraphSurface {
                    row: result.id,
                    shape: Shape::Box(*b),
                    key: b.iter().flatten().fold(6, |k, c| mix(k, c.to_bits())),
                    color: [color[0], color[1], color[2], color[3] * solid_fill],
                });
            }
            for corners in &result.polygons3 {
                let fill = row["fillOpacity"]
                    .as_f64()
                    .unwrap_or(POLYGON_FILL)
                    .clamp(0.0, 1.0) as f32;
                let key = corners.iter().flatten().fold(5, |k, c| mix(k, c.to_bits()));
                self.surfaces.push(GraphSurface {
                    row: result.id,
                    shape: Shape::Polygon(corners.clone()),
                    key,
                    color: [color[0], color[1], color[2], color[3] * fill],
                });
                self.polygons3.push(GraphPolygon3 {
                    row: result.id,
                    corners: corners.clone(),
                    color,
                    width,
                });
            }
            for polygon in &result.polygons {
                self.polygons.push(GraphPolygon {
                    row: Some(result.id),
                    points: polygon.clone(),
                    color,
                    fill: row["fillOpacity"]
                        .as_f64()
                        .unwrap_or(POLYGON_FILL)
                        .clamp(0.0, 1.0) as f32,
                    width,
                    style,
                });
            }
            for geo in &result.geo {
                // Angle marks are thinner, as in Desmos.
                let thin = matches!(geo, graph_expr::geometry::Geo::Angle { .. });
                self.geos.push(GraphGeo {
                    row: result.id,
                    geo: geo.clone(),
                    color,
                    width: if thin { width * 0.6 } else { width },
                    style,
                });
            }
            for fractal in &result.fractals {
                let shader = match fractal {
                    Fractal::Bifurcation { program, .. } => wgsl::body(program),
                    _ => None,
                };
                let twin = match fractal {
                    Fractal::Mandelbrot { .. } => deep::twin(None),
                    Fractal::Julia { c, .. } => deep::twin(Some(*c)),
                    _ => None,
                };
                let (formula, perturb, style) = match fractal {
                    Fractal::Recurrence3(r) => (
                        wgsl::recurrence3_body(r),
                        None,
                        FractalStyle::read(row, true, false),
                    ),
                    Fractal::Recurrence(r) => {
                        let formula = wgsl::recurrence_body(r);
                        let perturb = wgsl::perturbed_body(r);
                        let settles = row["fractal"]["mode"].is_null() && mostly_settles(r);
                        (formula, perturb, FractalStyle::read(row, true, settles))
                    }
                    _ => (
                        twin.as_ref().and_then(wgsl::recurrence_body),
                        twin.as_ref().and_then(wgsl::perturbed_body),
                        FractalStyle::read(row, false, false),
                    ),
                };
                self.fractals.push(GraphFractal {
                    fractal: fractal.clone(),
                    shader,
                    formula,
                    perturb,
                    twin,
                    color,
                    style,
                });
            }
            // A cobweb is a path: lines through its points, without dots.
            for path in &result.paths {
                self.points.push(GraphPoints {
                    row: result.id,
                    points: path.clone(),
                    color,
                    size: point_size(row),
                    style: point_style(row),
                    dots: false,
                    line: Some((width, style)),
                    drag: None,
                    seed: None,
                    moves: None,
                });
            }
            if let (true, RowKind::Variable(name), [p]) =
                (self.geometry, &result.kind, result.points.as_slice())
            {
                if !row["hideLabel"].as_bool().unwrap_or(false) {
                    self.names.push(graph_core::scene::Mark {
                        at: *p,
                        color: style_color(row),
                        kind: graph_core::scene::MarkKind::Name,
                        label: Some(point_name(name)),
                    });
                }
            }
            if !result.points.is_empty() {
                let mut points = GraphPoints::styled(result.id, result.points.clone(), row);
                points.drag = result.drag.clone();
                points.moves = result.moves.clone();
                // Desmos's drag modes: none, or along one axis only.
                match row["dragMode"].as_str() {
                    Some("NONE") => {
                        points.drag = None;
                        points.moves = None;
                    }
                    Some("X") => {
                        if let Some(d) = points.drag.as_mut() {
                            d[1] = None;
                        }
                    }
                    Some("Y") => {
                        if let Some(d) = points.drag.as_mut() {
                            d[0] = None;
                        }
                    }
                    _ => {}
                }
                if row["showLabel"].as_bool().unwrap_or(false) {
                    let template = row["label"].as_str().unwrap_or("");
                    for p in result.points.iter().take(MAX_LABELS) {
                        let text = if template.trim().is_empty() {
                            format!("({}, {})", label_number(p[0]), label_number(p[1]))
                        } else {
                            fill_label(template, &label_values)
                        };
                        let size = match row["labelSize"].as_str() {
                            Some("small") => 0,
                            Some("large") => 2,
                            _ => 1,
                        };
                        let place = graph_core::scene::LabelPlace::from_name(
                            row["labelPlace"].as_str().unwrap_or(""),
                        );
                        self.names.push(graph_core::scene::Mark {
                            at: *p,
                            color: style_color(row),
                            kind: graph_core::scene::MarkKind::Label { size, place },
                            label: Some(text),
                        });
                    }
                }
                // "Show point" off keeps the label alone, as in Desmos.
                if row["hidePoint"].as_bool().unwrap_or(false) {
                    points.dots = false;
                }
                self.points.push(points);
            }
            for stroke in &result.picture {
                self.draw_stroke(result.id, stroke, color);
            }
            // Each table column has its own colour and style.
            let columns = row["table"].as_array().map_or(&[][..], Vec::as_slice);
            for (style, column) in columns.iter().zip(&result.columns) {
                if !column.points.is_empty() && !style["hidden"].as_bool().unwrap_or(false) {
                    self.points
                        .push(GraphPoints::styled(result.id, column.points.clone(), style));
                }
            }
        }
        // Actions name the variables they set; the panel rewrites the rows
        // that define them.
        let defined: HashMap<&str, u64> = results
            .iter()
            .filter_map(|r| match &r.kind {
                RowKind::Variable(name) => Some((name.as_str(), r.id)),
                _ => None,
            })
            .collect();
        let degrees = self.grid.degrees;
        Value::Array(
            results
                .iter()
                .zip(checks)
                .zip(rows)
                .map(|((r, check), row)| {
                    let mut json = row_json(r, &defined, degrees);
                    if let Some(check) = check {
                        json["kind"] = json!("step");
                        json["check"] = check;
                    }
                    // A gravity row's energies over its run, for its plot.
                    if let Some(g) = self.orbits.iter().find(|g| g.row == r.id) {
                        if let Ok(sim) = g.sim.lock() {
                            json["orbit"]["energy"] = json!(sim.energy());
                            json["orbit"]["colors"] = json!(crate::orbits::body_colors(
                                row["color"].as_str().unwrap_or("#c74440"),
                                sim.spec.len()
                            ));
                        }
                    }
                    // The color a row takes from a color name, for its circle.
                    if row["colorLatex"].as_str().is_some_and(|l| !l.is_empty()) {
                        json["colorOf"] = row["color"].clone();
                    }
                    json
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_rows_are_checked_and_offer_the_correct_step() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "\\frac{d}{dx}x^3\\sin x"},
            {"id": 2, "latex": "=3x^3\\sin x+x^3\\cos x"},
            {"id": 3, "latex": "=x^3\\left(3\\sin x+\\cos x\\right)"},
            {"id": 4, "latex": "=3x^2\\sin x+x^3\\cos x"},
        ]));
        assert_eq!(reply[1]["kind"], "step");
        assert_eq!(reply[1]["error"], Value::Null, "a step isn't an error");
        assert_eq!(reply[1]["check"]["status"], "bad");
        assert_eq!(reply[1]["check"]["first"], true);
        assert_eq!(reply[2]["check"]["status"], "carried");
        assert_eq!(reply[3]["check"]["status"], "ok");
        let fix = crate::solve::fix_reply(&json!({
            "token": 7,
            "source": reply[1]["check"]["source"],
            "equation": false,
            "context": [],
        }));
        assert_eq!(fix["token"], 7);
        assert_eq!(
            fix["fix"],
            "=x^{3}\\cos\\left(x\\right)+3x^{2}\\sin\\left(x\\right)"
        );
    }

    #[test]
    fn vector_fields_take_their_menu_settings_and_div_shades() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "F\\left(x,y\\right)=\\left(y,-x\\right)",
             "seeds": "\\left(0,1\\right)",
             "field": {"show": "flow", "streamlines": true, "density": 2, "particles": true}},
            {"id": 2, "latex": "\\operatorname{div}\\left(\\left(x^2,y\\right)\\right)"},
        ]));
        assert_eq!(reply[0]["field"], true);
        assert_eq!(reply[0]["ode"]["field"], true);
        let style = engine.odes[0].vector.expect("a vector field");
        assert!(!style.arrows && style.flow && style.streamlines && style.particles);
        assert_eq!(style.density, 2.0);
        assert!(engine.animating());
        let vp = Viewport::new(400.0, 300.0);
        let vertices = engine.with_plot(&vp, 1.0, |plot| {
            graph_core::build_scene(&vp, 1.0, plot, &mut TextAtlas::system())
                .vertices
                .len()
        });
        assert!(vertices > 1000, "flow lines drawn: {vertices}");
        let shadings = engine.shadings(
            vp.to_world(0.0, 0.0),
            [vp.units_per_px, vp.units_per_px],
            [false; 2],
            1.0,
        );
        let heat = shadings
            .iter()
            .find(|s| s.heat)
            .expect("div F shades the plane");
        // div (x², y) = 2x + 1, about 20 across most of a ±13 view.
        assert!(heat.complex && heat.line_px > 5.0, "{}", heat.line_px);
    }

    #[test]
    fn chaos_rows_draw_sections_orbits_and_exponents() {
        let lorenz = "x'=10\\left(y-x\\right),y'=x\\left(28-z\\right)-y,z'=xy-\\frac{8}{3}z";
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": lorenz, "seeds": "\\left(1,1\\right)", "derivs": ["", "27"],
             "section": {"every": false, "latex": "z=27", "points": "200"}},
            {"id": 2, "latex": "P\\left(x,y\\right)=\\left(1-1.4x^{2}+y,0.3x\\right)", "hidden": true},
            {"id": 3, "latex": "\\operatorname{orbit}\\left(P,\\left(0,0\\right),1000\\right)"},
            {"id": 4, "latex": "f\\left(r,x\\right)=rx\\left(1-x\\right)"},
            {"id": 5, "latex": "\\operatorname{lyapunov}\\left(f\\right)"},
        ]));
        assert_eq!(reply[0]["section"]["count"], 200, "{}", reply[0]);
        assert_eq!(reply[0]["ode"]["space"], false);
        // The section's dots replace the solution curves.
        assert!(engine.odes.iter().all(|o| o.starts.is_empty()));
        let dots: Vec<&GraphPoints> = engine.points.iter().filter(|p| p.row == 1).collect();
        assert!(dots
            .iter()
            .any(|p| p.points.len() == 200 && p.size == CLOUD_DOT));
        let orbit: Vec<&GraphPoints> = engine.points.iter().filter(|p| p.row == 3).collect();
        assert_eq!(orbit.len(), 1);
        assert_eq!(orbit[0].points.len(), 1001);
        assert_eq!(engine.lyapunovs.len(), 1);
        let mut vp = Viewport::new(400.0, 300.0);
        vp.center = [3.0, 0.0];
        vp.units_per_px = 2.0 / 400.0;
        let lines = engine.lyapunov_lines(&engine.lyapunovs[0], &vp);
        let at4 = lines.iter().flatten().last().unwrap();
        assert!(
            (at4[0] - 4.0).abs() < 1e-9 && (at4[1] - 2f64.ln()).abs() < 0.05,
            "{at4:?}"
        );

        // In 3D the system's path is drawn through space.
        let mut engine = Engine::default();
        engine.mode = Mode::ThreeD;
        let reply =
            engine.update(&json!([{"id": 1, "latex": lorenz, "seeds": "\\left(1,1,1\\right)"}]));
        assert_eq!(reply[0]["error"], Value::Null, "{}", reply[0]);
        assert_eq!(reply[0]["ode"]["space"], true);
        assert_eq!(reply[0]["parameter"]["default"][1], "50");
        assert_eq!(engine.paths3.len(), 1);
        assert_eq!(engine.points3.len(), 1);
        assert!(engine.odes.is_empty());
    }

    #[test]
    fn fractal_rows_send_reference_orbits_and_cobwebs_draw_as_lines() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "\\operatorname{mandelbrot}\\left(\\right)"},
            {"id": 2, "latex": "\\operatorname{julia}\\left(-0.8+0.156i,50\\right)"},
            {"id": 3, "latex": "f\\left(x\\right)=3.7x\\left(1-x\\right)"},
            {"id": 4, "latex": "\\operatorname{cobweb}\\left(f,0.2,10\\right)"},
            {"id": 5, "latex": "g\\left(r,x\\right)=rx\\left(1-x\\right)"},
            {"id": 6, "latex": "\\operatorname{bifurcation}\\left(g\\right)"},
        ]));
        assert_eq!(reply[3]["lines"], true);
        assert_eq!(reply[3]["points"], false);
        assert_eq!(engine.fractals.len(), 3);
        let cobweb = &engine.points[0];
        assert!(!cobweb.dots && cobweb.line.is_some());
        assert_eq!(cobweb.points.len(), 21);

        // A 200 x 100 target whose middle is (-0.5, 0.25), 0.01 units a pixel.
        let jobs = engine.fractals([-1.5, 0.75], 0.01, (200, 100));
        let graph_render::Fractal::Escape(m) = &jobs[0] else {
            panic!("the Mandelbrot set is an escape-time set")
        };
        assert!(!m.julia && m.start_len == 0);
        assert_eq!(m.reference_px, [100.0, 50.0]);
        // The orbit of 0 under z² + c for c = -0.5 + 0.25i.
        assert_eq!(m.orbits[0], [0.0, 0.0]);
        assert_eq!(m.orbits[1], [-0.5, 0.25]);
        assert_eq!(
            m.orbits[2],
            [(0.25 - 0.0625 - 0.5) as f32, (-0.25 + 0.25) as f32]
        );
        assert!(m.iterations >= 250, "more iterations as the view narrows");
        let graph_render::Fractal::Escape(j) = &jobs[1] else {
            panic!("a Julia set is an escape-time set")
        };
        // The reference point's orbit, then the orbit of 0.
        assert!(j.julia && j.iterations == 50);
        assert_eq!(j.orbits[0], [-0.5, 0.25]);
        assert_eq!(j.orbits[j.start_len as usize], [0.0, 0.0]);
        assert!(matches!(&jobs[2], graph_render::Fractal::Bifurcation(b) if b.start == 0.5));

        // Deeper views get more iterations.
        let deep = engine.fractals([-1.5, 0.75], 1e-14, (200, 100));
        let graph_render::Fractal::Escape(d) = &deep[0] else {
            unreachable!()
        };
        assert!(d.iterations > 4 * m.iterations);
    }

    #[test]
    fn typed_fractals_draw_with_their_gradient() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "z_{n+1}=z_n^3+c"},
            {"id": 2, "latex": "z_{n+1}=z_n^2+\\sin\\left(c\\right)", "fractal": {
                "stops": [{"at": 1, "color": "#0000ff"}, {"at": 0, "color": "#ff0000"}],
                "interior": "#00ff00", "cycle": 0, "scale": "log", "iterations": 77, "bailout": 10
            }},
            {"id": 3, "latex": "w_{n+1}=w_n-\\frac{w_n^3-1}{3w_n^2}"},
            {"id": 4, "latex": "\\operatorname{mandelbrot}\\left(\\right)", "fractal": {
                "stops": [{"at": 0, "color": "#ffffff"}, {"at": 0.5, "color": "#000000"}]
            }},
        ]));
        assert_eq!(reply[0]["fractal"], "formula");
        assert_eq!(reply[0]["settles"], false);
        assert_eq!(reply[2]["settles"], true);
        assert_eq!(reply[3]["fractal"], "escape");
        let jobs = engine.fractals([-2.0, 1.0], 0.01, (400, 200));
        assert_eq!(jobs.len(), 4);
        // z^3 + c zooms by perturbation, coloured by the default gradient.
        let graph_render::Fractal::Escape(cubic) = &jobs[0] else {
            panic!("z^3 + c is drawn as a multibrot")
        };
        assert_eq!(cubic.power, 3);
        assert_eq!(
            cubic.palette.as_ref().map(|p| p.stops.len()),
            Some(DEFAULT_GRADIENT.len())
        );
        // Another formula runs as written, with the row's settings.
        let graph_render::Fractal::Formula(f) = &jobs[1] else {
            panic!("a formula fractal")
        };
        assert_eq!((f.iterations, f.bailout, f.converge), (77, 10.0, false));
        assert_eq!(
            f.palette.stops,
            vec![([1.0, 0.0, 0.0], 0.0), ([0.0, 0.0, 1.0], 1.0)]
        );
        assert_eq!(f.palette.interior, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(
            (f.palette.cycle, f.palette.scale),
            (0.0, graph_render::Scale::Log)
        );
        assert_eq!(f.center, [0.0, 0.0]);
        // Newton's method settles, so it is coloured by where it settles.
        let graph_render::Fractal::Formula(newton) = &jobs[2] else {
            panic!("a formula fractal")
        };
        assert!(newton.converge && newton.palette.by_root);
        // mandelbrot() takes a gradient when its row picks one.
        let graph_render::Fractal::Escape(m) = &jobs[3] else {
            panic!("the Mandelbrot set")
        };
        assert_eq!(m.power, 2);
        assert_eq!(m.palette.as_ref().map(|p| p.stops.len()), Some(2));
        engine.update(&json!([{"id": 4, "latex": "\\operatorname{mandelbrot}\\left(\\right)"}]));
        let graph_render::Fractal::Escape(m) = &engine.fractals([-2.0, 1.0], 0.01, (400, 200))[0]
        else {
            unreachable!()
        };
        assert!(m.palette.is_none(), "without one it keeps the row's colour");
    }

    /// Iterations in the deep comparisons: few enough that f64 itself
    /// still gives each pixel's true step.
    const STEPS: u32 = 60;

    /// Each pixel's escape (or settling) step for a typed fractal over a
    /// `size`-pixel square `width` wide around `center`: drawn by the GPU
    /// (read back from a black-to-white gradient over the steps) and worked
    /// out directly in f64. `None` for points that never escape.
    fn deep_both_ways(
        rows: serde_json::Value,
        center: [f64; 2],
        width: f64,
        size: u32,
    ) -> Option<(Vec<Option<u32>>, Vec<Option<u32>>)> {
        let gpu = graph_render::Gpu::new(&graph_render::new_instance(), None).ok()?;
        let mut engine = Engine::default();
        // One sample per pixel, to compare pixel for pixel.
        engine.grid.fractal_quality = 1;
        engine.update(&rows);
        let f = engine.fractals.last()?;
        let Fractal::Recurrence(r) = f.fractal.clone() else {
            return None;
        };
        let (bailout, converge) = (f.style.bailout, f.style.converge);
        let upp = width / size as f64;
        let half = size as f64 / 2.0;
        let origin = [center[0] - half * upp, center[1] + half * upp];
        let jobs = engine.fractals(origin, upp, (size, size));
        assert!(
            matches!(jobs.last(), Some(graph_render::Fractal::Perturbed(_))),
            "a deep view goes by perturbation"
        );
        let mut text = graph_core::TextAtlas::empty();
        let mut vp = Viewport::new(size as f64, size as f64);
        vp.center = center;
        vp.units_per_px = upp;
        let scene = graph_core::build_scene(&vp, 1.0, &graph_core::Plot::default(), &mut text);
        let px = graph_render::render_offscreen(&gpu, size, size, &scene, &text, &[], &jobs);
        let gpu_steps = px
            .chunks(4)
            .map(|p| (p[0] == p[1]).then_some((p[0] as f64 * STEPS as f64 / 255.0).round() as u32))
            .collect();
        let cpu_steps = (0..size * size)
            .map(|i| {
                let p = [
                    origin[0] + ((i % size) as f64 + 0.5) * upp,
                    origin[1] - ((i / size) as f64 + 0.5) * upp,
                ];
                let mut z = r.first(p);
                let mut prev = [0.0, 0.0];
                for n in 0..STEPS {
                    let next = r.next(z, p, prev, n as f64);
                    if !(next[0].is_finite() && next[1].is_finite()) {
                        return (!converge).then_some(n + 1);
                    }
                    let moved = (next[0] - z[0]).powi(2) + (next[1] - z[1]).powi(2);
                    prev = z;
                    z = next;
                    if converge && moved < 1e-10 {
                        return Some(n + 1);
                    }
                    if !converge && z[0] * z[0] + z[1] * z[1] > bailout * bailout {
                        return Some(n + 1);
                    }
                }
                None
            })
            .collect();
        Some((gpu_steps, cpu_steps))
    }

    /// The share of pixels whose step agrees to within one, and how many
    /// different steps the view has (so it isn't one flat color).
    fn agreement(both: (Vec<Option<u32>>, Vec<Option<u32>>)) -> (f64, usize) {
        agreement_within(both, 1)
    }

    /// `agreement`, with steps `within` apart counted as the same (the
    /// read-back gradient has only 256 levels).
    fn agreement_within(
        (gpu, cpu): (Vec<Option<u32>>, Vec<Option<u32>>),
        within: u32,
    ) -> (f64, usize) {
        let same = gpu
            .iter()
            .zip(&cpu)
            .filter(|(g, c)| match (g, c) {
                (Some(a), Some(b)) => a.abs_diff(*b) <= within,
                (None, None) => true,
                _ => false,
            })
            .count();
        let kinds: std::collections::HashSet<_> = cpu.iter().collect();
        (same as f64 / gpu.len() as f64, kinds.len())
    }

    fn stepped(latex: &[&str], converge: bool) -> serde_json::Value {
        stepped_with(latex, converge, STEPS)
    }

    fn stepped_with(latex: &[&str], converge: bool, steps: u32) -> serde_json::Value {
        let style = json!({
            "stops": [{"at": 0, "color": "#000000"}, {"at": 1, "color": "#ffffff"}],
            "interior": "#ff0000", "cycle": 0, "smooth": false, "iterations": steps,
            "bailout": 16, "mode": if converge { "converge" } else { "escape" }, "byRoot": false
        });
        serde_json::Value::Array(
            latex
                .iter()
                .enumerate()
                .map(|(i, l)| json!({"id": i + 1, "latex": l, "fractal": style}))
                .collect(),
        )
    }

    #[test]
    fn deep_formula_fractals_match_f64() {
        let cases: [(&[&str], bool, [f64; 2], f64); 4] = [
            // Burning ship, on a chaotic edge.
            (
                &["z_{n+1}=\\left(\\left|\\operatorname{real}\\left(z_n\\right)\\right|+i\\left|\\operatorname{imag}\\left(z_n\\right)\\right|\\right)^2+c"],
                false,
                [0.8425000000000002, -1.2175000000000002],
                1e-6,
            ),
            // A trig formula, started at c.
            (&["z_{n+1}=\\sin\\left(z_n\\right)c", "z_0=c"], false, [0.7749999999999999, -1.3049999999999997], 1e-6),
            // Phoenix: reads z_{n-1}.
            (&["z_{n+1}=z_n^2+c+0.3z_{n-1}"], false, [0.08160421196663689, 0.663], 1e-6),
            // Newton's method settles.
            (&["z_{n+1}=z_n-\\frac{z_n^3-1}{3z_n^2}"], true, [0.49249999999999994, 1.0925], 1e-6),
        ];
        for (latex, converge, center, width) in cases {
            let Some(both) = deep_both_ways(stepped(latex, converge), center, width, 48) else {
                return;
            };
            let (share, kinds) = agreement(both);
            eprintln!("{latex:?}: agrees on {share}, {kinds} different steps");
            assert!(kinds > 4, "{latex:?}: the view has detail ({kinds} steps)");
            assert!(share > 0.9, "{latex:?}: agrees on {share}");
        }
    }

    /// `deep_both_ways` for extreme zoom: the view's centre is decimal
    /// text, and the true steps come from orbits worked out with as many
    /// digits as the GPU's reference orbit.
    fn extreme_both_ways(
        rows: serde_json::Value,
        center: [&str; 2],
        width: f64,
        size: u32,
        steps: u32,
    ) -> Option<(Vec<Option<u32>>, Vec<Option<u32>>)> {
        let gpu = graph_render::Gpu::new(&graph_render::new_instance(), None).ok()?;
        let mut engine = Engine::default();
        // One sample per pixel, to compare pixel for pixel.
        engine.grid.fractal_quality = 1;
        engine.update(&rows);
        let f = engine.fractals.last()?;
        let r = match &f.fractal {
            Fractal::Recurrence(r) => r.clone(),
            _ => f.twin.clone()?,
        };
        let (bailout, converge) = (f.style.bailout, f.style.converge);
        let upp = width / size as f64;
        let bits = deep::bits_for(upp);
        let anchor = deep::Anchor::parse(center[0], center[1], bits)?;
        engine.anchor = Some(anchor.clone());
        let half = size as f64 / 2.0;
        let origin = [-half * upp, half * upp];
        let jobs = engine.fractals(origin, upp, (size, size));
        assert!(
            matches!(jobs.last(), Some(graph_render::Fractal::Perturbed(_))),
            "an extreme view goes by perturbation"
        );
        let scene = graph_core::Scene {
            vertices: Vec::new(),
            grid_after: 0,
            shade_after: 0,
        };
        let text = graph_core::TextAtlas::empty();
        let px = graph_render::render_offscreen(&gpu, size, size, &scene, &text, &[], &jobs);
        let gpu_steps = px
            .chunks(4)
            .map(|p| (p[0] == p[1]).then_some((p[0] as f64 * steps as f64 / 255.0).round() as u32))
            .collect();
        let mut eval = deep::BigEval::new(bits)?;
        let cpu_steps = (0..size * size)
            .map(|i| {
                let p = anchor.shifted(
                    [
                        origin[0] + ((i % size) as f64 + 0.5) * upp,
                        origin[1] - ((i / size) as f64 + 0.5) * upp,
                    ],
                    bits,
                );
                let orbit = eval.orbit(&r, &p, steps, bailout * bailout, converge);
                (orbit.len() <= steps as usize).then(|| orbit.len() as u32 - 1)
            })
            .collect();
        Some((gpu_steps, cpu_steps))
    }

    /// Where the orbit of 0 under z^2 + c + 0.1 sin z (0.1 as f64 has it)
    /// lands on a 2-cycle after two steps: c with f^4(0) = f^2(0), found by
    /// Newton's method at 600 bits.
    const MISIUREWICZ_TRIG: [&str; 2] = [
        "-0.0655591061984127697359582075369202160614520720201908429598039104546917849782803484233495243014680767658160350487849976700338964497034816069383330759642",
        "0.986263902102300462586416933289406851350268435909877422440070691288902926121340266540542798473341637837592112945928058912359233131662684314317942625956",
    ];

    #[test]
    fn extreme_zoom_matches_many_digit_orbits() {
        let cases: [(&[&str], [&str; 2], f64, u32); 5] = [
            // mandelbrot() at the tip of a spiral (c = i), far past f64,
            // then past f32's exponents.
            (
                &["\\operatorname{mandelbrot}\\left(\\right)"],
                ["0", "1"],
                1e-45,
                250,
            ),
            (&["z_{n+1}=z_n^2+c"], ["0", "1"], 1e-120, 400),
            // Trig and exp go through the same many-digit orbits (checked
            // here where their edges have detail at STEPS iterations).
            (
                &["z_{n+1}=\\sin\\left(z_n\\right)c", "z_0=c"],
                ["2.2350000000000003", "-1.2149999999999999"],
                1e-9,
                STEPS,
            ),
            (
                &["z_{n+1}=e^{z_n}+c"],
                ["0.8890058260899935", "1.455"],
                1e-9,
                STEPS,
            ),
            // A trig formula far past f64 and f32: at a point whose orbit
            // lands on a cycle, where its edge has detail at every depth.
            (
                &["z_{n+1}=z_n^2+c+0.1\\sin\\left(z_n\\right)"],
                [MISIUREWICZ_TRIG[0], MISIUREWICZ_TRIG[1]],
                1e-40,
                250,
            ),
        ];
        for (latex, center, width, steps) in cases {
            let rows = stepped_with(latex, false, steps);
            let Some(both) = extreme_both_ways(rows, center, width, 20, steps) else {
                return;
            };
            let (share, kinds) = agreement_within(both, steps / 200 + 1);
            eprintln!("{latex:?} at {width}: agrees on {share}, {kinds} different steps");
            assert!(kinds >= 2, "{latex:?}: the view has detail ({kinds} steps)");
            assert!(share > 0.9, "{latex:?}: agrees on {share}");
        }
    }

    #[test]
    fn polygons_draw_and_actions_name_their_rows() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "a=0.1"},
            {"id": 2, "latex": "a\\to a+0.2,L\\to\\operatorname{join}\\left(L,a\\right)"},
            {"id": 3, "latex": "L=\\left[1\\right]"},
            {"id": 4, "latex": "\\operatorname{polygon}\\left(\\left(0,0\\right),\\left(1,0\\right),\\left(0,a\\right)\\right)",
             "fillOpacity": 0.25},
            {"id": 5, "latex": "a\\to1", "hidden": true},
        ]));
        assert_eq!(reply[1]["kind"], "action");
        // Exact values, so running an action never loses precision.
        assert_eq!(
            reply[1]["updates"],
            json!([
                {"row": 1, "latex": "0.30000000000000004"},
                {"row": 3, "latex": "\\left[1,0.1\\right]"},
            ])
        );
        assert_eq!(reply[3]["polygons"], true);
        assert_eq!(engine.polygons.len(), 1);
        assert_eq!(
            engine.polygons[0].points,
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 0.1]]
        );
        assert_eq!(engine.polygons[0].fill, 0.25);
        assert_eq!(
            reply[4]["updates"],
            json!([{"row": 1, "latex": "1"}]),
            "hidden rows still run"
        );
    }

    #[test]
    fn actions_set_matrices() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "P", "matrix": [["0"], ["2"]]},
            {"id": 2, "latex": "V", "matrix": [["v_o"], ["0"]]},
            {"id": 3, "latex": "v_o=3"},
            {"id": 4, "latex": "a=\\frac{1}{2}\\cdot P"},
            {"id": 5, "latex": "V\\to V+a\\cdot d"},
            {"id": 6, "latex": "d=2"},
            {"id": 7, "latex": "B=\\begin{bmatrix}1&2\\\\3&4\\end{bmatrix}"},
            {"id": 8, "latex": "B\\to B^{2},d\\to\\det\\left(B\\right)"},
            {"id": 9, "latex": "d\\to P"},
            {"id": 10, "latex": "P\\to5"},
        ]));
        assert_eq!(reply[4]["kind"], "action");
        assert_eq!(
            reply[4]["updates"],
            json!([{
                "row": 2,
                "latex": "\\begin{bmatrix}3\\\\2\\end{bmatrix}",
                "cells": [["3"], ["2"]],
            }])
        );
        assert_eq!(reply[6]["matrix"]["cells"], json!([["1", "2"], ["3", "4"]]));
        assert_eq!(
            reply[7]["updates"],
            json!([
                {
                    "row": 7,
                    "latex": "\\begin{bmatrix}7&10\\\\15&22\\end{bmatrix}",
                    "cells": [["7", "10"], ["15", "22"]],
                },
                {"row": 6, "latex": "-2"},
            ])
        );
        assert_eq!(
            reply[8]["error"],
            "'d' isn't a matrix, so an action can't set it to one"
        );
        assert_eq!(
            reply[9]["error"],
            "'P' is a matrix, so an action sets it to a matrix"
        );
    }

    #[test]
    fn table_columns_draw_with_their_own_styles() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "", "table": [
                {"header": "x_1", "cells": ["1", "2", "3", ""]},
                {"header": "y_1", "cells": ["4", "", "6", ""], "color": "#388c46", "connect": true},
                {"header": "x_1^2", "cells": [], "dots": false, "connect": true, "style": "dashed"},
                {"header": "y_2", "cells": ["1", "1", "1"], "hidden": true},
            ]},
        ]));
        assert_eq!(reply[0]["kind"], "table");
        assert_eq!(reply[0]["columns"][2]["computed"], json!(["1", "4", "9"]));
        assert_eq!(engine.points.len(), 2, "the hidden column is not drawn");
        let (y1, sq) = (&engine.points[0], &engine.points[1]);
        assert_eq!(y1.points, vec![[1.0, 4.0], [3.0, 6.0]]);
        assert!(y1.dots && y1.line == Some((DEFAULT_CURVE_WIDTH, LineStyle::Solid)));
        assert_eq!(y1.color[1], 0x8c as f32 / 255.0);
        assert!(!sq.dots && sq.line.map(|l| l.1) == Some(LineStyle::Dashed));
    }

    #[test]
    fn segments_get_the_color_circle_and_row_style() {
        let mut engine = Engine::default();
        let rows = json!([
            {"id": 1, "latex": "A=(1,2)", "color": "#2d70b3"},
            {"id": 2, "latex": "\\operatorname{segment}((0,0),A)", "color": "#388c46", "style": "dotted", "width": 5, "opacity": 0.5},
        ]);
        let reply = engine.update(&rows);
        assert_eq!(reply[1]["graphed"], true, "the row shows its color circle");
        assert_eq!(
            reply[1]["lines"], true,
            "the style menu offers line options"
        );
        assert_eq!(engine.geos.len(), 1);
        let g = &engine.geos[0];
        assert_eq!(g.color[1], 0x8c as f32 / 255.0);
        assert_eq!(g.color[3], 0.5);
        assert_eq!(g.style, LineStyle::Dotted);
        assert_eq!(g.width, 5.0);
    }

    #[test]
    fn rows_become_curves_and_panel_results() {
        let mut engine = Engine::default();
        let rows = json!([
            {"id": 1, "latex": "a=2", "color": "#2d70b3"},
            {"id": 2, "latex": "y=ax", "color": "#2d70b3", "style": "dashed", "width": 4},
            {"id": 3, "latex": "x=y^2", "color": "#388c46", "hidden": true},
            {"id": 4, "latex": "y=mx", "color": "#000000"},
            {"id": 5, "latex": "1+1"},
        ]);
        let reply = engine.update(&rows);
        assert_eq!(
            engine.curves.len(),
            1,
            "hidden and incomplete rows are not drawn"
        );
        let c = &engine.curves[0];
        assert_eq!(c.program.eval(3.0), 6.0);
        assert_eq!(c.style, LineStyle::Dashed);
        assert_eq!(c.width, 4.0);
        assert_eq!(c.color[2], 0xb3 as f32 / 255.0);

        assert_eq!(reply[0]["kind"], "variable");
        assert_eq!(reply[0]["slider"], 2.0);
        assert_eq!(reply[1]["graphed"], true);
        assert_eq!(reply[2]["graphed"], true, "hidden rows still analyze");
        assert_eq!(reply[3]["missing"][0]["name"], "m");
        assert_eq!(reply[4]["value"], "2");
        engine.with_plot(&Viewport::new(800.0, 600.0), 1.0, |plot| {
            assert_eq!((plot.curves[0].f)(1.5), 3.0)
        });
    }

    #[test]
    fn complex_rows_color_the_plane_or_warp_the_grid() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "z^2", "color": "#c74440"},
            {"id": 2, "latex": "y>x", "color": "#2d70b3"},
        ]));
        assert_eq!(reply[0]["complex"], true);
        assert_eq!(reply[0]["graphed"], true);
        // The coloring goes first, so the inequality shades over it.
        let shadings = engine.shadings([-10.0, 10.0], [0.02, 0.02], [false; 2], 1.0);
        assert_eq!(shadings.len(), 2);
        assert!(shadings[0].complex && !shadings[1].complex);
        assert!(shadings[0].body.contains("vec2<f32>"));
        let vp = Viewport::new(1000.0, 1000.0);
        engine.with_plot(&vp, 1.0, |plot| assert!(plot.parametrics.is_empty()));

        // As a grid, the view's lines are drawn through z^2 instead.
        engine.update(&json!([
            {"id": 1, "latex": "z^2", "color": "#c74440", "complex": "grid"},
        ]));
        assert!(engine
            .shadings([-10.0, 10.0], [0.02, 0.02], [false; 2], 1.0)
            .is_empty());
        engine.with_plot(&vp, 1.0, |plot| {
            // -10 to 10 each way at the minor spacing, 0.5.
            assert_eq!(plot.parametrics.len(), 2 * 41);
            // The line Re z = 1 at Im z = 2: (1 + 2i)^2 = -3 + 4i.
            let line = plot
                .parametrics
                .iter()
                .find(|p| ((p.x)(1.0), (p.y)(1.0)) == (0.0, 2.0))
                .expect("the line through 1");
            assert_eq!(((line.x)(2.0), (line.y)(2.0)), (-3.0, 4.0));
        });

        // Without a GPU form, a coloring falls back to the grid.
        engine.update(
            &json!([{"id": 1, "latex": "z+\\left(\\operatorname{real}\\left(z\\right)\\right)!"}]),
        );
        assert!(engine.complex[0].shader.is_none());
        assert!(engine
            .shadings([-10.0, 10.0], [0.02, 0.02], [false; 2], 1.0)
            .is_empty());
        engine.with_plot(&vp, 1.0, |plot| assert!(!plot.parametrics.is_empty()));
    }

    #[test]
    fn implicit_rows_become_regions_and_shadings() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "x^2+y^2=25", "color": "#c74440"},
            // ≥: a strict > is drawn dashed, which the CPU traces.
            {"id": 2, "latex": "y\\ge x^2", "color": "#2d70b3"},
            {"id": 3, "latex": "x!\\ge y", "color": "#388c46"},
        ]));
        assert_eq!(engine.regions.len(), 3);
        assert_eq!(reply[0]["graphed"], true);
        assert_eq!(reply[1]["graphed"], true);

        // The circle and the parabola are drawn entirely by the GPU: the
        // equation as a line, the inequality as a line and a fill.
        let shadings = engine.shadings([-10.0, 10.0], [0.02, 0.02], [false; 2], 1.0);
        assert_eq!(shadings.len(), 2);
        assert_eq!(shadings[0].test, None, "an equation has no inside");
        assert!(shadings[0].line_px > 0.0);
        assert_eq!(shadings[1].test, Some(Test::GreaterOrEqual));
        assert!((shadings[1].fill_opacity - 0.4).abs() < 1e-6);

        // A factorial has no GPU form, so that row is traced on the CPU.
        assert!(engine.regions[2].shader.is_none());
        engine.with_plot(&Viewport::new(800.0, 600.0), 1.0, |plot| {
            let (curves, implicits) = (plot.curves, plot.implicits);
            assert!(curves.is_empty());
            assert_eq!(implicits.len(), 1, "only what the GPU cannot draw");
            // x! > y at (3, 4): 3! - 4 = 2.
            assert_eq!(implicits[0].field.value(3.0, 4.0), 2.0);
        });

        // A dashed boundary goes back to the CPU, which can run the pattern
        // along the curve, while its fill stays on the GPU.
        let mut engine = Engine::default();
        engine.update(&json!([
            {"id": 1, "latex": "x^2+y^2<4", "color": "#c74440", "style": "dashed"},
        ]));
        assert_eq!(
            engine.shadings([-10.0, 10.0], [0.02, 0.02], [false; 2], 1.0)[0].line_px,
            0.0
        );
        engine.with_plot(&Viewport::new(800.0, 600.0), 1.0, |plot| {
            assert_eq!(plot.implicits.len(), 1)
        });
    }

    #[test]
    fn parametrics_points_and_lists() {
        let mut engine = Engine::default();
        let reply = engine.update(&json!([
            {"id": 1, "latex": "\\left(\\cos t,\\sin t\\right)", "domain": ["0", "2\\pi"]},
            {"id": 2, "latex": "r=\\theta"},
            {"id": 3, "latex": "\\left[\\left(1,2\\right),\\left(3,4\\right)\\right]", "pointStyle": "open", "pointSize": 12},
            {"id": 4, "latex": "y=\\left[1,2\\right]x"},
            {"id": 5, "latex": "\\left[1,2,3\\right]^2"},
        ]));
        assert_eq!(engine.parametrics.len(), 2);
        assert!((engine.parametrics[0].domain.1 - std::f64::consts::TAU).abs() < 1e-12);
        assert_eq!(reply[0]["parameter"]["name"], "t");
        assert_eq!(reply[1]["parameter"]["default"][1], "12\\pi");
        assert_eq!(engine.points.len(), 1);
        assert_eq!(engine.points[0].points.len(), 2);
        assert_eq!(engine.points[0].style, PointStyle::Open);
        assert_eq!(engine.points[0].size, 12.0);
        assert_eq!(reply[2]["points"], true);
        assert_eq!(reply[2]["lines"], false);
        assert_eq!(engine.curves.len(), 2, "one curve per list element");
        assert_eq!(reply[4]["value"], "\\left[1,4,9\\right]");
        assert_eq!(engine.drawn(), 5);
        engine.with_plot(&Viewport::new(800.0, 600.0), 1.0, |plot| {
            assert_eq!(plot.parametrics.len(), 2);
            assert_eq!(plot.points[0].points.len(), 2);
        });
    }

    #[test]
    fn three_d_fractals_march_with_their_style() {
        let mut engine = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        let reply = engine.update(&json!([
            {"id": 1, "latex": "p_{n+1}=p_n^8+c"},
            {"id": 2, "latex": "s=2"},
            {"id": 3, "latex": "q_{n+1}=s\\operatorname{spherefold}\\left(\\operatorname{boxfold}\\left(q_n\\right)\\right)+c",
             "fractal": {"color3": "escape", "iterations": 20, "bailout": 50}},
            {"id": 4, "latex": "\\operatorname{mandelbrot}\\left(\\right)"},
        ]));
        assert_eq!(reply[0]["fractal"], "formula3");
        assert_eq!(reply[2]["fractal"], "formula3");
        assert!(
            reply[3]["error"].is_string(),
            "flat fractals need a flat graph"
        );
        let mut view = View3::new(400.0, 300.0);
        view.zoom(4.0);
        let jobs = engine.fractals_3d(&view);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].bulb, Some((8.0, None)));
        assert!(jobs[0].trap, "orbit trap colours by default");
        assert!(jobs[0].iterations > 12, "more iterations once zoomed in");
        assert_eq!(jobs[1].bulb, None);
        assert!(!jobs[1].trap);
        assert_eq!((jobs[1].iterations, jobs[1].bailout), (20, 50.0));
        assert!(jobs[1].step.contains("vec3<f32>("));
        // Flat views draw no 3D fractals, and 3D frames carry them.
        assert!(engine.fractals([-2.0, 1.0], 0.01, (40, 20)).is_empty());
        let mut text = TextAtlas::empty();
        let (n, rays) = engine.with_frame_3d(&view, 1.0, &mut text, &[], |f, _, _| {
            (f.fractals.len(), f.rays.is_some())
        });
        assert_eq!((n, rays), (2, true));
    }

    #[test]
    fn zooming_into_a_3d_fractal_closes_in_on_its_surface() {
        let mut engine = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        engine.update(&json!([{"id": 1, "latex": "p_{n+1}=p_n^8+c"}]));
        let mut view = View3::new(400.0, 300.0);
        let middle = [200.0, 150.0];
        let world = |v: &View3, b: [f64; 3]| [0, 1, 2].map(|i| v.center[i] + b[i] * v.half[i]);
        let (at, factor) = engine.zoom_3d_target(&view, middle, 1.25);
        assert_eq!(factor, 1.25, "full speed toward a surface");
        let first = world(&view, at);
        let r = first.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!((0.5..1.3).contains(&r), "on the bulb's surface: {first:?}");
        // Forty steps in, 7,500 times closer: still on the same surface
        // point, with empty space between it and the camera.
        for _ in 0..40 {
            let (at, factor) = engine.zoom_3d_target(&view, middle, 1.25);
            view.zoom_about(at, [factor; 3]);
        }
        assert!(view.half[0] < 1e-3, "{:?}", view.half);
        let (at, _) = engine.zoom_3d_target(&view, middle, 1.25);
        let now = world(&view, at);
        let moved = (0..3)
            .map(|i| (now[i] - first[i]).abs())
            .fold(0.0, f64::max);
        assert!(moved < 0.05, "kept near {first:?}, now {now:?}");
        let (eye, dir) = view.ray(middle);
        let length = dir.iter().map(|v| v * v).sum::<f64>().sqrt();
        let enters = (0..3)
            .map(|i| {
                let d = dir[i] / length;
                ((-1.0 - eye[i]) / d).min((1.0 - eye[i]) / d)
            })
            .fold(f64::NEG_INFINITY, f64::max);
        let hit = (0..3).map(|i| (at[i] - eye[i]).powi(2)).sum::<f64>().sqrt();
        assert!(hit > enters + 1e-3, "the box's face doesn't cut through it");
        // A Mandelbox (no bulb shortcut) closes in on its surface too.
        let mut boxed = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        boxed.update(&json!([{"id": 1, "latex":
            "p_{n+1}=-1.5\\operatorname{spherefold}(\\operatorname{boxfold}(p_n))+c"}]));
        let mut view = View3::new(400.0, 300.0);
        for _ in 0..20 {
            let (at, factor) = boxed.zoom_3d_target(&view, [150.0, 120.0], 1.25);
            assert!(
                factor == 1.25 && at != [0.0; 3],
                "toward its surface: {at:?}"
            );
            view.zoom_about(at, [factor; 3]);
        }
        // Without a 3D fractal, zoom stays about the centre.
        let plain = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        assert_eq!(plain.zoom_3d_target(&view, middle, 1.25), ([0.0; 3], 1.25));
    }

    #[test]
    fn zooming_into_a_3d_fractal_in_the_open_world_keeps_the_camera_outside() {
        let mut engine = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        engine.grid.clip_box = false;
        engine.update(&json!([{"id": 1, "latex": "p_{n+1}=p_n^8+c"}]));
        let mut view = View3::new(400.0, 300.0);
        view.set_clip(false);
        // Toward a spot off to one side, where the surface is outside the
        // box: the zoom must still close in on that surface point.
        for k in 0..120 {
            // The mouse over the bulb, then over empty space beside it.
            let px = if k < 60 {
                [240.0, 170.0]
            } else {
                [390.0, 10.0]
            };
            let (at, factor) = engine.zoom_3d_target(&view, px, 1.25);
            view.zoom_about(at, [factor; 3]);
        }
        assert!(view.half[0] < 1e-2, "zoomed in: {:?}", view.half);
        let drawn = engine.fractals_3d(&view);
        let fractals = engine.solid_fractals(&drawn);
        let (axes, _, eye_distance) = view.camera();
        let eye = axes[2].map(|v| v * eye_distance);
        let gap = fractal_gap(&view, &fractals, eye, 120, 1e-9);
        assert!(gap > 0.0, "the camera is outside the set: {gap}");
        // And the view still shows the surface: a ray through the middle
        // of the screen meets it.
        let (eye, dir) = view.ray([200.0, 150.0]);
        let length = dir.iter().map(|v| v * v).sum::<f64>().sqrt();
        let dir = dir.map(|v| v / length);
        let budget = std::cell::Cell::new(40_000u32);
        let found = march_ray(&view, &fractals, eye, dir, f64::INFINITY, 120, 0.5, &budget);
        assert!(found.hit.is_some(), "the surface fills the view");
    }

    #[test]
    fn three_d_rows_become_surfaces_with_kept_meshes() {
        let mut engine = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        let reply = engine.update(&json!([
            {"id": 1, "latex": "z=x+y", "color": "#2d70b3"},
            {"id": 2, "latex": "y=x"},
            {"id": 3, "latex": "x+z"},
        ]));
        assert_eq!(engine.surfaces.len(), 2, "y = x is a wall in 3D");
        assert_eq!(engine.curves.len(), 0, "flat curves are not drawn in 3D");
        assert_eq!(reply[0]["graphed"], true);
        assert!(reply[2]["error"].is_string());
        let mut view = View3::new(400.0, 300.0);
        let mut text = TextAtlas::empty();
        let key = engine.with_frame_3d(&view, 1.0, &mut text, &[], |f, _, _| {
            assert_eq!(f.surfaces.len(), 2);
            assert!(!f.lines.is_empty());
            f.surfaces_key
        });
        // Points and curves go into the frame's lines.
        let mut with_more = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        let reply = with_more.update(&json!([
            {"id": 1, "latex": "\\left(1,2,3\\right)", "pointSize": 12},
            {"id": 2, "latex": "\\left(\\cos t,\\sin t,t\\right)"},
        ]));
        assert_eq!(reply[0]["points"], true);
        assert_eq!(reply[1]["lines"], true);
        assert_eq!(with_more.points3[0].size, 12.0);
        assert_eq!(with_more.curves3.len(), 1);
        let bare = engine.with_frame_3d(&view, 1.0, &mut text, &[], |f, _, _| f.marks.len());
        let (more, marks_key) = with_more.with_frame_3d(&view, 1.0, &mut text, &[], |f, _, _| {
            (f.marks.len(), f.marks_key)
        });
        assert_eq!(bare, 0);
        assert!(more > 6, "{more} vertices for a point and a curve");
        // Points and curves are kept while the box turns.
        let mut turned = view;
        turned.turn_px(40.0, 0.0);
        let same = with_more.with_frame_3d(&turned, 1.0, &mut text, &[], |f, _, _| f.marks_key);
        assert_eq!(same, marks_key);

        // Turning the box keeps the mesh; zooming makes a new one.
        view.turn_px(40.0, 0.0);
        let turned = engine.with_frame_3d(&view, 1.0, &mut text, &[], |f, _, _| f.surfaces_key);
        assert_eq!(turned, key);
        view.zoom(2.0);
        let zoomed = engine.with_frame_3d(&view, 1.0, &mut text, &[], |f, _, _| f.surfaces_key);
        assert_ne!(zoomed, key);
    }

    #[test]
    fn gravity_rows_play_back_with_energies_for_the_panel() {
        let mut engine = Engine::default();
        let rows = json!([
            {"id": 1, "latex": "a=0.5"},
            {"id": 2, "latex": "\\operatorname{gravity}\\left(\\left[1,1\\right],\\left[\\left(-1,0\\right),\\left(1,0\\right)\\right],\\left[\\left(0,-a\\right),\\left(0,a\\right)\\right]\\right)",
             "sim": {"playing": false, "speed": 1, "end": 20}},
        ]);
        let reply = engine.update(&rows);
        assert_eq!(engine.orbits.len(), 1, "{reply}");
        assert_eq!(reply[1]["pde"]["orbit"], true);
        assert_eq!(reply[1]["orbit"]["bodies"], 2);
        let energy = reply[1]["orbit"]["energy"].as_array().unwrap();
        assert!(energy.len() > 100);
        // Circular: separation 2, so v = 1/2 keeps the kinetic energy put.
        let k0 = energy[0][1].as_f64().unwrap();
        let k1 = energy[energy.len() - 1][1].as_f64().unwrap();
        assert!(
            (k0 - 0.25).abs() < 1e-12 && (k1 - k0).abs() < 1e-6,
            "{k0} {k1}"
        );
        engine.seek_sim(2, 5.0);
        let status = engine.sim_status();
        assert_eq!(status[0]["value"], 5.0);
        // A slider change keeps the time shown and recomputes the run.
        let mut rows = rows;
        rows[0]["latex"] = json!("a=0.4");
        engine.update(&rows);
        assert_eq!(engine.sim_status()[0]["value"], 5.0);
        let sim = engine.orbits[0].sim.lock().unwrap();
        assert!((sim.spec.vel[1][1] - 0.4).abs() < 1e-12);
    }

    #[test]
    fn paused_simulations_follow_the_box_when_it_pans_or_zooms() {
        // A PDE surface (and a PDE curve) is drawn in the box's own
        // coordinates, so a new range needs a new mesh even while the
        // simulation stands still; otherwise the old picture rides along
        // with the camera.
        for (latex, surface) in [("u_{t}=u_{xx}+u_{yy}", true), ("u_{t}=u_{xx}", false)] {
            let mut engine = Engine {
                mode: Mode::ThreeD,
                ..Engine::default()
            };
            engine.update(&json!([
                {"id": 1, "latex": latex, "sim": {"playing": false, "speed": 1}},
                {"id": 2, "latex": "u\\left(x,0\\right)=e^{-x^{2}}"},
            ]));
            assert_eq!(engine.sims.len(), 1, "{latex} is simulated");
            assert!(!engine.animating(), "it waits for Play");
            let mut view = View3::new(400.0, 300.0);
            let mut text = TextAtlas::empty();
            let keys = |engine: &mut Engine, view: &View3, text: &mut TextAtlas| {
                engine.with_frame_3d(view, 1.0, text, &[], |f, _, _| {
                    if surface {
                        f.surfaces_key
                    } else {
                        f.marks_key
                    }
                })
            };
            let first = keys(&mut engine, &view, &mut text);
            assert_eq!(keys(&mut engine, &view, &mut text), first, "nothing moved");
            view.zoom(2.0);
            let zoomed = keys(&mut engine, &view, &mut text);
            assert_ne!(zoomed, first, "{latex}: zooming redraws the simulation");
            view.pan_px(30.0, 10.0);
            assert_ne!(
                keys(&mut engine, &view, &mut text),
                zoomed,
                "{latex}: panning too"
            );
        }
    }

    #[test]
    fn solids_have_a_fill_slider_that_reaches_solid() {
        let mut engine = Engine {
            mode: Mode::ThreeD,
            ..Engine::default()
        };
        let reply = engine.update(&json!([
            {"id": 1, "latex": "x^2+y^2+z^2<4", "color": "#2d70b3"},
            {"id": 2, "latex": "0\\le z\\le 1", "color": "#2d70b3", "fillOpacity": 1},
        ]));
        assert_eq!(reply[0]["polygons"], true, "a solid shows the Fill slider");
        assert_eq!(engine.surfaces[0].color[3], SOLID_OPACITY);
        assert_eq!(engine.surfaces[1].color[3], 1.0, "Fill at 1 is solid");
    }

    #[test]
    fn names_and_colors() {
        assert_eq!(name_latex("a"), "a");
        assert_eq!(name_latex("a_1"), "a_{1}");
        assert_eq!(name_latex("alpha"), "\\alpha");
        assert_eq!(parse_color("#ffffff", 0.5), [1.0, 1.0, 1.0, 0.5]);
        assert_eq!(parse_color("nope", 1.0)[0], 0xc7 as f32 / 255.0);
    }
}
