use crate::grid::{axis_lines, grid_spacing, line_indices, AxisLines, AxisSteps, GridSettings};
use crate::implicit::{trace_implicit, Field};
use crate::loggrid::{log_lines, LogLine};
use crate::ode::{phase_field_marks, phase_solutions, Axes, Equation};
use crate::sample::{sample_curve, sample_parametric, Axis};
use crate::tess::{
    disc, fill_polygon, fill_rect, stroke_polyline, stroke_styled, LineStyle, Vertex,
};
use crate::text::TextAtlas;
use crate::vector::{self, VectorStyle};
use crate::Viewport;
use std::collections::HashMap;

/// Desmos's default curve colors, in the order new expressions receive them.
pub const DESMOS_COLORS: [[f32; 4]; 6] = [
    rgb(0xc7, 0x44, 0x40), // red
    rgb(0x2d, 0x70, 0xb3), // blue
    rgb(0x38, 0x8c, 0x46), // green
    rgb(0x60, 0x42, 0xa6), // purple
    rgb(0xfa, 0x7e, 0x19), // orange
    rgb(0x00, 0x00, 0x00), // black
];

const BACKGROUND: [f32; 4] = rgb(0xff, 0xff, 0xff);
const MINOR_GRID: [f32; 4] = rgb(0xee, 0xee, 0xee);
const MAJOR_GRID: [f32; 4] = rgb(0xcc, 0xcc, 0xcc);
const AXIS: [f32; 4] = rgb(0x2a, 0x2a, 0x2a);
const LABEL: [f32; 4] = rgb(0x1a, 0x1a, 0x1a);
/// Axis number size and halo radius, in logical pixels.
const LABEL_SIZE: f32 = 14.0;
const LABEL_HALO: f32 = 2.0;
/// Gap between an axis and its numbers, in logical pixels.
const LABEL_GAP: f32 = 4.0;
/// Height of a digit as a fraction of the font size (Arial's cap height).
const DIGIT_HEIGHT: f32 = 0.716;
const MINUS: char = '\u{2212}';

/// Logical-pixel distance aimed for between major grid lines.
pub const MAJOR_SPACING_LOGICAL: f64 = 100.0;
/// Desmos's default line thickness, in logical pixels.
pub const DEFAULT_CURVE_WIDTH: f32 = 2.5;
/// Desmos's default point size: the diameter in logical pixels.
pub const DEFAULT_POINT_SIZE: f32 = 9.0;

const fn rgb(r: u8, g: u8, b: u8) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// A curve to draw: y = f(x), or x = f(y) when `axis` is `Axis::Y`.
pub struct Curve<'a> {
    pub f: &'a (dyn Fn(f64) -> f64 + Sync),
    pub axis: Axis,
    pub color: [f32; 4],
    /// Thickness in logical pixels.
    pub width: f32,
    pub style: LineStyle,
    /// Changes whenever `f` does, so a [`LineCache`] can keep its samples.
    /// None means sample it afresh every frame.
    pub key: Option<u64>,
}

impl<'a> Curve<'a> {
    /// A solid y = f(x) curve of the default thickness.
    pub fn new(f: &'a (dyn Fn(f64) -> f64 + Sync), color: [f32; 4]) -> Self {
        Curve {
            f,
            axis: Axis::X,
            color,
            width: DEFAULT_CURVE_WIDTH,
            style: LineStyle::Solid,
            key: None,
        }
    }
}

/// An implicit curve f(x, y) = 0, including the boundary of a shaded
/// inequality. The shading itself is drawn by the renderer, not here.
pub struct Implicit<'a> {
    pub field: &'a dyn Field,
    pub color: [f32; 4],
    /// Thickness in logical pixels.
    pub width: f32,
    pub style: LineStyle,
    /// As [`Curve::key`].
    pub key: Option<u64>,
}

/// A parametric curve (x(t), y(t)) for t across `domain`; polar curves are
/// drawn as these too.
pub struct Parametric<'a> {
    pub x: &'a (dyn Fn(f64) -> f64 + Sync),
    pub y: &'a (dyn Fn(f64) -> f64 + Sync),
    pub domain: (f64, f64),
    pub color: [f32; 4],
    /// Thickness in logical pixels.
    pub width: f32,
    pub style: LineStyle,
    /// As [`Curve::key`].
    pub key: Option<u64>,
}

/// How a point is marked, matching Desmos's point styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointStyle {
    #[default]
    Filled,
    Open,
    Cross,
    /// Desmos's other point shapes.
    Square,
    Plus,
    Triangle,
    Diamond,
    Star,
}

/// A filled shape round `c`: a fan of triangles to each corner, given as
/// offsets from the centre in order.
fn fan(c: [f32; 2], corners: &[[f32; 2]], color: [f32; 4], out: &mut Vec<Vertex>) {
    for i in 0..corners.len() {
        let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
        out.push(Vertex::solid(c, color));
        out.push(Vertex::solid([c[0] + a[0], c[1] + a[1]], color));
        out.push(Vertex::solid([c[0] + b[0], c[1] + b[1]], color));
    }
}

/// The corners of a regular shape: `n` corners at radius `r`, every other
/// one at `inner` times r for a star, the first straight up.
fn corners(n: usize, r: f32, inner: Option<f32>) -> Vec<[f32; 2]> {
    let count = if inner.is_some() { 2 * n } else { n };
    (0..count)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / count as f32;
            let k = if i % 2 == 1 {
                inner.unwrap_or(1.0)
            } else {
                1.0
            };
            [r * k * a.cos(), r * k * a.sin()]
        })
        .collect()
}

/// Points in world coordinates, all drawn alike.
pub struct Points<'a> {
    pub points: &'a [[f64; 2]],
    pub color: [f32; 4],
    /// Diameter in logical pixels.
    pub size: f32,
    pub style: PointStyle,
    /// Whether the points themselves are drawn.
    pub dots: bool,
    /// A line joining the points in order, as a table's "lines" option
    /// draws: its width and pattern.
    pub line: Option<(f32, LineStyle)>,
}

/// A filled polygon with its outline, as `polygon(...)` draws.
pub struct Polygon<'a> {
    pub points: &'a [[f64; 2]],
    pub color: [f32; 4],
    /// The fill's opacity; Desmos's default is 0.4.
    pub fill: f32,
    /// Outline thickness in logical pixels; 0 draws no outline.
    pub width: f32,
    pub style: LineStyle,
}

/// Values over a grid of the plane, colored blue where negative and red
/// where positive, as a live simulation of u(x, y, t) draws them.
pub struct ColorMap<'a> {
    /// The grid's coordinates across and up.
    pub xs: &'a [f64],
    pub ys: &'a [f64],
    /// One value per point, row by row (x fastest).
    pub values: &'a [f64],
    /// The size of value drawn in full color.
    pub scale: f64,
    pub opacity: f32,
    /// Set when xs are radii and ys angles: each cell is a piece of a
    /// ring round the origin.
    pub polar: bool,
}

/// A differential equation: its slope or direction field over the view,
/// and the solutions from each start (a value for each of its quantities:
/// x, y and any initial derivatives, or a system's t, x and y).
pub struct SlopeField<'a> {
    pub equation: Equation<'a>,
    /// Which quantities go across and up.
    pub axes: Axes,
    /// Whether the equation reads its independent variable not at all.
    pub autonomous: bool,
    pub starts: &'a [Vec<f64>],
    pub color: [f32; 4],
    /// The solution curves' thickness in logical pixels.
    pub width: f32,
    pub style: LineStyle,
    /// Set for a vector field row, which draws arrows and flow lines
    /// instead of slope marks and solutions.
    pub vector: Option<VectorDraw<'a>>,
}

/// A vector field: the field itself, how to draw it, the flow lines
/// spread over the view (worked out once per view by the caller) and the
/// time in seconds that moves its particles.
#[derive(Clone, Copy)]
pub struct VectorDraw<'a> {
    pub f: &'a (dyn Fn(f64, f64) -> (f64, f64) + Sync),
    pub style: VectorStyle,
    pub streamlines: &'a [Vec<[f64; 2]>],
    pub time: f64,
}

/// How much of the row's colour the slope marks get, so the solution
/// curves stand out over them.
const FIELD_OPACITY: f32 = 0.45;
/// Slope mark thickness in logical pixels.
const FIELD_WIDTH: f32 = 1.5;

/// How a mark on top of the graph looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// A grey point of interest on the selected curve.
    Poi,
    /// A point of interest under the mouse or clicked: larger and labelled.
    Hot,
    /// The point following the mouse along a curve while tracing.
    Trace,
    /// No point, just its label centred over it, such as the probability
    /// of a shaded part of a normal curve.
    Note,
    /// A point's name, as geometry shows it: plain text in the point's
    /// colour, up and to the right.
    Name,
    /// A point's label from its style menu: plain text in its colour, at a
    /// size (Desmos's small 0, medium 1, large 2) and a place beside the
    /// point (see `LabelPlace`).
    Label { size: u8, place: LabelPlace },
}

/// Where a point's label goes, as Desmos's label orientation picks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelPlace {
    #[default]
    Default,
    Above,
    Below,
    Left,
    Right,
    Center,
}

impl LabelPlace {
    pub fn from_name(name: &str) -> LabelPlace {
        match name {
            "above" => LabelPlace::Above,
            "below" => LabelPlace::Below,
            "left" => LabelPlace::Left,
            "right" => LabelPlace::Right,
            "center" => LabelPlace::Center,
            _ => LabelPlace::Default,
        }
    }
}

/// A point drawn over everything else, with an optional coordinate label.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: [f64; 2],
    /// The curve's colour, used by trace points.
    pub color: [f32; 4],
    pub kind: MarkKind,
    pub label: Option<String>,
}

const POI: [f32; 4] = rgb(0x80, 0x80, 0x80);
const LABEL_BORDER: [f32; 4] = rgb(0xcc, 0xcc, 0xcc);

/// Everything to plot in one frame.
#[derive(Default)]
pub struct Plot<'a> {
    pub curves: &'a [Curve<'a>],
    pub parametrics: &'a [Parametric<'a>],
    pub implicits: &'a [Implicit<'a>],
    pub polygons: &'a [Polygon<'a>],
    pub points: &'a [Points<'a>],
    pub fields: &'a [SlopeField<'a>],
    /// Colored grids, drawn on the paper under the axes.
    pub maps: &'a [ColorMap<'a>],
    pub marks: &'a [Mark],
    /// Grid, axes and angle settings.
    pub grid: GridSettings,
    /// The wrench menu's axis steps, worked out.
    pub steps: AxisSteps,
}

/// One frame's triangles, in parts: the renderer draws `vertices` up to
/// `grid_after` (paper and grid), then any complex function's coloring,
/// then up to `shade_after` (the axes), then any inequality shading, then
/// the rest (axis numbers and curves), so shading sits over the grid and
/// under everything that has to stay readable.
pub struct Scene {
    pub vertices: Vec<Vertex>,
    pub grid_after: usize,
    pub shade_after: usize,
}

/// Blue below zero, clear at zero, red above, as heat maps are shaded.
fn map_color(v: f64, scale: f64, opacity: f32) -> [f32; 4] {
    if !v.is_finite() {
        return [1.0, 1.0, 1.0, 0.0];
    }
    let t = (v / scale.max(1e-300)).clamp(-1.0, 1.0) as f32;
    let alpha = opacity * t.abs().powf(0.7);
    if t > 0.0 {
        [0.85, 0.22, 0.2, alpha]
    } else {
        [0.17, 0.4, 0.85, alpha]
    }
}

/// A color map's cells, each two triangles shaded between its corners'
/// colors. Cells out of view are left out.
fn color_map(vp: &Viewport, map: &ColorMap, out: &mut Vec<Vertex>) {
    let (nx, ny) = (map.xs.len(), map.ys.len());
    if nx < 2 || ny < 2 || map.values.len() < nx * ny {
        return;
    }
    let (w, h) = (vp.width_px, vp.height_px);
    if map.polar {
        polar_color_map(vp, map, out);
        return;
    }
    let sx: Vec<f32> = map
        .xs
        .iter()
        .map(|x| vp.to_screen(*x, 0.0)[0] as f32)
        .collect();
    let sy: Vec<f32> = map
        .ys
        .iter()
        .map(|y| vp.to_screen(0.0, *y)[1] as f32)
        .collect();
    let colors: Vec<[f32; 4]> = map
        .values
        .iter()
        .map(|v| map_color(*v, map.scale, map.opacity))
        .collect();
    for j in 0..ny - 1 {
        let (y0, y1) = (sy[j], sy[j + 1]);
        if y0.min(y1) > h as f32 || y0.max(y1) < 0.0 {
            continue;
        }
        for i in 0..nx - 1 {
            let (x0, x1) = (sx[i], sx[i + 1]);
            if x0.min(x1) > w as f32 || x0.max(x1) < 0.0 {
                continue;
            }
            let c = |i: usize, j: usize| colors[j * nx + i];
            let (a, b, cc, d) = (c(i, j), c(i + 1, j), c(i + 1, j + 1), c(i, j + 1));
            if a[3] + b[3] + cc[3] + d[3] < 0.004 {
                continue;
            }
            out.extend_from_slice(&[
                Vertex::solid([x0, y0], a),
                Vertex::solid([x1, y0], b),
                Vertex::solid([x1, y1], cc),
                Vertex::solid([x0, y0], a),
                Vertex::solid([x1, y1], cc),
                Vertex::solid([x0, y1], d),
            ]);
        }
    }
}

/// A color map in polar coordinates: cells between rings and rays.
fn polar_color_map(vp: &Viewport, map: &ColorMap, out: &mut Vec<Vertex>) {
    let (nx, ny) = (map.xs.len(), map.ys.len());
    let (w, h) = (vp.width_px as f32, vp.height_px as f32);
    let rays: Vec<(f64, f64)> = map.ys.iter().map(|a| (a.cos(), a.sin())).collect();
    let mut at = Vec::with_capacity(nx * ny);
    for (c, s) in &rays {
        for r in map.xs {
            let p = vp.to_screen(r * c, r * s);
            at.push([p[0] as f32, p[1] as f32]);
        }
    }
    let colors: Vec<[f32; 4]> = map
        .values
        .iter()
        .map(|v| map_color(*v, map.scale, map.opacity))
        .collect();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let k = |i: usize, j: usize| j * nx + i;
            let corners = [k(i, j), k(i + 1, j), k(i + 1, j + 1), k(i, j + 1)];
            let ps = corners.map(|c| at[c]);
            if ps.iter().all(|p| p[0] < 0.0)
                || ps.iter().all(|p| p[0] > w)
                || ps.iter().all(|p| p[1] < 0.0)
                || ps.iter().all(|p| p[1] > h)
            {
                continue;
            }
            let cs = corners.map(|c| colors[c]);
            if cs.iter().map(|c| c[3]).sum::<f32>() < 0.004 {
                continue;
            }
            out.extend_from_slice(&[
                Vertex::solid(ps[0], cs[0]),
                Vertex::solid(ps[1], cs[1]),
                Vertex::solid(ps[2], cs[2]),
                Vertex::solid(ps[0], cs[0]),
                Vertex::solid(ps[2], cs[2]),
                Vertex::solid(ps[3], cs[3]),
            ]);
        }
    }
}

/// Builds the triangles for one frame: paper, grid, axes, axis numbers,
/// curves, then points on top. `scale` is the display's DPI scale (1.0 at
/// 100%, 1.5 at 150%).
pub fn build_scene(vp: &Viewport, scale: f32, plot: &Plot, text: &mut TextAtlas) -> Scene {
    build_scene_cached(vp, scale, plot, text, &mut LineCache::default())
}

/// The sampled lines of keyed curves from earlier frames. A curve whose key
/// and scale are unchanged is not sampled again: panning moves its lines,
/// and a slider that moves one curve leaves the others alone. When panning
/// leaves the area sampled, the curve is sampled over three times the view
/// each way, so the next stretch of panning is free too.
#[derive(Default)]
pub struct LineCache {
    curves: HashMap<u64, Sampled>,
    parametrics: HashMap<u64, Sampled>,
    implicits: HashMap<u64, Sampled>,
    /// Each line's triangles, by its key, width, style and colour, for the
    /// exact view they were made in: typing in one row or moving one slider
    /// redraws every other line from here instead of stroking it again.
    strokes: HashMap<u64, (Viewport, Vec<Vertex>)>,
}

/// Lines in the screen coordinates of the view they were sampled in.
struct Sampled {
    vp: Viewport,
    lines: Vec<Vec<[f32; 2]>>,
}

/// What to do for one curve this frame.
enum Plan {
    Reuse(Vec<Vec<[f32; 2]>>),
    Sample(Viewport),
}

/// Extra screen space kept when clipping reused lines, so thick lines and
/// round caps at the edge still draw.
const CLIP_MARGIN_PX: f32 = 32.0;

fn plan(cached: Option<&Sampled>, vp: &Viewport, widen: bool) -> Plan {
    let Some(c) = cached.filter(|c| {
        c.vp.units_per_px == vp.units_per_px && c.vp.y_scale == vp.y_scale && c.vp.log == vp.log
    }) else {
        return Plan::Sample(*vp);
    };
    let ((x0, x1), (y0, y1)) = (vp.x_range(), vp.y_range());
    let ((cx0, cx1), (cy0, cy1)) = (c.vp.x_range(), c.vp.y_range());
    if cx0 <= x0 && x1 <= cx1 && cy0 <= y0 && y1 <= cy1 {
        return Plan::Reuse(moved(&c.lines, &c.vp, vp));
    }
    if !widen {
        return Plan::Sample(*vp);
    }
    // Panning: sample a wider area so the next frames can reuse it.
    let mut wide = *vp;
    wide.width_px *= 3.0;
    wide.height_px *= 3.0;
    Plan::Sample(wide)
}

/// `lines` sampled in view `from`, moved into view `to` (same scale) and
/// cut down to what can be seen there.
fn moved(lines: &[Vec<[f32; 2]>], from: &Viewport, to: &Viewport) -> Vec<Vec<[f32; 2]>> {
    if from == to {
        return lines.to_vec();
    }
    let at = to.paper_to_screen(from.center[0], from.center[1]);
    let dx = (at[0] - from.width_px / 2.0) as f32;
    let dy = (at[1] - from.height_px / 2.0) as f32;
    let (w, h, m) = (to.width_px as f32, to.height_px as f32, CLIP_MARGIN_PX);
    let seen = |p: [f32; 2], q: [f32; 2]| {
        p[0].max(q[0]) >= -m
            && p[0].min(q[0]) <= w + m
            && p[1].max(q[1]) >= -m
            && p[1].min(q[1]) <= h + m
    };
    let mut out = Vec::new();
    for line in lines {
        let mut piece: Vec<[f32; 2]> = Vec::new();
        for pair in line.windows(2) {
            let p = [pair[0][0] + dx, pair[0][1] + dy];
            let q = [pair[1][0] + dx, pair[1][1] + dy];
            if seen(p, q) {
                if piece.is_empty() {
                    piece.push(p);
                }
                piece.push(q);
            } else if !piece.is_empty() {
                out.push(std::mem::take(&mut piece));
            }
        }
        if let [p] = line[..] {
            let p = [p[0] + dx, p[1] + dy];
            if seen(p, p) {
                piece.push(p);
            }
        }
        if !piece.is_empty() {
            out.push(piece);
        }
    }
    out
}

/// Samples (or reuses) one kind of curve: `key` and `sample` for each.
fn sample_all<T: Sync>(
    items: &[T],
    cache: &mut HashMap<u64, Sampled>,
    vp: &Viewport,
    widen: bool,
    key: impl Fn(&T) -> Option<u64>,
    sample: impl Fn(&T, &Viewport) -> Vec<Vec<[f32; 2]>> + Sync,
) -> Vec<Vec<Vec<[f32; 2]>>> {
    let plans: Vec<Plan> = items
        .iter()
        .map(|item| match key(item) {
            Some(k) => plan(cache.get(&k), vp, widen),
            None => Plan::Sample(*vp),
        })
        .collect();
    let sample = &sample;
    let results: Vec<Option<Vec<Vec<[f32; 2]>>>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = items
            .iter()
            .zip(&plans)
            .map(|(item, plan)| match plan {
                Plan::Sample(v) => Some(scope.spawn(move || sample(item, v))),
                Plan::Reuse(_) => None,
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.map(|j| j.join().unwrap_or_default()))
            .collect()
    });
    let mut used = HashMap::new();
    let mut out = Vec::with_capacity(items.len());
    for ((item, plan), result) in items.iter().zip(plans).zip(results) {
        let k = key(item);
        match (plan, result) {
            (Plan::Reuse(lines), _) => {
                if let Some(k) = k {
                    if let Some(c) = cache.remove(&k) {
                        used.insert(k, c);
                    }
                }
                out.push(lines);
            }
            (Plan::Sample(v), Some(lines)) => {
                let shown = moved(&lines, &v, vp);
                if let Some(k) = k {
                    used.insert(k, Sampled { vp: v, lines });
                }
                out.push(shown);
            }
            (Plan::Sample(_), None) => out.push(Vec::new()),
        }
    }
    // Only what this frame drew is kept.
    *cache = used;
    out
}

/// Lines to stroke: the lines, width in pixels, style and colour.
type Stroke = (Vec<Vec<[f32; 2]>>, f32, LineStyle, [f32; 4]);

fn stroke_key(kind: u64, key: u64, width: f32, style: LineStyle, color: [f32; 4]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (kind, key, width.to_bits(), style as u8).hash(&mut h);
    color.map(f32::to_bits).hash(&mut h);
    h.finish()
}

/// As [`stroke_all`], taking each keyed line's triangles from `cache` when
/// it was stroked in this same view, and keeping what this frame made.
fn stroke_cached(
    strokes: &[Stroke],
    keys: &[Option<u64>],
    vp: &Viewport,
    cache: &mut HashMap<u64, (Viewport, Vec<Vertex>)>,
    out: &mut Vec<Vertex>,
) {
    let hit = |k: &Option<u64>| k.and_then(|k| cache.get(&k)).is_some_and(|(v, _)| v == vp);
    let missing: Vec<usize> = (0..strokes.len()).filter(|&i| !hit(&keys[i])).collect();
    // A moving view (panning, zooming) can use nothing kept, and keeping
    // this frame's lines would only cost a copy: stroke straight into `out`.
    if missing.len() == strokes.len() && cache.values().any(|(v, _)| v != vp) {
        cache.clear();
        stroke_all(strokes, out);
        // An empty entry marks the view, so a still next frame starts keeping.
        cache.insert(0, (*vp, Vec::new()));
        return;
    }
    let kept: usize = cache.values().map(|(_, v)| v.len()).sum();
    out.reserve(kept);
    // The lines to stroke afresh, each on its own, split over threads.
    let fresh: Vec<Vec<Vertex>> = {
        let todo: Vec<&Stroke> = missing.iter().map(|&i| &strokes[i]).collect();
        stroke_each(&todo)
    };
    let mut fresh = missing.into_iter().zip(fresh).peekable();
    let mut used = HashMap::new();
    for (i, key) in keys.iter().enumerate() {
        let vertices = match fresh.peek() {
            Some((j, _)) if *j == i => fresh.next().map(|(_, v)| v).unwrap_or_default(),
            _ => key
                .and_then(|k| cache.remove(&k))
                .map(|(_, v)| v)
                .unwrap_or_default(),
        };
        out.extend_from_slice(&vertices);
        if let Some(k) = key {
            used.insert(*k, (*vp, vertices));
        }
    }
    *cache = used;
}

/// Strokes every line, in order, splitting the work across threads when
/// there is enough of it.
fn stroke_all(strokes: &[Stroke], out: &mut Vec<Vertex>) {
    let stroke = |strokes: &[Stroke], out: &mut Vec<Vertex>| {
        for (lines, width, style, color) in strokes {
            for line in lines {
                stroke_styled(line, *width, *style, *color, out);
            }
        }
    };
    let points: usize = strokes.iter().flat_map(|s| &s.0).map(Vec::len).sum();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    // Below this a thread costs more than it saves.
    const POINTS_PER_THREAD: usize = 4096;
    let threads = threads.min(points / POINTS_PER_THREAD).min(strokes.len());
    if threads <= 1 {
        stroke(strokes, out);
        return;
    }
    // Contiguous runs of about equal points, so the order is kept.
    let mut runs = Vec::with_capacity(threads);
    let (mut start, mut seen) = (0, 0);
    for (i, s) in strokes.iter().enumerate() {
        seen += s.0.iter().map(Vec::len).sum::<usize>();
        if seen * threads >= points * (runs.len() + 1) {
            runs.push(&strokes[start..=i]);
            start = i + 1;
        }
    }
    if start < strokes.len() {
        runs.push(&strokes[start..]);
    }
    let parts: Vec<Vec<Vertex>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = runs
            .iter()
            .map(|run| {
                scope.spawn(move || {
                    let mut part = Vec::new();
                    stroke(run, &mut part);
                    part
                })
            })
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap_or_default())
            .collect()
    });
    out.reserve(parts.iter().map(Vec::len).sum());
    for part in parts {
        out.extend_from_slice(&part);
    }
}

/// Each stroke's triangles on their own, in order, split across threads
/// when there is enough work.
fn stroke_each(strokes: &[&Stroke]) -> Vec<Vec<Vertex>> {
    let one = |&&(ref lines, width, style, color): &&Stroke| {
        // About 14 corners a point; growing a big buffer step by step
        // costs more than the stroking.
        let n: usize = lines.iter().map(Vec::len).sum();
        let mut part = Vec::with_capacity(n * 16);
        for line in lines {
            stroke_styled(line, width, style, color, &mut part);
        }
        part
    };
    let points: usize = strokes.iter().flat_map(|s| &s.0).map(Vec::len).sum();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    const POINTS_PER_THREAD: usize = 4096;
    let threads = threads.min(points / POINTS_PER_THREAD).min(strokes.len());
    if threads <= 1 {
        return strokes.iter().map(one).collect();
    }
    // Contiguous runs of about equal points, so the order is kept.
    let mut runs = Vec::with_capacity(threads);
    let (mut start, mut seen) = (0, 0);
    for (i, s) in strokes.iter().enumerate() {
        seen += s.0.iter().map(Vec::len).sum::<usize>();
        if seen * threads >= points * (runs.len() + 1) {
            runs.push(&strokes[start..=i]);
            start = i + 1;
        }
    }
    if start < strokes.len() {
        runs.push(&strokes[start..]);
    }
    std::thread::scope(|scope| {
        let jobs: Vec<_> = runs
            .into_iter()
            .map(|run| scope.spawn(move || run.iter().map(one).collect::<Vec<_>>()))
            .collect();
        jobs.into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect()
    })
}

/// As [`build_scene`], reusing lines from `cache` where it can.
pub fn build_scene_cached(
    vp: &Viewport,
    scale: f32,
    plot: &Plot,
    text: &mut TextAtlas,
    cache: &mut LineCache,
) -> Scene {
    let Plot {
        curves,
        parametrics,
        implicits,
        polygons,
        points,
        fields,
        maps,
        marks,
        grid: ref settings,
        steps,
    } = *plot;
    // Projector mode draws every line and label bigger, as Desmos does.
    let scale = if settings.projector {
        scale * 1.4
    } else {
        scale
    };
    let mut out = Vec::with_capacity(64 * 1024);
    let (w, h) = (vp.width_px as f32, vp.height_px as f32);
    fill_rect(0.0, 0.0, w, h, BACKGROUND, &mut out);

    let target = MAJOR_SPACING_LOGICAL * scale as f64;
    let spacing = grid_spacing(vp.units_per_px, target);
    let xs = axis_lines(steps.x_step, steps.x_center, vp.units_per_px, target);
    let ys = axis_lines(steps.y_step, 0.0, vp.y_units_per_px(), target);
    let (x0, x1) = vp.x_range();
    let (y0, y1) = vp.y_range();
    let thin = scale.max(1.0).round();
    // A log axis has lines of its own, picked along the paper.
    let min_minor = MIN_MINOR_PX * scale as f64;
    let log_x = vp.log[0].then(|| {
        let (a, b) = (
            vp.screen_to_paper(0.0, 0.0)[0],
            vp.screen_to_paper(vp.width_px, 0.0)[0],
        );
        log_lines(a, b, vp.units_per_px, target, min_minor)
    });
    let log_y = vp.log[1].then(|| {
        let (a, b) = (
            vp.screen_to_paper(0.0, vp.height_px)[1],
            vp.screen_to_paper(0.0, 0.0)[1],
        );
        log_lines(a, b, vp.y_units_per_px(), target, min_minor)
    });

    if settings.grid && settings.polar {
        polar_grid(
            vp,
            spacing.major,
            spacing.minor,
            settings.minor,
            thin,
            &mut out,
        );
    } else if settings.grid {
        // Minor lines first so major lines and axes draw over them.
        let passes: &[Pass] = if settings.minor {
            &[Pass::Minor, Pass::Major]
        } else {
            &[Pass::Major]
        };
        for &pass in passes {
            let color = match pass {
                Pass::Minor => MINOR_GRID,
                Pass::Major => MAJOR_GRID,
            };
            for (axis, (lo, hi), upp) in [
                (&xs, (x0, x1), vp.units_per_px),
                (&ys, (y0, y1), vp.y_units_per_px()),
            ] {
                let vertical = std::ptr::eq(axis, &xs);
                let log = if vertical { &log_x } else { &log_y };
                if let Some(lines) = log {
                    for line in lines.iter().filter(|l| l.major == (pass == Pass::Major)) {
                        if vertical {
                            let sx = snap(vp.to_screen(line.at, 1.0)[0] as f32, thin);
                            stroke_polyline(&[[sx, 0.0], [sx, h]], thin, color, &mut out);
                        } else {
                            let sy = snap(vp.to_screen(1.0, line.at)[1] as f32, thin);
                            stroke_polyline(&[[0.0, sy], [w, sy]], thin, color, &mut out);
                        }
                    }
                    continue;
                }
                let step = match pass {
                    Pass::Minor => axis.minor,
                    Pass::Major => axis.major,
                };
                // Minor lines closer than a few pixels are a grey smear.
                if pass == Pass::Minor && step / upp < MIN_MINOR_PX * scale as f64 {
                    continue;
                }
                let ratio = (axis.major / axis.minor).round() as i64;
                for i in line_indices(lo - axis.origin, hi - axis.origin, step) {
                    let at = axis.origin + i as f64 * step;
                    let on_axis = at.abs() < step * 1e-9;
                    let skipped = match pass {
                        Pass::Minor => i % ratio == 0,
                        Pass::Major => on_axis,
                    };
                    if skipped {
                        continue;
                    }
                    if vertical {
                        let sx = snap(vp.to_screen(at, 0.0)[0] as f32, thin);
                        stroke_polyline(&[[sx, 0.0], [sx, h]], thin, color, &mut out);
                    } else {
                        let sy = snap(vp.to_screen(0.0, at)[1] as f32, thin);
                        stroke_polyline(&[[0.0, sy], [w, sy]], thin, color, &mut out);
                    }
                }
            }
        }
    }

    for map in maps {
        color_map(vp, map, &mut out);
    }
    let grid_after = out.len();
    let axis_w = (1.5 * scale).round().max(1.0);
    let [ox, oy] = vp.to_screen(steps.y_axis_x, 0.0);
    let (ox, oy) = (snap(ox as f32, axis_w), snap(oy as f32, axis_w));
    if settings.y_axis && (0.0..=w).contains(&ox) {
        stroke_polyline(&[[ox, 0.0], [ox, h]], axis_w, AXIS, &mut out);
    }
    if settings.x_axis && (0.0..=h).contains(&oy) {
        stroke_polyline(&[[0.0, oy], [w, oy]], axis_w, AXIS, &mut out);
    }
    // Arrows and labels at the axes' ends, as Desmos's settings add them.
    let head = 9.0 * scale;
    let arrow = |tip: [f32; 2], dir: [f32; 2], out: &mut Vec<Vertex>| {
        let back = [tip[0] - dir[0] * head, tip[1] - dir[1] * head];
        let side = [-dir[1] * head * 0.45, dir[0] * head * 0.45];
        fill_polygon(
            &[
                tip,
                [back[0] + side[0], back[1] + side[1]],
                [back[0] - side[0], back[1] - side[1]],
            ],
            AXIS,
            out,
        );
    };
    if settings.x_axis && (0.0..=h).contains(&oy) {
        if settings.x_arrows >= 1 {
            arrow([w - 1.0, oy], [1.0, 0.0], &mut out);
        }
        if settings.x_arrows >= 2 {
            arrow([1.0, oy], [-1.0, 0.0], &mut out);
        }
        if !settings.x_label.is_empty() && text.has_font() {
            let size = (16.0 * scale).round();
            let tw = text.measure(&settings.x_label, size);
            let x = w - tw - 6.0 * scale - if settings.x_arrows > 0 { head } else { 0.0 };
            text.draw(
                &settings.x_label,
                size,
                2.0 * scale,
                x,
                oy - 8.0 * scale,
                AXIS,
                &mut out,
            );
        }
    }
    if settings.y_axis && (0.0..=w).contains(&ox) {
        if settings.y_arrows >= 1 {
            arrow([ox, 1.0], [0.0, -1.0], &mut out);
        }
        if settings.y_arrows >= 2 {
            arrow([ox, h - 1.0], [0.0, 1.0], &mut out);
        }
        if !settings.y_label.is_empty() && text.has_font() {
            let size = (16.0 * scale).round();
            let y = 18.0 * scale + if settings.y_arrows > 0 { head } else { 0.0 };
            text.draw(
                &settings.y_label,
                size,
                2.0 * scale,
                ox + 8.0 * scale,
                y,
                AXIS,
                &mut out,
            );
        }
    }

    let shade_after = out.len();
    if settings.polar {
        let square = |major| AxisLines {
            major,
            minor: major,
            origin: 0.0,
            multiple: 1,
            custom: false,
        };
        let (major, major_y) = (square(spacing.major), square(spacing.major));
        labels(
            vp,
            scale,
            &major,
            &major_y,
            None,
            0.0,
            [None, None],
            settings,
            text,
            &mut out,
        );
    } else {
        let at = steps.y_axis_x;
        labels(
            vp,
            scale,
            &xs,
            &ys,
            steps.sigma,
            at,
            [log_x.as_deref(), log_y.as_deref()],
            settings,
            text,
            &mut out,
        );
    }
    if settings.grid && settings.polar {
        angle_labels(vp, scale, settings.degrees, text, &mut out);
    }

    // Sampling and tracing are the expensive parts, so every curve runs on
    // its own thread, unless its lines from an earlier frame still serve.
    let sampled = sample_all(
        curves,
        &mut cache.curves,
        vp,
        true,
        |c| c.key,
        |c, v| sample_curve(c.f, v, c.axis),
    );
    let swept = sample_all(
        parametrics,
        &mut cache.parametrics,
        vp,
        true,
        |p| p.key,
        |p, v| sample_parametric(p.x, p.y, p.domain, v),
    );
    // Tracing three times the view each way costs too much to do ahead.
    let traced = sample_all(
        implicits,
        &mut cache.implicits,
        vp,
        false,
        |i| i.key,
        |i, v| trace_implicit(i.field, v),
    );
    for polygon in polygons {
        draw_polygon(vp, scale, polygon, &mut out);
    }
    let strokes: Vec<Stroke> = (curves.iter().zip(sampled))
        .map(|(c, lines)| (lines, c.width * scale, c.style, c.color))
        .chain((parametrics.iter().zip(swept)).map(|(p, l)| (l, p.width * scale, p.style, p.color)))
        .chain((implicits.iter().zip(traced)).map(|(i, l)| (l, i.width * scale, i.style, i.color)))
        .collect();
    // Lines can share a key (the branches of one list row), so each also
    // carries how many times its key came before.
    let mut seen: HashMap<u64, u64> = HashMap::new();
    let keys: Vec<Option<u64>> = (curves.iter().map(|c| c.key.map(|k| (0, k))))
        .chain(parametrics.iter().map(|p| p.key.map(|k| (1, k))))
        .chain(implicits.iter().map(|i| i.key.map(|k| (2, k))))
        .zip(&strokes)
        .map(|(key, (_, width, style, color))| {
            key.map(|(kind, k)| {
                let key = stroke_key(kind, k, *width, *style, *color);
                let nth = seen.entry(key).or_default();
                *nth += 1;
                key ^ nth.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            })
        })
        .collect();
    // Slope marks go under every curve, and solutions over them.
    for field in fields {
        draw_marks(vp, scale, field, &mut out);
    }
    stroke_cached(&strokes, &keys, vp, &mut cache.strokes, &mut out);
    for field in fields {
        draw_solutions(vp, scale, field, &mut out);
    }
    for set in points {
        draw_points(vp, scale, set, &mut out);
    }
    // Labels go after every dot so none is hidden under a neighbour.
    for mark in marks {
        draw_mark(vp, scale, mark, &mut out);
    }
    for mark in marks {
        if let (MarkKind::Name, Some(label)) = (mark.kind, &mark.label) {
            draw_name(
                vp,
                scale,
                mark,
                label,
                1,
                LabelPlace::Default,
                text,
                &mut out,
            );
            continue;
        }
        if let (MarkKind::Label { size, place }, Some(label)) = (mark.kind, &mark.label) {
            draw_name(vp, scale, mark, label, size, place, text, &mut out);
            continue;
        }
        if let Some(label) = &mark.label {
            let centred = mark.kind == MarkKind::Note;
            draw_mark_label(vp, scale, mark.at, label, centred, text, &mut out);
        }
    }
    Scene {
        vertices: out,
        grid_after,
        shade_after,
    }
}

fn draw_polygon(vp: &Viewport, scale: f32, polygon: &Polygon, out: &mut Vec<Vertex>) {
    // Far-off vertices are clamped so f32 vertices stay accurate.
    const CLAMP: f64 = 1.0e5;
    let ring: Vec<[f32; 2]> = polygon
        .points
        .iter()
        .map(|p| vp.to_screen(p[0], p[1]))
        .filter(|s| s[0].is_finite() && s[1].is_finite())
        .map(|s| {
            [
                s[0].clamp(-CLAMP, CLAMP) as f32,
                s[1].clamp(-CLAMP, CLAMP) as f32,
            ]
        })
        .collect();
    let [r, g, b, a] = polygon.color;
    if polygon.fill > 0.0 {
        fill_polygon(&ring, [r, g, b, a * polygon.fill], out);
    }
    if polygon.width > 0.0 && ring.len() >= 2 {
        let mut closed = ring.clone();
        closed.push(ring[0]);
        stroke_styled(
            &closed,
            polygon.width * scale,
            polygon.style,
            polygon.color,
            out,
        );
    }
}

fn draw_marks(vp: &Viewport, scale: f32, field: &SlopeField, out: &mut Vec<Vertex>) {
    if let Some(v) = &field.vector {
        return draw_arrows(vp, scale, field, v, out);
    }
    let [r, g, b, a] = field.color;
    let faint = [r, g, b, a * FIELD_OPACITY];
    let to_f32 = |p: [f64; 2]| {
        let s = vp.to_screen(p[0], p[1]);
        [s[0] as f32, s[1] as f32]
    };
    for [p, q] in phase_field_marks(
        &field.equation,
        field.axes,
        field.autonomous,
        vp,
        scale as f64,
    ) {
        stroke_polyline(&[to_f32(p), to_f32(q)], FIELD_WIDTH * scale, faint, out);
    }
}

/// A vector field's arrows, faint in the row's color or colored by
/// strength.
fn draw_arrows(
    vp: &Viewport,
    scale: f32,
    field: &SlopeField,
    v: &VectorDraw,
    out: &mut Vec<Vertex>,
) {
    if !v.style.arrows {
        return;
    }
    let [r, g, b, a] = field.color;
    let faint = [r, g, b, a * VECTOR_OPACITY];
    let to_f32 = |p: [f64; 2]| {
        let s = vp.to_screen(p[0], p[1]);
        [s[0] as f32, s[1] as f32]
    };
    for arrow in vector::arrows(v.f, vp, scale as f64, &v.style) {
        let color = if v.style.magnitude {
            vector::strength_color(arrow.strength, a * 0.85)
        } else {
            faint
        };
        for [p, q] in arrow.strokes {
            stroke_polyline(&[to_f32(p), to_f32(q)], FIELD_WIDTH * scale, color, out);
        }
    }
}

/// A vector field's flow lines through its points and spread over the
/// view, and the particles drifting along them.
fn draw_flow(vp: &Viewport, scale: f32, field: &SlopeField, v: &VectorDraw, out: &mut Vec<Vertex>) {
    let mut lines: Vec<Vec<[f64; 2]>> = Vec::new();
    if v.style.flow {
        lines = std::thread::scope(|s| {
            let jobs: Vec<_> = field
                .starts
                .iter()
                .filter(|st| st.len() >= 3)
                .map(|st| s.spawn(move || vector::flow_line(v.f, [st[1], st[2]], vp)))
                .collect();
            jobs.into_iter().filter_map(|j| j.join().ok()).collect()
        });
    }
    let auto = if v.style.streamlines {
        v.streamlines
    } else {
        &[]
    };
    let to_f32 = |p: [f64; 2]| {
        let s = vp.to_screen(p[0], p[1]);
        [s[0] as f32, s[1] as f32]
    };
    let [r, g, b, a] = field.color;
    // Spread-out lines are thinner and lighter than ones through points.
    let light = [r, g, b, a * 0.7];
    // Pieces are colored by the field's strength against the strongest
    // arrow in view.
    let strongest = if v.style.magnitude {
        strongest_in_view(v.f, vp)
    } else {
        0.0
    };
    for (line, through) in lines
        .iter()
        .map(|l| (l, true))
        .chain(auto.iter().map(|l| (l, false)))
    {
        if v.style.magnitude {
            for w in line.windows(2) {
                let (u, q) = (v.f)(w[0][0], w[0][1]);
                let share = if strongest > 0.0 {
                    u.hypot(q) / strongest
                } else {
                    0.0
                };
                let width = if through {
                    field.width
                } else {
                    field.width * 0.6
                };
                stroke_polyline(
                    &[to_f32(w[0]), to_f32(w[1])],
                    width * scale,
                    vector::strength_color(share, a),
                    out,
                );
            }
        } else if through {
            draw_points(
                vp,
                scale,
                &Points {
                    points: line,
                    color: field.color,
                    size: 0.0,
                    style: PointStyle::Filled,
                    dots: false,
                    line: Some((field.width, field.style)),
                },
                out,
            );
        } else {
            let pts: Vec<[f32; 2]> = line.iter().map(|p| to_f32(*p)).collect();
            stroke_polyline(&pts, field.width * 0.6 * scale, light, out);
        }
    }
    if v.style.particles {
        let dark = [r * 0.6, g * 0.6, b * 0.6, a];
        for line in lines.iter().chain(auto.iter()) {
            for [p, q] in
                vector::particles(line, vp, v.time, 36.0 * scale as f64, 40.0 * scale as f64)
            {
                stroke_polyline(&[to_f32(p), to_f32(q)], 3.0 * scale, dark, out);
            }
        }
    }
}

/// The field's largest size over the arrow lattice in view.
fn strongest_in_view(f: &(dyn Fn(f64, f64) -> (f64, f64) + Sync), vp: &Viewport) -> f64 {
    let (x0, x1) = vp.x_range();
    let (y0, y1) = vp.y_range();
    let mut m: f64 = 0.0;
    for i in 0..=16 {
        for j in 0..=16 {
            let (u, v) = f(
                x0 + (x1 - x0) * i as f64 / 16.0,
                y0 + (y1 - y0) * j as f64 / 16.0,
            );
            let n = u.hypot(v);
            if n.is_finite() {
                m = m.max(n);
            }
        }
    }
    m
}

/// How much of the row's colour a vector field's arrows get.
const VECTOR_OPACITY: f32 = 0.6;

fn draw_solutions(vp: &Viewport, scale: f32, field: &SlopeField, out: &mut Vec<Vertex>) {
    if let Some(v) = &field.vector {
        return draw_flow(vp, scale, field, v, out);
    }
    // Each solution is integrated on its own thread.
    let lines: Vec<Vec<[f64; 2]>> = std::thread::scope(|s| {
        let jobs: Vec<_> = field
            .starts
            .iter()
            .map(|start| {
                s.spawn(move || {
                    phase_solutions(&field.equation, field.axes, field.autonomous, start, vp)
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect()
    });
    for line in &lines {
        draw_points(
            vp,
            scale,
            &Points {
                points: line,
                color: field.color,
                size: 0.0,
                style: PointStyle::Filled,
                dots: false,
                line: Some((field.width, field.style)),
            },
            out,
        );
    }
}

/// Point sets longer than this are thinned as they are drawn: points
/// that would land on top of one already drawn are skipped.
const CROWDED: usize = 10_000;

fn draw_points(vp: &Viewport, scale: f32, set: &Points, out: &mut Vec<Vertex>) {
    if let Some((width, style)) = set.line {
        // Far-off points are clamped so f32 vertices stay accurate.
        const CLAMP: f64 = 1.0e5;
        // A long run drops points within a tenth of a pixel of the last
        // one kept, which can't be seen, so a huge list stays cheap to draw.
        let thin = set.points.len() > CROWDED;
        let mut run: Vec<[f32; 2]> = Vec::new();
        for p in set
            .points
            .iter()
            .chain(std::iter::once(&[f64::NAN, f64::NAN]))
        {
            let [sx, sy] = vp.to_screen(p[0], p[1]);
            if sx.is_finite() && sy.is_finite() {
                let q = [
                    sx.clamp(-CLAMP, CLAMP) as f32,
                    sy.clamp(-CLAMP, CLAMP) as f32,
                ];
                if thin {
                    if let Some(last) = run.last() {
                        if (q[0] - last[0]).abs() < 0.1 && (q[1] - last[1]).abs() < 0.1 {
                            continue;
                        }
                    }
                }
                run.push(q);
            } else {
                if run.len() >= 2 {
                    stroke_styled(&run, width * scale, style, set.color, out);
                }
                run.clear();
            }
        }
    }
    if !set.dots {
        return;
    }
    let r = set.size * scale / 2.0;
    let (w, h) = (vp.width_px as f32, vp.height_px as f32);
    // In a crowded set, a point is drawn only when no earlier one landed
    // in its cell of the screen (a quarter of a point across), so a list
    // of millions of points costs at most one point per cell.
    let mut taken = Vec::new();
    let cell = (r / 2.0).max(1.0);
    let cols = ((w + 2.0 * r) / cell) as usize + 1;
    if set.points.len() > CROWDED {
        taken = vec![false; cols * (((h + 2.0 * r) / cell) as usize + 1)];
    }
    for p in set.points {
        let [sx, sy] = vp.to_screen(p[0], p[1]);
        let c = [sx as f32, sy as f32];
        let visible = (-r..=w + r).contains(&c[0]) && (-r..=h + r).contains(&c[1]);
        if !visible {
            continue;
        }
        if !taken.is_empty() {
            let at = ((c[1] + r) / cell) as usize * cols + ((c[0] + r) / cell) as usize;
            if std::mem::replace(&mut taken[at], true) {
                continue;
            }
        }
        match set.style {
            PointStyle::Filled => disc(c, r, set.color, out),
            PointStyle::Open => {
                // A white centre inside a ring of the point's colour.
                disc(c, r, set.color, out);
                disc(c, r * 0.55, BACKGROUND, out);
            }
            PointStyle::Square => {
                let a = r * 0.85;
                fan(c, &[[-a, -a], [a, -a], [a, a], [-a, a]], set.color, out);
            }
            PointStyle::Diamond => fan(c, &corners(4, r * 1.1, None), set.color, out),
            PointStyle::Triangle => {
                let mut t = corners(3, r * 1.15, None);
                t.iter_mut().for_each(|p| p[1] += r * 0.2);
                fan(c, &t, set.color, out);
            }
            PointStyle::Star => fan(c, &corners(5, r * 1.25, Some(0.45)), set.color, out),
            PointStyle::Plus => {
                let (a, k) = (r * 0.95, (r * 0.45).max(1.0));
                stroke_polyline(&[[c[0] - a, c[1]], [c[0] + a, c[1]]], k, set.color, out);
                stroke_polyline(&[[c[0], c[1] - a], [c[0], c[1] + a]], k, set.color, out);
            }
            PointStyle::Cross => {
                let (a, k) = (r * 0.8, (r * 0.45).max(1.0));
                stroke_polyline(
                    &[[c[0] - a, c[1] - a], [c[0] + a, c[1] + a]],
                    k,
                    set.color,
                    out,
                );
                stroke_polyline(
                    &[[c[0] - a, c[1] + a], [c[0] + a, c[1] - a]],
                    k,
                    set.color,
                    out,
                );
            }
        }
    }
}

fn draw_mark(vp: &Viewport, scale: f32, mark: &Mark, out: &mut Vec<Vertex>) {
    let [sx, sy] = vp.to_screen(mark.at[0], mark.at[1]);
    if !(sx.is_finite() && sy.is_finite()) {
        return;
    }
    let c = [sx as f32, sy as f32];
    match mark.kind {
        MarkKind::Poi => disc(c, 4.0 * scale, POI, out),
        MarkKind::Hot => {
            disc(c, 6.5 * scale, BACKGROUND, out);
            disc(c, 5.0 * scale, POI, out);
        }
        MarkKind::Trace => {
            disc(c, 7.5 * scale, BACKGROUND, out);
            disc(c, 6.0 * scale, mark.color, out);
        }
        MarkKind::Note | MarkKind::Name | MarkKind::Label { .. } => {}
    }
}

/// A point's name beside it, in its colour, with a white halo so lines
/// under it don't hide it.
#[allow(clippy::too_many_arguments)]
fn draw_name(
    vp: &Viewport,
    scale: f32,
    mark: &Mark,
    label: &str,
    size: u8,
    place: LabelPlace,
    text: &mut TextAtlas,
    out: &mut Vec<Vertex>,
) {
    if !text.has_font() {
        return;
    }
    let [sx, sy] = vp.to_screen(mark.at[0], mark.at[1]);
    if !(sx.is_finite() && sy.is_finite()) {
        return;
    }
    let size = ([13.0, 16.0, 22.0][size.min(2) as usize] * scale).round();
    let parts = subscripted(label);
    let sub_size = (size * 0.72).round();
    let width: f32 = parts
        .iter()
        .map(|(part, sub)| text.measure(part, if *sub { sub_size } else { size }))
        .sum();
    let (sx, sy) = (sx as f32, sy as f32);
    let gap = 7.0 * scale;
    // The baseline sits about a third of the size below the text's middle.
    let mid = size * 0.35;
    let (mut x, y) = match place {
        LabelPlace::Default => (sx + gap, sy - gap),
        LabelPlace::Above => (sx - width / 2.0, sy - gap - size * 0.2),
        LabelPlace::Below => (sx - width / 2.0, sy + gap + size * 0.8),
        LabelPlace::Left => (sx - gap - width, sy + mid),
        LabelPlace::Right => (sx + gap, sy + mid),
        LabelPlace::Center => (sx - width / 2.0, sy + mid),
    };
    // F_g or T_{AB}: the part after _ as a smaller, lower subscript.
    for (part, sub) in parts {
        let (sz, dy) = if sub {
            (sub_size, size * 0.28)
        } else {
            (size, 0.0)
        };
        text.draw(&part, sz, 2.0 * scale, x, y + dy, mark.color, out);
        x += text.measure(&part, sz);
    }
}

/// A label split into plain and subscript parts: `F_g = 5` is F, g
/// (subscript), " = 5"; `T_{AB}` takes the braces' contents.
fn subscripted(label: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut plain = String::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' && chars.peek().is_some() {
            if !plain.is_empty() {
                out.push((std::mem::take(&mut plain), false));
            }
            let mut sub = String::new();
            if chars.peek() == Some(&'{') {
                chars.next();
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    sub.push(c);
                }
            } else {
                while let Some(&c) = chars.peek() {
                    if !c.is_alphanumeric() {
                        break;
                    }
                    sub.push(c);
                    chars.next();
                }
            }
            out.push((sub, true));
        } else {
            plain.push(c);
        }
    }
    if !plain.is_empty() {
        out.push((plain, false));
    }
    out
}

/// A coordinate label in a white box up and to the right of the point,
/// flipped to stay on screen, or `centred` on it.
fn draw_mark_label(
    vp: &Viewport,
    scale: f32,
    at: [f64; 2],
    label: &str,
    centred: bool,
    text: &mut TextAtlas,
    out: &mut Vec<Vertex>,
) {
    if !text.has_font() {
        return;
    }
    let [sx, sy] = vp.to_screen(at[0], at[1]);
    let size = [vp.width_px as f32, vp.height_px as f32];
    label_box(
        [sx as f32, sy as f32],
        size,
        scale,
        label,
        centred,
        text,
        out,
    );
}

/// A trace point at pixel `c` in the curve's `color`, with its
/// coordinates in a white box beside it, as a 3D graph's trace shows.
/// `area` is the graph area's size in pixels.
pub fn trace_mark_px(
    c: [f32; 2],
    area: [f32; 2],
    scale: f32,
    color: [f32; 4],
    label: &str,
    text: &mut TextAtlas,
    out: &mut Vec<Vertex>,
) {
    // A shade darker than the surface it usually sits on, so it shows.
    let dark = [color[0] * 0.7, color[1] * 0.7, color[2] * 0.7, 1.0];
    disc(c, 7.5 * scale, BACKGROUND, out);
    disc(c, 6.0 * scale, dark, out);
    if text.has_font() {
        label_box(c, area, scale, label, false, text, out);
    }
}

/// A coordinate label in a white box up and to the right of pixel
/// (`sx`, `sy`), flipped to stay inside `area`, or `centred` on it.
fn label_box(
    [sx, sy]: [f32; 2],
    [w, h]: [f32; 2],
    scale: f32,
    label: &str,
    centred: bool,
    text: &mut TextAtlas,
    out: &mut Vec<Vertex>,
) {
    let size = (15.0 * scale).round();
    let pad = 5.0 * scale;
    let width = text.measure(label, size) + 2.0 * pad;
    let height = size + 2.0 * pad;
    let gap = 10.0 * scale;
    let mut x0 = sx + gap;
    if x0 + width > w {
        x0 = sx - gap - width;
    }
    let mut y0 = sy - gap - height;
    if y0 < 0.0 {
        y0 = sy + gap;
    }
    if centred {
        (x0, y0) = (sx - width / 2.0, sy - height / 2.0);
    }
    let (x0, y0) = (
        x0.clamp(0.0, (w - width).max(0.0)),
        y0.clamp(0.0, (h - height).max(0.0)),
    );
    let border = scale.max(1.0);
    fill_rect(
        x0 - border,
        y0 - border,
        x0 + width + border,
        y0 + height + border,
        LABEL_BORDER,
        out,
    );
    fill_rect(x0, y0, x0 + width, y0 + height, BACKGROUND, out);
    text.draw(
        label,
        size,
        0.0,
        x0 + pad,
        y0 + pad + size * 0.78,
        LABEL,
        out,
    );
}

/// Text of the axis number at `i` major steps, as Desmos writes it: plain
/// decimals with as many places as the step needs, and `m×10ⁿ` (returned as
/// the mantissa part and the exponent) when numbers get very large or small.
pub fn axis_label(i: i64, major: f64) -> (String, Option<String>) {
    let value = i as f64 * major;
    let step_exp = major.log10().floor() as i32;
    let (text, exponent) = if !(-4..6).contains(&step_exp) && value != 0.0 {
        let exp = value.abs().log10().floor() as i32;
        let mantissa = value / 10f64.powi(exp);
        let m = trim_zeros(format!("{mantissa:.3}"));
        (format!("{m}\u{d7}10"), Some(exp.to_string()))
    } else {
        let places = (-step_exp).max(0) as usize;
        (trim_zeros(format!("{value:.places$}")), None)
    };
    let minus = |s: String| s.replace('-', &MINUS.to_string());
    (minus(text), exponent.map(minus))
}

/// `1.50` becomes `1.5` and `2.0` becomes `2`.
fn trim_zeros(mut s: String) -> String {
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

/// Width of a label, including its raised exponent.
fn label_width(text: &TextAtlas, label: &(String, Option<String>), size: f32) -> f32 {
    text.measure(&label.0, size)
        + label
            .1
            .as_ref()
            .map_or(0.0, |e| text.measure(e, size * 0.75))
}

fn draw_label(
    text: &mut TextAtlas,
    label: &(String, Option<String>),
    size: f32,
    halo: f32,
    x: f32,
    baseline: f32,
    out: &mut Vec<Vertex>,
) {
    let pen = text.draw(&label.0, size, halo, x, baseline, LABEL, out);
    if let Some(exp) = &label.1 {
        text.draw(
            exp,
            size * 0.75,
            halo,
            pen,
            baseline - size * 0.4,
            LABEL,
            out,
        );
    }
}

/// The number at a major line of a set step: as many places as the step
/// and the centre need, up to three significant figures of the step, so
/// σ = 0.0997… reads 0.0997, 0.1995, …
pub fn step_label(value: f64, step: f64, origin: f64) -> (String, Option<String>) {
    let step_exp = step.log10().floor() as i32;
    if !(-4..6).contains(&step_exp) {
        return axis_label(1, value);
    }
    // The fewest places that write `v` exactly, up to 6.
    let exact = |v: f64| {
        (0..6)
            .find(|&p| {
                let scaled = v * 10f64.powi(p);
                (scaled - scaled.round()).abs() < 1e-6 * scaled.abs().max(1.0)
            })
            .unwrap_or(6)
    };
    let places = exact(step)
        .min((2 - step_exp).max(0))
        .max(exact(origin).min(4)) as usize;
    let text = trim_zeros(format!("{value:.places$}"));
    let text = if text
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        "0".to_string()
    } else {
        text
    };
    (text.replace('-', &MINUS.to_string()), None)
}

/// `π/2`, `π`, `3π/2`, … for line `i` of a step that is a simple fraction
/// of π, as Desmos writes a step of π.
pub fn pi_label(i: i64, step: f64) -> Option<String> {
    let ratio = step / std::f64::consts::PI;
    let (top, bottom) = [1i64, 2, 3, 4, 6, 8, 12].iter().find_map(|&d| {
        let n = (ratio * d as f64).round();
        ((ratio * d as f64 - n).abs() < 1e-9 && n >= 1.0 && n < 1e6).then_some((n as i64, d))
    })?;
    let (mut n, mut d) = (i * top, bottom);
    let gcd = |mut a: i64, mut b: i64| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a.abs()
    };
    let g = gcd(n, d).max(1);
    (n, d) = (n / g, d / g);
    let sign = if n < 0 {
        MINUS.to_string()
    } else {
        String::new()
    };
    let top = match n.abs() {
        1 => "\u{3c0}".to_string(),
        k => format!("{k}\u{3c0}"),
    };
    Some(if d == 1 {
        format!("{sign}{top}")
    } else {
        format!("{sign}{top}/{d}")
    })
}

/// `μ`, `μ+σ`, `μ−2σ`, … for the line `k` σs from the mean.
pub fn sigma_label(k: i64) -> String {
    match k {
        0 => "\u{3bc}".to_string(),
        1 => "\u{3bc}+\u{3c3}".to_string(),
        -1 => format!("\u{3bc}{MINUS}\u{3c3}"),
        k if k > 0 => format!("\u{3bc}+{k}\u{3c3}"),
        k => format!("\u{3bc}{MINUS}{}\u{3c3}", -k),
    }
}

/// Numbers along both axes at every major grid line. When an axis is off
/// screen its numbers stay pinned to the nearest edge, as in Desmos. With
/// `sigma` (μ and σ) the x axis is labelled in σs from μ instead. The y
/// axis is drawn at x = `y_axis_x`, which is 0 but for the normal helper.
#[allow(clippy::too_many_arguments)]
fn labels(
    vp: &Viewport,
    scale: f32,
    xs: &AxisLines,
    ys: &AxisLines,
    sigma: Option<[f64; 2]>,
    y_axis_x: f64,
    log: [Option<&[LogLine]>; 2],
    settings: &GridSettings,
    text: &mut TextAtlas,
    out: &mut Vec<Vertex>,
) {
    if !text.has_font() {
        return;
    }
    let show_x = settings.x_axis && settings.x_numbers;
    let show_y = settings.y_axis && settings.y_numbers;
    let size = (LABEL_SIZE * scale).round();
    let halo = LABEL_HALO * scale;
    let gap = LABEL_GAP * scale;
    let digit = size * DIGIT_HEIGHT;
    let (w, h) = (vp.width_px as f32, vp.height_px as f32);
    let [ox, oy] = vp.to_screen(y_axis_x, 0.0);
    let (ox, oy) = (ox as f32, oy as f32);
    let moved = y_axis_x != 0.0;
    let (x0, x1) = vp.x_range();
    let (y0, y1) = vp.y_range();
    let major_px = (xs.major / vp.units_per_px) as f32;
    let minus_w = text.measure(&MINUS.to_string(), size);
    // The label of a line `i` majors from an axis's origin, and whether it
    // is the 0 that the corner label stands for.
    let label = |axis: &AxisLines, i: i64, sigma: bool| {
        let value = axis.origin + i as f64 * axis.major;
        if sigma {
            return ((sigma_label(i * axis.multiple), None), false);
        }
        let zero = value.abs() < axis.major * 1e-9;
        let pi = (axis.custom && axis.origin == 0.0 && !zero)
            .then(|| pi_label(i, axis.major))
            .flatten();
        let text = if let Some(pi) = pi {
            (pi, None)
        } else if axis.custom || axis.origin != 0.0 {
            step_label(value, axis.major, axis.origin)
        } else {
            axis_label(i, axis.major)
        };
        (text, zero)
    };

    // A log axis's numbers, at its numbered lines, each left out when it
    // would overlap the one before.
    if let Some(lines) = log[0].filter(|_| show_x) {
        let baseline = (oy + gap + digit).clamp(gap + digit, h - gap);
        let mut free_from = f32::NEG_INFINITY;
        for line in lines {
            let Some(label) = &line.label else { continue };
            let width = label_width(text, label, size);
            let sx = vp.to_screen(line.at, 1.0)[0] as f32;
            let left = sx - width / 2.0;
            // Not cut off at either edge.
            if left < free_from || left < 0.0 || left + width > w {
                continue;
            }
            free_from = left + width + 2.0 * gap;
            draw_label(text, label, size, halo, left, baseline, out);
        }
    }
    if let Some(lines) = log[1].filter(|_| show_y) {
        let mut free_below = f32::INFINITY;
        for line in lines {
            let Some(label) = &line.label else { continue };
            let width = label_width(text, label, size);
            let right = (ox - gap).min(w - gap);
            let left = (right - width).max(gap);
            let sy = vp.to_screen(1.0, line.at)[1] as f32;
            let bottom = sy + digit / 2.0;
            // Up the axis, from the bottom: room for the raised power too,
            // and none cut off at the top or bottom.
            if bottom > free_below || bottom > h || bottom - digit * 1.4 < 0.0 {
                continue;
            }
            free_below = bottom - digit * 1.6 - gap;
            draw_label(text, label, size, halo, left, bottom, out);
        }
    }

    // x axis: centred under each line, skipping every other one if crowded.
    let in_sigmas = sigma.is_some();
    // A log axis's own numbers are above; its world range could hold
    // more linear lines than there are numbers to count them.
    let indices = if log[0].is_some() {
        1..=0
    } else {
        line_indices(x0 - xs.origin, x1 - xs.origin, xs.major)
    };
    let widest = [*indices.start(), *indices.end()]
        .iter()
        .map(|&i| label_width(text, &label(xs, i, in_sigmas).0, size))
        .fold(0.0, f32::max);
    let every = if widest + 2.0 * gap > major_px { 2 } else { 1 };
    let baseline = (oy + gap + digit).clamp(gap + digit, h - gap);
    for i in indices {
        let (text_of, zero) = label(xs, i, in_sigmas);
        if !show_x || zero || i % every != 0 {
            continue;
        }
        let width = label_width(text, &text_of, size);
        // Centre the digits, letting a minus sign hang to the left.
        let sign = if text_of.0.starts_with(MINUS) {
            minus_w
        } else {
            0.0
        };
        let sx = vp.to_screen(xs.origin + i as f64 * xs.major, 0.0)[0] as f32;
        draw_label(
            text,
            &text_of,
            size,
            halo,
            sx - (width - sign) / 2.0 - sign,
            baseline,
            out,
        );
    }

    // y axis: right-aligned left of the axis, centred on each line.
    let rows = if log[1].is_some() {
        1..=0
    } else {
        line_indices(y0 - ys.origin, y1 - ys.origin, ys.major)
    };
    for i in rows {
        let (text_of, zero) = label(ys, i, false);
        if !show_y || zero {
            continue;
        }
        let width = label_width(text, &text_of, size);
        let right = (ox - gap).min(w - gap);
        let left = (right - width).max(gap);
        let sy = vp.to_screen(0.0, ys.origin + i as f64 * ys.major)[1] as f32;
        draw_label(text, &text_of, size, halo, left, sy + digit / 2.0, out);
    }

    // A single 0 sits below and left of the origin, unless σ labels have
    // the x axis.
    let corner = (show_y || (show_x && !in_sigmas)) && !moved;
    if corner && (0.0..=w).contains(&ox) && (0.0..=h).contains(&oy) {
        let zero = ("0".to_string(), None);
        let width = label_width(text, &zero, size);
        draw_label(text, &zero, size, halo, ox - gap - width, baseline, out);
    }
}

/// Spokes of the polar grid, every 15°, as in Desmos; every other one is a
/// major line and is labelled.
const SPOKES: usize = 24;
/// How far inside the edge of the graph the angle labels sit, in logical
/// pixels.
const ANGLE_LABEL_INSET: f32 = 22.0;

/// The angles, from the origin, that the visible part of the graph spans:
/// a whole turn when the origin is on screen.
fn visible_angles(vp: &Viewport) -> (f64, f64) {
    let (x0, x1) = vp.x_range();
    let (y0, y1) = vp.y_range();
    if x0 <= 0.0 && 0.0 <= x1 && y0 <= 0.0 && 0.0 <= y1 {
        return (0.0, std::f64::consts::TAU);
    }
    // The origin is outside, so the rectangle spans less than half a turn
    // seen from it: measure each corner from the centre's direction.
    let mid = ((y0 + y1) / 2.0).atan2((x0 + x1) / 2.0);
    let wrap = |a: f64| {
        (a - mid + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
    };
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for (x, y) in [(x0, y0), (x0, y1), (x1, y0), (x1, y1)] {
        let d = wrap(y.atan2(x));
        lo = lo.min(d);
        hi = hi.max(d);
    }
    (mid + lo, mid + hi)
}

/// The nearest and farthest the visible graph comes to the origin.
fn visible_radii(vp: &Viewport) -> (f64, f64) {
    let (x0, x1) = vp.x_range();
    let (y0, y1) = vp.y_range();
    let nx = 0.0f64.clamp(x0, x1);
    let ny = 0.0f64.clamp(y0, y1);
    let fx = x0.abs().max(x1.abs());
    let fy = y0.abs().max(y1.abs());
    ((nx * nx + ny * ny).sqrt(), (fx * fx + fy * fy).sqrt())
}

/// The part of the screen segment from `a` to `b` inside the box from
/// `lo` to `hi`, if any.
fn clip_segment(
    a: [f64; 2],
    b: [f64; 2],
    lo: [f64; 2],
    hi: [f64; 2],
) -> Option<([f64; 2], [f64; 2])> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = [b[0] - a[0], b[1] - a[1]];
    for k in 0..2 {
        for (p, q) in [(-d[k], a[k] - lo[k]), (d[k], hi[k] - a[k])] {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
            }
        }
    }
    (t0 <= t1).then(|| {
        let at = |t: f64| [a[0] + d[0] * t, a[1] + d[1] * t];
        (at(t0), at(t1))
    })
}

/// Desmos's polar grid: circles at each grid spacing about the origin and
/// spokes every 15°.
fn polar_grid(
    vp: &Viewport,
    major: f64,
    minor: f64,
    show_minor: bool,
    thin: f32,
    out: &mut Vec<Vertex>,
) {
    let (w, h) = (vp.width_px, vp.height_px);
    let [ox, oy] = vp.to_screen(0.0, 0.0);
    let (near, far) = visible_radii(vp);
    let (a0, a1) = visible_angles(vp);
    let ratio = (major / minor).round() as i64;
    // A little past the edges, so lines run off the paper cleanly.
    let (lo, hi) = ([-4.0, -4.0], [w + 4.0, h + 4.0]);
    let inside = |p: [f64; 2]| p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1];
    let passes: &[Pass] = if show_minor {
        &[Pass::Minor, Pass::Major]
    } else {
        &[Pass::Major]
    };

    for &pass in passes {
        let (step, color) = match pass {
            Pass::Minor => (minor, MINOR_GRID),
            Pass::Major => (major, MAJOR_GRID),
        };
        // Circles.
        let first = ((near / step).ceil() as i64).max(1);
        let last = (far / step).floor() as i64;
        if last - first < 4000 {
            for i in first..=last {
                if pass == Pass::Minor && i % ratio == 0 {
                    continue;
                }
                let r_px = i as f64 * step / vp.units_per_px;
                // Segments about 3 px long along the visible arc.
                let n = ((r_px * (a1 - a0) / 3.0).ceil() as usize).clamp(16, 20_000);
                let at = |k: usize| {
                    let a = a0 + (a1 - a0) * k as f64 / n as f64;
                    [ox + r_px * a.cos(), oy - r_px * a.sin()]
                };
                // Only the runs on screen are stroked, each with one point
                // past either end.
                let mut run: Vec<[f32; 2]> = Vec::new();
                let mut prev = at(0);
                let mut prev_in = inside(prev);
                for k in 1..=n {
                    let p = at(k);
                    let p_in = inside(p);
                    if p_in || prev_in {
                        if run.is_empty() {
                            run.push([prev[0] as f32, prev[1] as f32]);
                        }
                        run.push([p[0] as f32, p[1] as f32]);
                    } else if !run.is_empty() {
                        stroke_polyline(&run, thin, color, out);
                        run.clear();
                    }
                    prev = p;
                    prev_in = p_in;
                }
                if run.len() >= 2 {
                    stroke_polyline(&run, thin, color, out);
                }
            }
        }
        // Spokes: odd ones are minor, even ones major.
        for k in 0..SPOKES {
            let major_spoke = k % 2 == 0;
            if major_spoke != (pass == Pass::Major) {
                continue;
            }
            let a = k as f64 * std::f64::consts::TAU / SPOKES as f64;
            let reach = far / vp.units_per_px + 10.0;
            let end = [ox + reach * a.cos(), oy - reach * a.sin()];
            if let Some((p, q)) = clip_segment([ox, oy], end, lo, hi) {
                let line = [[p[0] as f32, p[1] as f32], [q[0] as f32, q[1] as f32]];
                stroke_polyline(&line, thin, color, out);
            }
        }
    }
}

/// The angle on each major spoke, just inside the edge of the graph where
/// the spoke leaves it: π/6, π/3, … or 30°, 60°, … in degree mode.
fn angle_labels(
    vp: &Viewport,
    scale: f32,
    degrees: bool,
    text: &mut TextAtlas,
    out: &mut Vec<Vertex>,
) {
    if !text.has_font() {
        return;
    }
    const RADIANS: [&str; 12] = [
        "0",
        "\u{3c0}/6",
        "\u{3c0}/3",
        "\u{3c0}/2",
        "2\u{3c0}/3",
        "5\u{3c0}/6",
        "\u{3c0}",
        "7\u{3c0}/6",
        "4\u{3c0}/3",
        "3\u{3c0}/2",
        "5\u{3c0}/3",
        "11\u{3c0}/6",
    ];
    let size = (LABEL_SIZE * scale).round();
    let halo = LABEL_HALO * scale;
    let digit = size * DIGIT_HEIGHT;
    let inset = (ANGLE_LABEL_INSET * scale) as f64;
    let (w, h) = (vp.width_px, vp.height_px);
    let [ox, oy] = vp.to_screen(0.0, 0.0);
    let (lo, hi) = ([inset, inset], [w - inset, h - inset]);
    if hi[0] <= lo[0] || hi[1] <= lo[1] {
        return;
    }
    let reach = w + h + (ox.abs() + oy.abs());
    for (k, radians) in RADIANS.iter().enumerate() {
        // 0 sits on the x axis among its numbers.
        if k == 0 {
            continue;
        }
        let a = k as f64 * std::f64::consts::PI / 6.0;
        let end = [ox + reach * a.cos(), oy - reach * a.sin()];
        let Some((_, at)) = clip_segment([ox, oy], end, lo, hi) else {
            continue;
        };
        let label = if degrees {
            (format!("{}\u{b0}", k * 30), None)
        } else {
            (radians.to_string(), None)
        };
        let width = label_width(text, &label, size);
        let gap = LABEL_GAP * scale;
        // Labels on an axis sit beside it, clear of the line and its numbers.
        let (dx, dy) = match k {
            3 | 9 => (width / 2.0 + gap, 0.0),
            6 => (0.0, -(digit / 2.0 + gap)),
            _ => (0.0, 0.0),
        };
        let x = at[0] as f32 - width / 2.0 + dx;
        let baseline = at[1] as f32 + digit / 2.0 + dy;
        draw_label(text, &label, size, halo, x, baseline, out);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Minor,
    Major,
}

/// The closest minor grid lines come, in logical pixels, before they are
/// left out.
const MIN_MINOR_PX: f64 = 6.0;

/// Centres a line of `width` pixels on the pixel grid so 1 px lines stay crisp.
fn snap(v: f32, width: f32) -> f32 {
    (v - width / 2.0).round() + width / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panned_lines_come_from_the_cache_and_stay_on_the_curve() {
        let sin = |x: f64| x.sin();
        let mut curve = Curve::new(&sin, DESMOS_COLORS[0]);
        curve.key = Some(7);
        let mut cache = HashMap::new();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let mut draw = |vp: &Viewport| {
            sample_all(
                &[&curve],
                &mut cache,
                vp,
                true,
                |c| c.key,
                |c, v| {
                    calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    sample_curve(c.f, v, c.axis)
                },
            )
            .remove(0)
        };
        let mut vp = Viewport::new(800.0, 600.0);
        draw(&vp);
        let mut lines = Vec::new();
        for _ in 0..5 {
            vp.pan_px(37.0, -11.0);
            lines = draw(&vp);
        }
        // The first pan samples three times the view; the rest reuse it.
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
        let (w, h) = (vp.width_px as f32, vp.height_px as f32);
        let mut seen = 0;
        for p in lines.iter().flatten() {
            assert!(p[0] > -100.0 && p[0] < w + 100.0 && p[1] > -100.0 && p[1] < h + 100.0);
            let [x, y] = vp.to_world(p[0] as f64, p[1] as f64);
            assert!(
                (y - x.sin()).abs() < vp.units_per_px,
                "{p:?} is off the curve"
            );
            seen += 1;
        }
        assert!(seen > 20);
        // Zooming samples again.
        vp.zoom_at(400.0, 300.0, 1.1);
        draw(&vp);
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 3);
    }

    #[test]
    fn scene_has_paper_grid_axes_and_curve() {
        let vp = Viewport::new(1000.0, 600.0);
        let curve = Curve::new(&f64::sin, DESMOS_COLORS[0]);
        let plot = Plot {
            curves: &[curve],
            ..Plot::default()
        };
        let verts = build_scene(&vp, 1.0, &plot, &mut TextAtlas::empty()).vertices;
        assert!(verts.len() > 1000);
        assert!(verts.iter().any(|v| v.color == DESMOS_COLORS[0]));
        assert!(verts.iter().any(|v| v.color == AXIS));
        assert!(verts.iter().any(|v| v.color == MINOR_GRID));
    }

    #[test]
    fn an_implicit_circle_reaches_the_scene() {
        let vp = Viewport::new(600.0, 600.0);
        let field = |x: f64, y: f64| x * x + y * y - 9.0;
        let implicit = Implicit {
            field: &field,
            color: DESMOS_COLORS[1],
            width: DEFAULT_CURVE_WIDTH,
            style: LineStyle::Solid,
            key: None,
        };
        let plot = Plot {
            implicits: &[implicit],
            ..Plot::default()
        };
        let scene = build_scene(&vp, 1.0, &plot, &mut TextAtlas::empty());
        let verts = scene.vertices;
        assert!(verts.iter().any(|v| v.color == DESMOS_COLORS[1]));
    }

    #[test]
    fn parametrics_and_points_reach_the_scene() {
        let vp = Viewport::new(600.0, 600.0);
        let (cos, sin) = (f64::cos, f64::sin);
        let parametric = Parametric {
            x: &cos,
            y: &sin,
            domain: (0.0, std::f64::consts::TAU),
            color: DESMOS_COLORS[2],
            width: DEFAULT_CURVE_WIDTH,
            style: LineStyle::Solid,
            key: None,
        };
        let points = Points {
            points: &[[1.0, 2.0], [f64::NAN, 0.0], [1e9, 0.0]],
            color: DESMOS_COLORS[3],
            size: DEFAULT_POINT_SIZE,
            style: PointStyle::Filled,
            dots: true,
            line: None,
        };
        let plot = Plot {
            parametrics: &[parametric],
            points: &[points],
            ..Plot::default()
        };
        let verts = build_scene(&vp, 1.0, &plot, &mut TextAtlas::empty()).vertices;
        assert!(verts.iter().any(|v| v.color == DESMOS_COLORS[2]));
        let dots: Vec<_> = verts
            .iter()
            .filter(|v| v.color == DESMOS_COLORS[3])
            .collect();
        assert!(!dots.is_empty(), "the visible point is drawn");
        let centre = vp.to_screen(1.0, 2.0);
        assert!(dots
            .iter()
            .all(|v| (v.pos[0] as f64 - centre[0]).abs() < 6.0));
    }

    #[test]
    fn slope_fields_and_solutions_reach_the_scene() {
        let vp = Viewport::new(600.0, 600.0);
        let slope = |x: f64, s: &[f64]| x - s[0];
        let field = SlopeField {
            equation: Equation::Explicit {
                order: 1,
                f: &slope,
            },
            axes: [0, 1],
            autonomous: false,
            starts: &[vec![0.0, 1.0]],
            color: DESMOS_COLORS[0],
            width: DEFAULT_CURVE_WIDTH,
            style: LineStyle::Solid,
            vector: None,
        };
        let plot = Plot {
            fields: &[field],
            ..Plot::default()
        };
        let verts = build_scene(&vp, 1.0, &plot, &mut TextAtlas::empty()).vertices;
        let faint = |v: &&Vertex| v.color[3] < 1.0 && v.color[0] == DESMOS_COLORS[0][0];
        assert!(verts.iter().filter(faint).count() > 1000, "slope marks");
        // The solution y = x - 1 + 2e^{-x} passes through (1, 2/e).
        let c = vp.to_screen(1.0, 2.0 / std::f64::consts::E);
        assert!(verts.iter().any(|v| v.color == DESMOS_COLORS[0]
            && (v.pos[0] as f64 - c[0]).abs() < 2.0
            && (v.pos[1] as f64 - c[1]).abs() < 2.0));
    }

    #[test]
    fn points_can_be_joined_without_dots() {
        let vp = Viewport::new(600.0, 600.0);
        let points = Points {
            points: &[[-2.0, -2.0], [0.0, 1.0], [2.0, -2.0]],
            color: DESMOS_COLORS[4],
            size: DEFAULT_POINT_SIZE,
            style: PointStyle::Filled,
            dots: false,
            line: Some((DEFAULT_CURVE_WIDTH, LineStyle::Solid)),
        };
        let plot = Plot {
            points: &[points],
            ..Plot::default()
        };
        let verts = build_scene(&vp, 1.0, &plot, &mut TextAtlas::empty()).vertices;
        let line: Vec<_> = verts
            .iter()
            .filter(|v| v.color == DESMOS_COLORS[4])
            .collect();
        // The line reaches every point, and with no dots nothing sticks
        // out further than the line's half-width plus a joint.
        for p in [[-2.0, -2.0], [0.0, 1.0], [2.0, -2.0]] {
            let c = vp.to_screen(p[0], p[1]);
            let near = |v: &&Vertex| {
                (v.pos[0] as f64 - c[0]).abs() < 3.0 && (v.pos[1] as f64 - c[1]).abs() < 3.0
            };
            assert!(line.iter().any(near), "line reaches {p:?}");
        }
        let left = vp.to_screen(-2.0, -2.0)[0];
        assert!(line.iter().all(|v| v.pos[0] as f64 > left - 3.0));
    }

    #[test]
    fn set_steps_label_as_typed() {
        assert_eq!(
            pi_label(1, std::f64::consts::FRAC_PI_2).unwrap(),
            "\u{3c0}/2"
        );
        assert_eq!(pi_label(2, std::f64::consts::FRAC_PI_2).unwrap(), "\u{3c0}");
        assert_eq!(
            pi_label(-3, std::f64::consts::FRAC_PI_2).unwrap(),
            "\u{2212}3\u{3c0}/2"
        );
        assert_eq!(pi_label(1, 0.5), None);
        assert_eq!(sigma_label(-2), "\u{3bc}\u{2212}2\u{3c3}");
        // σ = 15 about μ = 100, and a peak of 0.0997… a quarter at a time.
        assert_eq!(step_label(115.0, 15.0, 100.0).0, "115");
        assert_eq!(step_label(0.0997356, 0.0997356, 0.0).0, "0.0997");
        assert_eq!(step_label(-2.5, 0.5, 0.25).0, "\u{2212}2.5");
    }

    #[test]
    fn labels_follow_desmos_formatting() {
        let t = |i, major| axis_label(i, major);
        assert_eq!(t(2, 2.0), ("4".into(), None));
        assert_eq!(t(-3, 2.0), ("\u{2212}6".into(), None));
        assert_eq!(t(3, 0.5), ("1.5".into(), None));
        assert_eq!(t(4, 0.5), ("2".into(), None));
        assert_eq!(t(1, 0.05), ("0.05".into(), None));
        assert_eq!(t(3, 1e6), ("3\u{d7}10".into(), Some("6".into())));
        assert_eq!(t(15, 1e6), ("1.5\u{d7}10".into(), Some("7".into())));
        assert_eq!(t(2, 1e-5), ("2\u{d7}10".into(), Some("\u{2212}5".into())));
        assert_eq!(t(1, 1000.0), ("1000".into(), None));
    }

    #[test]
    fn scene_draws_labels_when_a_font_exists() {
        let mut text = TextAtlas::system();
        if !text.has_font() {
            return;
        }
        let vp = Viewport::new(1000.0, 600.0);
        let verts = build_scene(&vp, 1.0, &Plot::default(), &mut text).vertices;
        assert!(verts.iter().any(|v| v.color == LABEL));
    }
}
