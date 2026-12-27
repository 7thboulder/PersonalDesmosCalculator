//! Works out what each expression row means, the way Desmos does: which rows
//! define variables or functions, which are curves, points or regions, which
//! just show a value, and which names still need defining (offered as
//! sliders).
//!
//! Lists and points are handled here, not in compiled programs: a list
//! becomes one program per element, as Desmos draws one curve per element,
//! and a point becomes a pair of programs.

use crate::ast::{Condition, Coord, Expr, Relation, Repeat, ShapeFn, Statement};
use crate::builtins::Builtin;
use crate::calculus::derivative;
use crate::compile::{Arg, BinOp, Low, Program};
use crate::matrix::{self, Matrix, Stroke};
use crate::parser::parse;
use crate::recursion::{Body, Recursion};
use crate::units;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

mod chaos;
mod curvefit;
mod fractal;
mod fractal3;
pub mod pdesim;
mod statistics;
mod tools;
pub use chaos::{Lyapunov, SectionInput, SectionOut};
pub use fractal::{reads as recurrence_reads, Fractal, Power, Recurrence};
pub use fractal3::{reads3 as recurrence3_reads, Bulb, Recurrence3};
pub use statistics::{set_random_seed, StatKind, StatOptions, StatsOut};
pub use tools::{ToolOptions, RIEMANN_METHODS};

#[derive(Clone, Debug, Default)]
pub struct RowInput {
    pub id: u64,
    pub latex: String,
    /// The LaTeX of a parametric or polar row's domain bounds, when the
    /// person has edited them; otherwise Desmos's defaults apply.
    pub domain: Option<[String; 2]>,
    /// The LaTeX of a differential equation's initial points, such as
    /// `(0, 1)` or `[(0, 1), (a, b)]`.
    pub seeds: Option<String>,
    /// The LaTeX of an equation of order n's initial derivatives, y' to
    /// y⁽ⁿ⁻¹⁾ (a system's y, when its axes leave y off), each a number or
    /// a list with one per initial point.
    pub derivs: Vec<String>,
    /// Which of a differential equation's quantities go across and up, as
    /// indices into [`RowAnalysis::ode_names`]: None for the usual y
    /// against x. The initial points then give those two quantities.
    pub axes: Option<[usize; 2]>,
    /// The LaTeX of the starting values of the first two quantities (x or
    /// t, then y or a system's x) when the axes leave them off.
    pub start: [String; 2],
    /// A differential equation's Poincaré section, when it is on.
    pub section: Option<SectionInput>,
    /// Set when the row is a table instead of an expression.
    pub table: Option<Vec<ColumnInput>>,
    /// Set when the row is a matrix: the LaTeX of each cell, row by row.
    /// `latex` is then the matrix's name.
    pub matrix: Option<Vec<Vec<String>>>,
    /// How far along a 2×2 matrix's transformation view is, from 0 (the
    /// plane as it is) to 1 (the plane after the matrix), when it is on.
    pub transform: Option<f64>,
    /// A statistics row's settings: cumulative probability, bins, tails.
    pub stats: StatOptions,
    /// A calculus tool row's settings: a Riemann sum's method, a solid's
    /// axis, angle and slices.
    pub tool: ToolOptions,
}

/// One column of a table: its header and the LaTeX of each cell.
#[derive(Clone, Debug, Default)]
pub struct ColumnInput {
    pub header: String,
    pub cells: Vec<String>,
}

/// What a table column means and draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnAnalysis {
    pub error: Option<String>,
    /// Undefined names in the header or cells, offered as sliders.
    pub missing: Vec<String>,
    /// For a column whose header is a formula (`x_1^2`), its value in
    /// each table row, NaN where undefined.
    pub computed: Option<Vec<f64>>,
    /// Points against the first column, skipping incomplete rows.
    pub points: Vec<[f64; 2]>,
    /// Cells that could not be read, by table row.
    pub cell_errors: Vec<(usize, String)>,
}

/// Which variable a curve is a function of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// y = f(x)
    X,
    /// x = g(y)
    Y,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub axis: Axis,
    /// The curve with every Dirac delta in it set to 0.
    pub program: Program,
    /// The impulses its deltas add, drawn as arrows.
    pub spikes: Vec<Spike>,
}

/// The impulses of `weight · δ⁽ⁿ⁾(at)` in a curve: an arrow at each zero
/// of `at`, as tall as the weight there over |at'|. Both programs read
/// the curve's variable.
#[derive(Clone, Debug, PartialEq)]
pub struct Spike {
    pub at: Program,
    pub weight: Program,
    pub order: u8,
}

/// A curve along `axis`, its deltas taken out as spikes.
fn curve(axis: Axis, low: &Low) -> Result<Curve, String> {
    let (smooth, parts) = crate::compile::dirac_parts(low, &|g| g.uses(Arg::X));
    let spikes = parts
        .into_iter()
        .map(|p| {
            Ok(Spike {
                at: Program::compile(&p.g)?,
                weight: Program::compile(&p.coef)?,
                order: p.order,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Curve {
        axis,
        program: Program::compile(&smooth)?,
        spikes,
    })
}

/// Every curve of `val`, one per list element.
fn curves_of(val: &Val, axis: Axis, error: &mut Option<String>) -> Vec<Curve> {
    let mut out = Vec::new();
    for item in &val.items {
        if let Item::Num(low) = item {
            match curve(axis, low) {
                Ok(c) => out.push(c),
                Err(e) => {
                    *error = Some(e);
                    return Vec::new();
                }
            }
        }
    }
    out
}

/// A curve traced by a parameter: `(cos t, sin t)` or `r = 1 + cos θ`.
/// Both programs read the parameter as their argument.
#[derive(Clone, Debug, PartialEq)]
pub struct Parametric {
    pub x: Program,
    pub y: Program,
    pub domain: (f64, f64),
}

/// A surface `z = f(x, y)` in a 3D graph. The program reads x as
/// `Arg::X` and y as `Arg::Y`.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub program: Program,
}

/// A curve in 3D traced by t: `(cos t, sin t, t)`. All three programs
/// read t as their argument.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve3 {
    pub x: Program,
    pub y: Program,
    pub z: Program,
    pub domain: (f64, f64),
}

/// An equation in x, y and z drawn as a surface, such as
/// `x^2 + y^2 + z^2 = 25`. The program is the left side minus the right,
/// reading x, y and z as `Arg::X`, `Arg::Y` and `Arg::Z`.
#[derive(Clone, Debug, PartialEq)]
pub struct Implicit3 {
    pub program: Program,
    /// For an inequality, how the program compares with zero inside the
    /// shaded solid: `x^2 + y^2 + z^2 < 25` is the program
    /// `x^2 + y^2 + z^2 - 25` with `Lt`.
    pub shade: Option<Compare>,
}

/// A surface traced by u and v: `(u, v, u v)`. All three programs read u
/// as `Arg::X` and v as `Arg::Y`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamSurface {
    pub x: Program,
    pub y: Program,
    pub z: Program,
    pub u: (f64, f64),
    pub v: (f64, f64),
}

/// A complex function `w = f(z)` over the plane, with z = x + iy: the
/// real and imaginary parts of w, each reading x as `Arg::X` and y as
/// `Arg::Y`.
#[derive(Clone, Debug, PartialEq)]
pub struct ComplexPlot {
    pub re: Program,
    pub im: Program,
}

/// A point a differential equation's solution passes through.
#[derive(Clone, Debug, PartialEq)]
pub struct Seed {
    pub at: [f64; 2],
    /// For a point written with slider variables, as in `(a, b)`: the
    /// variable each coordinate drags.
    pub drag: Option<[Option<String>; 2]>,
    /// Every quantity there, in the order of [`RowAnalysis::ode_names`]:
    /// x, y, y', … or a system's t, x, y.
    pub state: Vec<f64>,
}

/// A differential equation, as its row draws it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ode {
    /// `y⁽ⁿ⁾ = f`, where f reads x as `Arg::X` and y, y', …, y⁽ⁿ⁻¹⁾ in
    /// order, as [`Program::eval_n`] passes them.
    Explicit { order: usize, f: Program },
    /// `F = 0` where F reads y⁽ⁿ⁾ too, so it has to be solved for it.
    Implicit { order: usize, f: Program },
    /// `(x', y') = (f, g)`, each reading x, y and t as `Arg::X`, `Arg::Y`
    /// and `Arg::Z`.
    System { f: Program, g: Program },
    /// `(x', y', z') = (f, g, h)`, each reading x, y, z and t as `Arg::X`,
    /// `Arg::Y`, `Arg::Z` and `Arg::Extra(0)` (see [`Program::eval_n`]).
    System3 { f: [Program; 3] },
}

impl Ode {
    /// How many initial values past (x, y) a start needs, plus one.
    pub fn order(&self) -> usize {
        match self {
            Ode::Explicit { order, .. } | Ode::Implicit { order, .. } => *order,
            Ode::System { .. } | Ode::System3 { .. } => 1,
        }
    }

    /// The equation as a flow of its state (y, y', … or a system's x, y
    /// and z) in its independent variable, for the chaos tools. None for
    /// an equation not solved for its highest derivative.
    pub fn flow(&self) -> Option<Box<crate::chaos::Flow<'_>>> {
        Some(match self {
            Ode::Explicit { order, f } => {
                let order = *order;
                Box::new(move |s: f64, z: &[f64], out: &mut [f64]| {
                    out[..order - 1].copy_from_slice(&z[1..order]);
                    out[order - 1] = f.eval_n(s, z);
                    true
                })
            }
            Ode::Implicit { .. } => return None,
            Ode::System { f, g } => Box::new(move |t: f64, z: &[f64], out: &mut [f64]| {
                out[0] = f.eval3(z[0], z[1], t);
                out[1] = g.eval3(z[0], z[1], t);
                true
            }),
            Ode::System3 { f } => Box::new(move |t: f64, z: &[f64], out: &mut [f64]| {
                let rest = [z[1], z[2], t];
                for (o, p) in out.iter_mut().zip(f) {
                    *o = p.eval_n(z[0], &rest);
                }
                true
            }),
        })
    }
}

/// How long a trajectory in space runs when the row doesn't say: t from
/// 0 to 50, which goes round the Lorenz attractor about forty times.
const ODE_TIME: (f64, f64) = (0.0, 50.0);

/// Highest order of differential equation drawn.
pub const MAX_ODE_ORDER: usize = 6;

/// What the graph variables of a differential equation in y(x) read: x,
/// then y and its derivatives.
const ODE_FREE: &[(&str, Arg)] = &[
    ("x", Arg::X),
    ("y", Arg::Y),
    ("y'", Arg::Z),
    ("y''", Arg::Extra(0)),
    ("y'''", Arg::Extra(1)),
    ("y''''", Arg::Extra(2)),
    ("y'''''", Arg::Extra(3)),
    ("y''''''", Arg::Extra(4)),
];
/// And of a system: x, y and t.
const SYSTEM_FREE: &[(&str, Arg)] = &[("x", Arg::X), ("y", Arg::Y), ("t", Arg::Z)];
/// And of a system in three unknowns: x, y, z and t.
const SYSTEM3_FREE: &[(&str, Arg)] = &[
    ("x", Arg::X),
    ("y", Arg::Y),
    ("z", Arg::Z),
    ("t", Arg::Extra(0)),
];

/// How a relation compares its two sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Compare {
    /// Whether `v`, the left side minus the right, satisfies the relation.
    pub fn holds(self, v: f64) -> bool {
        match self {
            Compare::Eq => v == 0.0,
            Compare::Lt => v < 0.0,
            Compare::Le => v <= 0.0,
            Compare::Gt => v > 0.0,
            Compare::Ge => v >= 0.0,
        }
    }

    /// True for `<` and `>`, which Desmos draws with a dashed boundary.
    pub fn is_strict(self) -> bool {
        matches!(self, Compare::Lt | Compare::Gt)
    }

    /// True for everything but `=`, which shades a region.
    pub fn shades(self) -> bool {
        self != Compare::Eq
    }
}

/// A relation between x and y that is not a function of either: an implicit
/// equation such as `x^2 + y^2 = 25`, or an inequality to shade. `program`
/// is the left side minus the right, so the relation holds where
/// `compare.holds(program)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub program: Program,
    pub compare: Compare,
}

/// A computed result to show under a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Point(f64, f64),
    Numbers(Vec<f64>),
    Points(Vec<[f64; 2]>),
    /// A point in 3D, and a list of them.
    Point3([f64; 3]),
    Points3(Vec<[f64; 3]>),
    Polygon(Vec<[f64; 2]>),
    Polygons(Vec<Vec<[f64; 2]>>),
    /// A polygon with corners in 3D, and a list of them.
    Polygon3(Vec<[f64; 3]>),
    Polygons3(Vec<Vec<[f64; 3]>>),
    /// A complex number, real part then imaginary part.
    Complex(f64, f64),
    Complexes(Vec<[f64; 2]>),
    /// A probability distribution, such as `normaldist(0, 1)`.
    Dist(crate::stats::Dist),
    /// A geometric object, such as `segment(A, B)`, and a list of them.
    Geo(crate::geometry::Geo),
    Geos(Vec<crate::geometry::Geo>),
}

/// What an action sets a variable to: a value, or a whole matrix.
#[derive(Clone, Debug, PartialEq)]
pub enum NewValue {
    Value(Value),
    Matrix(Matrix),
}

/// The parameter a parametric or polar row runs over.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    /// `t` or `theta`.
    pub name: &'static str,
    pub domain: (f64, f64),
    /// What is wrong with an edited bound, which is then ignored.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowKind {
    Empty,
    Variable(String),
    Function(String),
    Curve,
    Table,
    Value,
    /// An action, such as `a \to a + 1`, which runs when clicked.
    Action,
    /// A regression, such as `y_1 \sim m x_1 + b`.
    Regression,
    /// Valid math this version cannot graph yet, such as a derivative.
    NotYet,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowAnalysis {
    pub id: u64,
    pub kind: RowKind,
    pub error: Option<String>,
    /// A computed value to show under the row, as Desmos does for `2+3` or `b = 2a`.
    pub value: Option<Value>,
    /// When `value` is an undefined number, the form that made it so, as
    /// LaTeX: `\frac{1}{0}` for tan(π/2), `\ln\left(0\right)` for ln 0.
    pub undefined_as: Option<String>,
    /// Undefined names that could be added as sliders.
    pub missing: Vec<String>,
    /// The row is `name = number`, so the panel shows a slider for it.
    pub slider: Option<f64>,
    /// Explicit curves, one per list element.
    pub curves: Vec<Curve>,
    pub parametrics: Vec<Parametric>,
    /// Implicit equations and inequalities to plot over the plane.
    pub regions: Vec<Region>,
    /// Surfaces over the xy plane, in a 3D graph.
    pub surfaces: Vec<Surface>,
    /// Equations in space and surfaces traced by u and v.
    pub implicits3: Vec<Implicit3>,
    pub param_surfaces: Vec<ParamSurface>,
    /// Points and curves in 3D.
    pub points3: Vec<[f64; 3]>,
    pub curves3: Vec<Curve3>,
    /// Fixed points to draw.
    pub points: Vec<[f64; 2]>,
    /// Filled polygons to draw, each a list of vertices.
    pub polygons: Vec<Vec<[f64; 2]>>,
    /// Polygons in a 3D graph.
    pub polygons3: Vec<Vec<[f64; 3]>>,
    /// Shaded boxes in a 3D graph, from inequalities that bound x, y and z
    /// by constants: the low and high end on each axis (infinite where
    /// unbounded).
    pub boxes3: Vec<[[f64; 2]; 3]>,
    /// Complex functions of z to color the plane by, one per list element.
    pub complex: Vec<ComplexPlot>,
    /// For an action row: what each variable becomes when it runs, worked
    /// out from the current values.
    pub updates: Vec<(String, NewValue)>,
    /// Set for parametric and polar rows, whose domain the panel shows.
    pub parameter: Option<Parameter>,
    /// One entry per column for a table row.
    pub columns: Vec<ColumnAnalysis>,
    /// For a point whose coordinates are slider variables, as in
    /// `(a, b)`: the variable each coordinate drags.
    pub drag: Option<[Option<String>; 2]>,
    /// The same for a point in a 3D graph, as in `(a, b, c)`. A flat
    /// point `(a, b)` in a 3D graph drags in the xy plane.
    pub drag3: Option<[Option<String>; 3]>,
    /// For a regression: the fitted parameters and how well they fit.
    pub fit: Option<Fit>,
    /// Escape-time sets and bifurcation diagrams, drawn over the plane.
    pub fractals: Vec<Fractal>,
    /// Lines through points in order, such as a cobweb diagram.
    pub paths: Vec<Vec<[f64; 2]>>,
    /// Lines through points in space, such as a system's trajectory.
    pub paths3: Vec<Vec<[f64; 3]>>,
    /// Many small dots, such as the orbit of a map.
    pub cloud: Vec<[f64; 2]>,
    /// A differential equation's Poincaré section, when it is on.
    pub section: Option<SectionOut>,
    /// `lyapunov(f)`: a curve the engine works out for the view.
    pub lyapunov: Option<Lyapunov>,
    /// A matrix value to show under the row.
    pub matrix: Option<Matrix>,
    /// Lines and shapes a matrix draws: its transformation view, or its
    /// eigenvectors.
    pub picture: Vec<Stroke>,
    /// The unit the value is shown in, as LaTeX, when it has one.
    pub unit: Option<String>,
    /// For a differential equation: one per list element.
    pub odes: Vec<Ode>,
    /// Set for a differential equation to its order, so the panel shows
    /// its initial points and the initial derivatives it needs.
    pub ode: Option<usize>,
    /// Where its solution curves start, with what is wrong with them and
    /// with the initial derivatives.
    pub seeds: Vec<Seed>,
    pub seeds_error: Option<String>,
    pub derivs_error: Option<String>,
    /// Whether every initial point is written as plain numbers, so
    /// dragging one can rewrite them.
    pub seeds_fixed: bool,
    /// A differential equation's quantities as LaTeX: the independent
    /// variable, then its state (x, y, y', … or a system's t, x, y).
    pub ode_names: Vec<String>,
    /// Which of them go across and up.
    pub ode_axes: [usize; 2],
    /// Whether the equation leaves the independent variable out, so
    /// where it starts makes no difference.
    pub ode_autonomous: bool,
    /// For a distribution, a statistics plot, a test or a summary: what
    /// the row shows under it.
    pub stats: Option<StatsOut>,
    /// For a statement such as `∀n∈ℕ: n>0`: true or false, with a
    /// counterexample or witness, as LaTeX shown after `=`.
    pub verdict: Option<String>,
    /// Set for a vector field `(P, Q)` in x and y (or `F(x, y) = (P, Q)`):
    /// its `odes` are the autonomous systems x' = P, y' = Q, whose
    /// solutions through the `seeds` are its flow lines.
    pub vector_field: bool,
    /// Vector fields in space, `(P, Q, R)` in x, y and z: each component
    /// reads x, y, z as `Arg::X`, `Arg::Y`, `Arg::Z`.
    pub fields3: Vec<[Program; 3]>,
    /// Scalar functions of x and y to color the plane by, such as div(F):
    /// one per list element.
    pub heat: Vec<Program>,
    /// For a calculus tool row, such as `riemann(f, 0, 1, 10)`: its name,
    /// so the row's menu shows its settings.
    pub tool: Option<&'static str>,
    /// Flat pieces in a 3D graph drawn filled without outlines, such as a
    /// solid's slices.
    pub facets3: Vec<Vec<[f64; 3]>>,
    /// Scalar functions of x, y and z, such as div(F) for a field in
    /// space, shown colored on a slice plane the row's menu moves.
    pub slices: Vec<Program>,
    /// Segments, lines, circles, angle marks and the other geometric
    /// objects to draw.
    pub geo: Vec<crate::geometry::Geo>,
    /// A point written with plain numbers, or a glider, that can be
    /// dragged: dragging rewrites its numbers.
    pub moves: Option<Move>,
    /// For `c = rgb(255, 0, 0)` or `hsv(120, 1, 1)`: the colors, each red,
    /// green and blue from 0 to 255 (one per list element).
    pub colors: Vec<[f64; 3]>,
    /// A partial differential equation in time to simulate live, with the
    /// start and edges other rows give it.
    pub pde: Option<pdesim::PdeSim>,
}

/// How a point written with plain numbers moves when dragged.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    /// Anywhere: `A = (1, 2)` becomes `A = (x, y)`.
    Point,
    /// Along an object: `glider(s, 0.3)` changes its number.
    Glider(crate::geometry::Geo),
}

/// What a regression found.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Each parameter with its best value, in the order they first appear.
    pub params: Vec<(String, f64)>,
    /// The share of the left side's variation the model explains, when
    /// the left side varies.
    pub r2: Option<f64>,
    /// The variable holding the residuals (left minus right side), e_1 for
    /// the first regression, as in Desmos.
    pub residuals: Option<String>,
}

impl RowAnalysis {
    fn new(id: u64, kind: RowKind) -> Self {
        Self {
            id,
            kind,
            error: None,
            value: None,
            undefined_as: None,
            missing: Vec::new(),
            slider: None,
            curves: Vec::new(),
            parametrics: Vec::new(),
            regions: Vec::new(),
            surfaces: Vec::new(),
            implicits3: Vec::new(),
            param_surfaces: Vec::new(),
            points3: Vec::new(),
            curves3: Vec::new(),
            points: Vec::new(),
            polygons: Vec::new(),
            polygons3: Vec::new(),
            boxes3: Vec::new(),
            complex: Vec::new(),
            updates: Vec::new(),
            parameter: None,
            columns: Vec::new(),
            drag: None,
            drag3: None,
            fit: None,
            fractals: Vec::new(),
            paths: Vec::new(),
            paths3: Vec::new(),
            cloud: Vec::new(),
            section: None,
            lyapunov: None,
            matrix: None,
            picture: Vec::new(),
            unit: None,
            odes: Vec::new(),
            ode: None,
            seeds: Vec::new(),
            seeds_error: None,
            derivs_error: None,
            seeds_fixed: false,
            ode_names: Vec::new(),
            ode_axes: [0, 1],
            ode_autonomous: true,
            stats: None,
            verdict: None,
            vector_field: false,
            fields3: Vec::new(),
            geo: Vec::new(),
            moves: None,
            colors: Vec::new(),
            heat: Vec::new(),
            slices: Vec::new(),
            tool: None,
            facets3: Vec::new(),
            pde: None,
        }
    }

    fn error(id: u64, message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            ..Self::new(id, RowKind::Error)
        }
    }

    /// The first explicit curve, for rows that have one.
    pub fn curve(&self) -> Option<&Curve> {
        self.curves.first()
    }

    /// The first region, for rows that have one.
    pub fn region(&self) -> Option<&Region> {
        self.regions.first()
    }

    /// The value when it is a single number.
    pub fn number(&self) -> Option<f64> {
        match self.value {
            Some(Value::Number(v)) => Some(v),
            _ => None,
        }
    }

    /// Whether the row draws anything.
    pub fn graphed(&self) -> bool {
        !(self.curves.is_empty()
            && self.parametrics.is_empty()
            && self.regions.is_empty()
            && self.surfaces.is_empty()
            && self.implicits3.is_empty()
            && self.param_surfaces.is_empty()
            && self.points3.is_empty()
            && self.curves3.is_empty()
            && self.points.is_empty()
            && self.fractals.is_empty()
            && self.paths.is_empty()
            && self.paths3.is_empty()
            && self.cloud.is_empty()
            && self.lyapunov.is_none()
            && self.polygons.is_empty()
            && self.polygons3.is_empty()
            && self.boxes3.is_empty()
            && self.picture.is_empty()
            && self.complex.is_empty()
            && self.odes.is_empty()
            && self.geo.is_empty()
            && self.fields3.is_empty()
            && self.facets3.is_empty()
            && self.heat.is_empty()
            && self.slices.is_empty()
            && self.pde.is_none()
            && self.columns.iter().all(|c| c.points.is_empty()))
    }
}

/// The error for adding to or scaling a distribution.
const DIST_ARITHMETIC: &str =
    "Distributions can't be used in arithmetic; try D.pdf(x), D.cdf(x) or D.random(n)";

/// The error for adding to or scaling a segment, circle or other object.
const GEO_ARITHMETIC: &str =
    "Segments, lines, circles and other objects can't be used in arithmetic; try length, radius or translate";

/// Names with fixed meanings that rows cannot redefine.
const CONSTANTS: &[(&str, f64)] = &[
    ("pi", std::f64::consts::PI),
    ("tau", std::f64::consts::TAU),
    ("e", std::f64::consts::E),
    ("infty", f64::INFINITY),
];
const GRAPH_VARIABLES: &[&str] = &["x", "y", "r", "theta"];
/// Names that are coordinates in a 3D graph and so can't be defined there.
const SPACE_VARIABLES: &[&str] = &["z", "rho", "phi"];
/// Desmos 3D's domain for u and v in a parametric surface.
const UV_DOMAIN: (f64, f64) = (0.0, 1.0);
const MAX_INLINE_DEPTH: usize = 64;
/// Desmos's limit on the terms of a sum or product. Lists have no limit.
const MAX_TERMS: usize = 10_000;
/// An empty list with room for `n` elements, or None (with an error) when
/// there isn't the memory for them. Lists have no fixed length limit, so a
/// range such as `[1...10^{12}]` is refused here rather than crashing.
fn list_with_room<T>(n: f64, problems: &mut Problems) -> Option<Vec<T>> {
    let mut out = Vec::new();
    let fits = n < usize::MAX as f64 && out.try_reserve_exact(n as usize).is_ok();
    if !fits {
        let n = if n < 1e15 {
            // Grouped in thousands, as 1,000,000.
            let digits = (n as u64).to_string();
            let mut grouped = String::new();
            for (i, c) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i).is_multiple_of(3) {
                    grouped.push(',');
                }
                grouped.push(c);
            }
            grouped
        } else {
            format!("{n:e}")
        };
        problems.error(format!(
            "There isn't enough memory for a list of {n} elements"
        ));
        return None;
    }
    Some(out)
}

/// Lists at least this long are broadcast through a compiled program.
const FAST_BROADCAST_LEN: usize = 64;
/// Sums with at least this many terms (less one) are compiled.
const FAST_SUM_TERMS: f64 = 7.0;

/// What a name means while compiling a sum: a local of the program, or a
/// value fixed for the whole sum (None when it has none).
#[derive(Clone)]
enum Bind {
    Slot(u16),
    Value(Option<Scalar>),
}

/// A sum being compiled, with the lists it reads by name.
struct FastCompile<'a> {
    prog: fastsum::Program,
    lists: Vec<String>,
    free: Free<'a>,
}
/// Desmos's default domains: 0 ≤ t ≤ 1 and 0 ≤ θ ≤ 12π.
const T_DOMAIN: (f64, f64) = (0.0, 1.0);
const THETA_DOMAIN: (f64, f64) = (0.0, 12.0 * std::f64::consts::PI);
/// The same six turns in degree mode.
const THETA_DOMAIN_DEGREES: (f64, f64) = (0.0, 2160.0);

/// No graph variable is in scope (a plain value or a variable's definition).
const NO_FREE: &[(&str, Arg)] = &[];
/// Inside a function body, only its parameters are in scope.
const PARAM_ONLY: &[(&str, Arg)] = &[];

#[derive(PartialEq)]
struct FuncDef {
    params: Vec<String>,
    body: Expr,
}

/// Variable values kept from one analysis to the next, each with what it
/// was worked out from, so a ticker or slider that changes one variable
/// does not make every other variable be worked out again.
#[derive(Default)]
pub struct Cache {
    vars: HashMap<String, Cached>,
    /// Function results, as `Env::calls` keeps them within one analysis.
    calls: FastMap<CallKey, CachedCall>,
    /// Function definitions, so an unchanged one keeps its pointer and the
    /// results above are checked against it without comparing bodies.
    funcs: FastMap<String, Rc<FuncDef>>,
    /// Expression rows by id, so a row over a long list isn't worked out
    /// again while another row is edited.
    rows: FastMap<u64, CachedRow>,
    /// The graph's mode and the names defined when `rows` were worked out.
    /// A row also reads whether names are defined (and function bodies)
    /// without recording it, so `rows` are reused only while these match.
    names: Vec<String>,
}

struct CachedRow {
    statement: Statement,
    input: RowKey,
    deps: Vec<Dep>,
    out: RowAnalysis,
}

/// What of a row's input, besides its statement, its analysis reads.
#[derive(PartialEq)]
struct RowKey {
    domain: Option<[String; 2]>,
    seeds: Option<String>,
    derivs: Vec<String>,
    axes: Option<[usize; 2]>,
    start: [String; 2],
    section: Option<SectionInput>,
    transform: Option<u64>,
    stats: StatOptions,
}

impl RowKey {
    fn of(row: &RowInput) -> RowKey {
        RowKey {
            domain: row.domain.clone(),
            seeds: row.seeds.clone(),
            derivs: row.derivs.clone(),
            axes: row.axes,
            start: row.start.clone(),
            section: row.section.clone(),
            transform: row.transform.map(f64::to_bits),
            stats: row.stats.clone(),
        }
    }
}

/// A function's name and its constant arguments, then (when the result
/// read graph variables) which ones were in scope.
type CallKey = (String, Vec<u64>);

struct CachedCall {
    val: Val,
    used: Vec<&'static str>,
    reads: Vec<Read>,
    deps: Vec<Dep>,
}

struct Cached {
    expr: Expr,
    deps: Vec<Dep>,
    value: Result<Value, String>,
}

/// Something a value was worked out from.
#[derive(Clone)]
enum Dep {
    /// Another variable, with the value it had.
    Var(String, Rc<Result<Value, String>>),
    /// A function, with its definition at the time.
    Func(String, Rc<FuncDef>),
    /// A name that was not defined.
    Missing(String),
}

/// A name read while working a value out. Only the name is noted, since the
/// values read are already kept; they are looked up once the value is done.
#[derive(Clone)]
enum Read {
    Var(String),
    Func(String, Rc<FuncDef>),
    Missing(String),
}

/// Within one analysis a function has one definition, so reads of it are
/// told apart by name and pointer: comparing whole bodies made recording
/// reads a large share of a ticker's time.
impl PartialEq for Read {
    fn eq(&self, other: &Read) -> bool {
        match (self, other) {
            (Read::Var(a), Read::Var(b)) | (Read::Missing(a), Read::Missing(b)) => a == b,
            (Read::Func(a, f), Read::Func(b, g)) => Rc::ptr_eq(f, g) && a == b,
            _ => false,
        }
    }
}

/// Whether two values are the same, counting undefined as equal to itself.
fn same_value(a: &Result<Value, String>, b: &Result<Value, String>) -> bool {
    fn bits(v: &Value) -> Vec<u64> {
        let mut out = Vec::new();
        let mut push = |tag: u64, xs: &[f64]| {
            out.push(tag);
            out.extend(
                xs.iter()
                    .map(|x| if x.is_nan() { u64::MAX } else { x.to_bits() }),
            );
        };
        match v {
            Value::Number(n) => push(0, &[*n]),
            Value::Point(a, b) => push(1, &[*a, *b]),
            Value::Complex(a, b) => push(2, &[*a, *b]),
            Value::Numbers(ns) => push(3, ns),
            Value::Points(ps) => push(4, ps.as_flattened()),
            Value::Complexes(zs) => push(5, zs.as_flattened()),
            Value::Polygon(p) => push(6, p.as_flattened()),
            Value::Polygons(ps) => {
                for p in ps {
                    push(7, p.as_flattened());
                }
            }
            Value::Point3(p) => push(8, p),
            Value::Points3(ps) => push(9, ps.as_flattened()),
            Value::Polygon3(p) => push(10, p.as_flattened()),
            Value::Polygons3(ps) => {
                for p in ps {
                    push(11, p.as_flattened());
                }
            }
            Value::Dist(d) => {
                push(12 + d.kind as u64, &d.p);
            }
            Value::Geo(g) => push(100, &g.numbers()),
            Value::Geos(gs) => {
                for g in gs {
                    push(101, &g.numbers());
                }
            }
        }
        out
    }
    match (a, b) {
        (Ok(x), Ok(y)) => bits(x) == bits(y),
        (Err(x), Err(y)) => x == y,
        _ => false,
    }
}

enum Def {
    Var(String, Expr),
    Func(String, FuncDef),
}

/// One element of a value: a number or a point, each still an expression
/// of the graph variables.
#[derive(Clone, Debug)]
enum Item {
    Num(Low),
    Point(Low, Low),
    Point3(Low, Low, Low),
    /// A polygon's vertices, which are always constants.
    Polygon(Vec<[f64; 2]>),
    Polygon3(Vec<[f64; 3]>),
    /// A complex number with a nonzero imaginary part: real, imaginary.
    Complex(Low, Low),
    /// A distribution and its parameters, all of them given.
    Dist(crate::stats::DistKind, Vec<Low>),
    /// A segment, circle, angle or other geometric object, from constant
    /// points.
    Geo(crate::geometry::Geo),
}

impl Item {
    /// A complex number, or a real one when its imaginary part is zero.
    fn complex(re: Low, im: Low) -> Item {
        match im {
            Low::Const(0.0) => Item::Num(re),
            im => Item::Complex(re, im),
        }
    }

    /// The real and imaginary parts of a number.
    fn parts(&self) -> Option<(Low, Low)> {
        match self {
            Item::Num(l) => Some((l.clone(), Low::Const(0.0))),
            Item::Complex(a, b) => Some((a.clone(), b.clone())),
            _ => None,
        }
    }
}

/// What an expression lowers to: a single item, or a list of them.
#[derive(Clone, Debug)]
struct Val {
    items: Vec<Item>,
    list: bool,
}

impl Val {
    fn num(low: Low) -> Val {
        Val {
            items: vec![Item::Num(low)],
            list: false,
        }
    }

    fn nan() -> Val {
        Val::num(Low::Const(f64::NAN))
    }

    fn list(items: Vec<Item>) -> Val {
        Val { items, list: true }
    }

    fn item(&self, i: usize) -> &Item {
        if self.list {
            &self.items[i]
        } else {
            &self.items[0]
        }
    }

    /// Whether any element is a point, in 2D or 3D.
    fn has_points(&self) -> bool {
        self.items
            .iter()
            .any(|i| matches!(i, Item::Point(..) | Item::Point3(..)))
    }

    fn has_points3(&self) -> bool {
        self.items.iter().any(|i| matches!(i, Item::Point3(..)))
    }

    fn has_polygons(&self) -> bool {
        self.items
            .iter()
            .any(|i| matches!(i, Item::Polygon(_) | Item::Polygon3(_)))
    }

    fn has_complex(&self) -> bool {
        self.items.iter().any(|i| matches!(i, Item::Complex(..)))
    }

    /// The value as constants, when nothing in it depends on a graph
    /// variable.
    fn constant(&self) -> Option<Value> {
        let num = |l: &Low| match l.clone().fold() {
            Low::Const(v) => Some(v),
            _ => None,
        };
        if let [Item::Dist(kind, params)] = self.items.as_slice() {
            let params = params.iter().map(num).collect::<Option<Vec<f64>>>()?;
            return crate::stats::Dist::from_args(*kind, &params).map(Value::Dist);
        }
        if self.items.iter().any(|i| matches!(i, Item::Geo(_))) {
            let geos = self
                .items
                .iter()
                .map(|i| match i {
                    Item::Geo(g) => Some(g.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(if self.list {
                Value::Geos(geos)
            } else {
                Value::Geo(geos.into_iter().next()?)
            });
        }
        if self.items.iter().any(|i| matches!(i, Item::Polygon3(_))) {
            let polygons = self
                .items
                .iter()
                .map(|i| match i {
                    Item::Polygon3(p) => Some(p.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(if self.list {
                Value::Polygons3(polygons)
            } else {
                Value::Polygon3(polygons.into_iter().next()?)
            });
        }
        if self.has_polygons() {
            let polygons = self
                .items
                .iter()
                .map(|i| match i {
                    Item::Polygon(p) => Some(p.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(if self.list {
                Value::Polygons(polygons)
            } else {
                Value::Polygon(polygons.into_iter().next()?)
            });
        }
        if self.has_complex() {
            let numbers = self
                .items
                .iter()
                .map(|i| {
                    let (a, b) = i.parts()?;
                    Some([num(&a)?, num(&b)?])
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(if self.list {
                Value::Complexes(numbers)
            } else {
                Value::Complex(numbers[0][0], numbers[0][1])
            });
        }
        if self.has_points3() {
            let points = self
                .items
                .iter()
                .map(|i| match i {
                    Item::Point3(a, b, c) => Some([num(a)?, num(b)?, num(c)?]),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(if self.list {
                Value::Points3(points)
            } else {
                Value::Point3(points[0])
            });
        }
        if self.has_points() {
            let points = self
                .items
                .iter()
                .map(|i| match i {
                    Item::Point(a, b) => Some([num(a)?, num(b)?]),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(if self.list {
                Value::Points(points)
            } else {
                Value::Point(points[0][0], points[0][1])
            });
        }
        let numbers = self
            .items
            .iter()
            .map(|i| match i {
                Item::Num(l) => num(l),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(if self.list {
            Value::Numbers(numbers)
        } else {
            Value::Number(numbers[0])
        })
    }

    fn from_value(v: &Value) -> Val {
        let c = |v: f64| Low::Const(v);
        match v {
            Value::Number(n) => Val::num(c(*n)),
            Value::Point(a, b) => Val {
                items: vec![Item::Point(c(*a), c(*b))],
                list: false,
            },
            Value::Numbers(ns) => Val::list(ns.iter().map(|n| Item::Num(c(*n))).collect()),
            Value::Points(ps) => {
                Val::list(ps.iter().map(|p| Item::Point(c(p[0]), c(p[1]))).collect())
            }
            Value::Point3(p) => Val {
                items: vec![Item::Point3(c(p[0]), c(p[1]), c(p[2]))],
                list: false,
            },
            Value::Points3(ps) => Val::list(
                ps.iter()
                    .map(|p| Item::Point3(c(p[0]), c(p[1]), c(p[2])))
                    .collect(),
            ),
            Value::Polygon(p) => Val {
                items: vec![Item::Polygon(p.clone())],
                list: false,
            },
            Value::Polygons(ps) => Val::list(ps.iter().cloned().map(Item::Polygon).collect()),
            Value::Polygon3(p) => Val {
                items: vec![Item::Polygon3(p.clone())],
                list: false,
            },
            Value::Polygons3(ps) => Val::list(ps.iter().cloned().map(Item::Polygon3).collect()),
            Value::Geo(g) => Val {
                items: vec![Item::Geo(g.clone())],
                list: false,
            },
            Value::Geos(gs) => Val::list(gs.iter().cloned().map(Item::Geo).collect()),
            Value::Complex(a, b) => Val {
                items: vec![Item::complex(c(*a), c(*b))],
                list: false,
            },
            Value::Complexes(zs) => {
                Val::list(zs.iter().map(|z| Item::complex(c(z[0]), c(z[1]))).collect())
            }
            Value::Dist(d) => Val {
                items: vec![Item::Dist(
                    d.kind,
                    d.p[..d.kind.params()].iter().map(|v| c(*v)).collect(),
                )],
                list: false,
            },
        }
    }
}

fn bin(op: BinOp, a: Low, b: Low) -> Low {
    match (&a, &b) {
        (Low::Const(x), Low::Const(y)) => Low::Const(op.apply(*x, *y)),
        _ => Low::Bin(op, Box::new(a), Box::new(b)),
    }
}

/// Works out a node at once when its operands are already numbers, so
/// sums of thousands of constant terms stay numbers instead of growing
/// into trees.
fn call1(f: Builtin, a: Low) -> Low {
    shallow(Low::Call(f, vec![a]))
}

/// e to the power of a complex number.
fn complex_exp(a: Low, b: Low) -> Item {
    let scale = call1(Builtin::Exp, a);
    Item::complex(
        bin(BinOp::Mul, scale.clone(), call1(Builtin::Cos, b.clone())),
        bin(BinOp::Mul, scale, call1(Builtin::Sin, b)),
    )
}

/// Whether `complex_call` knows the function.
fn has_complex_form(f: Builtin) -> bool {
    use Builtin::*;
    matches!(
        f,
        Abs | Exp
            | Sqrt
            | Sin
            | Cos
            | Tan
            | Csc
            | Sec
            | Cot
            | Sinh
            | Cosh
            | Tanh
            | Ln
            | Log
            | Gamma
            | Zeta
    )
}

/// A built-in function of the complex number a + bi, for the functions
/// that have a complex form.
fn complex_call(f: Builtin, a: Low, b: Low) -> Option<Result<Item, String>> {
    use Builtin::*;
    let (sin, cos, sinh, cosh) = (
        || call1(Sin, a.clone()),
        || call1(Cos, a.clone()),
        || call1(Sinh, b.clone()),
        || call1(Cosh, b.clone()),
    );
    let mul = |x: Low, y: Low| bin(BinOp::Mul, x, y);
    let one = (Low::Const(1.0), Low::Const(0.0));
    let ratio = |n: Item, d: Item| complex_op(BinOp::Div, n.parts()?, d.parts()?).ok();
    let sine = || Item::complex(mul(sin(), cosh()), mul(cos(), sinh()));
    let cosine = || {
        Item::complex(
            mul(cos(), cosh()),
            shallow(Low::Neg(Box::new(mul(sin(), sinh())))),
        )
    };
    // sinh(a + bi) = -i sin(i(a + bi)) = sinh a cos b + i cosh a sin b.
    let hyper = |cosine: bool| {
        let (sa, ca) = (call1(Sinh, a.clone()), call1(Cosh, a.clone()));
        let (sb, cb) = (call1(Sin, b.clone()), call1(Cos, b.clone()));
        if cosine {
            Item::complex(mul(ca, cb), mul(sa, sb))
        } else {
            Item::complex(mul(sa, cb), mul(ca, sb))
        }
    };
    let ln = || {
        let modulus = call1(
            Sqrt,
            bin(
                BinOp::Add,
                mul(a.clone(), a.clone()),
                mul(b.clone(), b.clone()),
            ),
        );
        (
            call1(Ln, modulus),
            shallow(Low::Call(Arctan, vec![b.clone(), a.clone()])),
        )
    };
    let inverse = |w: Item| complex_op(BinOp::Div, one.clone(), w.parts()?).ok();
    Some(Ok(match f {
        Abs => Item::Num(call1(
            Sqrt,
            bin(
                BinOp::Add,
                mul(a.clone(), a.clone()),
                mul(b.clone(), b.clone()),
            ),
        )),
        Exp => complex_exp(a, b),
        Gamma | Zeta => {
            let (re, im) = if f == Gamma {
                (GammaRe, GammaIm)
            } else {
                (ZetaRe, ZetaIm)
            };
            Item::complex(
                shallow(Low::Call(re, vec![a.clone(), b.clone()])),
                shallow(Low::Call(im, vec![a, b])),
            )
        }
        Sqrt => {
            return Some(complex_op(
                BinOp::Pow,
                (a, b),
                (Low::Const(0.5), Low::Const(0.0)),
            ))
        }
        Sin => sine(),
        Cos => cosine(),
        Tan => ratio(sine(), cosine())?,
        Csc => inverse(sine())?,
        Sec => inverse(cosine())?,
        Cot => ratio(cosine(), sine())?,
        Sinh => hyper(false),
        Cosh => hyper(true),
        Tanh => ratio(hyper(false), hyper(true))?,
        Ln => {
            let (re, im) = ln();
            Item::complex(re, im)
        }
        Log => {
            let (re, im) = ln();
            let ten = Low::Const(std::f64::consts::LN_10);
            Item::complex(bin(BinOp::Div, re, ten.clone()), bin(BinOp::Div, im, ten))
        }
        _ => return None,
    }))
}

/// The arithmetic of complex numbers, on real and imaginary parts.
fn complex_op(op: BinOp, (a, b): (Low, Low), (c, d): (Low, Low)) -> Result<Item, String> {
    let (add, sub, mul, div) = (
        |x: Low, y: Low| bin(BinOp::Add, x, y),
        |x: Low, y: Low| bin(BinOp::Sub, x, y),
        |x: Low, y: Low| bin(BinOp::Mul, x, y),
        |x: Low, y: Low| bin(BinOp::Div, x, y),
    );
    Ok(match op {
        BinOp::Add => Item::complex(add(a, c), add(b, d)),
        BinOp::Sub => Item::complex(sub(a, c), sub(b, d)),
        BinOp::Mul => Item::complex(
            sub(mul(a.clone(), c.clone()), mul(b.clone(), d.clone())),
            add(mul(a, d), mul(b, c)),
        ),
        BinOp::Div => {
            let den = add(mul(c.clone(), c.clone()), mul(d.clone(), d.clone()));
            Item::complex(
                div(
                    add(mul(a.clone(), c.clone()), mul(b.clone(), d.clone())),
                    den.clone(),
                ),
                div(sub(mul(b, c), mul(a, d)), den),
            )
        }
        BinOp::Pow => {
            // Whole powers multiply out exactly, as z^2 should.
            if let (Low::Const(n), Low::Const(m)) = (&c, &d) {
                if *m == 0.0 && n.fract() == 0.0 && n.abs() <= 64.0 {
                    let mut result = Item::Num(Low::Const(1.0));
                    for _ in 0..n.abs() as u32 {
                        result = complex_op(
                            BinOp::Mul,
                            result.parts().expect("number"),
                            (a.clone(), b.clone()),
                        )?;
                    }
                    if *n < 0.0 {
                        result = complex_op(
                            BinOp::Div,
                            (Low::Const(1.0), Low::Const(0.0)),
                            result.parts().expect("number"),
                        )?;
                    }
                    return Ok(result);
                }
            }
            // e^w directly, and z^w as e^(w ln z) otherwise.
            if matches!((&a, &b), (Low::Const(e), Low::Const(z)) if *e == std::f64::consts::E && *z == 0.0)
            {
                return Ok(complex_exp(c, d));
            }
            let modulus = call1(
                Builtin::Sqrt,
                add(mul(a.clone(), a.clone()), mul(b.clone(), b.clone())),
            );
            let ln_r = call1(Builtin::Ln, modulus);
            let theta = shallow(Low::Call(Builtin::Arctan, vec![b, a]));
            let p = sub(mul(c.clone(), ln_r.clone()), mul(d.clone(), theta.clone()));
            let q = add(mul(c, theta), mul(d, ln_r));
            complex_exp(p, q)
        }
        _ => return Err("Complex numbers can't be compared".into()),
    })
}

/// A hash map keyed by names, with a hash much quicker than the standard
/// one: names come from the user's own rows, so resisting crafted keys does
/// not matter, and heavy graphs look names up millions of times.
type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FxHasher>>;

/// The Fx hash (from Firefox and rustc).
#[derive(Default)]
struct FxHasher(u64);

impl std::hash::Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Notes in the innermost recording that the value being worked out read all
/// of `reads`.
fn record_into(recording: &mut [Vec<Read>], reads: &[Read]) {
    if let Some(frame) = recording.last_mut() {
        for r in reads {
            if !frame.contains(r) {
                frame.push(r.clone());
            }
        }
    }
}

/// A plain number as its real and imaginary parts (0 for a real number), for
/// [`Env::quick`].
use crate::fastsum::{self, scalar_op, Scalar};

/// The number `v` holds, when it is one constant real or complex number.
fn scalar_of(v: &Val) -> Option<Scalar> {
    if v.list || v.items.len() != 1 {
        return None;
    }
    scalar_item(&v.items[0])
}

fn scalar_item(item: &Item) -> Option<Scalar> {
    match item {
        Item::Num(Low::Const(a)) => Some((*a, 0.0)),
        Item::Complex(Low::Const(a), Low::Const(b)) => Some((*a, *b)),
        _ => None,
    }
}

/// A built-in function of plain numbers, as `Env::call` works it out: real
/// arguments directly, and a complex one for the functions that have a
/// complex form.
pub(crate) fn scalar_call(f: Builtin, parts: &[Scalar]) -> Option<Scalar> {
    if f == Builtin::Length || parts.is_empty() {
        return None;
    }
    let k = Low::Const;
    if parts.iter().any(|p| p.1 != 0.0) {
        let [(a, b)] = parts[..] else {
            return None;
        };
        return scalar_item(&complex_call(f, k(a), k(b))?.ok()?);
    }
    if let [(a, _)] = parts {
        return Some((f.eval(&[*a]), 0.0));
    }
    let values: Vec<f64> = parts.iter().map(|p| p.0).collect();
    Some((f.eval(&values), 0.0))
}

fn shallow(l: Low) -> Low {
    match l {
        Low::Neg(a) => match *a {
            Low::Const(v) => Low::Const(-v),
            a => Low::Neg(Box::new(a)),
        },
        Low::Call(f, args) if args.iter().all(|a| matches!(a, Low::Const(_))) => {
            let values: Vec<f64> = args
                .iter()
                .map(|a| match a {
                    Low::Const(v) => *v,
                    _ => f64::NAN,
                })
                .collect();
            Low::Const(f.eval(&values))
        }
        Low::Select(c, a, b) => match *c {
            Low::Const(v) if v.is_nan() => Low::Const(f64::NAN),
            Low::Const(v) if v != 0.0 => *a,
            Low::Const(_) => *b,
            c => Low::Select(Box::new(c), a, b),
        },
        other => other,
    }
}

pub fn analyze(rows: &[RowInput]) -> Vec<RowAnalysis> {
    analyze_cached(rows, &mut Cache::default())
}

/// Whether rows are read for a flat graph or a 3D one, where z is a graph
/// variable and `z = f(x, y)` is a surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Flat,
    ThreeD,
}

/// As `analyze`, reusing variable values from `cache` where nothing they
/// depend on has changed, and leaving this analysis's values in it.
pub fn analyze_cached(rows: &[RowInput], cache: &mut Cache) -> Vec<RowAnalysis> {
    analyze_mode(rows, cache, Mode::Flat)
}

/// As `analyze_cached`, for a graph in the given mode.
pub fn analyze_mode(rows: &[RowInput], cache: &mut Cache, mode: Mode) -> Vec<RowAnalysis> {
    analyze_angles(rows, cache, mode, false)
}

/// As `analyze_mode`, with angles in degrees when `degrees` is set, as in
/// Desmos's degree mode: trig functions take degrees, inverse ones give
/// degrees, and θ in polar rows is in degrees. A cache must not be shared
/// between the two.
/// Finds rows like `f(0) = 1` that give a recursive function's base
/// cases, puts each into its function's definition as a first branch,
/// `f(n) = {n = 0: 1, …}`, and takes the row out. Returns their ids.
fn base_cases(parsed: &mut [Option<Result<Statement, String>>], rows: &[RowInput]) -> HashSet<u64> {
    let mut found = HashSet::new();
    // Functions defined by rows, with their parameters.
    let mut defs: HashMap<String, (usize, Vec<String>)> = HashMap::new();
    for (i, p) in parsed.iter().enumerate() {
        if let Some(Ok(Statement::Relation(Expr::Apply(name, params), Relation::Eq, _))) = p {
            let names: Option<Vec<String>> = params
                .iter()
                .map(|a| match a {
                    Expr::Var(v) => Some(v.clone()),
                    _ => None,
                })
                .collect();
            if let Some(names) = names {
                defs.insert(name.clone(), (i, names));
            }
        }
    }
    if defs.is_empty() {
        return found;
    }
    // Which defined functions each body calls.
    let calls: HashMap<String, HashSet<String>> = defs
        .iter()
        .map(|(name, (i, _))| {
            let mut out = HashSet::new();
            if let Some(Ok(Statement::Relation(_, _, body))) = &parsed[*i] {
                body.visit_names(&mut |n, _| {
                    if defs.contains_key(n) {
                        out.insert(n.to_owned());
                    }
                });
            }
            (name.clone(), out)
        })
        .collect();
    let recursive = |name: &str| {
        let mut seen = HashSet::new();
        let mut todo: Vec<&str> = calls[name].iter().map(String::as_str).collect();
        while let Some(n) = todo.pop() {
            if n == name {
                return true;
            }
            if seen.insert(n) {
                todo.extend(calls[n].iter().map(String::as_str));
            }
        }
        false
    };
    let mut bases: HashMap<String, Vec<(Vec<Expr>, Expr)>> = HashMap::new();
    for (i, p) in parsed.iter_mut().enumerate() {
        let Some(Ok(Statement::Relation(Expr::Apply(name, args), Relation::Eq, value))) = p else {
            continue;
        };
        let Some((_, params)) = defs.get(name.as_str()) else {
            continue;
        };
        let literal = args.iter().all(|a| a.as_literal().is_some());
        if !literal || args.len() != params.len() || !recursive(name) {
            continue;
        }
        bases
            .entry(name.clone())
            .or_default()
            .push((args.clone(), value.clone()));
        found.insert(rows[i].id);
        *p = None;
    }
    for (name, cases) in bases {
        let (i, params) = &defs[&name];
        if let Some(Ok(Statement::Relation(_, _, body))) = &mut parsed[*i] {
            let is = |p: &str, a: Expr| Condition {
                operands: vec![Expr::Var(p.to_owned()), a],
                relations: vec![Relation::Eq],
            };
            let mut branches = Vec::new();
            for (args, value) in cases {
                // Several parameters: every one must match, so the value
                // nests a branch per parameter after the first.
                let mut args = args.into_iter();
                let first = args.next().expect("one argument at least");
                let mut v = value;
                let rest: Vec<(String, Expr)> = params.iter().skip(1).cloned().zip(args).collect();
                for (p, a) in rest.into_iter().rev() {
                    v = Expr::Piecewise(vec![(is(&p, a), v)], Some(Box::new(body.clone())));
                }
                branches.push((is(&params[0], first), v));
            }
            *body = Expr::Piecewise(branches, Some(Box::new(body.clone())));
        }
    }
    found
}

pub fn analyze_angles(
    rows: &[RowInput],
    cache: &mut Cache,
    mode: Mode,
    degrees: bool,
) -> Vec<RowAnalysis> {
    // rgb(r, g, b) and hsv(h, s, v) rows are read as the point (r, g, b),
    // then shown as colors.
    let mut color_rows = HashMap::new();
    let rewritten: Vec<RowInput>;
    let rows = if rows.iter().any(|r| crate::colors::is_color_row(&r.latex)) {
        rewritten = rows
            .iter()
            .map(|r| match crate::colors::as_point(&r.latex) {
                Some((latex, space)) => {
                    color_rows.insert(r.id, space);
                    RowInput { latex, ..r.clone() }
                }
                None => r.clone(),
            })
            .collect();
        &rewritten[..]
    } else {
        rows
    };
    let mut out = analyze_rows_in(rows, cache, mode, degrees, &color_rows);
    for row in &mut out {
        if let Some(&space) = color_rows.get(&row.id) {
            crate::colors::finish(row, space);
        }
    }
    out
}

fn analyze_rows_in(
    rows: &[RowInput],
    cache: &mut Cache,
    mode: Mode,
    degrees: bool,
    color_rows: &HashMap<u64, crate::colors::Space>,
) -> Vec<RowAnalysis> {
    // Statements (∀n∈ℕ: …, 3 ∈ A, A ⊆ B) show true or false; they define
    // nothing and draw nothing.
    let mut statements: HashMap<u64, Result<crate::logic::Prop, String>> = rows
        .iter()
        .filter(|r| r.table.is_none() && r.matrix.is_none())
        .filter_map(|r| crate::parser::parse_statement(&r.latex).map(|p| (r.id, p)))
        .collect();
    let written: Vec<Option<Result<Statement, String>>> = rows
        .iter()
        .map(|r| {
            (r.table.is_none()
                && r.matrix.is_none()
                && !r.latex.trim().is_empty()
                && !statements.contains_key(&r.id))
            .then(|| crate::lexer::with_graph_times(|| crate::parser::parse_with_units(&r.latex)))
        })
        .collect();
    // Units are checked as written, then become plain SI numbers.
    let shown: Vec<Result<Option<units::Shown>, String>> = {
        let defs = units::Defs::new(written.iter().flatten().flatten());
        written
            .iter()
            .map(|w| match w {
                Some(Ok(statement)) => units::row_units(statement, &defs),
                _ => Ok(None),
            })
            .collect()
    };
    // Integrals without bounds become their antiderivatives.
    let all_latex: Vec<String> = rows
        .iter()
        .find(|r| r.latex.contains("\\int"))
        .map(|_| rows.iter().map(|r| r.latex.clone()).collect())
        .unwrap_or_default();
    let mut parsed: Vec<Option<Result<Statement, String>>> = written
        .into_iter()
        .zip(rows)
        .map(|(w, row)| {
            w.map(|r| {
                r.map(units::lower_statement).and_then(|s| {
                    if row.latex.contains("\\int") {
                        crate::symbolic::resolve_indefinite(s, &all_latex)
                    } else {
                        Ok(s)
                    }
                })
            })
        })
        .collect();
    let grids: Vec<Option<Result<matrix::Grid, String>>> = rows
        .iter()
        .map(|r| r.matrix.as_ref().map(|cells| read_grid(&r.latex, cells)))
        .collect();
    let mut tables: Vec<Option<Table>> = rows
        .iter()
        .map(|r| r.table.as_deref().map(Table::read))
        .collect();

    // `f(0) = 1` beside a recursive `f(n) = … f(n-1) …` is a base case, as
    // Desmos's "Add base case" makes: it joins f's definition, and its own
    // row shows nothing.
    let base_rows = base_cases(&mut parsed, rows);

    // Special functions written as letters, Γ(x) or J_n(x), are calls
    // wherever the graph doesn't define the name itself.
    {
        let mut defined: HashSet<String> = parsed
            .iter()
            .filter_map(|p| match p {
                Some(Ok(statement)) => definition(statement),
                _ => None,
            })
            .flatten()
            .map(|d| def_name(&d).to_owned())
            .collect();
        for table in tables.iter().flatten() {
            defined.extend(table.defined_names().map(str::to_owned));
        }
        for grid in grids.iter().flatten().flatten() {
            defined.insert(grid.name.clone());
        }
        // div(F) and curl(F), with F's parameters known.
        let field_params: HashMap<String, usize> = parsed
            .iter()
            .filter_map(|p| match p {
                Some(Ok(statement)) => definition(statement),
                _ => None,
            })
            .flatten()
            .filter_map(|d| match d {
                Def::Func(name, f) => Some((name, f.params.len())),
                _ => None,
            })
            .collect();
        for statement in parsed.iter_mut().flatten().flatten() {
            let fix = |e: &mut Expr| {
                *e = vector_ops(std::mem::replace(e, Expr::Num(0.0)), &field_params);
            };
            match statement {
                Statement::Expr(e) => fix(e),
                Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
                    fix(a);
                    fix(b);
                }
                Statement::Chain(c) => c.operands.iter_mut().for_each(fix),
            }
        }
        // u(t − c) is the unit step only while no row uses u otherwise,
        // as a parametric surface's u or an unknown function does.
        let mut defined = defined;
        if mode == Mode::ThreeD || parsed.iter().flatten().flatten().any(uses_u_otherwise) {
            defined.insert("u".to_owned());
        }
        for statement in parsed.iter_mut().flatten().flatten() {
            special_calls(statement, &defined);
            if degrees {
                degree_calls(statement);
            }
            if mode != Mode::ThreeD {
                crate::logic::discrete_dots(statement);
            }
        }
        for prop in statements.values_mut().flatten() {
            let skip = |n: &str| defined.contains(n);
            prop.map_exprs(&mut |e| {
                let mut out = special_expr(std::mem::replace(e, Expr::Num(0.0)), &skip);
                if degrees {
                    out = degree_expr(out);
                }
                *e = out;
            });
        }
        // `H_5` and `H_m` with only `H_n = …` written are H at 5 and m.
        let indexed = crate::subscripts::functions(
            parsed
                .iter()
                .flatten()
                .flatten()
                .filter_map(crate::subscripts::var_definition),
        );
        if !indexed.is_empty() {
            let is_function = |n: &str| indexed.contains_key(n);
            let is_defined = |n: &str| defined.contains(n);
            for statement in parsed.iter_mut().flatten().flatten() {
                crate::subscripts::rewrite_statement(statement, &is_defined, &is_function);
            }
        }
    }

    // Collect definitions, refusing duplicates and reserved names.
    let define = |p: &Option<Result<Statement, String>>| match p {
        // In 3D, z = … is a surface rather than a variable, and ρ and φ
        // are spherical coordinates.
        Some(Ok(statement)) => definition(statement).filter(|d| {
            !(mode == Mode::ThreeD
                && matches!(d, Ok(Def::Var(n, _)) if SPACE_VARIABLES.contains(&n.as_str())))
        }),
        _ => None,
    };
    let mut defs: Vec<Option<Result<Def, String>>> = parsed.iter().map(define).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for def in defs.iter().flatten().flatten() {
        *counts.entry(def_name(def).to_owned()).or_default() += 1;
    }
    for table in tables.iter().flatten() {
        for name in table.defined_names() {
            *counts.entry(name.to_owned()).or_default() += 1;
        }
    }
    for grid in grids.iter().flatten().flatten() {
        *counts.entry(grid.name.clone()).or_default() += 1;
    }
    let twice = |name: &str| format!("'{}' is defined more than once", name);
    for def in defs.iter_mut() {
        if let Some(Ok(d)) = def {
            let name = def_name(d).to_owned();
            if counts[&name] > 1 {
                *def = Some(Err(twice(&name)));
            }
        }
    }
    for table in tables.iter_mut().flatten() {
        for column in &mut table.columns {
            if let Header::Defines(name) = &column.header {
                if counts[name] > 1 {
                    column.header = Header::Bad(twice(name));
                }
            }
        }
    }

    let grids: Vec<Option<Result<matrix::Grid, String>>> = grids
        .into_iter()
        .map(|g| {
            g.map(|g| {
                g.and_then(|g| match counts[&g.name] {
                    1 => Ok(g),
                    _ => Err(twice(&g.name)),
                })
            })
        })
        .collect();

    let mut env = Env {
        vars: FastMap::default(),
        funcs: FastMap::default(),
        values: FastMap::default(),
        fast_lists: FastMap::default(),
        next_hole: 0,
        actions: HashSet::new(),
        matrices: HashSet::new(),
        calls: FastMap::default(),
        snapshots: FastMap::default(),
        checked: FastMap::default(),
        old: std::mem::take(cache),
        new: Cache::default(),
        recording: Vec::new(),
        mode,
        degrees,
        recursive: HashSet::new(),
        recursions: FastMap::default(),
        building: Vec::new(),
        salt: std::cell::Cell::new(0),
        draws: std::cell::Cell::new(0),
    };
    for table in tables.iter().flatten() {
        for column in &table.columns {
            if let Header::Defines(name) = &column.header {
                env.vars
                    .insert(name.clone(), Expr::List(column.cells.clone()));
            }
        }
    }
    for def in defs.iter().flatten().flatten() {
        match def {
            Def::Var(name, expr) => {
                env.vars.insert(name.clone(), expr.clone());
            }
            Def::Func(name, f) => {
                let def = match env.old.funcs.get(name) {
                    Some(old) if old.params == f.params && old.body == f.body => Rc::clone(old),
                    _ => Rc::new(FuncDef {
                        params: f.params.clone(),
                        body: f.body.clone(),
                    }),
                };
                env.funcs.insert(name.clone(), def);
            }
        }
    }
    // `H_n = …` also defines H with any subscript, as the function `H_`.
    let indexed =
        crate::subscripts::functions(defs.iter().flatten().flatten().filter_map(|d| match d {
            Def::Var(name, expr) => Some((name.as_str(), expr)),
            Def::Func(..) => None,
        }));
    for (name, (param, body)) in indexed {
        if env.funcs.contains_key(&name) {
            continue;
        }
        let def = match env.old.funcs.get(&name) {
            Some(old) if old.params == [param.clone()] && old.body == body => Rc::clone(old),
            _ => Rc::new(FuncDef {
                params: vec![param],
                body,
            }),
        };
        env.funcs.insert(name, def);
    }
    env.recursive = recursive_functions(&env.funcs);

    // Matrices are worked out first, and every row that mentions one is
    // rewritten without it, or finished here when its value is a matrix.
    let mut finished: HashMap<u64, RowAnalysis> = HashMap::new();
    {
        let mut ok_grids = Vec::new();
        for (row, grid) in rows.iter().zip(&grids) {
            match grid {
                Some(Ok(g)) => ok_grids.push(matrix::Grid {
                    name: g.name.clone(),
                    cells: g.cells.clone(),
                }),
                Some(Err(e)) => {
                    finished.insert(row.id, RowAnalysis::error(row.id, e.clone()));
                }
                None => {}
            }
        }
        let vars: Vec<(String, Expr)> = defs
            .iter()
            .flatten()
            .flatten()
            .filter_map(|d| match d {
                Def::Var(n, e) => Some((n.clone(), e.clone())),
                Def::Func(..) => None,
            })
            .collect();
        let funcs: Vec<(String, Vec<String>, Expr)> = defs
            .iter()
            .flatten()
            .flatten()
            .filter_map(|d| match d {
                Def::Func(n, f) => Some((n.clone(), f.params.clone(), f.body.clone())),
                Def::Var(..) => None,
            })
            .collect();
        let mut layer = matrix::Layer::new(ok_grids, vars, funcs);
        if layer.active() || rows.iter().any(|r| matrix::may_mention(&r.latex)) {
            for (i, row) in rows.iter().enumerate() {
                if let Some(Ok(g)) = &grids[i] {
                    let out = match layer.grid(&g.name, &mut env) {
                        Ok(m) => matrix_row(row, Some(&g.name), m, false, mode),
                        Err(f) => failed_row(row.id, f),
                    };
                    finished.insert(row.id, out);
                    continue;
                }
                if matches!(defs[i], Some(Err(_))) {
                    continue;
                }
                let Some(Ok(statement)) = &parsed[i] else {
                    continue;
                };
                match layer.row(statement, &mut env) {
                    None => {}
                    Some(matrix::Outcome::Rewritten(st)) => {
                        parsed[i] = Some(Ok(st));
                        defs[i] = define(&parsed[i]);
                    }
                    Some(matrix::Outcome::Matrix { matrix, eigen }) => {
                        let name = match &defs[i] {
                            Some(Ok(Def::Var(n, _))) => Some(n.as_str()),
                            _ => None,
                        };
                        finished.insert(row.id, matrix_row(row, name, matrix, eigen, mode));
                    }
                    Some(matrix::Outcome::Failed(f)) => {
                        finished.insert(row.id, failed_row(row.id, f));
                    }
                }
            }
        }
        env.matrices = layer.matrices();
    }

    // Names of actions, including names for other names of actions.
    loop {
        let found: Vec<String> = env
            .vars
            .iter()
            .filter(|(n, e)| !env.actions.contains(*n) && env.is_action(e))
            .map(|(n, _)| n.clone())
            .collect();
        if found.is_empty() {
            break;
        }
        env.actions.extend(found);
    }

    // Regressions define their parameters and residuals for every other
    // row, so they are fitted before any row is worked out.
    let mut fits: HashMap<u64, Result<Fit, String>> = HashMap::new();
    for (row, statement) in rows.iter().zip(&parsed) {
        if let Some(Ok(Statement::Regression(lhs, rhs))) = statement {
            let fit = env.fit(lhs, rhs);
            if let Ok((fit, residuals)) = &fit {
                for (name, v) in &fit.params {
                    env.vars.insert(name.clone(), Expr::Num(*v));
                }
                if let Some(name) = &fit.residuals {
                    let cells = residuals.iter().map(|r| Expr::Num(*r)).collect();
                    env.vars.insert(name.clone(), Expr::List(cells));
                }
            }
            fits.insert(row.id, fit.map(|(fit, _)| fit));
        }
    }
    // Recursive functions lowered while fitting read the old parameters.
    env.recursions.clear();

    let names = env.names();
    if env.old.names != names {
        env.old.rows.clear();
    }
    env.new.names = names;

    // Partial differential equations in time are simulated live; the rows
    // setting their starts and edges say so.
    for (id, done) in pdesim::rows(&mut env, rows) {
        finished.insert(id, done);
    }
    // Other partial differential equations and their conditions: Solve's.
    let mut pde_notes = HashMap::new();
    if rows
        .iter()
        .any(|r| r.latex.contains("partial") || r.latex.contains('_'))
    {
        let latex: Vec<String> = rows.iter().map(|r| r.latex.clone()).collect();
        for (row, note) in rows.iter().zip(crate::symbolic::pde::graph_notes(&latex)) {
            if let Some(note) = note {
                pde_notes.insert(row.id, note);
            }
        }
    }
    // Fractals typed as recurrences, `z_{n+1} = …`, by letter; a row
    // `z_0 = …` says where they start.
    let recurrences: HashSet<String> = {
        parsed
            .iter()
            .filter_map(|p| match p {
                Some(Ok(Statement::Relation(lhs, Relation::Eq, _))) => {
                    fractal::recurrence_lhs(lhs).map(|(letter, _)| letter)
                }
                _ => None,
            })
            .collect()
    };
    let results = rows
        .iter()
        .zip(parsed)
        .zip(defs)
        .zip(tables)
        .zip(shown)
        .map(|((((row, parsed), def), table), shown)| {
            let mut point = None;
            if let Some(done) = finished.remove(&row.id) {
                return done;
            }
            env.draw_for(row.id);
            if let Some(note) = pde_notes.remove(&row.id) {
                return RowAnalysis {
                    kind: RowKind::NotYet,
                    ..RowAnalysis::error(row.id, note)
                };
            }
            if let Some(statement) = statements.remove(&row.id) {
                return match statement {
                    Ok(prop) => env.statement_row(row.id, &prop),
                    Err(e) => RowAnalysis::error(row.id, e),
                };
            }
            if let Some(Ok(Statement::Relation(lhs, Relation::Eq, rhs))) = &parsed {
                if let Some((letter, index)) = fractal::recurrence_lhs(lhs) {
                    if recurrences.contains(&letter) {
                        let start = env.vars.get(&format!("{letter}_0")).cloned();
                        return match mode {
                            Mode::ThreeD => {
                                env.recurrence3_row(row.id, &letter, &index, rhs, start.as_ref())
                            }
                            Mode::Flat => {
                                env.recurrence_row(row.id, &letter, &index, rhs, start.as_ref())
                            }
                        };
                    }
                }
            }
            if let Some(Ok(Def::Var(name, _))) = &def {
                if let Some(letter) = name.strip_suffix("_0") {
                    if recurrences.contains(letter) {
                        return RowAnalysis {
                            kind: RowKind::NotYet,
                            ..RowAnalysis::error(
                                row.id,
                                format!(
                                    "Where {letter} starts in the fractal {letter}_{{n+1}} = …"
                                ),
                            )
                        };
                    }
                }
            }
            let mut out = match (parsed, def) {
                _ if table.is_some() => env.table_row(row.id, &table.expect("checked")),
                _ if base_rows.contains(&row.id) => RowAnalysis::new(row.id, RowKind::NotYet),
                (None, _) => RowAnalysis::new(row.id, RowKind::Empty),
                (Some(Err(e)), _) if e == crate::dots::SYMBOLIC => {
                    // Dots of unknown length, such as an n-fold integral: fine
                    // as written, and Solve works with it.
                    RowAnalysis::new(row.id, RowKind::NotYet)
                }
                (Some(Err(e)), _) => RowAnalysis::error(row.id, e),
                (Some(Ok(_)), Some(Err(e))) => RowAnalysis::error(row.id, e),
                (Some(Ok(_)), Some(Ok(Def::Var(name, _)))) if env.actions.contains(&name) => {
                    let expr = env.vars[&name].clone();
                    env.action_row(row.id, &expr)
                }
                (Some(Ok(Statement::Expr(e))), None) if env.is_action(&e) => {
                    env.action_row(row.id, &e)
                }
                // `T = ttest(L)`: the test's own row, which T.p and the
                // rest read, as in Desmos.
                (Some(Ok(_)), Some(Ok(Def::Var(_, Expr::Shape(ShapeFn::StatRow(r), args)))))
                    if !matches!(
                        r,
                        crate::ast::StatRow::Histogram
                            | crate::ast::StatRow::Dotplot
                            | crate::ast::StatRow::Boxplot
                    ) =>
                {
                    env.stat_row(row, r, &args)
                }
                (Some(Ok(_)), Some(Ok(Def::Var(name, expr)))) => {
                    point = Some(expr.clone());
                    env.variable_row(row.id, &name, &expr)
                }
                (Some(Ok(_)), Some(Ok(Def::Func(name, f)))) => env.function_row(row, &name, &f),
                (Some(Ok(Statement::Regression(_, rhs))), None) => {
                    let fit = fits.remove(&row.id).expect("fitted above");
                    env.regression_row(row.id, &rhs, fit)
                }
                (Some(Ok(statement)), None) => {
                    if let Statement::Expr(e) = &statement {
                        point = Some(e.clone());
                    }
                    env.other_row_cached(row, statement)
                }
            };
            if let Some(Value::Dist(d)) = out.value {
                env.dist_row(row, d, &mut out);
            }
            if out.error.is_none() && out.points.len() == 1 && out.stats.is_none() {
                out.drag = point.as_ref().and_then(|e| env.drag_of(e));
                if out.drag.is_none() {
                    out.moves = point.as_ref().and_then(|e| env.moves_of(e));
                }
            }
            if out.error.is_none() && out.points3.len() == 1 && out.points.is_empty() {
                out.drag3 = point.as_ref().and_then(|e| env.drag3_of(e));
            }
            show_units(&mut out, shown);
            if color_rows.contains_key(&out.id) {
                // Its point (r, g, b) is a color, not something to draw.
                out.colors = std::mem::take(&mut out.points3);
                out.value = None;
                out.drag3 = None;
                return out;
            }
            match mode {
                Mode::ThreeD => into_3d(&mut out),
                Mode::Flat => flat(&mut out),
            }
            out
        })
        .collect::<Vec<_>>();
    env.new.funcs = std::mem::take(&mut env.funcs);
    *cache = std::mem::take(&mut env.new);
    results
}

/// Shows a row's answer in its units, or says why its units don't agree.
fn show_units(row: &mut RowAnalysis, shown: Result<Option<units::Shown>, String>) {
    match shown {
        Err(e) => {
            if row.error.is_none() {
                row.error = Some(e);
            }
            row.value = None;
        }
        Ok(Some(shown)) => {
            let scale = |v: &mut f64| *v /= shown.factor;
            match &mut row.value {
                Some(Value::Number(v)) => scale(v),
                Some(Value::Numbers(vs)) => vs.iter_mut().for_each(scale),
                _ => return,
            }
            row.unit = Some(shown.latex);
        }
        Ok(None) => {}
    }
}

/// In a 3D graph, flat points and parametric curves sit on the xy plane,
/// as in Desmos 3D. What only a flat graph can draw (curves of x, shading,
/// polygons, tables) is dropped and the row says so.
fn into_3d(row: &mut RowAnalysis) {
    if !row.fractals.is_empty()
        && row
            .fractals
            .iter()
            .all(|f| matches!(f, Fractal::Recurrence3(_)))
    {
        return;
    }
    for p in std::mem::take(&mut row.points) {
        row.points3.push([p[0], p[1], 0.0]);
    }
    if !row.parametrics.is_empty() {
        let zero = Program::compile(&Low::Const(0.0)).expect("a constant compiles");
        for p in std::mem::take(&mut row.parametrics) {
            row.curves3.push(Curve3 {
                x: p.x,
                y: p.y,
                z: zero.clone(),
                domain: p.domain,
            });
        }
    }
    for p in std::mem::take(&mut row.polygons) {
        row.polygons3
            .push(p.iter().map(|q| [q[0], q[1], 0.0]).collect());
    }
    if let Some([x, y]) = row.drag.take() {
        if row.points3.len() == 1 {
            row.drag3 = Some([x, y, None]);
        }
    }
    row.moves = None;
    let flat = !(row.curves.is_empty()
        && row.odes.iter().all(|o| matches!(o, Ode::System3 { .. }))
        && row.regions.is_empty()
        && row.fractals.is_empty()
        && row.paths.is_empty()
        && row.cloud.is_empty()
        && row.lyapunov.is_none()
        && row.polygons.is_empty()
        && row.columns.iter().all(|c| c.points.is_empty()));
    if !flat {
        return;
    }
    row.curves.clear();
    row.odes.clear();
    row.ode = None;
    row.seeds.clear();
    row.regions.clear();
    row.fractals.clear();
    row.paths.clear();
    row.cloud.clear();
    row.lyapunov = None;
    row.polygons.clear();
    row.parameter = None;
    for column in &mut row.columns {
        column.points.clear();
    }
    // A function of x defined for other rows to use, as by revolve(f, a,
    // b), only defines it.
    if row.error.is_none() && !matches!(row.kind, RowKind::Function(_)) {
        row.error = Some("3D graphs can't draw this yet".into());
    }
}

/// In a flat graph, 3D points and curves can't be drawn.
fn flat(row: &mut RowAnalysis) {
    if row.points3.is_empty()
        && row.curves3.is_empty()
        && row.param_surfaces.is_empty()
        && row.polygons3.is_empty()
    {
        return;
    }
    row.points3.clear();
    row.drag3 = None;
    row.polygons3.clear();
    row.curves3.clear();
    row.param_surfaces.clear();
    row.parameter = None;
    if row.error.is_none() {
        row.error = Some("Points with three coordinates need a 3D graph".into());
    }
}

/// A matrix row's name and cells, read.
fn read_grid(name: &str, cells: &[Vec<String>]) -> Result<matrix::Grid, String> {
    let name = match parse(name) {
        _ if name.trim().is_empty() => return Err("Name this matrix, like A".into()),
        Ok(Statement::Expr(Expr::Var(n))) if definable(&n) => n,
        _ => return Err("A matrix's name is a letter, like A or M_1".into()),
    };
    let cells = cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|c| {
                    (!c.trim().is_empty()).then(|| match parse(c) {
                        Ok(Statement::Expr(e)) => Ok(e),
                        Ok(_) => Err("Each entry of a matrix is a number".into()),
                        Err(e) => Err(e),
                    })
                })
                .collect()
        })
        .collect();
    Ok(matrix::Grid { name, cells })
}

/// A row whose value is a matrix: a matrix row, `B = A^{-1}`, or
/// `\operatorname{rref}(A)`.
fn matrix_row(
    input: &RowInput,
    name: Option<&str>,
    m: Matrix,
    eigen: bool,
    mode: Mode,
) -> RowAnalysis {
    let kind = match name {
        Some(n) => RowKind::Variable(n.to_owned()),
        None => RowKind::Value,
    };
    let mut row = RowAnalysis::new(input.id, kind);
    let flat = m.rows == 2 && m.cols == 2 && !eigen;
    match input.transform {
        Some(_) if !flat => {}
        Some(_) if mode == Mode::ThreeD => {
            row.error = Some("The transformation view needs a 2D graph".into());
        }
        Some(t) if m.data.iter().all(|v| v.is_finite()) => {
            row.picture = matrix::transformation(&m, t);
        }
        _ => {}
    }
    if eigen && mode == Mode::Flat {
        row.picture = matrix::eigen_picture(&m);
    }
    row.matrix = Some(m);
    row
}

fn failed_row(id: u64, f: matrix::Failure) -> RowAnalysis {
    let mut row = RowAnalysis::error(id, f.message);
    row.missing = slider_names(&f.missing);
    row
}

/// Rewrites trig calls for degree mode: `sin(a)` becomes `sin(a·π/180)`
/// and `arcsin(a)` becomes `arcsin(a)·180/π`.
fn degree_calls(statement: &mut Statement) {
    let fix = |e: &mut Expr| {
        let taken = std::mem::replace(e, Expr::Num(0.0));
        *e = degree_expr(taken);
    };
    match statement {
        Statement::Expr(e) => fix(e),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            if !matches!(a, Expr::Apply(..)) {
                fix(a);
            }
            fix(b);
        }
        Statement::Chain(c) => c.operands.iter_mut().for_each(fix),
    }
}

fn degree_expr(e: Expr) -> Expr {
    use Builtin::*;
    const RADIANS_PER_DEGREE: f64 = std::f64::consts::PI / 180.0;
    units::rewrite(e, &mut |e| match e {
        Expr::Call(f @ (Sin | Cos | Tan | Csc | Sec | Cot), args) => {
            let args = args
                .into_iter()
                .map(|a| {
                    Expr::Mul(
                        Box::new(degree_expr(a)),
                        Box::new(Expr::Num(RADIANS_PER_DEGREE)),
                    )
                })
                .collect();
            Ok(Expr::Call(f, args))
        }
        Expr::Call(f @ (Arcsin | Arccos | Arctan | Arccsc | Arcsec | Arccot), args) => {
            let args = args.into_iter().map(degree_expr).collect();
            Ok(Expr::Mul(
                Box::new(Expr::Call(f, args)),
                Box::new(Expr::Num(1.0 / RADIANS_PER_DEGREE)),
            ))
        }
        e => Err(e),
    })
}

/// Rewrites `Γ(x)`, `ζ(s)`, `J_n(x)` and the other special functions
/// written with letters as calls, unless `defined` (or the parameters of
/// the function this row defines) has the name.
fn special_calls(statement: &mut Statement, defined: &HashSet<String>) {
    let mut params: Vec<String> = Vec::new();
    if let Statement::Relation(Expr::Apply(_, args), Relation::Eq, _) = statement {
        params = args
            .iter()
            .filter_map(|a| match a {
                Expr::Var(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
    }
    let skip = |name: &str| defined.contains(name) || params.iter().any(|p| p == name);
    let fix = |e: &mut Expr| {
        let taken = std::mem::replace(e, Expr::Num(0.0));
        *e = special_expr(taken, &skip);
    };
    match statement {
        Statement::Expr(e) => fix(e),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            // The left of a definition is its name, not a call.
            if !matches!(a, Expr::Apply(..)) {
                fix(a);
            }
            fix(b);
        }
        Statement::Chain(c) => c.operands.iter_mut().for_each(fix),
    }
}

/// div(F) and curl(F) written out as partial derivatives: F a vector
/// field function of (x, y) or (x, y, z), or a point written in place.
/// In the plane, curl is the scalar ∂Q/∂x − ∂P/∂y.
fn vector_ops(e: Expr, params: &HashMap<String, usize>) -> Expr {
    use crate::ast::Coord;
    units::rewrite(e, &mut |e| match e {
        Expr::Apply(op, mut args) if (op == "div" || op == "curl") && args.len() == 1 => {
            let arg = vector_ops(args.pop().unwrap(), params);
            let comps: Vec<Expr> = match &arg {
                Expr::Point(a, b) => vec![(**a).clone(), (**b).clone()],
                Expr::Point3(a, b, c) => vec![(**a).clone(), (**b).clone(), (**c).clone()],
                Expr::Var(f) if matches!(params.get(f), Some(2 | 3)) => {
                    let n = params[f];
                    let vars: Vec<Expr> = ["x", "y", "z"][..n]
                        .iter()
                        .map(|v| Expr::Var((*v).to_owned()))
                        .collect();
                    let call = Expr::Apply(f.clone(), vars);
                    [Coord::X, Coord::Y, Coord::Z][..n]
                        .iter()
                        .map(|c| Expr::Coord(Box::new(call.clone()), *c))
                        .collect()
                }
                _ => return Err(Expr::Apply(op, vec![arg])),
            };
            let d = |v: &str, e: &Expr| Expr::Derivative(v.to_owned(), Box::new(e.clone()));
            let sub = |a: Expr, b: Expr| Expr::bin(Expr::Sub, a, b);
            Ok(match (op.as_str(), comps.len()) {
                ("div", 2) => Expr::bin(Expr::Add, d("x", &comps[0]), d("y", &comps[1])),
                ("div", _) => Expr::bin(
                    Expr::Add,
                    Expr::bin(Expr::Add, d("x", &comps[0]), d("y", &comps[1])),
                    d("z", &comps[2]),
                ),
                ("curl", 2) => sub(d("x", &comps[1]), d("y", &comps[0])),
                _ => Expr::Point3(
                    Box::new(sub(d("y", &comps[2]), d("z", &comps[1]))),
                    Box::new(sub(d("z", &comps[0]), d("x", &comps[2]))),
                    Box::new(sub(d("x", &comps[1]), d("y", &comps[0]))),
                ),
            })
        }
        e => Err(e),
    })
}

fn special_expr(e: Expr, skip: &dyn Fn(&str) -> bool) -> Expr {
    units::rewrite(e, &mut |e| match e {
        // δ_{mn}: the Kronecker delta of two one-character subscripts.
        Expr::Var(name) if !skip(&name) && !skip("delta") => match kronecker_parts(&name) {
            Some((m, n)) => Ok(Expr::Call(Builtin::Kronecker, vec![m, n])),
            None => Err(Expr::Var(name)),
        },
        // δ'(x), δ''(x): derivatives of the delta, and H'(x) = δ(x).
        Expr::Prime(name, order, mut args)
            if args.len() == 1 && (name == "delta" || name == "H") && !skip(&name) =>
        {
            let arg = special_expr(args.pop().unwrap(), skip);
            let order = order as f64 - if name == "H" { 1.0 } else { 0.0 };
            Ok(Expr::Call(Builtin::Dirac, vec![arg, Expr::Num(order)]))
        }
        // u(t − c): the unit step, when nothing else in the graph uses u.
        Expr::Apply(name, mut args) if name == "u" && args.len() == 1 && !skip("u") => {
            Ok(Expr::Call(
                Builtin::Heaviside,
                vec![special_expr(args.pop().unwrap(), skip)],
            ))
        }
        Expr::Apply(name, args) if !skip(&name) => {
            let lower = |args: Vec<Expr>| -> Vec<Expr> {
                args.into_iter().map(|a| special_expr(a, skip)).collect()
            };
            if let Some(b) = crate::builtins::from_letter(&name, args.len()) {
                return Ok(Expr::Call(b, lower(args)));
            }
            // J_{n+1}(x): the order is an expression, the first argument.
            if let Some(letter) = name.strip_suffix('_') {
                if let (Some(b), 2) = (crate::builtins::bessel(letter), args.len()) {
                    return Ok(Expr::Call(b, lower(args)));
                }
            }
            // J_n(x): the subscript is the order, a number or a variable.
            if let Some((letter, sub)) = name.split_once('_').filter(|(_, sub)| !sub.is_empty()) {
                if let (Some(b), 1) = (crate::builtins::bessel(letter), args.len()) {
                    let order = sub
                        .parse::<f64>()
                        .map(Expr::Num)
                        .unwrap_or_else(|_| Expr::Var(sub.to_owned()));
                    let mut all = vec![order];
                    all.extend(lower(args));
                    return Ok(Expr::Call(b, all));
                }
            }
            Err(Expr::Apply(name, args))
        }
        e => Err(e),
    })
}

/// δ_{mn} read as the Kronecker delta's two indices: a subscript of two
/// characters, each a letter or a digit, as in δ_{ij}, δ_{n1} or δ_{12}.
pub(crate) fn kronecker_parts(name: &str) -> Option<(Expr, Expr)> {
    let sub = name.strip_prefix("delta_")?;
    let mut chars = sub.chars();
    let (a, b) = (chars.next()?, chars.next()?);
    if chars.next().is_some() || !a.is_ascii_alphanumeric() || !b.is_ascii_alphanumeric() {
        return None;
    }
    let side = |c: char| match c.to_digit(10) {
        Some(d) => Expr::Num(d as f64),
        None => Expr::Var(c.to_string()),
    };
    Some((side(a), side(b)))
}

/// Whether a statement uses `u` other than as the step u(t − c): as a
/// variable, a function of more than one argument or a derivative.
pub(crate) fn uses_u_otherwise(statement: &Statement) -> bool {
    let mut found = false;
    let mut look = |e: &Expr| {
        e.walk(&mut |e| match e {
            Expr::Var(n) | Expr::Prime(n, ..) if n == "u" => found = true,
            Expr::Apply(n, args) if n == "u" && args.len() != 1 => found = true,
            _ => {}
        })
    };
    // u(0) = 1 is a condition on an unknown u.
    let condition = matches!(
        statement,
        Statement::Relation(Expr::Apply(n, _), ..) | Statement::Regression(Expr::Apply(n, _), _)
            if n == "u"
    );
    match statement {
        Statement::Expr(e) => look(e),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            look(a);
            look(b);
        }
        Statement::Chain(c) => c.operands.iter().for_each(&mut look),
    }
    found || condition
}

/// The functions `body` calls by name.
fn callees(body: &Expr, funcs: &FastMap<String, Rc<FuncDef>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    body.walk(&mut |e| {
        if let Expr::Apply(n, _) | Expr::Prime(n, ..) = e {
            if funcs.contains_key(n) && !out.contains(n) {
                out.push(n.clone());
            }
        }
    });
    out
}

/// Every function reachable from `start`'s calls (not `start` itself,
/// unless it calls itself back).
fn reachable(start: &str, funcs: &FastMap<String, Rc<FuncDef>>) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut todo: Vec<String> = funcs
        .get(start)
        .map(|f| callees(&f.body, funcs))
        .unwrap_or_default();
    while let Some(n) = todo.pop() {
        if seen.insert(n.clone()) {
            if let Some(f) = funcs.get(&n) {
                todo.extend(callees(&f.body, funcs));
            }
        }
    }
    seen
}

/// The functions that call themselves, directly or through others.
fn recursive_functions(funcs: &FastMap<String, Rc<FuncDef>>) -> HashSet<String> {
    funcs
        .keys()
        .filter(|n| reachable(n, funcs).contains(*n))
        .cloned()
        .collect()
}

/// `name` and the functions that call it back: the group lowered together.
fn recursive_group(name: &str, funcs: &FastMap<String, Rc<FuncDef>>) -> Vec<String> {
    let mut group: Vec<String> = reachable(name, funcs)
        .into_iter()
        .filter(|g| g == name || reachable(g, funcs).contains(name))
        .collect();
    if !group.iter().any(|g| g == name) {
        group.push(name.to_owned());
    }
    group.sort();
    group
}

fn def_name(def: &Def) -> &str {
    match def {
        Def::Var(n, _) | Def::Func(n, _) => n,
    }
}

fn definable(name: &str) -> bool {
    // `y'` is a derivative in a differential equation, never a variable.
    !name.contains('\'')
        && !GRAPH_VARIABLES.contains(&name)
        && !CONSTANTS.iter().any(|(c, _)| *c == name)
}

fn definition(statement: &Statement) -> Option<Result<Def, String>> {
    let Statement::Relation(lhs, Relation::Eq, rhs) = statement else {
        return None;
    };
    match lhs {
        Expr::Var(name) if definable(name) => {
            // `a_n = 2a_{n-1}` uses itself through the subscript.
            let recurs =
                crate::subscripts::indexed(name).is_some_and(|(key, _)| rhs.mentions(&key));
            if rhs.mentions(name) || recurs {
                return Some(Err(format!("'{name}' is defined in terms of itself")));
            }
            Some(Ok(Def::Var(name.clone(), rhs.clone())))
        }
        Expr::Var(name) if CONSTANTS.iter().any(|(c, _)| c == name) => Some(Err(format!(
            "'{name}' is a built-in constant and can't be redefined"
        ))),
        // x and y can name functions too, as in `x(t) = 4 sin t`.
        Expr::Apply(name, args) if definable(name) || name == "x" || name == "y" => {
            let mut params = Vec::new();
            for arg in args {
                match arg {
                    Expr::Var(p)
                        if !params.contains(p) && !CONSTANTS.iter().any(|(c, _)| c == p) =>
                    {
                        params.push(p.clone())
                    }
                    // Not a definition: `a(x+1) = 3` is an equation in x.
                    _ => return None,
                }
            }
            Some(Ok(Def::Func(
                name.clone(),
                FuncDef {
                    params,
                    body: rhs.clone(),
                },
            )))
        }
        _ => None,
    }
}

/// What a table column's header says.
enum Header {
    /// No header yet.
    Blank,
    /// A name such as `y_1`, which the column's cells define as a list.
    Defines(String),
    /// `x` or `y`: the cells are plotted but define nothing.
    Plain(String),
    /// A formula of the first column, such as `x_1^2`, filled in by the
    /// engine.
    Formula(Expr),
    Bad(String),
}

struct TableColumn {
    header: Header,
    /// One expression per table row; blank cells are NaN.
    cells: Vec<Expr>,
    cell_errors: Vec<(usize, String)>,
    /// Whether any cell has something typed in it.
    filled: bool,
}

/// A table with its headers and cells parsed.
struct Table {
    columns: Vec<TableColumn>,
    /// Rows up to the last one with anything in it.
    rows: usize,
}

impl Table {
    fn read(columns: &[ColumnInput]) -> Table {
        let blank = |s: &str| s.trim().is_empty();
        let rows = columns
            .iter()
            .filter_map(|c| c.cells.iter().rposition(|cell| !blank(cell)))
            .max()
            .map_or(0, |last| last + 1);
        let columns = columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let header = if blank(&c.header) {
                    Header::Blank
                } else {
                    match parse(&c.header) {
                        Err(e) => Header::Bad(e),
                        Ok(Statement::Expr(Expr::Var(name))) if definable(&name) => {
                            Header::Defines(name)
                        }
                        Ok(Statement::Expr(Expr::Var(name))) if name == "x" || name == "y" => {
                            Header::Plain(name)
                        }
                        Ok(Statement::Expr(Expr::Var(name)))
                            if CONSTANTS.iter().any(|(c, _)| *c == name) =>
                        {
                            Header::Bad(format!(
                                "'{name}' is a built-in constant and can't be redefined"
                            ))
                        }
                        Ok(Statement::Expr(_)) if i == 0 => {
                            Header::Bad("The first column needs a name, like x_1".into())
                        }
                        Ok(Statement::Expr(e)) => Header::Formula(e),
                        Ok(_) => Header::Bad(
                            "A column header is a name like y_1 or a formula like x_1^2".into(),
                        ),
                    }
                };
                let mut cell_errors = Vec::new();
                let cells = (0..rows)
                    .map(|r| {
                        let latex = c.cells.get(r).map_or("", String::as_str);
                        if blank(latex) {
                            return Expr::Num(f64::NAN);
                        }
                        match parse(latex) {
                            Ok(Statement::Expr(e)) => e,
                            Ok(_) => {
                                cell_errors.push((r, "A cell holds a number or expression".into()));
                                Expr::Num(f64::NAN)
                            }
                            Err(e) => {
                                cell_errors.push((r, e));
                                Expr::Num(f64::NAN)
                            }
                        }
                    })
                    .collect();
                TableColumn {
                    header,
                    cells,
                    cell_errors,
                    filled: c.cells.iter().any(|cell| !blank(cell)),
                }
            })
            .collect();
        Table { columns, rows }
    }

    fn defined_names(&self) -> impl Iterator<Item = &str> {
        self.columns.iter().filter_map(|c| match &c.header {
            Header::Defines(name) => Some(name.as_str()),
            _ => None,
        })
    }
}

struct Env {
    vars: FastMap<String, Expr>,
    /// Shared, so inlining a call does not copy the function's body.
    funcs: FastMap<String, Rc<FuncDef>>,
    /// Memoised variable values.
    values: FastMap<String, Result<Value, String>>,
    /// List values as compiled sums read them, made once per analysis.
    fast_lists: FastMap<String, Rc<[Scalar]>>,
    /// The next unused placeholder for a variable being differentiated or
    /// integrated over.
    next_hole: u32,
    /// Variables that name actions, as in `A = a \to a + 1`.
    actions: HashSet<String>,
    /// Variables whose value is a matrix, which actions can set to a new
    /// matrix.
    matrices: HashSet<String>,
    /// Results of function calls with constant arguments, so a function
    /// called thousands of times with the same arguments is worked out once.
    calls: FastMap<CallKey, (Val, Vec<&'static str>, Vec<Read>)>,
    /// The value each variable had when a remembered value read it, shared
    /// by everything remembered in this analysis.
    snapshots: FastMap<String, Rc<Result<Value, String>>>,
    /// Variables already compared with the last analysis's values.
    checked: FastMap<String, bool>,
    /// Values from the last analysis, and this one's, for the next.
    old: Cache,
    new: Cache,
    /// What each value being worked out has read so far, innermost last.
    recording: Vec<Vec<Read>>,
    mode: Mode,
    /// Angles in degrees: θ in polar rows is in degrees.
    degrees: bool,
    /// Functions that call themselves, directly or through others.
    recursive: HashSet<String>,
    /// Recursive functions lowered so far: each one's group, its place in
    /// it, and what lowering the group read.
    recursions: FastMap<String, Lowered>,
    /// The groups of recursive functions whose bodies are being lowered,
    /// innermost last.
    building: Vec<Vec<String>>,
    /// What random draws are told apart by (the row or variable being
    /// worked out), and how many it has made so far.
    salt: std::cell::Cell<u64>,
    draws: std::cell::Cell<u64>,
}

/// A recursive function's group, its place in it, and what lowering the
/// group read.
type Lowered = (Arc<Recursion>, u16, Rc<Vec<Read>>);

/// A value's constants as bits, to key remembered function calls; None
/// when it depends on a graph variable.
fn constant_key(v: &Val, key: &mut Vec<u64>) -> Option<()> {
    let bits = |l: &Low| match l {
        Low::Const(c) => Some(c.to_bits()),
        _ => None,
    };
    key.push(if v.list { v.items.len() as u64 + 1 } else { 0 });
    for item in &v.items {
        match item {
            Item::Num(a) => key.extend([0, bits(a)?]),
            Item::Point(a, b) => key.extend([1, bits(a)?, bits(b)?]),
            Item::Complex(a, b) => key.extend([2, bits(a)?, bits(b)?]),
            Item::Point3(a, b, c) => key.extend([3, bits(a)?, bits(b)?, bits(c)?]),
            Item::Dist(kind, params) => {
                key.extend([4, *kind as u64]);
                for p in params {
                    key.push(bits(p)?);
                }
            }
            Item::Polygon(_) | Item::Polygon3(_) | Item::Geo(_) => return None,
        }
    }
    Some(())
}

/// Collected while resolving names.
#[derive(Default)]
struct Problems {
    missing: Vec<String>,
    errors: Vec<String>,
    /// Graph variables the expression read.
    used: Vec<&'static str>,
}

impl Problems {
    fn missing(&mut self, name: &str) {
        if !self.missing.iter().any(|m| m == name) {
            self.missing.push(name.to_owned());
        }
    }

    fn error(&mut self, message: impl Into<String>) {
        let message = message.into();
        if !self.errors.contains(&message) {
            self.errors.push(message);
        }
    }

    fn uses(&self, name: &str) -> bool {
        self.used.contains(&name)
    }

    fn first_message(&self) -> Option<String> {
        if let Some(e) = self.errors.first() {
            return Some(e.clone());
        }
        match self.missing.as_slice() {
            [] => None,
            [one] => Some(format!("'{one}' is not defined")),
            many => Some(format!(
                "{} are not defined",
                many.iter()
                    .map(|m| format!("'{m}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

/// Graph variables in scope, each with the program argument it reads.
type Free<'a> = &'a [(&'static str, Arg)];

impl crate::logic::Eval for Env {
    fn program(
        &mut self,
        e: &Expr,
        bound: &[String],
    ) -> Result<crate::logic::Program, crate::logic::Failure> {
        const ARGS: [Arg; 3] = [Arg::X, Arg::Y, Arg::Z];
        let bindings: HashMap<String, Val> = bound
            .iter()
            .zip(ARGS)
            .map(|(n, a)| (n.clone(), Val::num(Low::Arg(a))))
            .collect();
        let mut problems = Problems::default();
        let val = self.lower(e, &bindings, NO_FREE, &mut problems);
        if let Some(message) = problems.first_message() {
            return Err(crate::logic::Failure {
                message,
                missing: problems.missing,
            });
        }
        let low = match val.items.as_slice() {
            [Item::Num(l)] if !val.list => l.clone(),
            _ => return Err("Each side of a statement must be a number".into()),
        };
        let program = Program::compile(&low.fold()).map_err(crate::logic::Failure::from)?;
        Ok(Box::new(move |a: &[f64; 3]| {
            program.eval3(a[0], a[1], a[2])
        }))
    }

    fn numbers(&mut self, e: &Expr, bound: &[String]) -> Result<Vec<f64>, crate::logic::Failure> {
        if bound.iter().any(|b| e.mentions(b)) {
            return Err("A list in a statement can't depend on the ∀ or ∃ variable".into());
        }
        let mut problems = Problems::default();
        let val = self.lower(e, &HashMap::new(), NO_FREE, &mut problems);
        if let Some(message) = problems.first_message() {
            return Err(crate::logic::Failure {
                message,
                missing: problems.missing,
            });
        }
        match val.constant() {
            Some(Value::Number(v)) => Ok(vec![v]),
            Some(Value::Numbers(v)) => Ok(v),
            _ => Err("Sets in statements are lists of numbers".into()),
        }
    }
}

impl matrix::Scalars for Env {
    fn value(&mut self, e: &Expr) -> Result<Value, matrix::Failure> {
        let mut problems = Problems::default();
        let val = self.lower(e, &HashMap::new(), NO_FREE, &mut problems);
        if let Some(message) = problems.first_message() {
            return Err(matrix::Failure {
                message,
                missing: problems.missing,
            });
        }
        val.constant()
            .ok_or_else(|| "Matrix entries can't depend on x or y".into())
    }

    fn defines(&self, name: &str) -> bool {
        self.vars.contains_key(name)
    }

    fn define(&mut self, name: &str, e: Option<Expr>) {
        self.values.remove(name);
        self.recursions.clear();
        match e {
            Some(e) => self.vars.insert(name.to_owned(), e),
            None => self.vars.remove(name),
        };
    }

    fn define_func(&mut self, name: &str, params: &[String], body: Expr) {
        self.funcs.insert(
            name.to_owned(),
            Rc::new(FuncDef {
                params: params.to_vec(),
                body,
            }),
        );
        self.recursive = recursive_functions(&self.funcs);
        self.recursions.clear();
    }
}

impl Env {
    /// The mode, every variable, function (by definition) and action, as
    /// [`Cache::names`] keeps them.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.vars.keys().map(|n| format!("v {n}")).collect();
        names.extend(
            self.funcs
                .iter()
                .map(|(n, f)| format!("f {n} {:p}", Rc::as_ptr(f))),
        );
        names.extend(self.actions.iter().map(|n| format!("a {n}")));
        names.sort();
        names.push(format!("{:?}", self.mode));
        names
    }

    /// The slider variables a point's coordinates are, when it is written
    /// as `(a, b)` or `(a, 3)` with `a` and `b` defined as plain numbers.
    /// Whether a point is written with plain numbers, or is a glider
    /// along an object at a plain number, so dragging can rewrite it.
    fn moves_of(&mut self, e: &Expr) -> Option<Move> {
        match e {
            Expr::Point(x, y) if x.as_literal().is_some() && y.as_literal().is_some() => {
                Some(Move::Point)
            }
            Expr::Shape(ShapeFn::Geo(crate::geometry::GeoFn::Glider), args)
                if args.len() == 2 && args[1].as_literal().is_some() =>
            {
                let mut problems = Problems::default();
                let v = self.lower(&args[0], &HashMap::new(), NO_FREE, &mut problems);
                match v.constant() {
                    Some(Value::Geo(g)) if problems.errors.is_empty() => Some(Move::Glider(g)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn drag_of(&self, e: &Expr) -> Option<[Option<String>; 2]> {
        let Expr::Point(x, y) = e else { return None };
        let slider = |c: &Expr| match c {
            Expr::Var(n) if self.vars.get(n).and_then(Expr::as_literal).is_some() => {
                Some(n.clone())
            }
            _ => None,
        };
        let drag = [slider(x), slider(y)];
        (drag[0].is_some() || drag[1].is_some()).then_some(drag)
    }

    /// The slider variables a 3D point `(a, b, c)` drags.
    fn drag3_of(&self, e: &Expr) -> Option<[Option<String>; 3]> {
        let Expr::Point3(x, y, z) = e else {
            return None;
        };
        let slider = |c: &Expr| match c {
            Expr::Var(n) if self.vars.get(n).and_then(Expr::as_literal).is_some() => {
                Some(n.clone())
            }
            _ => None,
        };
        let drag = [slider(x), slider(y), slider(z)];
        drag.iter().any(Option::is_some).then_some(drag)
    }

    /// Whether `e` is an action, by its form or because it names one.
    fn is_action(&self, e: &Expr) -> bool {
        match e {
            Expr::Var(n) => self.actions.contains(n),
            Expr::Piecewise(branches, otherwise) => {
                branches.iter().any(|(_, v)| self.is_action(v))
                    || otherwise.as_ref().is_some_and(|o| self.is_action(o))
            }
            other => other.is_action(),
        }
    }

    fn action_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Action);
        let mut problems = Problems::default();
        match self.run(e, &mut problems, &mut HashSet::new()) {
            Some(updates) if problems.errors.is_empty() && problems.missing.is_empty() => {
                row.updates = updates
            }
            _ => {
                row.error = problems.first_message();
                row.missing = slider_names(&problems.missing);
            }
        }
        row
    }

    /// What running the action `e` would set each variable to, from the
    /// current values. Every new value is worked out before any is set, as
    /// in Desmos, so `a \to b, b \to a` swaps them.
    fn run(
        &mut self,
        e: &Expr,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Option<Vec<(String, NewValue)>> {
        match e {
            // The matrix layer has already worked the new matrix out.
            Expr::Update(name, value) if self.matrices.contains(name) => {
                match matrix::literal(value) {
                    Some(m) => Some(vec![(name.clone(), NewValue::Matrix(m))]),
                    None => {
                        problems.error(format!(
                            "'{name}' is a matrix, so an action sets it to a matrix"
                        ));
                        None
                    }
                }
            }
            Expr::Update(name, value) => {
                if !self.vars.contains_key(name) || self.actions.contains(name) {
                    if self.actions.contains(name) || self.funcs.contains_key(name) {
                        problems.error(format!("'{name}' can't be updated by an action"));
                    } else if definable(name) {
                        problems.missing(name);
                    } else {
                        problems.error(format!("'{name}' can't be updated by an action"));
                    }
                    return None;
                }
                let val = self.lower_with(value, &HashMap::new(), NO_FREE, 0, problems, visiting);
                if !problems.errors.is_empty() || !problems.missing.is_empty() {
                    return None;
                }
                match val.constant() {
                    Some(v) => Some(vec![(name.clone(), NewValue::Value(v))]),
                    None => {
                        problems.error("An action's new value can't depend on x or y");
                        None
                    }
                }
            }
            Expr::Actions(items) => {
                let mut all: Vec<(String, NewValue)> = Vec::new();
                for item in items {
                    for (name, v) in self.run(item, problems, visiting)? {
                        if all.iter().any(|(n, _)| *n == name) {
                            problems.error(format!("'{name}' is updated twice by one action"));
                            return None;
                        }
                        all.push((name, v));
                    }
                }
                Some(all)
            }
            Expr::Var(name) if self.actions.contains(name) => {
                if !visiting.insert(name.clone()) {
                    problems.error(format!("'{name}' is defined in terms of itself"));
                    return None;
                }
                let body = self.vars[name].clone();
                let out = self.run(&body, problems, visiting);
                visiting.remove(name);
                out
            }
            Expr::Piecewise(branches, otherwise) => {
                for (condition, value) in branches {
                    let c =
                        self.condition(condition, &HashMap::new(), NO_FREE, 0, problems, visiting);
                    let holds = match c.constant() {
                        Some(Value::Number(v)) => v != 0.0 && !v.is_nan(),
                        _ => {
                            problems.error("An action's conditions can't depend on x or y");
                            return None;
                        }
                    };
                    if holds {
                        return self.run(value, problems, visiting);
                    }
                }
                match otherwise {
                    Some(o) => self.run(o, problems, visiting),
                    None => Some(Vec::new()),
                }
            }
            _ => {
                problems.error("This isn't an action; an action looks like a \\to a+1");
                None
            }
        }
    }

    /// Draws a row's geometric objects, and shows under it what they
    /// measure: an angle's size and a segment's or vector's length.
    fn geo_row(&self, row: &mut RowAnalysis, value: &Value) {
        let geos = match value {
            Value::Geo(g) => vec![g.clone()],
            Value::Geos(gs) => gs.clone(),
            _ => return,
        };
        let unit = if self.degrees {
            std::f64::consts::PI / 180.0
        } else {
            1.0
        };
        let measure = |g: &crate::geometry::Geo| match g {
            crate::geometry::Geo::Angle { .. } => g.measure().map(|m| m / unit),
            crate::geometry::Geo::Segment(..) | crate::geometry::Geo::Vector(..) => g.length(),
            _ => None,
        };
        let measures: Option<Vec<f64>> = geos.iter().map(measure).collect();
        row.value = match (value, measures) {
            (Value::Geo(_), Some(m)) => Some(Value::Number(m[0])),
            (Value::Geos(_), Some(m)) if !m.is_empty() => Some(Value::Numbers(m)),
            _ => None,
        };
        row.geo = geos;
    }

    fn variable_row(&mut self, id: u64, name: &str, expr: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Variable(name.to_owned()));
        match self.value_of(name, &mut HashSet::new()) {
            Ok(value) => {
                match (&value, expr.as_literal()) {
                    (Value::Number(_), Some(literal)) => row.slider = Some(literal),
                    // A list or point written out in full needs no echo.
                    (_, _) if is_literal(expr) => {}
                    _ => row.value = Some(value.clone()),
                }
                if let Value::Number(n) = value {
                    if !n.is_finite() {
                        row.undefined_as = self.undefined_form(expr);
                    }
                }
                // A point or polygon variable is drawn, as in Desmos.
                row.points = points_of(&value);
                row.points3 = points3_of(&value);
                row.polygons = polygons_of(&value);
                row.polygons3 = polygons3_of(&value);
                if !row.polygons.is_empty() || !row.polygons3.is_empty() {
                    row.value = None;
                }
                self.geo_row(&mut row, &value);
            }
            Err(e) => {
                // `H_n = …` with no n of its own defines H at any
                // subscript, so it is a definition, not a missing n: only
                // its other letters can be missing.
                let indexed = crate::subscripts::indexed(name).and_then(|(key, param)| {
                    let f = self.funcs.get(&key)?;
                    (f.params == [param.clone()]).then(|| (param, Rc::clone(f)))
                });
                if let Some((param, f)) = indexed {
                    let bindings: HashMap<String, Val> =
                        [(param, Val::num(Low::Const(1.0)))].into_iter().collect();
                    let mut problems = Problems::default();
                    self.lower(&f.body, &bindings, PARAM_ONLY, &mut problems);
                    row.missing = slider_names(&problems.missing);
                    row.error = problems.first_message();
                    return row;
                }
                row.error = Some(e);
                row.missing = self.missing_in(expr);
            }
        }
        row
    }

    fn function_row(&mut self, input: &RowInput, name: &str, f: &FuncDef) -> RowAnalysis {
        let id = input.id;
        let mut row = RowAnalysis::new(id, RowKind::Function(name.to_owned()));
        if self.mode == Mode::ThreeD && f.params == ["x", "y", "z"] && f.body.is_point_like() {
            return self.vector_field_3d_row(id, &f.body, Some(RowKind::Function(name.to_owned())));
        }
        // In a 3D graph, f(x, y) = … is also drawn as the surface z = f(x, y).
        let surface = self.mode == Mode::ThreeD && f.params == ["x", "y"];
        if surface {
            let bindings: HashMap<String, Val> = [
                ("x".to_owned(), Val::num(Low::Arg(Arg::X))),
                ("y".to_owned(), Val::num(Low::Arg(Arg::Y))),
            ]
            .into_iter()
            .collect();
            let mut problems = Problems::default();
            let val = self.lower(&f.body, &bindings, PARAM_ONLY, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            if row.error.is_none() && !val.has_points() {
                row.surfaces = compile_all(&val, &mut row.error, |program| Surface { program });
            }
            return row;
        }
        // F(x, y) = (P, Q) is a vector field, and F(x, y, z) = (P, Q, R) one
        // in space.
        if self.mode == Mode::Flat && f.params == ["x", "y"] && f.body.is_point_like() {
            return self.vector_field_row(input, &f.body, Some(RowKind::Function(name.to_owned())));
        }
        let graph_param = f.params.len() == 1 && f.params[0] == "x";
        let mut problems = Problems::default();
        let bindings: HashMap<String, Val> = f
            .params
            .iter()
            .map(|p| {
                (
                    p.clone(),
                    Val::num(if graph_param {
                        Low::Arg(Arg::X)
                    } else {
                        Low::Const(1.0)
                    }),
                )
            })
            .collect();
        // x is free inside a function only when it is the parameter.
        let val = self.lower(&f.body, &bindings, PARAM_ONLY, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && graph_param && !val.has_points() {
            row.curves = curves_of(&val, Axis::X, &mut row.error);
        }
        row
    }

    /// As `other_row`, reusing the last analysis's result when the row and
    /// everything it read are unchanged.
    fn other_row_cached(&mut self, input: &RowInput, statement: Statement) -> RowAnalysis {
        let key = RowKey::of(input);
        let mut visiting = HashSet::new();
        let (out, deps) = match self.old.rows.remove(&input.id) {
            Some(c)
                if c.statement == statement
                    && c.input == key
                    && self.still_valid(&c.deps, &mut visiting) =>
            {
                (c.out, c.deps)
            }
            _ => {
                self.recording.push(Vec::new());
                let out = self.other_row(input, &statement);
                let reads = self.recording.pop().unwrap_or_default();
                (out, self.deps_of(&reads))
            }
        };
        self.new.rows.insert(
            input.id,
            CachedRow {
                statement,
                input: key,
                deps,
                out: out.clone(),
            },
        );
        out
    }

    fn other_row(&mut self, input: &RowInput, statement: &Statement) -> RowAnalysis {
        let id = input.id;
        if let Some(order) = ode_order(statement) {
            if self.mode == Mode::ThreeD && !is_system3_statement(statement) {
                return RowAnalysis::error(
                    id,
                    "In 3D, differential equations are systems in x, y and z, like x'=y, y'=-x, z'=1",
                );
            }
            return self.ode_row(input, statement, order);
        }
        if self.mode == Mode::ThreeD {
            return self.other_row_3d(input, statement);
        }
        match statement {
            Statement::Relation(lhs, Relation::Eq, rhs) => {
                let (lhs_x, lhs_y) = (lhs.mentions("x"), lhs.mentions("y"));
                let (rhs_x, rhs_y) = (rhs.mentions("x"), rhs.mentions("y"));
                let xy = |e: &Expr| e.mentions("x") || e.mentions("y") || e.mentions("r");
                if is_var(lhs, "y") && !rhs_y {
                    self.curve_row(id, rhs, Axis::X)
                } else if is_var(rhs, "y") && !lhs_y {
                    self.curve_row(id, lhs, Axis::X)
                } else if is_var(lhs, "x") && !rhs_x {
                    self.curve_row(id, rhs, Axis::Y)
                } else if is_var(rhs, "x") && !lhs_x {
                    self.curve_row(id, lhs, Axis::Y)
                } else if is_var(lhs, "r") && !xy(rhs) {
                    self.polar_row(input, rhs)
                } else if is_var(rhs, "r") && !xy(lhs) {
                    self.polar_row(input, lhs)
                } else {
                    // Implicit equations, and constant ones such as 1 = 2.
                    self.region_row(id, lhs, rhs, Compare::Eq)
                }
            }
            Statement::Relation(lhs, rel, rhs) => {
                let compare = match rel {
                    Relation::Lt => Compare::Lt,
                    Relation::Le => Compare::Le,
                    Relation::Gt => Compare::Gt,
                    Relation::Ge => Compare::Ge,
                    Relation::Eq => Compare::Eq,
                };
                self.region_row(id, lhs, rhs, compare)
            }
            Statement::Chain(condition) => self.chain_row(id, condition),
            Statement::Regression(..) => unreachable!("regressions have their own rows"),
            Statement::Expr(e) => self.expression_row(input, e),
        }
    }

    /// A differential equation: `y⁽ⁿ⁾ = f(x, y, …)`, an equation in x, y
    /// and its derivatives not solved for the highest, or a system
    /// `(x', y') = (f, g)`. `order` is the highest derivative of y, or 0
    /// for a system.
    fn ode_row(&mut self, input: &RowInput, statement: &Statement, order: usize) -> RowAnalysis {
        let id = input.id;
        let Statement::Relation(lhs, rel, rhs) = statement else {
            return RowAnalysis::error(id, "Write a differential equation like y' = x - y");
        };
        if *rel != Relation::Eq {
            return RowAnalysis::error(id, "Differential equations are written with =");
        }
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let is_system =
            |e: &Expr| matches!(e, Expr::Point(a, b) if is_var(a, "x'") && is_var(b, "y'"));
        if is_system3(lhs) || is_system3(rhs) {
            let f = if is_system3(lhs) { rhs } else { lhs };
            if ode_order(&Statement::Expr(f.clone())).is_some() {
                return RowAnalysis::error(id, "x', y' and z' can't depend on x', y' or z'");
            }
            row.ode = Some(1);
            let val = self.lower(f, &HashMap::new(), SYSTEM3_FREE, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            for item in &val.items {
                if row.error.is_some() {
                    break;
                }
                let Item::Point3(a, b, c) = item else {
                    row.error =
                        Some("A system in x, y and z needs three slopes, like (y, -x, 1)".into());
                    break;
                };
                match (
                    Program::compile(a),
                    Program::compile(b),
                    Program::compile(c),
                ) {
                    (Ok(f), Ok(g), Ok(h)) => row.odes.push(Ode::System3 { f: [f, g, h] }),
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => row.error = Some(e),
                }
            }
            row.ode_names = ["t", "x", "y", "z"].map(String::from).to_vec();
            row.ode_axes = [1, 2];
            if self.mode == Mode::ThreeD {
                row.parameter = Some(self.parameter(input, "t", ODE_TIME));
            }
        } else if is_system(lhs) || is_system(rhs) {
            let f = if is_system(lhs) { rhs } else { lhs };
            if ode_order(&Statement::Expr(f.clone())).is_some() {
                return RowAnalysis::error(id, "x' and y' can't depend on x' or y'");
            }
            row.ode = Some(1);
            let val = self.lower(f, &HashMap::new(), SYSTEM_FREE, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            for item in &val.items {
                if row.error.is_some() {
                    break;
                }
                let Item::Point(a, b) = item else {
                    row.error = Some("A system needs a point of slopes, like (y, -x)".into());
                    break;
                };
                match (Program::compile(a), Program::compile(b)) {
                    (Ok(f), Ok(g)) => row.odes.push(Ode::System { f, g }),
                    (Err(e), _) | (_, Err(e)) => row.error = Some(e),
                }
            }
            row.ode_names = ["t", "x", "y"].map(String::from).to_vec();
            row.ode_axes = [1, 2];
        } else {
            let mentions_x = |e: &Expr| {
                let mut found = false;
                e.visit_names(&mut |n, _| found |= n.starts_with("x'"));
                found
            };
            if mentions_x(lhs) || mentions_x(rhs) {
                return RowAnalysis::error(id, "x' belongs in a system, like (x', y') = (y, -x)");
            }
            let mentions_z = |e: &Expr| {
                let mut found = false;
                e.visit_names(&mut |n, _| found |= n.starts_with("z'"));
                found
            };
            if mentions_z(lhs) || mentions_z(rhs) {
                return RowAnalysis::error(id, "z' belongs in a system, like x'=y, y'=-x, z'=1");
            }
            if order > MAX_ODE_ORDER {
                return RowAnalysis::error(
                    id,
                    format!("Differential equations go up to order {MAX_ODE_ORDER}"),
                );
            }
            row.ode = Some(order);
            let top = format!("y{}", "'".repeat(order));
            let explicit = if is_var(lhs, &top) && !rhs.mentions(&top) {
                Some(rhs)
            } else if is_var(rhs, &top) && !lhs.mentions(&top) {
                Some(lhs)
            } else {
                None
            };
            let (e, free) = match explicit {
                Some(f) => (f.clone(), &ODE_FREE[..order + 1]),
                None => (
                    Expr::bin(Expr::Sub, lhs.clone(), rhs.clone()),
                    &ODE_FREE[..order + 2],
                ),
            };
            let val = self.lower(&e, &HashMap::new(), free, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            if row.error.is_none() && val.has_points() {
                row.error = Some(format!("{top} can't equal a point"));
            }
            if row.error.is_none() {
                row.odes = compile_all(&val, &mut row.error, |f| match explicit {
                    Some(_) => Ode::Explicit { order, f },
                    None => Ode::Implicit { order, f },
                });
            }
            // θ'' = -sin θ is read as y'' = -sin y, in t, and shown as typed.
            let (unknown, var) = match crate::parser::greek_unknown_of(&input.latex) {
                Some((g, var)) => (format!("\\{g}"), var),
                None => ("y".to_owned(), "x".to_owned()),
            };
            row.ode_names = std::iter::once(var)
                .chain((0..order).map(|k| format!("{unknown}{}", "'".repeat(k))))
                .collect();
        }
        row.ode_autonomous = row.odes.iter().all(|o| match o {
            Ode::Explicit { f, .. } | Ode::Implicit { f, .. } => !f.uses_x(),
            Ode::System { f, g } => !(f.uses_z() || g.uses_z()),
            Ode::System3 { f } => !f.iter().any(|p| p.reads_extra(0)),
        });
        let m = row.ode_names.len();
        if let Some([a, b]) = input.axes {
            if a != b && a < m && b < m {
                row.ode_axes = [a, b];
            }
        }
        self.read_seeds(input, &mut row);
        self.read_section(input, &mut row);
        if self.mode == Mode::ThreeD {
            self.trajectories_3d(&mut row);
        }
        row
    }

    /// A differential equation's initial points and derivatives.
    fn read_seeds(&mut self, input: &RowInput, row: &mut RowAnalysis) {
        let latex = input.seeds.as_deref().unwrap_or("").trim();
        if latex.is_empty() {
            row.seeds_fixed = true;
            return;
        }
        let mut missing = Vec::new();
        let mut value_of = |env: &mut Env, latex: &str| -> Result<(Expr, Option<Value>), String> {
            let e = match parse(latex)? {
                Statement::Expr(e) => e,
                _ => return Err(SEEDS_HINT.into()),
            };
            let mut problems = Problems::default();
            let val = env.lower(&e, &HashMap::new(), NO_FREE, &mut problems);
            missing.extend(slider_names(&problems.missing));
            match problems.first_message() {
                Some(m) => Err(m),
                None => Ok((e, val.constant())),
            }
        };
        // In space, a system's starts are points (x, y, z).
        let space = self.mode == Mode::ThreeD && row.ode_names.len() == 4;
        let mut heights: Vec<f64> = Vec::new();
        let (seeds, at) = match value_of(self, latex) {
            Ok((e, Some(Value::Point3(p)))) if space => {
                heights.push(p[2]);
                (e, vec![[p[0], p[1]]])
            }
            Ok((e, Some(Value::Points3(ps)))) if space => {
                heights = ps.iter().map(|p| p[2]).collect();
                (e, ps.iter().map(|p| [p[0], p[1]]).collect())
            }
            Ok(_) if space => {
                row.seeds_error =
                    Some("Starting points in space are written like (1, 1, 1)".into());
                (Expr::List(Vec::new()), Vec::new())
            }
            Ok((e, Some(Value::Point(x, y)))) => (e, vec![[x, y]]),
            Ok((e, Some(Value::Points(ps)))) => (e, ps),
            Ok((e, Some(Value::Numbers(ns)))) if ns.is_empty() => (e, Vec::new()),
            Ok(_) => {
                row.seeds_error = Some(SEEDS_HINT.into());
                (Expr::List(Vec::new()), Vec::new())
            }
            Err(e) => {
                row.seeds_error = Some(e);
                (Expr::List(Vec::new()), Vec::new())
            }
        };
        // Every quantity the points leave off: x₀ or t₀, y'(x₀), y''(x₀), …
        // A number for every point, or a list with one for each.
        let quantities = row.ode_names.len();
        let axes = row.ode_axes;
        let mut others: Vec<Vec<f64>> = Vec::new();
        for k in 0..quantities {
            if axes.contains(&k) {
                others.push(Vec::new());
                continue;
            }
            let latex = if k < 2 {
                input.start[k].trim()
            } else {
                input.derivs.get(k - 2).map_or("", |l| l.trim())
            };
            let values = if latex.is_empty() {
                Ok(vec![0.0])
            } else {
                match value_of(self, latex) {
                    Ok((_, Some(Value::Number(v)))) => Ok(vec![v]),
                    Ok((_, Some(Value::Numbers(vs)))) if !vs.is_empty() => Ok(vs),
                    Ok(_) => Err("Initial values are numbers, or a list of them".into()),
                    Err(e) => Err(e),
                }
            };
            match values {
                Ok(vs) => others.push(vs),
                Err(e) => {
                    row.derivs_error.get_or_insert(e);
                    others.push(vec![f64::NAN]);
                }
            }
        }
        for name in missing {
            if !row.missing.contains(&name) {
                row.missing.push(name);
            }
        }
        let drags: Vec<Option<[Option<String>; 2]>> = match &seeds {
            Expr::List(items) if items.len() == at.len() => {
                items.iter().map(|e| self.drag_of(e)).collect()
            }
            e if at.len() == 1 => vec![self.drag_of(e)],
            _ => vec![None; at.len()],
        };
        row.seeds_fixed = row.seeds_error.is_none() && is_literal(&seeds);
        row.seeds = at
            .into_iter()
            .zip(drags)
            .enumerate()
            .map(|(i, (at, drag))| {
                let state: Vec<f64> = (0..quantities)
                    .map(|k| {
                        if k == axes[0] {
                            at[0]
                        } else if k == axes[1] {
                            at[1]
                        } else {
                            let vs = &others[k];
                            match vs.len() {
                                1 => vs[0],
                                _ => vs.get(i).copied().unwrap_or(f64::NAN),
                            }
                        }
                    })
                    .collect();
                Seed { at, drag, state }
            })
            .collect();
        if space {
            for (seed, z) in row.seeds.iter_mut().zip(heights) {
                seed.state[3] = z;
                seed.drag = None;
            }
        }
    }

    /// A row of a 3D graph that defines nothing: `z = f(x, y)` (either way
    /// round) or a bare expression in x and y is a surface, and anything
    /// without a graph variable is a value or points as in 2D.
    fn other_row_3d(&mut self, input: &RowInput, statement: &Statement) -> RowAnalysis {
        let id = input.id;
        let spherical = |e: &Expr| e.mentions("rho") || e.mentions("phi");
        let spatial = |e: &Expr| ["x", "y", "z", "r", "theta"].iter().any(|v| e.mentions(v));
        match statement {
            Statement::Relation(lhs, Relation::Eq, rhs)
                if is_var(lhs, "z") && !rhs.mentions("z") && !spherical(rhs) =>
            {
                self.surface_row(id, rhs)
            }
            Statement::Relation(lhs, Relation::Eq, rhs)
                if is_var(rhs, "z") && !lhs.mentions("z") && !spherical(lhs) =>
            {
                self.surface_row(id, lhs)
            }
            Statement::Relation(lhs, Relation::Eq, rhs) => self.implicit3_row(id, lhs, rhs),
            Statement::Expr(e)
                if e.is_point3_like()
                    && !e.mentions("t")
                    && ["x", "y", "z"].iter().any(|v| e.mentions(v)) =>
            {
                self.vector_field_3d_row(id, e, None)
            }
            // div F of a field in space: colored on a movable slice plane.
            Statement::Expr(e)
                if e.mentions("z")
                    && !spherical(e)
                    && !e.is_point3_like()
                    && input.latex.contains("operatorname{div}") =>
            {
                self.slice_row(id, e)
            }
            Statement::Expr(e) if e.mentions("z") || spherical(e) => RowAnalysis {
                kind: RowKind::NotYet,
                ..RowAnalysis::error(id, "Try writing this as an equation, such as z = …")
            },
            Statement::Expr(e) if self.uses_uv(e) => self.param_surface_row(id, e),
            Statement::Expr(e) if spatial(e) && !self.is_parametric(e) => self.surface_row(id, e),
            Statement::Expr(e) => self.expression_row(input, e),
            Statement::Relation(lhs, rel, rhs) => {
                let condition = Condition {
                    operands: vec![lhs.clone(), rhs.clone()],
                    relations: vec![*rel],
                };
                self.solid_row(id, &condition)
            }
            Statement::Chain(condition) => self.solid_row(id, condition),
            Statement::Regression(..) => unreachable!("regressions have their own rows"),
        }
    }

    /// Lowers one side of an equation in space: x, y and z, with r and θ
    /// measured around the z axis and ρ and φ from the origin and the z
    /// axis, as in Desmos 3D.
    fn lower_space(&mut self, e: &Expr, problems: &mut Problems) -> Val {
        let x = || Low::Arg(Arg::X);
        let y = || Low::Arg(Arg::Y);
        let z = || Low::Arg(Arg::Z);
        let sq = |a: Low| bin(BinOp::Mul, a.clone(), a);
        let r = Low::Call(Builtin::Sqrt, vec![bin(BinOp::Add, sq(x()), sq(y()))]);
        let rho = Low::Call(
            Builtin::Sqrt,
            vec![bin(BinOp::Add, bin(BinOp::Add, sq(x()), sq(y())), sq(z()))],
        );
        let theta = Low::Call(
            Builtin::Mod,
            vec![
                Low::Call(Builtin::Arctan, vec![y(), x()]),
                Low::Const(std::f64::consts::TAU),
            ],
        );
        let phi = Low::Call(Builtin::Arccos, vec![bin(BinOp::Div, z(), rho.clone())]);
        let bindings: HashMap<String, Val> = [
            ("r".to_owned(), Val::num(r)),
            ("theta".to_owned(), Val::num(theta)),
            ("rho".to_owned(), Val::num(rho)),
            ("phi".to_owned(), Val::num(phi)),
        ]
        .into_iter()
        .collect();
        self.lower(
            e,
            &bindings,
            &[("x", Arg::X), ("y", Arg::Y), ("z", Arg::Z)],
            problems,
        )
    }

    /// An equation in space, drawn where the left side equals the right.
    fn implicit3_row(&mut self, id: u64, lhs: &Expr, rhs: &Expr) -> RowAnalysis {
        let mut problems = Problems::default();
        let left = self.lower_space(lhs, &mut problems);
        let right = self.lower_space(rhs, &mut problems);
        let difference = self.broadcast(&[left, right], &mut problems, |items| {
            match (items[0], items[1]) {
                (Item::Num(a), Item::Num(b)) => {
                    Ok(Item::Num(bin(BinOp::Sub, a.clone(), b.clone())))
                }
                _ => Err("Points can't be compared".into()),
            }
        });
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        let mut constants = Vec::new();
        for item in &difference.items {
            let Item::Num(low) = item else { continue };
            match Program::compile(low) {
                Ok(program) if !program.uses_arg() => constants.push(program.constant()),
                Ok(program) => row.implicits3.push(Implicit3 {
                    program,
                    shade: None,
                }),
                Err(e) => row.error = Some(e),
            }
        }
        if row.implicits3.is_empty() && row.error.is_none() {
            row.kind = RowKind::Value;
            row.verdict = Some(truth_latex(&constants, Compare::Eq));
        }
        row
    }

    /// Whether a bare expression is a 3D point that reads u or v (unless a
    /// row defines them), which makes it a surface.
    fn uses_uv(&mut self, e: &Expr) -> bool {
        if !(e.mentions("u") || e.mentions("v")) {
            return false;
        }
        let mut free = Vec::new();
        for (name, arg) in [("u", Arg::X), ("v", Arg::Y)] {
            if !self.vars.contains_key(name) {
                free.push((name, arg));
            }
        }
        let mut probe = Problems::default();
        let val = self.lower(e, &HashMap::new(), &free, &mut probe);
        val.has_points3() && (probe.uses("u") || probe.uses("v"))
    }

    /// `(f(u, v), g(u, v), h(u, v))`, one surface per point in a list,
    /// over Desmos 3D's 0 ≤ u ≤ 1 and 0 ≤ v ≤ 1.
    fn param_surface_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let mut free = Vec::new();
        for (name, arg) in [("u", Arg::X), ("v", Arg::Y)] {
            if !self.vars.contains_key(name) {
                free.push((name, arg));
            }
        }
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        for item in &val.items {
            let compiled = match item {
                Item::Point3(a, b, c) => (|| {
                    let compile = |l: &Low| Program::compile(l);
                    row.param_surfaces.push(ParamSurface {
                        x: compile(a)?,
                        y: compile(b)?,
                        z: compile(c)?,
                        u: UV_DOMAIN,
                        v: UV_DOMAIN,
                    });
                    Ok(())
                })(),
                _ => Err("A surface needs points with three coordinates".to_string()),
            };
            if let Err(e) = compiled {
                row.error = Some(e);
                row.param_surfaces.clear();
                break;
            }
        }
        row
    }

    /// Whether a bare expression is a point that moves with t.
    fn is_parametric(&mut self, e: &Expr) -> bool {
        let mut probe = Problems::default();
        let val = self.lower(e, &HashMap::new(), &[("t", Arg::X)], &mut probe);
        val.has_points()
    }

    /// `z = f(x, y)`, one surface per list element. r and θ are measured
    /// around the z axis, so `z = r` is a cone.
    fn surface_row(&mut self, id: u64, expr: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower_plane(expr, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && val.has_points() {
            row.error = Some("z can't equal a point".into());
        }
        if row.error.is_none() {
            row.surfaces = compile_all(&val, &mut row.error, |program| Surface { program });
        }
        row
    }

    /// A bare expression: a curve in x, a point or list of points, a
    /// parametric curve in t, or a value.
    fn expression_row(&mut self, input: &RowInput, e: &Expr) -> RowAnalysis {
        let id = input.id;
        if let Expr::Shape(f, args) = e {
            if fractal::draws_row(*f) {
                return self.fractal_row(id, *f, args);
            }
            if tools::draws_row(*f) {
                return self.tool_row(input, *f, args);
            }
            if curvefit::draws_row(*f) {
                return self.curve_fit_row(input, *f, args);
            }
            if chaos::draws_row(*f) {
                return self.chaos_row(id, *f, args);
            }
            if let ShapeFn::StatRow(r) = f {
                return self.stat_row(input, *r, args);
            }
        }
        if self.mode == Mode::Flat && e.mentions("z") && !self.vars.contains_key("z") {
            if let Some(row) = self.complex_row(id, e) {
                return row;
            }
        }
        // First see what the expression is and which graph variables it
        // reads, with t free unless a row defines it.
        let t_free = !self.vars.contains_key("t");
        let mut probe_free = vec![("x", Arg::X), ("y", Arg::Y)];
        if t_free {
            probe_free.push(("t", Arg::X));
        }
        let mut probe = Problems::default();
        let val = self.lower(e, &HashMap::new(), &probe_free, &mut probe);
        if val.has_points() && probe.errors.is_empty() {
            if probe.uses("x") || probe.uses("y") {
                if probe.uses("t") {
                    return RowAnalysis::error(
                        id,
                        "A vector field reads x and y only; for a curve use t alone",
                    );
                }
                return self.vector_field_row(input, e, None);
            }
            if probe.uses("t") {
                return self.parametric_row(input, e);
            }
        }
        // A number at every point of the plane, such as div(F): a heat map.
        if !val.has_points() && probe.errors.is_empty() && probe.uses("y") && probe.uses("x") {
            return self.heat_row(id, e);
        }
        if !val.has_points() && probe.uses("y") && !probe.uses("x") {
            return RowAnalysis::error(id, "Try writing this as x = …");
        }
        if probe.uses("x") || probe.uses("y") {
            return self.curve_row(id, e, Axis::X);
        }
        self.value_row(id, e)
    }

    /// A vector field: `e` is a point (or list of points) in x and y, the
    /// arrow at each point of the plane. Drawn as the autonomous system
    /// x' = P, y' = Q, whose solutions are the flow lines. `bindings` maps
    /// a definition's parameters to x and y.
    fn vector_field_row(
        &mut self,
        input: &RowInput,
        e: &Expr,
        kind: Option<RowKind>,
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, kind.unwrap_or(RowKind::Curve));
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        for item in &val.items {
            if row.error.is_some() {
                break;
            }
            let Item::Point(a, b) = item else {
                row.error = Some("A vector field is a point at each (x, y), like (y, -x)".into());
                break;
            };
            match (Program::compile(a), Program::compile(b)) {
                (Ok(f), Ok(g)) => row.odes.push(Ode::System { f, g }),
                (Err(e), _) | (_, Err(e)) => row.error = Some(e),
            }
        }
        if row.error.is_some() {
            row.odes.clear();
        }
        row.vector_field = true;
        row.ode = Some(1);
        row.ode_names = ["t", "x", "y"].map(String::from).to_vec();
        row.ode_axes = [1, 2];
        row.ode_autonomous = true;
        self.read_seeds(input, &mut row);
        row
    }

    /// A vector field in space, `(P, Q, R)` in x, y and z.
    fn vector_field_3d_row(&mut self, id: u64, e: &Expr, kind: Option<RowKind>) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, kind.unwrap_or(RowKind::Curve));
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y), ("z", Arg::Z)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        for item in &val.items {
            if row.error.is_some() {
                break;
            }
            let Item::Point3(a, b, c) = item else {
                row.error = Some(
                    "A vector field in space is a point at each (x, y, z), like (-y, x, z)".into(),
                );
                break;
            };
            match (
                Program::compile(a),
                Program::compile(b),
                Program::compile(c),
            ) {
                (Ok(p), Ok(q), Ok(r)) => row.fields3.push([p, q, r]),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => row.error = Some(e),
            }
        }
        if row.error.is_some() {
            row.fields3.clear();
        }
        row.vector_field = true;
        row
    }

    /// A number at every point of space, colored on a slice plane.
    fn slice_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y), ("z", Arg::Z)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() {
            row.slices = compile_all(&val, &mut row.error, |p| p);
        }
        row
    }

    /// A number at every point of the plane, colored blue below 0 and red
    /// above it.
    fn heat_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() {
            row.heat = compile_all(&val, &mut row.error, |p| p);
        }
        row
    }

    /// A bare expression in z, such as `z^2 + 1`, colors the plane by its
    /// value at z = x + iy. `None` when z turns out not to be free, as in
    /// `[z^2 for z = [1...3]]`, so the row is read as usual.
    fn complex_row(&mut self, id: u64, e: &Expr) -> Option<RowAnalysis> {
        let z = Val {
            items: vec![Item::Complex(Low::Arg(Arg::X), Low::Arg(Arg::Y))],
            list: false,
        };
        let bindings: HashMap<String, Val> = [("z".to_owned(), z)].into_iter().collect();
        let mut problems = Problems::default();
        let val = self.lower(e, &bindings, &[("x", Arg::X), ("y", Arg::Y)], &mut problems);
        let reads_z = val.items.iter().any(|i| match i {
            Item::Num(l) => l.uses_arg(),
            Item::Complex(a, b) | Item::Point(a, b) => a.uses_arg() || b.uses_arg(),
            _ => false,
        });
        if !reads_z && problems.errors.is_empty() {
            return None;
        }
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && (problems.uses("x") || problems.uses("y")) {
            row.error = Some("A complex plot reads only z; write x + iy as z".into());
        }
        if row.error.is_some() {
            return Some(row);
        }
        for item in &val.items {
            let Some((re, im)) = item.parts() else {
                row.error = Some("A complex plot needs a number, not a point".into());
                row.complex.clear();
                break;
            };
            match (Program::compile(&re), Program::compile(&im)) {
                (Ok(re), Ok(im)) => row.complex.push(ComplexPlot { re, im }),
                (Err(e), _) | (_, Err(e)) => {
                    row.error = Some(e);
                    row.complex.clear();
                    break;
                }
            }
        }
        Some(row)
    }

    fn curve_row(&mut self, id: u64, expr: &Expr, axis: Axis) -> RowAnalysis {
        let free: Free = match axis {
            Axis::X => &[("x", Arg::X)],
            Axis::Y => &[("y", Arg::X)],
        };
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower(expr, &HashMap::new(), free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && val.has_points() {
            row.error = Some(format!(
                "{} can't equal a point",
                if axis == Axis::X { "y" } else { "x" }
            ));
        }
        if row.error.is_none() {
            row.curves = curves_of(&val, axis, &mut row.error);
        }
        row
    }

    /// `(f(t), g(t))`, one curve per point in a list.
    fn parametric_row(&mut self, input: &RowInput, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower(e, &HashMap::new(), &[("t", Arg::X)], &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        let parameter = self.parameter(input, "t", T_DOMAIN);
        if row.error.is_none() {
            for item in &val.items {
                let compile = |l: &Low| Program::compile(l);
                let compiled = match item {
                    Item::Point(a, b) => (|| {
                        let (x, y) = (compile(a)?, compile(b)?);
                        row.parametrics.push(Parametric {
                            x,
                            y,
                            domain: parameter.domain,
                        });
                        Ok(())
                    })(),
                    Item::Point3(a, b, c) => (|| {
                        let (x, y, z) = (compile(a)?, compile(b)?, compile(c)?);
                        row.curves3.push(Curve3 {
                            x,
                            y,
                            z,
                            domain: parameter.domain,
                        });
                        Ok(())
                    })(),
                    _ => Err("A list mixing points and numbers can't be graphed".into()),
                };
                if let Err(e) = compiled {
                    row.error = Some(e);
                    break;
                }
            }
        }
        row.parameter = Some(parameter);
        row
    }

    /// `r = f(θ)`, traced as the parametric curve (f(θ)cos θ, f(θ)sin θ).
    fn polar_row(&mut self, input: &RowInput, rhs: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower(rhs, &HashMap::new(), &[("theta", Arg::X)], &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && val.has_points() {
            row.error = Some("r can't equal a point".into());
        }
        let parameter = if self.degrees {
            self.parameter(input, "theta", THETA_DOMAIN_DEGREES)
        } else {
            self.parameter(input, "theta", THETA_DOMAIN)
        };
        if row.error.is_none() {
            let degrees = self.degrees;
            let theta = || {
                if degrees {
                    bin(
                        BinOp::Mul,
                        Low::Arg(Arg::X),
                        Low::Const(std::f64::consts::PI / 180.0),
                    )
                } else {
                    Low::Arg(Arg::X)
                }
            };
            for item in &val.items {
                let Item::Num(radius) = item else { continue };
                let x = bin(
                    BinOp::Mul,
                    radius.clone(),
                    Low::Call(Builtin::Cos, vec![theta()]),
                );
                let y = bin(
                    BinOp::Mul,
                    radius.clone(),
                    Low::Call(Builtin::Sin, vec![theta()]),
                );
                match (Program::compile(&x), Program::compile(&y)) {
                    (Ok(x), Ok(y)) => row.parametrics.push(Parametric {
                        x,
                        y,
                        domain: parameter.domain,
                    }),
                    (Err(e), _) | (_, Err(e)) => row.error = Some(e),
                }
            }
        }
        row.parameter = Some(parameter);
        row
    }

    /// The domain a parametric or polar row runs over: the person's bounds
    /// when they are numbers, otherwise Desmos's defaults.
    fn parameter(
        &mut self,
        input: &RowInput,
        name: &'static str,
        default: (f64, f64),
    ) -> Parameter {
        let mut parameter = Parameter {
            name,
            domain: default,
            error: None,
        };
        let Some([lo, hi]) = &input.domain else {
            return parameter;
        };
        let mut bound = |latex: &str, fallback: f64| -> Result<f64, String> {
            if latex.trim().is_empty() {
                return Ok(fallback);
            }
            let Statement::Expr(e) = parse(latex)? else {
                return Err("A domain bound must be a number".into());
            };
            let mut problems = Problems::default();
            let val = self.lower(&e, &HashMap::new(), NO_FREE, &mut problems);
            if let Some(message) = problems.first_message() {
                return Err(message);
            }
            match val.constant() {
                Some(Value::Number(v)) if v.is_finite() => Ok(v),
                _ => Err("A domain bound must be a number".into()),
            }
        };
        match (bound(lo, default.0), bound(hi, default.1)) {
            (Ok(a), Ok(b)) => parameter.domain = (a, b),
            (Err(e), _) | (_, Err(e)) => parameter.error = Some(e),
        }
        parameter
    }

    /// An implicit equation or an inequality: both sides are lowered over x
    /// and y (and r and θ, measured from the origin), and what is plotted
    /// is the left minus the right.
    fn region_row(&mut self, id: u64, lhs: &Expr, rhs: &Expr, compare: Compare) -> RowAnalysis {
        let mut problems = Problems::default();
        let left = self.lower_side(lhs, &mut problems);
        let right = self.lower_side(rhs, &mut problems);
        let difference = self.broadcast(&[left, right], &mut problems, |items| {
            match (items[0], items[1]) {
                (Item::Num(a), Item::Num(b)) => {
                    Ok(Item::Num(bin(BinOp::Sub, a.clone(), b.clone())))
                }
                _ => Err("Points can't be compared".into()),
            }
        });
        let mut row = self.region_from(id, difference, compare, problems);
        let polar = |e: &Expr| e.mentions("r") || e.mentions("theta") || e.mentions("\u{3b8}");
        if row.error.as_deref() == Some(EVERYWHERE) && (polar(lhs) || polar(rhs)) {
            row.error = Some(format!(
                "{EVERYWHERE} Here r is the distance from the origin (and \u{3b8} the angle), not a slider: use another letter, like a."
            ));
        }
        row
    }

    /// `a < b < c` is shaded where both comparisons hold, which is where
    /// the larger of `a - b` and `b - c` is negative. The boundary of that
    /// is exactly the boundary of the shaded region.
    fn chain_row(&mut self, id: u64, c: &Condition) -> RowAnalysis {
        self.chains_row(id, std::slice::from_ref(c))
    }

    /// Where every chain in `conditions` holds, as [`Self::chain_row`].
    fn chains_row(&mut self, id: u64, conditions: &[Condition]) -> RowAnalysis {
        let mut problems = Problems::default();
        let mut gaps: Vec<Val> = Vec::new();
        let mut strict = true;
        for c in conditions {
            let Some(ascending) = direction(c) else {
                return RowAnalysis::error(
                    id,
                    "A chain of inequalities must all point the same way",
                );
            };
            strict &= c
                .relations
                .iter()
                .all(|r| matches!(r, Relation::Lt | Relation::Gt));
            let operands: Vec<Val> = c
                .operands
                .iter()
                .map(|e| self.lower_side(e, &mut problems))
                .collect();
            for pair in operands.windows(2) {
                let (lo, hi) = if ascending { (0, 1) } else { (1, 0) };
                gaps.push(self.broadcast(
                    &[pair[lo].clone(), pair[hi].clone()],
                    &mut problems,
                    |items| match (items[0], items[1]) {
                        (Item::Num(a), Item::Num(b)) => {
                            Ok(Item::Num(bin(BinOp::Sub, a.clone(), b.clone())))
                        }
                        _ => Err("Points can't be compared".into()),
                    },
                ));
            }
        }
        let largest = self.broadcast(&gaps, &mut problems, |items| {
            let mut args = Vec::new();
            for item in items {
                match item {
                    Item::Num(l) => args.push(l.clone()),
                    _ => return Err("Points can't be compared".into()),
                }
            }
            // max skips undefined values, but a restriction on any operand
            // must leave the whole chain undefined there, so add 0 times
            // each gap.
            let undefined_where_any_is = args.iter().fold(Low::Const(0.0), |acc, a| {
                bin(BinOp::Add, acc, bin(BinOp::Mul, Low::Const(0.0), a.clone()))
            });
            Ok(Item::Num(shallow(bin(
                BinOp::Add,
                Low::Call(Builtin::Max, args),
                undefined_where_any_is,
            ))))
        });
        let compare = if strict { Compare::Lt } else { Compare::Le };
        self.region_from(id, largest, compare, problems)
    }

    fn region_from(
        &mut self,
        id: u64,
        val: Val,
        compare: Compare,
        problems: Problems,
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        let mut constants = Vec::new();
        for item in &val.items {
            let Item::Num(low) = item else { continue };
            match Program::compile(low) {
                Ok(program) if !program.uses_arg() => constants.push(program.constant()),
                Ok(program) if compare == Compare::Eq && zero_everywhere(&program) => {
                    row.error = Some(EVERYWHERE.into());
                }
                Ok(program) => row.regions.push(Region { program, compare }),
                Err(e) => row.error = Some(e),
            }
        }
        if row.regions.is_empty() && row.error.is_none() {
            // Something like 1 = 2 or 3 < 4: true or false everywhere.
            row.kind = RowKind::Value;
            row.verdict = Some(truth_latex(&constants, compare));
        }
        row
    }

    /// Lowers one side of a relation over the plane: x and y, plus r and θ
    /// measured from the origin.
    /// An inequality or chain in a 3D graph: a see-through solid, or
    /// exact boxes when every comparison bounds x, y or z by constants
    /// (as a 3D Riemann sum does). Restrictions such as
    /// `\{0 \le x \le 1\}` are part of the solid.
    fn solid_row(&mut self, id: u64, condition: &Condition) -> RowAnalysis {
        let mut conditions = Vec::new();
        let main = Condition {
            operands: condition
                .operands
                .iter()
                .map(|e| peel_restrictions(e, &mut conditions))
                .collect(),
            relations: condition.relations.clone(),
        };
        conditions.insert(0, main);
        if let Some(row) = self.box_row(id, &conditions) {
            return row;
        }
        solids(self.chains_row(id, &conditions))
    }

    /// Boxes, when each condition is `a ≤ v ≤ b` (or one side of it) for v
    /// one of x, y and z, each at most once, and a and b don't depend on
    /// where in space. A list among the bounds makes one box per element.
    fn box_row(&mut self, id: u64, conditions: &[Condition]) -> Option<RowAnalysis> {
        const SPATIAL: [&str; 7] = ["x", "y", "z", "r", "theta", "rho", "phi"];
        let mut bounds: [[Option<Val>; 2]; 3] = Default::default();
        let mut problems = Problems::default();
        for c in conditions {
            let ascending = direction(c)?;
            if c.operands.len() > 3 {
                return None;
            }
            let axes: Vec<(usize, usize)> = c
                .operands
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    ["x", "y", "z"]
                        .iter()
                        .position(|v| is_var(e, v))
                        .map(|a| (i, a))
                })
                .collect();
            let &[(at, axis)] = axes.as_slice() else {
                return None;
            };
            if bounds[axis].iter().any(Option::is_some) {
                return None;
            }
            for (i, e) in c.operands.iter().enumerate() {
                if i == at {
                    continue;
                }
                if SPATIAL.iter().any(|v| e.mentions(v)) {
                    return None;
                }
                let below = (i < at) == ascending;
                let side = if below { 0 } else { 1 };
                if bounds[axis][side].is_some() {
                    return None;
                }
                bounds[axis][side] = Some(self.lower_side(e, &mut problems));
            }
        }
        if !problems.errors.is_empty() || !problems.missing.is_empty() {
            return None;
        }
        let vals: Vec<&Val> = bounds.iter().flatten().flatten().collect();
        let n = vals
            .iter()
            .filter(|v| v.list)
            .map(|v| v.items.len())
            .min()
            .unwrap_or(1);
        let constant = |v: &Val, k: usize| match v.item(k) {
            Item::Num(low) => match low.clone().fold() {
                Low::Const(c) => Some(c),
                _ => None,
            },
            _ => None,
        };
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        for k in 0..n {
            let mut b = [[f64::NEG_INFINITY, f64::INFINITY]; 3];
            for (axis, ends) in bounds.iter().enumerate() {
                for (side, end) in ends.iter().enumerate() {
                    if let Some(v) = end {
                        b[axis][side] = constant(v, k)?;
                    }
                }
            }
            if b.iter().all(|[lo, hi]| lo <= hi) {
                row.boxes3.push(b);
            }
        }
        Some(row)
    }

    /// One side of an inequality: in the plane, or in space in a 3D graph.
    fn lower_side(&mut self, e: &Expr, problems: &mut Problems) -> Val {
        if self.mode == Mode::ThreeD {
            self.lower_space(e, problems)
        } else {
            self.lower_plane(e, problems)
        }
    }

    fn lower_plane(&mut self, e: &Expr, problems: &mut Problems) -> Val {
        let x = || Low::Arg(Arg::X);
        let y = || Low::Arg(Arg::Y);
        let r = Low::Call(
            Builtin::Sqrt,
            vec![bin(
                BinOp::Add,
                bin(BinOp::Mul, x(), x()),
                bin(BinOp::Mul, y(), y()),
            )],
        );
        // atan2 gives θ between -π and π; Desmos uses 0 to 2π for one turn.
        let theta = Low::Call(
            Builtin::Mod,
            vec![
                Low::Call(Builtin::Arctan, vec![y(), x()]),
                Low::Const(std::f64::consts::TAU),
            ],
        );
        let theta = if self.degrees {
            bin(BinOp::Mul, theta, Low::Const(180.0 / std::f64::consts::PI))
        } else {
            theta
        };
        let bindings: HashMap<String, Val> = [
            ("r".to_owned(), Val::num(r)),
            ("theta".to_owned(), Val::num(theta)),
        ]
        .into_iter()
        .collect();
        self.lower(e, &bindings, &[("x", Arg::X), ("y", Arg::Y)], problems)
    }

    /// A table: each column after the first is drawn as points against
    /// the first, and columns headed by a name define it as a list.
    fn table_row(&mut self, id: u64, table: &Table) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Table);
        let mut columns: Vec<ColumnAnalysis> = Vec::new();
        let mut values: Vec<Option<Vec<f64>>> = Vec::new();
        for (i, column) in table.columns.iter().enumerate() {
            let mut out = ColumnAnalysis {
                cell_errors: column.cell_errors.clone(),
                ..ColumnAnalysis::default()
            };
            let mut problems = Problems::default();
            let numbers = match &column.header {
                Header::Blank => {
                    if column.filled {
                        out.error = Some("Give this column a header, like y_1".into());
                    }
                    None
                }
                Header::Bad(e) => {
                    out.error = Some(e.clone());
                    None
                }
                Header::Defines(name) => match self.value_of(name, &mut HashSet::new()) {
                    Ok(v) => numbers_of(&v, table.rows, &mut out.error),
                    Err(e) => {
                        out.error = Some(e);
                        out.missing = self.missing_in(&Expr::List(column.cells.clone()));
                        None
                    }
                },
                Header::Plain(_) => {
                    let val = self.lower(
                        &Expr::List(column.cells.clone()),
                        &HashMap::new(),
                        NO_FREE,
                        &mut problems,
                    );
                    self.column_numbers(&val, table.rows, &problems, &mut out)
                }
                Header::Formula(e) => {
                    // The formula reads the first column's name as its list,
                    // even when that name is x.
                    let mut bindings = HashMap::new();
                    if let (Some(first), Some(Some(xs))) = (table.columns.first(), values.first()) {
                        if let Header::Defines(n) | Header::Plain(n) = &first.header {
                            bindings
                                .insert(n.clone(), Val::from_value(&Value::Numbers(xs.clone())));
                        }
                    }
                    let val = self.lower(e, &bindings, NO_FREE, &mut problems);
                    let numbers = self.column_numbers(&val, table.rows, &problems, &mut out);
                    out.computed = numbers.clone();
                    numbers
                }
            };
            if i > 0 {
                if let (Some(Some(xs)), Some(ys)) = (values.first(), &numbers) {
                    out.points = xs
                        .iter()
                        .zip(ys)
                        .map(|(x, y)| [*x, *y])
                        .filter(|p| p[0].is_finite() && p[1].is_finite())
                        .collect();
                }
            }
            for m in &out.missing {
                if !row.missing.contains(m) {
                    row.missing.push(m.clone());
                }
            }
            values.push(numbers);
            columns.push(out);
        }
        row.columns = columns;
        row
    }

    /// A column's numbers from its lowered value, padded with NaN to the
    /// table's length, or None with the reason recorded.
    fn column_numbers(
        &self,
        val: &Val,
        rows: usize,
        problems: &Problems,
        out: &mut ColumnAnalysis,
    ) -> Option<Vec<f64>> {
        out.missing = slider_names(&problems.missing);
        if let Some(e) = problems.first_message() {
            out.error = Some(e);
            return None;
        }
        match val.constant() {
            Some(v) => numbers_of(&v, rows, &mut out.error),
            None => {
                out.error = Some("Variables can't depend on x or y".into());
                None
            }
        }
    }

    /// A statement: true or false, checked numerically over infinite sets.
    fn statement_row(&mut self, id: u64, prop: &crate::logic::Prop) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Value);
        match crate::logic::check(prop, self) {
            Ok(v) => row.verdict = Some(v.latex),
            Err(f) => {
                row.missing = slider_names(&f.missing);
                row.error = Some(f.message);
            }
        }
        row
    }

    fn value_row(&mut self, id: u64, expr: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Value);
        let mut problems = Problems::default();
        let val = self.lower(expr, &HashMap::new(), NO_FREE, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() {
            row.value = val.constant();
            if let Some(Value::Number(n)) = row.value {
                if !n.is_finite() {
                    row.undefined_as = self.undefined_form(expr);
                }
            }
            if let Some(v) = &row.value {
                row.points = points_of(v);
                row.points3 = points3_of(v);
                row.polygons = polygons_of(v);
                row.polygons3 = polygons3_of(v);
                let v = v.clone();
                self.geo_row(&mut row, &v);
                if !row.geo.is_empty() {
                    row.kind = RowKind::Curve;
                }
                if !row.points.is_empty()
                    || !row.points3.is_empty()
                    || !row.polygons.is_empty()
                    || !row.polygons3.is_empty()
                    || matches!(v, Value::Point(..) | Value::Point3(_))
                {
                    // Points are shown on the graph, not echoed under the row.
                    row.kind = RowKind::Curve;
                    row.value = None;
                }
            }
        }
        row
    }

    fn missing_in(&mut self, expr: &Expr) -> Vec<String> {
        let mut problems = Problems::default();
        self.lower(expr, &HashMap::new(), NO_FREE, &mut problems);
        slider_names(&problems.missing)
    }

    /// The value of a variable, evaluated once and remembered.
    fn value_of(&mut self, name: &str, visiting: &mut HashSet<String>) -> Result<Value, String> {
        self.value_of_ref(name, visiting)?;
        self.values[name].clone()
    }

    /// Makes sure the variable's value is worked out and remembered.
    fn value_of_ref(&mut self, name: &str, visiting: &mut HashSet<String>) -> Result<(), String> {
        if let Some(v) = self.values.get(name) {
            return v.as_ref().map(|_| ()).map_err(Clone::clone);
        }
        if self.actions.contains(name) {
            return Err(format!("'{name}' is an action; it can only be run"));
        }
        if !visiting.insert(name.to_owned()) {
            return Err(format!("'{name}' is defined in terms of itself"));
        }
        let expr = self
            .vars
            .get(name)
            .cloned()
            .expect("caller checked the variable exists");
        // Reuse the last analysis's value if the definition and everything
        // it read are unchanged.
        let reused = match self.old.vars.remove(name) {
            Some(c) if c.expr == expr && self.still_valid(&c.deps, visiting) => Some(c),
            _ => None,
        };
        let (result, deps) = match reused {
            Some(c) => (c.value, c.deps),
            None => {
                self.recording.push(Vec::new());
                let mut problems = Problems::default();
                let salt = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
                });
                let draws = self.draw_for(salt);
                let val =
                    self.lower_with(&expr, &HashMap::new(), NO_FREE, 0, &mut problems, visiting);
                self.restore_draws(draws);
                let reads = self.recording.pop().unwrap_or_default();
                let deps = self.deps_of(&reads);
                let result = match (problems.first_message(), val.constant()) {
                    (Some(e), _) => Err(e),
                    (None, Some(v)) => Ok(v),
                    (None, None) => Err("Variables can't depend on x or y".into()),
                };
                (result, deps)
            }
        };
        visiting.remove(name);
        self.new.vars.insert(
            name.to_owned(),
            Cached {
                expr,
                deps,
                value: result.clone(),
            },
        );
        let out = result.as_ref().map(|_| ()).map_err(Clone::clone);
        self.values.insert(name.to_owned(), result);
        out
    }

    /// The reads of a value just worked out, with the values they saw, to
    /// remember it by.
    fn deps_of(&mut self, reads: &[Read]) -> Vec<Dep> {
        reads
            .iter()
            .map(|r| match r {
                Read::Var(n) => {
                    if !self.snapshots.contains_key(n) {
                        let v = self.values.get(n).cloned();
                        let v = Rc::new(v.unwrap_or_else(|| Err(String::new())));
                        self.snapshots.insert(n.clone(), v);
                    }
                    Dep::Var(n.clone(), Rc::clone(&self.snapshots[n]))
                }
                Read::Func(n, f) => Dep::Func(n.clone(), Rc::clone(f)),
                Read::Missing(n) => Dep::Missing(n.clone()),
            })
            .collect()
    }

    /// Whether everything a remembered value read is as it was.
    fn still_valid(&mut self, deps: &[Dep], visiting: &mut HashSet<String>) -> bool {
        deps.iter().all(|d| match d {
            Dep::Var(n, v) => {
                // Everything remembered saw the same value of each variable
                // (the last analysis's), so each is compared only once.
                if let Some(&same) = self.checked.get(n) {
                    return same;
                }
                if !self.vars.contains_key(n) {
                    return false;
                }
                match self.value_of_ref(n, visiting) {
                    Ok(()) => {
                        let same = same_value(&self.values[n], v);
                        self.checked.insert(n.clone(), same);
                        same
                    }
                    Err(e) => matches!(&**v, Err(old) if *old == e),
                }
            }
            Dep::Func(n, f) => self
                .funcs
                .get(n)
                .is_some_and(|g| Rc::ptr_eq(g, f) || g == f),
            Dep::Missing(n) => !self.vars.contains_key(n) && !self.funcs.contains_key(n),
        })
    }

    /// Notes that the value being worked out read `dep`.
    fn record(&mut self, read: Read) {
        if let Some(frame) = self.recording.last_mut() {
            if !frame.contains(&read) {
                frame.push(read);
            }
        }
    }

    /// Notes that the value being worked out read all of `reads`.
    fn record_all(&mut self, reads: &[Read]) {
        record_into(&mut self.recording, reads);
    }

    /// Works out `e` straight to a number when everything it uses is a
    /// plain constant number: sums and function calls over numbers, the
    /// common case in heavy graphs such as Fourier drawings. None means some
    /// part needs the general path (a list, a point, x or y, an error), which
    /// then lowers `e` as usual and gives the same result, only slower.
    /// `scope` holds the names bound here, None for any that is not a
    /// constant number.
    fn quick(
        &mut self,
        e: &Expr,
        scope: &[(&str, Option<Scalar>)],
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<Scalar> {
        macro_rules! go {
            ($e:expr) => {
                self.quick($e, scope, free, depth, visiting)?
            };
        }
        let real = |(a, b): Scalar| (b == 0.0).then_some(a);
        Some(match e {
            Expr::Num(v) => (*v, 0.0),
            Expr::Var(name) => {
                if let Some((_, v)) = scope.iter().rev().find(|(n, _)| n == name) {
                    return *v;
                }
                if free.iter().any(|(n, _)| n == name) {
                    return None;
                }
                if let Some((_, v)) = CONSTANTS.iter().find(|(c, _)| c == name) {
                    return Some((*v, 0.0));
                }
                if !self.values.contains_key(name) && self.vars.contains_key(name) {
                    self.value_of_ref(name, visiting).ok()?;
                }
                if let Some(v) = self.values.get(name) {
                    let v = match v.as_ref().ok()? {
                        Value::Number(n) => (*n, 0.0),
                        Value::Complex(a, b) => (*a, *b),
                        _ => return None,
                    };
                    self.note_var(name);
                    return Some(v);
                }
                if name == "i" && !self.vars.contains_key(name) && !self.funcs.contains_key(name) {
                    self.note_missing(name);
                    return Some((0.0, 1.0));
                }
                return None;
            }
            Expr::Neg(a) => match go!(a) {
                (a, 0.0) => (-a, 0.0),
                (a, b) => (-a, -b),
            },
            Expr::Add(a, b) => scalar_op(BinOp::Add, go!(a), go!(b))?,
            Expr::Sub(a, b) => scalar_op(BinOp::Sub, go!(a), go!(b))?,
            Expr::Mul(a, b) => scalar_op(BinOp::Mul, go!(a), go!(b))?,
            Expr::Div(a, b) => scalar_op(BinOp::Div, go!(a), go!(b))?,
            Expr::Pow(a, b) => scalar_op(BinOp::Pow, go!(a), go!(b))?,
            Expr::Factorial(a) => {
                let a = real(go!(a))?;
                scalar_item(&Item::Num(call1(Builtin::Factorial, Low::Const(a))))?
            }
            Expr::Call(f, args) => {
                if *f == Builtin::Length {
                    return None;
                }
                let mut parts = Vec::with_capacity(args.len());
                for a in args {
                    parts.push(go!(a));
                }
                scalar_call(*f, &parts)?
            }
            Expr::Index(base, index) => {
                let Expr::Var(name) = &**base else {
                    return None;
                };
                let global = !scope.iter().any(|(n, _)| n == name)
                    && !free.iter().any(|(n, _)| n == name)
                    && self.vars.contains_key(name);
                if !global {
                    return None;
                }
                let n = real(go!(index))?.round();
                self.value_of_ref(name, visiting).ok()?;
                self.note_var(name);
                let value = self.values.get(name)?.as_ref().ok()?;
                let len = match value {
                    Value::Numbers(v) => v.len(),
                    Value::Complexes(v) => v.len(),
                    _ => return None,
                };
                if n < 1.0 || n as usize > len {
                    return Some((f64::NAN, 0.0));
                }
                let k = n as usize - 1;
                match value {
                    Value::Numbers(v) => (v[k], 0.0),
                    Value::Complexes(v) => {
                        scalar_item(&Item::complex(Low::Const(v[k][0]), Low::Const(v[k][1])))?
                    }
                    _ => return None,
                }
            }
            Expr::Shape(
                f @ (ShapeFn::Real | ShapeFn::Imag | ShapeFn::Conj | ShapeFn::Arg),
                args,
            ) => {
                let [a] = &args[..] else {
                    return None;
                };
                let (a, b) = go!(a);
                match f {
                    ShapeFn::Real => (a, 0.0),
                    ShapeFn::Imag => (b, 0.0),
                    ShapeFn::Conj if b == 0.0 => (a, 0.0),
                    ShapeFn::Conj => (a, -b),
                    _ => scalar_item(&Item::Num(shallow(Low::Call(
                        Builtin::Arctan,
                        vec![Low::Const(b), Low::Const(a)],
                    ))))?,
                }
            }
            Expr::Apply(name, args) => {
                if scope.iter().any(|(n, _)| n == name)
                    || depth >= MAX_INLINE_DEPTH
                    || self.recursive.contains(name)
                {
                    return None;
                }
                let f = Rc::clone(self.funcs.get(name)?);
                if f.params.len() != args.len() {
                    return None;
                }
                self.note_func(name, &f);
                let mut inner = Vec::with_capacity(args.len());
                // The key Env::lower_with gives these arguments, so results
                // are shared with it.
                let mut key = Vec::with_capacity(3 * args.len());
                for (p, a) in f.params.iter().zip(args) {
                    let (re, im) = go!(a);
                    key.push(0);
                    if im == 0.0 {
                        key.extend([0, re.to_bits()]);
                    } else {
                        key.extend([2, re.to_bits(), im.to_bits()]);
                    }
                    inner.push((p.as_str(), Some((re, im))));
                }
                let key = (name.clone(), key);
                if let Some((v, used)) = self.remembered_call([Some(&key), None], free, visiting) {
                    if !used.is_empty() {
                        return None;
                    }
                    return scalar_of(&v);
                }
                // Inside the body only its parameters are in scope.
                self.recording.push(Vec::new());
                self.note_func(name, &f);
                let result = self.quick(&f.body, &inner, free, depth + 1, visiting);
                let reads = self.recording.pop().unwrap_or_default();
                self.record_all(&reads);
                let (re, im) = result?;
                let v = Val {
                    items: vec![Item::complex(Low::Const(re), Low::Const(im))],
                    list: false,
                };
                self.remember_call(key, v, Vec::new(), reads);
                (re, im)
            }
            Expr::Repeat(kind, var, lo, hi, body) => {
                let (lo_v, hi_v) = (real(go!(lo))?, real(go!(hi))?);
                if lo_v.is_infinite() || hi_v.is_infinite() {
                    let v = self.infinite_repeat(
                        *kind, var, lo_v, hi_v, body, scope, free, depth, visiting,
                    )?;
                    crate::series::record(v);
                    return Some((v.number(), 0.0));
                }
                let bound = |v: f64| Some(v).filter(|n| n.is_finite()).map(f64::round);
                let a = bound(lo_v)?;
                let b = bound(hi_v)?;
                let (op, empty) = match kind {
                    Repeat::Sum => (BinOp::Add, 0.0),
                    Repeat::Product => (BinOp::Mul, 1.0),
                };
                if b < a {
                    return Some((empty, 0.0));
                }
                if b - a >= MAX_TERMS as f64 {
                    return None;
                }
                // A long sum is compiled once rather than read for every term.
                if b - a >= FAST_SUM_TERMS {
                    if let Some(v) =
                        self.fast_repeat(*kind, var, a, b, body, scope, free, depth, visiting)
                    {
                        return Some(v);
                    }
                }
                let mut inner = scope.to_vec();
                inner.push((var.as_str(), None));
                let last = inner.len() - 1;
                let mut total: Option<Scalar> = None;
                let mut k = a;
                while k <= b {
                    inner[last].1 = Some((k, 0.0));
                    let term = self.quick(body, &inner, free, depth, visiting)?;
                    total = Some(match total {
                        None => term,
                        Some(acc) => scalar_op(op, acc, term)?,
                    });
                    k += 1.0;
                }
                total.unwrap_or((empty, 0.0))
            }
            _ => return None,
        })
    }

    /// `\sum_{var=a}^{\infty} body` (or a product, or from -∞), worked out
    /// numerically with a check that it converges. Through a compiled
    /// program when the body allows, so a million terms take moments;
    /// term by term otherwise, with fewer terms. None when a term isn't a
    /// real number.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn infinite_repeat(
        &mut self,
        kind: Repeat,
        var: &str,
        lo: f64,
        hi: f64,
        body: &Expr,
        scope: &[(&str, Option<Scalar>)],
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<crate::series::Outcome> {
        // `n(n+1)` multiplies when n is the sum's own variable.
        let bound: Vec<&str> = scope.iter().map(|(n, _)| *n).chain([var]).collect();
        let body = &products(body, &|n| bound.contains(&n) || !self.funcs.contains_key(n));
        let mut names: Vec<(String, Bind)> = scope
            .iter()
            .map(|(n, v)| (n.to_string(), Bind::Value(*v)))
            .collect();
        names.push((var.to_owned(), Bind::Slot(0)));
        let mut c = FastCompile {
            prog: fastsum::Program {
                slots: 1,
                ..Default::default()
            },
            lists: Vec::new(),
            free,
        };
        let mut ops = Vec::new();
        let compiled = self
            .compile_fast(body, &names, &mut ops, &mut c, depth, visiting)
            .is_some();
        let run = |term: &mut dyn FnMut(f64) -> Option<f64>, budget: usize| match kind {
            Repeat::Sum => crate::series::sum(term, lo, hi, budget),
            Repeat::Product => crate::series::product(term, lo, hi, budget),
        };
        let real = |(a, b): Scalar| (b == 0.0 || !a.is_finite()).then_some(a);
        if compiled {
            c.prog.ops = ops;
            let mut slots = vec![(f64::NAN, 0.0); c.prog.slots.max(1)];
            let mut stack = Vec::with_capacity(32);
            let prog = &c.prog;
            let mut term = |k: f64| {
                slots[0] = (k, 0.0);
                prog.run(&prog.ops, &mut slots, &mut stack).and_then(real)
            };
            return run(&mut term, crate::series::MAX_TERMS);
        }
        let mut inner = scope.to_vec();
        inner.push((var, None));
        let last = inner.len() - 1;
        let mut term = |k: f64| {
            inner[last].1 = Some((k, 0.0));
            self.quick(body, &inner, free, depth, visiting)
                .and_then(real)
        };
        run(&mut term, 1 << 14)
    }

    /// `\sum_{var=a}^{b} body` (or a product) through a compiled program,
    /// with what it reads recorded as `quick` would. None when the body
    /// holds something the program cannot do, or a term fails; the caller
    /// then works the sum out term by term.
    #[allow(clippy::too_many_arguments)]
    fn fast_repeat(
        &mut self,
        kind: Repeat,
        var: &str,
        a: f64,
        b: f64,
        body: &Expr,
        scope: &[(&str, Option<Scalar>)],
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<Scalar> {
        let mut names: Vec<(String, Bind)> = scope
            .iter()
            .map(|(n, v)| (n.to_string(), Bind::Value(*v)))
            .collect();
        names.push((var.to_owned(), Bind::Slot(0)));
        let mut c = FastCompile {
            prog: fastsum::Program {
                slots: 1,
                ..Default::default()
            },
            lists: Vec::new(),
            free,
        };
        let mut ops = Vec::new();
        self.compile_fast(body, &names, &mut ops, &mut c, depth, visiting)?;
        c.prog.ops = ops;
        c.prog.repeat(kind == Repeat::Product, 0, a, b)
    }

    /// Arithmetic on long lists of numbers, such as `(n/500 cos(an), ...)`
    /// for `n` in `[1...5000]`, worked out element by element by a compiled
    /// program rather than as one symbolic item per element. Gives the same
    /// numbers as the general path; None when the shortcut does not apply
    /// (no long list, points or complex numbers in play, or anything the
    /// compiler cannot express), and the general path takes over.
    fn fast_broadcast(
        &mut self,
        e: &Expr,
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<Val> {
        let parts: Vec<&Expr> = match e {
            Expr::Point(a, b) => vec![a, b],
            Expr::Neg(_)
            | Expr::Add(..)
            | Expr::Sub(..)
            | Expr::Mul(..)
            | Expr::Div(..)
            | Expr::Pow(..)
            | Expr::Call(..)
            | Expr::Apply(..) => vec![e],
            _ => return None,
        };
        // Functions of whole lists, such as total(n), would see one element.
        if self.reads_whole_lists(e, 0) {
            return None;
        }
        let mut names: Vec<String> = Vec::new();
        e.visit_names(&mut |n, applied| {
            if !applied && !names.iter().any(|m| m == n) {
                names.push(n.to_owned());
            }
        });
        // `i` brings in complex numbers, whose items the general path keeps.
        if names.iter().any(|n| n == "i" && !self.vars.contains_key(n)) {
            return None;
        }
        let mut binds: Vec<(String, Bind)> = Vec::new();
        let mut columns: Vec<Rc<[Scalar]>> = Vec::new();
        for name in names {
            if free.iter().any(|(n, _)| *n == name) {
                return None;
            }
            if !self.vars.contains_key(&name) {
                continue;
            }
            self.value_of_ref(&name, visiting).ok()?;
            let Value::Numbers(v) = self.values.get(&name)?.as_ref().ok()? else {
                continue;
            };
            let column: Rc<[Scalar]> = match self.fast_lists.get(&name) {
                Some(list) => Rc::clone(list),
                None => {
                    let list: Rc<[Scalar]> = v.iter().map(|x| (*x, 0.0)).collect();
                    self.fast_lists.insert(name.clone(), Rc::clone(&list));
                    list
                }
            };
            binds.push((name, Bind::Slot(u16::try_from(columns.len()).ok()?)));
            columns.push(column);
        }
        let len = columns.iter().map(|c| c.len()).min()?;
        if len < FAST_BROADCAST_LEN {
            return None;
        }
        let mut c = FastCompile {
            prog: fastsum::Program {
                slots: columns.len(),
                ..Default::default()
            },
            lists: Vec::new(),
            free,
        };
        let mut programs = Vec::new();
        for part in &parts {
            let mut ops = Vec::new();
            self.compile_fast(part, &binds, &mut ops, &mut c, depth, visiting)?;
            programs.push(ops);
        }
        for (name, _) in &binds {
            self.note_var(name);
        }
        let values = c.prog.broadcast(&programs, &columns, len)?;
        let real = |v: &Scalar| (v.1 == 0.0).then_some(Low::Const(v.0));
        let items = match &values[..] {
            [xs, ys] => xs
                .iter()
                .zip(ys)
                .map(|(x, y)| Some(Item::Point(real(x)?, real(y)?)))
                .collect::<Option<Vec<_>>>()?,
            [vs] => vs
                .iter()
                .map(|v| real(v).map(Item::Num))
                .collect::<Option<Vec<_>>>()?,
            _ => return None,
        };
        Some(Val::list(items))
    }

    /// Whether `e`, or a function it calls, uses a function of whole lists.
    fn reads_whole_lists(&self, e: &Expr, depth: usize) -> bool {
        if depth > MAX_INLINE_DEPTH {
            return true;
        }
        let mut found = false;
        let mut visit = |e: &Expr| match e {
            Expr::Call(f, _) => found |= f.reads_whole_list(),
            Expr::Apply(name, _) | Expr::Prime(name, ..) => {
                // A recursive function's calls are worked out one at a time.
                found |= !self.recursive.contains(name)
                    && self
                        .funcs
                        .get(name)
                        .is_some_and(|f| self.reads_whole_lists(&f.body, depth + 1))
            }
            _ => {}
        };
        e.walk(&mut visit);
        found
    }

    /// Appends ops for `e` to `ops`, returning which locals it reads as a
    /// bit mask (bit 63 standing for every local past 62).
    fn compile_fast(
        &mut self,
        e: &Expr,
        names: &[(String, Bind)],
        ops: &mut Vec<fastsum::Op>,
        c: &mut FastCompile,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<u64> {
        use fastsum::Op;
        if ops.len() + c.prog.len() > fastsum::MAX_OPS {
            return None;
        }
        let bit = |s: u16| 1u64 << (s as u32).min(63);
        macro_rules! go {
            ($e:expr) => {
                self.compile_fast($e, names, ops, c, depth, visiting)?
            };
        }
        Some(match e {
            Expr::Num(v) => {
                ops.push(Op::Const((*v, 0.0)));
                0
            }
            Expr::Var(name) => {
                if let Some((_, bind)) = names.iter().rev().find(|(n, _)| n == name) {
                    return match bind {
                        Bind::Slot(s) => {
                            ops.push(Op::Slot(*s));
                            Some(bit(*s))
                        }
                        Bind::Value(v) => {
                            ops.push(Op::Const((*v)?));
                            Some(0)
                        }
                    };
                }
                let v = self.quick(e, &[], c.free, depth, visiting)?;
                ops.push(Op::Const(v));
                0
            }
            Expr::Neg(a) => {
                let m = go!(a);
                ops.push(Op::Neg);
                m
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b) => {
                let m = go!(a) | go!(b);
                ops.push(Op::Bin(match e {
                    Expr::Add(..) => BinOp::Add,
                    Expr::Sub(..) => BinOp::Sub,
                    Expr::Mul(..) => BinOp::Mul,
                    Expr::Div(..) => BinOp::Div,
                    _ => BinOp::Pow,
                }));
                m
            }
            Expr::Call(f, args) => {
                if *f == Builtin::Length || args.is_empty() || args.len() > 255 {
                    return None;
                }
                let mut m = 0;
                for a in args {
                    m |= go!(a);
                }
                ops.push(Op::Call(*f, args.len() as u8));
                m
            }
            Expr::Shape(
                f @ (ShapeFn::Real | ShapeFn::Imag | ShapeFn::Conj | ShapeFn::Arg),
                args,
            ) => {
                let [a] = &args[..] else {
                    return None;
                };
                let m = go!(a);
                ops.push(match f {
                    ShapeFn::Real => Op::Real,
                    ShapeFn::Imag => Op::Imag,
                    ShapeFn::Conj => Op::Conj,
                    _ => Op::Arg,
                });
                m
            }
            Expr::Index(base, index) => {
                let Expr::Var(name) = &**base else {
                    return None;
                };
                let global = !names.iter().any(|(n, _)| n == name)
                    && !c.free.iter().any(|(n, _)| n == name)
                    && self.vars.contains_key(name);
                if !global {
                    return None;
                }
                let m = go!(index);
                let id = match c.lists.iter().position(|n| n == name) {
                    Some(id) => id,
                    None => {
                        self.value_of_ref(name, visiting).ok()?;
                        self.note_var(name);
                        let list = match self.fast_lists.get(name) {
                            Some(list) => Rc::clone(list),
                            None => {
                                let list: Rc<[Scalar]> =
                                    match self.values.get(name)?.as_ref().ok()? {
                                        Value::Numbers(v) => v.iter().map(|x| (*x, 0.0)).collect(),
                                        Value::Complexes(v) => v
                                            .iter()
                                            .map(|[re, im]| {
                                                scalar_item(&Item::complex(
                                                    Low::Const(*re),
                                                    Low::Const(*im),
                                                ))
                                            })
                                            .collect::<Option<_>>()?,
                                        _ => return None,
                                    };
                                self.fast_lists.insert(name.clone(), Rc::clone(&list));
                                list
                            }
                        };
                        c.lists.push(name.clone());
                        c.prog.lists.push(list);
                        c.lists.len() - 1
                    }
                };
                ops.push(Op::Index(u16::try_from(id).ok()?));
                m
            }
            Expr::Apply(name, args) => {
                if names.iter().any(|(n, _)| n == name)
                    || depth >= MAX_INLINE_DEPTH
                    || self.recursive.contains(name)
                {
                    return None;
                }
                let f = Rc::clone(self.funcs.get(name)?);
                if f.params.len() != args.len() {
                    return None;
                }
                let start = ops.len();
                let mut m = 0;
                for a in args {
                    m |= go!(a);
                }
                if m == 0 {
                    // Constant arguments: worked out (and remembered) once,
                    // as quick would.
                    ops.truncate(start);
                    let scope: Vec<(&str, Option<Scalar>)> = names
                        .iter()
                        .filter_map(|(n, b)| match b {
                            Bind::Value(v) => Some((n.as_str(), *v)),
                            Bind::Slot(_) => None,
                        })
                        .collect();
                    let v = self.quick(e, &scope, c.free, depth, visiting)?;
                    ops.push(Op::Const(v));
                    return Some(0);
                }
                self.note_func(name, &f);
                // Inside the body only its parameters are in scope.
                let first = u16::try_from(c.prog.slots).ok()?;
                c.prog.slots += f.params.len();
                let inner: Vec<(String, Bind)> = f
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.clone(), Bind::Slot(first + i as u16)))
                    .collect();
                for i in (0..f.params.len()).rev() {
                    ops.push(Op::Store(first + i as u16));
                }
                self.compile_fast(&f.body, &inner, ops, c, depth + 1, visiting)?;
                m
            }
            Expr::Repeat(kind, var, lo, hi, body) => {
                let m = go!(lo) | go!(hi);
                let slot = u16::try_from(c.prog.slots).ok()?;
                c.prog.slots += 1;
                let mut inner = names.to_vec();
                inner.push((var.clone(), Bind::Slot(slot)));
                let mut sub = Vec::new();
                let mb = self.compile_fast(body, &inner, &mut sub, c, depth, visiting)?;
                c.prog.subs.push(sub);
                ops.push(Op::Repeat {
                    product: *kind == Repeat::Product,
                    slot,
                    sub: u16::try_from(c.prog.subs.len() - 1).ok()?,
                });
                m | (mb & !bit(slot))
            }
            _ => return None,
        })
    }

    /// A function result already worked out, in this analysis or (if
    /// nothing it read has changed) the last, under the first of `keys` that
    /// has one: with what it read recorded, and the graph variables it used.
    /// `keys` are the key for any scope, which serves only if the result
    /// read none of the graph variables in `free`, and the key for `free`.
    fn remembered_call(
        &mut self,
        keys: [Option<&CallKey>; 2],
        free: Free,
        visiting: &mut HashSet<String>,
    ) -> Option<(Val, Vec<&'static str>)> {
        for k in keys.into_iter().flatten() {
            if self.calls.contains_key(k) {
                continue;
            }
            let Some(c) = self.old.calls.remove(k) else {
                continue;
            };
            if self.still_valid(&c.deps, visiting) {
                let kept = (c.val.clone(), c.used.clone(), c.reads.clone());
                self.calls.insert(k.clone(), kept);
                self.new.calls.insert(k.clone(), c);
            }
        }
        let reads_free = |reads: &[Read]| {
            reads.iter().any(|d| match d {
                Read::Var(n) | Read::Missing(n) => free.iter().any(|(f, _)| f == n),
                Read::Func(..) => false,
            })
        };
        let [any, key] = keys;
        let (v, used, reads) = any
            .and_then(|k| self.calls.get(k))
            .filter(|(_, _, reads)| !reads_free(reads))
            .or_else(|| key.and_then(|k| self.calls.get(k)))?;
        record_into(&mut self.recording, reads);
        Some((v.clone(), used.clone()))
    }

    /// Keeps a function result for the rest of this analysis, and when it
    /// is constant, for the next.
    fn remember_call(&mut self, k: CallKey, v: Val, used: Vec<&'static str>, reads: Vec<Read>) {
        // Anything not constant may hold this analysis's numbered holes.
        if v.constant().is_some() {
            let call = CachedCall {
                val: v.clone(),
                used: used.clone(),
                deps: self.deps_of(&reads),
                reads: reads.clone(),
            };
            self.new.calls.insert(k.clone(), call);
        }
        self.calls.insert(k, (v, used, reads));
    }

    /// Records a read of variable `name`, without allocating when it was
    /// already recorded.
    fn note_var(&mut self, name: &str) {
        if let Some(frame) = self.recording.last_mut() {
            if !frame.iter().any(|r| matches!(r, Read::Var(n) if n == name)) {
                frame.push(Read::Var(name.to_owned()));
            }
        }
    }

    fn note_missing(&mut self, name: &str) {
        if let Some(frame) = self.recording.last_mut() {
            if !frame
                .iter()
                .any(|r| matches!(r, Read::Missing(n) if n == name))
            {
                frame.push(Read::Missing(name.to_owned()));
            }
        }
    }

    fn note_func(&mut self, name: &str, f: &Rc<FuncDef>) {
        if let Some(frame) = self.recording.last_mut() {
            let seen = frame
                .iter()
                .any(|r| matches!(r, Read::Func(n, g) if n == name && Rc::ptr_eq(g, f)));
            if !seen {
                frame.push(Read::Func(name.to_owned(), Rc::clone(f)));
            }
        }
    }

    fn lower(
        &mut self,
        e: &Expr,
        bindings: &HashMap<String, Val>,
        free: Free,
        problems: &mut Problems,
    ) -> Val {
        self.lower_with(e, bindings, free, 0, problems, &mut HashSet::new())
    }

    /// Applies `f` to matching items of each value: element by element
    /// when any is a list (to the shortest list's length, as in Desmos),
    /// or once when none is.
    fn broadcast(
        &self,
        vals: &[Val],
        problems: &mut Problems,
        f: impl Fn(&[&Item]) -> Result<Item, String>,
    ) -> Val {
        let list = vals.iter().any(|v| v.list);
        let len = vals
            .iter()
            .filter(|v| v.list)
            .map(|v| v.items.len())
            .min()
            .unwrap_or(1);
        let items = (0..len)
            .map(|i| {
                let args: Vec<&Item> = vals.iter().map(|v| v.item(i)).collect();
                f(&args).unwrap_or_else(|e| {
                    problems.error(e);
                    Item::Num(Low::Const(f64::NAN))
                })
            })
            .collect();
        Val { items, list }
    }

    /// Angles used as numbers: their measure, in degrees in degree mode.
    fn numeric(&self, v: Val) -> Val {
        if !v.items.iter().any(|i| matches!(i, Item::Geo(_))) {
            return v;
        }
        let unit = if self.degrees {
            std::f64::consts::PI / 180.0
        } else {
            1.0
        };
        Val {
            items: v
                .items
                .into_iter()
                .map(|i| match i {
                    Item::Geo(g) => match g.measure() {
                        Some(m) => Item::Num(Low::Const(m / unit)),
                        None => Item::Geo(g),
                    },
                    other => other,
                })
                .collect(),
            list: v.list,
        }
    }

    fn arithmetic(&self, op: BinOp, a: Val, b: Val, problems: &mut Problems) -> Val {
        let (a, b) = (self.numeric(a), self.numeric(b));
        self.broadcast(&[a, b], problems, |items| {
            use Item::*;
            let op2 = |a: &Low, b: &Low| bin(op, a.clone(), b.clone());
            let polygon = |i: &Item| matches!(i, Polygon(_) | Polygon3(_));
            if polygon(items[0]) || polygon(items[1]) {
                return Err("Polygons can't be used in arithmetic".into());
            }
            if matches!(items[0], Geo(_)) || matches!(items[1], Geo(_)) {
                return Err(GEO_ARITHMETIC.into());
            }
            if matches!(items[0], Dist(..)) || matches!(items[1], Dist(..)) {
                return Err(DIST_ARITHMETIC.into());
            }
            if matches!(items[0], Complex(..)) || matches!(items[1], Complex(..)) {
                return match (items[0].parts(), items[1].parts()) {
                    (Some(z), Some(w)) => complex_op(op, z, w),
                    _ => Err("Points and complex numbers can't be combined".into()),
                };
            }
            Ok(match (op, items[0], items[1]) {
                (_, Num(a), Num(b)) => Num(op2(a, b)),
                (BinOp::Add | BinOp::Sub, Point(a, b), Point(c, d)) => Point(op2(a, c), op2(b, d)),
                (BinOp::Mul, Point(a, b), Num(k)) | (BinOp::Div, Point(a, b), Num(k)) => {
                    Point(op2(a, k), op2(b, k))
                }
                (BinOp::Mul, Num(k), Point(a, b)) => Point(op2(k, a), op2(k, b)),
                (BinOp::Add | BinOp::Sub, Point3(a, b, c), Point3(d, e, f)) => {
                    Point3(op2(a, d), op2(b, e), op2(c, f))
                }
                (BinOp::Mul | BinOp::Div, Point3(a, b, c), Num(k)) => {
                    Point3(op2(a, k), op2(b, k), op2(c, k))
                }
                (BinOp::Mul, Num(k), Point3(a, b, c)) => Point3(op2(k, a), op2(k, b), op2(k, c)),
                (BinOp::Add | BinOp::Sub, _, _) => {
                    return Err("Points can't be added to numbers".into())
                }
                // `p · q`: the dot product, as in Desmos.
                (BinOp::Mul, Point(a, b), Point(c, d)) => {
                    Num(bin(BinOp::Add, op2(a, c), op2(b, d)))
                }
                (BinOp::Mul, Point3(a, b, c), Point3(d, e, f)) => Num(bin(
                    BinOp::Add,
                    bin(BinOp::Add, op2(a, d), op2(b, e)),
                    op2(c, f),
                )),
                (BinOp::Mul, _, _) => return Err("Points can't be multiplied together".into()),
                (BinOp::Div, _, _) => return Err("Can't divide by a point".into()),
                (BinOp::Pow, p @ Point3(..), d) => {
                    return fractal3::point_power(p, d).expect("a 3D point")
                }
                (BinOp::Pow, _, _) => return Err("Points can't be raised to powers".into()),
                _ => return Err("Points can't be compared".into()),
            })
        })
    }

    /// Resolves every name in `e`: function parameters, then the graph
    /// variables, then constants, then variables. Records anything undefined.
    fn lower_with(
        &mut self,
        e: &Expr,
        bindings: &HashMap<String, Val>,
        free: Free,
        depth: usize,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Val {
        macro_rules! go {
            ($e:expr) => {
                self.lower_with($e, bindings, free, depth, problems, visiting)
            };
        }
        // `x(12-2x)^2` with x not a function is x·(12-2x)^2.
        if let Some(m) =
            e.product_power(&|n| self.funcs.contains_key(n) && !bindings.contains_key(n))
        {
            return go!(&m);
        }
        if bindings.is_empty() {
            if let Some(v) = self.fast_broadcast(e, free, depth, visiting) {
                return v;
            }
        }
        match e {
            Expr::Num(v) => Val::num(Low::Const(*v)),
            // Rows are read with units already lowered; these are for safety.
            Expr::Unit(q) => Val::num(Low::Const(q.factor)),
            Expr::Convert(a, _) => go!(a),
            Expr::Var(name) => self.resolve_name(name, bindings, free, problems, visiting),
            Expr::Neg(a) => {
                let a = go!(a);
                let a = self.numeric(a);
                self.broadcast(&[a], problems, |items| {
                    let neg = |l: &Low| shallow(Low::Neg(Box::new(l.clone())));
                    Ok(match items[0] {
                        Item::Num(a) => Item::Num(neg(a)),
                        Item::Point(a, b) => Item::Point(neg(a), neg(b)),
                        Item::Point3(a, b, c) => Item::Point3(neg(a), neg(b), neg(c)),
                        Item::Polygon(_) | Item::Polygon3(_) => {
                            return Err("Polygons can't be negated".into())
                        }
                        Item::Geo(_) => return Err(GEO_ARITHMETIC.into()),
                        Item::Dist(..) => return Err(DIST_ARITHMETIC.into()),
                        Item::Complex(a, b) => Item::Complex(neg(a), neg(b)),
                    })
                })
            }
            Expr::Add(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Add, a, b, problems)
            }
            Expr::Sub(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Sub, a, b, problems)
            }
            Expr::Mul(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Mul, a, b, problems)
            }
            Expr::Div(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Div, a, b, problems)
            }
            Expr::Pow(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Pow, a, b, problems)
            }
            Expr::Factorial(a) => {
                let a = go!(a);
                self.call(Builtin::Factorial, vec![a], problems)
            }
            Expr::Call(f, args) => {
                let args: Vec<Val> = args.iter().map(|a| go!(a)).collect();
                self.call(*f, args, problems)
            }
            Expr::Point(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.broadcast(&[a, b], problems, |items| match (items[0], items[1]) {
                    (Item::Num(a), Item::Num(b)) => Ok(Item::Point(a.clone(), b.clone())),
                    _ => Err("A point's coordinates must be numbers".into()),
                })
            }
            Expr::Point3(a, b, c) => {
                let (a, b, c) = (go!(a), go!(b), go!(c));
                self.broadcast(&[a, b, c], problems, |items| {
                    match (items[0], items[1], items[2]) {
                        (Item::Num(a), Item::Num(b), Item::Num(c)) => {
                            Ok(Item::Point3(a.clone(), b.clone(), c.clone()))
                        }
                        _ => Err("A point's coordinates must be numbers".into()),
                    }
                })
            }
            Expr::Coord(a, coord) => {
                let a = go!(a);
                self.broadcast(&[a], problems, |items| match (items[0], coord) {
                    (Item::Point(x, _) | Item::Point3(x, _, _), Coord::X) => {
                        Ok(Item::Num(x.clone()))
                    }
                    (Item::Point(_, y) | Item::Point3(_, y, _), Coord::Y) => {
                        Ok(Item::Num(y.clone()))
                    }
                    (Item::Point3(_, _, z), Coord::Z) => Ok(Item::Num(z.clone())),
                    (Item::Point(..), Coord::Z) => Err("Only 3D points have .z".into()),
                    _ => Err("Only points have .x and .y".into()),
                })
            }
            Expr::List(items) => {
                let mut out = Vec::new();
                for item in items {
                    let v = go!(item);
                    if v.list {
                        problems.error("Lists can't contain lists");
                        return Val::nan();
                    }
                    out.extend(v.items);
                }
                Val::list(out)
            }
            Expr::Range(start, second, end) => {
                let mut number = |e: &Expr, problems: &mut Problems| -> Option<f64> {
                    let v = self.lower_with(e, bindings, free, depth, problems, visiting);
                    match v.constant() {
                        Some(Value::Number(n)) if n.is_finite() => Some(n),
                        _ => None,
                    }
                };
                let (Some(a), Some(z)) = (number(start, problems), number(end, problems)) else {
                    problems.error("A range's ends must be numbers");
                    return Val::nan();
                };
                let step = match second {
                    Some(s) => match number(s, problems) {
                        Some(b) => b - a,
                        None => {
                            problems.error("A range's elements must be numbers");
                            return Val::nan();
                        }
                    },
                    None if z >= a => 1.0,
                    None => -1.0,
                };
                if step == 0.0 || (z - a) / step < 0.0 {
                    return Val::list(vec![Item::Num(Low::Const(a))]);
                }
                let count = ((z - a) / step + 1e-9).floor() + 1.0;
                let Some(mut out) = list_with_room(count, problems) else {
                    return Val::nan();
                };
                let count = count as usize;
                out.extend((0..count).map(|i| Item::Num(Low::Const(a + step * i as f64))));
                Val::list(out)
            }
            Expr::Index(base, index) => {
                // `L[n]` with L a variable reads the one element straight from
                // L's remembered value, without copying the whole list.
                if let Expr::Var(name) = &**base {
                    let global = !bindings.contains_key(name)
                        && !free.iter().any(|(n, _)| n == name)
                        && self.vars.contains_key(name);
                    if global {
                        let index_val = go!(index);
                        if let Some(v) = self.element_of(name, &index_val, problems, visiting) {
                            return v;
                        }
                        let base = self.resolve_name(name, bindings, free, problems, visiting);
                        return self.index(base, index_val, problems);
                    }
                }
                let base = go!(base);
                let index = go!(index);
                self.index(base, index, problems)
            }
            Expr::Filter(base, mask) => {
                let base = go!(base);
                let mask = go!(mask);
                self.filter(base, mask, problems)
            }
            Expr::Comprehension(body, generators) => {
                let mut lists = Vec::new();
                for (name, list) in generators {
                    let v = go!(list);
                    if !v.list {
                        problems.error(format!("'{name}' must range over a list"));
                        return Val::nan();
                    }
                    lists.push((name.clone(), v));
                }
                let total = lists.iter().map(|(_, v)| v.items.len() as f64).product();
                let Some(mut out) = list_with_room(total, problems) else {
                    return Val::nan();
                };
                let total = total as usize;
                for k in 0..total {
                    let mut inner = bindings.clone();
                    let mut rest = k;
                    // The last variable varies fastest.
                    for (name, v) in lists.iter().rev() {
                        let n = v.items.len();
                        inner.insert(
                            name.clone(),
                            Val {
                                items: vec![v.items[rest % n].clone()],
                                list: false,
                            },
                        );
                        rest /= n;
                    }
                    let item = self.lower_with(body, &inner, free, depth, problems, visiting);
                    if item.list {
                        problems.error("Lists can't contain lists");
                        return Val::nan();
                    }
                    out.extend(item.items);
                }
                Val::list(out)
            }
            Expr::Piecewise(branches, otherwise) => {
                let mut result = match otherwise {
                    Some(e) => go!(e),
                    None => Val::nan(),
                };
                for (condition, value) in branches.iter().rev() {
                    let c = self.condition(condition, bindings, free, depth, problems, visiting);
                    let v = go!(value);
                    result = self.broadcast(&[c, v, result], problems, |items| {
                        let sel = |c: &Low, a: &Low, b: &Low| {
                            shallow(Low::Select(
                                Box::new(c.clone()),
                                Box::new(a.clone()),
                                Box::new(b.clone()),
                            ))
                        };
                        let nan = Low::Const(f64::NAN);
                        Ok(match (items[0], items[1], items[2]) {
                            (Item::Num(c), Item::Num(a), Item::Num(b)) => Item::Num(sel(c, a, b)),
                            (Item::Num(c), Item::Point(a, b), Item::Point(p, q)) => {
                                Item::Point(sel(c, a, p), sel(c, b, q))
                            }
                            // No else: a point that is undefined elsewhere.
                            (Item::Num(c), Item::Point(a, b), Item::Num(_)) => {
                                Item::Point(sel(c, a, &nan), sel(c, b, &nan))
                            }
                            (
                                Item::Num(c),
                                a @ (Item::Num(_) | Item::Complex(..)),
                                b @ (Item::Num(_) | Item::Complex(..)),
                            ) => {
                                let ((ar, ai), (br, bi)) =
                                    (a.parts().expect("number"), b.parts().expect("number"));
                                Item::complex(sel(c, &ar, &br), sel(c, &ai, &bi))
                            }
                            _ => {
                                return Err(
                                    "A piecewise definition can't mix points and numbers".into()
                                )
                            }
                        })
                    });
                }
                result
            }
            Expr::Derivative(var, body) => {
                // `∂f/∂x` with f a function: f at its own variables.
                let called;
                let body = match &**body {
                    Expr::Var(n) if !bindings.contains_key(n) && self.funcs.contains_key(n) => {
                        let params = self.funcs[n].params.clone();
                        called =
                            Expr::Apply(n.clone(), params.into_iter().map(Expr::Var).collect());
                        &called
                    }
                    other => other,
                };
                // Differentiate with the variable as a placeholder, then
                // put the variable's own value back in.
                let hole = self.hole();
                let mut inner = bindings.clone();
                inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                let at = self.resolve_name(var, bindings, free, problems, visiting);
                self.broadcast(&[body, at], problems, |items| {
                    let slope = |l: &Low, a: &Low| derivative(l, &Low::Hole(hole)).fill(hole, a);
                    match (items[0], items[1]) {
                        (Item::Num(l), Item::Num(a)) => Ok(Item::Num(slope(l, a))),
                        (Item::Point(p, q), Item::Num(a)) => {
                            Ok(Item::Point(slope(p, a), slope(q, a)))
                        }
                        _ => Err("Can't differentiate with respect to a point".into()),
                    }
                })
            }
            Expr::Prime(name, order, args) => {
                let Some(f) = self
                    .funcs
                    .get(name)
                    .filter(|_| !bindings.contains_key(name))
                    .cloned()
                else {
                    // A cached value must be worked out again once f is
                    // defined.
                    if !bindings.contains_key(name) {
                        self.record(Read::Missing(name.clone()));
                    }
                    problems.error(format!(
                        "'{name}' is not a function, so {name}' has no meaning"
                    ));
                    return Val::nan();
                };
                self.record(Read::Func(name.clone(), Rc::clone(&f)));
                if f.params.len() != 1 || args.len() != 1 {
                    problems.error(format!("{name}' needs a function of one variable"));
                    return Val::nan();
                }
                if depth >= MAX_INLINE_DEPTH {
                    problems.error(format!("'{name}' is defined in terms of itself"));
                    return Val::nan();
                }
                let (param, body) = (f.params[0].clone(), f.body.clone());
                let hole = self.hole();
                let inner: HashMap<String, Val> =
                    [(param, Val::num(Low::Hole(hole)))].into_iter().collect();
                let body = self.lower_with(&body, &inner, free, depth + 1, problems, visiting);
                let at = go!(&args[0]);
                let order = *order;
                self.broadcast(&[body, at], problems, |items| {
                    let slope = |l: &Low, a: &Low| {
                        let mut d = l.clone();
                        for _ in 0..order {
                            d = derivative(&d, &Low::Hole(hole));
                        }
                        d.fill(hole, a)
                    };
                    match (items[0], items[1]) {
                        (Item::Num(l), Item::Num(a)) => Ok(Item::Num(slope(l, a))),
                        (Item::Point(p, q), Item::Num(a)) => {
                            Ok(Item::Point(slope(p, a), slope(q, a)))
                        }
                        _ => Err(format!("{name}' takes a number")),
                    }
                })
            }
            Expr::Repeat(kind, var, lo, hi, body) => {
                let scope: Vec<(&str, Option<Scalar>)> = bindings
                    .iter()
                    .map(|(n, v)| (n.as_str(), scalar_of(v)))
                    .collect();
                if let Some((re, im)) = self.quick(e, &scope, free, depth, visiting) {
                    return Val {
                        items: vec![Item::complex(Low::Const(re), Low::Const(im))],
                        list: false,
                    };
                }
                let what = if *kind == Repeat::Sum {
                    "sum"
                } else {
                    "product"
                };
                let mut bound = |e: &Expr, problems: &mut Problems| -> Option<f64> {
                    let v = self.lower_with(e, bindings, free, depth, problems, visiting);
                    match v.constant() {
                        Some(Value::Number(n)) if n.is_finite() => Some(n.round()),
                        _ => None,
                    }
                };
                let infinite = |e: &Expr| crate::symbolic::convert::infinity(e);
                if infinite(lo).is_some() || infinite(hi).is_some() {
                    // Out to ∞ and reading x: a sum (or product) worked
                    // out at each point of the graph.
                    let mut end = |e: &Expr, problems: &mut Problems| -> Option<f64> {
                        infinite(e).or_else(|| bound(e, problems))
                    };
                    let (Some(a), Some(b)) = (end(lo, problems), end(hi, problems)) else {
                        problems.error(format!("A {what}'s bounds must be whole numbers or ∞"));
                        return Val::nan();
                    };
                    let hole = self.hole();
                    let mut inner = bindings.clone();
                    inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                    let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                    let how = match kind {
                        Repeat::Sum => crate::compile::Accum::Sum,
                        Repeat::Product => crate::compile::Accum::Product,
                    };
                    return self.broadcast(&[body], problems, |items| match items[0] {
                        Item::Num(f) => Ok(Item::Num(Low::Integral {
                            how,
                            hole,
                            body: Box::new(f.clone()),
                            lo: Box::new(Low::Const(a)),
                            hi: Box::new(Low::Const(b)),
                        })),
                        _ => Err(format!("An infinite {what} of points isn't supported")),
                    });
                }
                let (Some(a), Some(b)) = (bound(lo, problems), bound(hi, problems)) else {
                    // Bounds that read x (or a quantified variable, as in
                    // ∀n∈ℕ: Σ_{k=1}^{n} k = …): added up at each point.
                    let ends = [
                        self.lower_with(lo, bindings, free, depth, problems, visiting),
                        self.lower_with(hi, bindings, free, depth, problems, visiting),
                    ];
                    let hole = self.hole();
                    let mut inner = bindings.clone();
                    inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                    let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                    let how = match kind {
                        Repeat::Sum => crate::compile::Accum::Sum,
                        Repeat::Product => crate::compile::Accum::Product,
                    };
                    let [a, b] = ends;
                    return self.broadcast(&[a, b, body], problems, |items| {
                        match (items[0], items[1], items[2]) {
                            (Item::Num(a), Item::Num(b), Item::Num(f)) => {
                                Ok(Item::Num(Low::Integral {
                                    how,
                                    hole,
                                    body: Box::new(f.clone()),
                                    lo: Box::new(a.clone()),
                                    hi: Box::new(b.clone()),
                                }))
                            }
                            _ => Err(format!("A {what}'s bounds must be numbers")),
                        }
                    });
                };
                let (op, empty) = match kind {
                    Repeat::Sum => (BinOp::Add, 0.0),
                    Repeat::Product => (BinOp::Mul, 1.0),
                };
                if b < a {
                    return Val::num(Low::Const(empty));
                }
                if b - a >= MAX_TERMS as f64 {
                    problems.error(format!("A {what} can have at most 10,000 terms"));
                    return Val::nan();
                }
                let mut total: Option<Val> = None;
                let mut k = a;
                while k <= b {
                    let mut inner = bindings.clone();
                    inner.insert(var.clone(), Val::num(Low::Const(k)));
                    let term = self.lower_with(body, &inner, free, depth, problems, visiting);
                    total = Some(match total {
                        None => term,
                        Some(acc) => self.arithmetic(op, acc, term, problems),
                    });
                    k += 1.0;
                }
                total.unwrap_or_else(|| Val::num(Low::Const(empty)))
            }
            Expr::Integral(var, lo, hi, body) => {
                let lo = go!(lo);
                let hi = go!(hi);
                let hole = self.hole();
                let mut inner = bindings.clone();
                inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                self.broadcast(&[lo, hi, body], problems, |items| {
                    match (items[0], items[1], items[2]) {
                        (Item::Num(a), Item::Num(b), Item::Num(f)) => Ok(Item::Num(
                            crate::compile::integral(hole, f.clone(), a.clone(), b.clone()),
                        )),
                        _ => Err("Integrals of points aren't supported".into()),
                    }
                })
            }
            Expr::Shape(f, _) if fractal::draws_row(*f) => {
                problems.error(fractal::whole_row(*f));
                Val::nan()
            }
            // segment, vector, distance and midpoint of 3D points, as in
            // Desmos 3D. A segment or vector is the curve A + t(B − A).
            Expr::Shape(
                f @ (ShapeFn::Geo(crate::geometry::GeoFn::Segment)
                | ShapeFn::Geo(crate::geometry::GeoFn::Vector)
                | ShapeFn::Distance
                | ShapeFn::Midpoint),
                args,
            ) if self.mode == Mode::ThreeD
                && (args.len() == 2
                    || (args.len() == 1 && *f == ShapeFn::Geo(crate::geometry::GeoFn::Vector)))
                && args.iter().all(|a| {
                    let mut quiet = Problems::default();
                    let v = self.lower_with(a, bindings, free, depth, &mut quiet, visiting);
                    !v.list && matches!(v.items.as_slice(), [Item::Point3(..)])
                }) =>
            {
                let mut ends: Vec<[Low; 3]> = args
                    .iter()
                    .map(|a| match go!(a).items.remove(0) {
                        Item::Point3(x, y, z) => [x, y, z],
                        _ => unreachable!("checked above"),
                    })
                    .collect();
                if ends.len() == 1 {
                    ends.insert(0, [Low::Const(0.0), Low::Const(0.0), Low::Const(0.0)]);
                }
                let (a, b) = (ends[0].clone(), ends[1].clone());
                let sub = |i: usize| bin(BinOp::Sub, b[i].clone(), a[i].clone());
                match f {
                    ShapeFn::Distance => {
                        let sq = |i: usize| bin(BinOp::Mul, sub(i), sub(i));
                        let sum = bin(BinOp::Add, bin(BinOp::Add, sq(0), sq(1)), sq(2));
                        Val::num(Low::Call(Builtin::Sqrt, vec![sum]))
                    }
                    ShapeFn::Midpoint => {
                        let mid = |i: usize| {
                            bin(
                                BinOp::Div,
                                bin(BinOp::Add, a[i].clone(), b[i].clone()),
                                Low::Const(2.0),
                            )
                        };
                        Val {
                            items: vec![Item::Point3(mid(0), mid(1), mid(2))],
                            list: false,
                        }
                    }
                    _ => {
                        let t = go!(&Expr::Var("t".into()));
                        let Some(Item::Num(t)) = t.items.into_iter().next() else {
                            return Val::nan();
                        };
                        let at = |i: usize| {
                            bin(BinOp::Add, a[i].clone(), bin(BinOp::Mul, t.clone(), sub(i)))
                        };
                        Val {
                            items: vec![Item::Point3(at(0), at(1), at(2))],
                            list: false,
                        }
                    }
                }
            }
            Expr::Shape(ShapeFn::TestValue(prop), parts) => match self.test_call(*prop, parts) {
                Ok(call) => {
                    let values: Vec<Val> = call.args().map(|a| go!(a)).collect();
                    self.test_value(*prop, &call, values, problems)
                }
                Err(e) => {
                    problems.error(e);
                    Val::nan()
                }
            },
            Expr::Shape(f, args) => {
                let args: Vec<Val> = args.iter().map(|a| go!(a)).collect();
                self.shape(*f, args, problems)
            }
            Expr::Update(..) | Expr::Actions(_) => {
                problems.error("An action can only be run, not used in a calculation");
                Val::nan()
            }
            // `a × b`: the cross product of two 3D points, and plain
            // multiplication of anything else.
            Expr::Apply(name, args)
                if name == crate::parser::CROSS
                    && args.len() == 2
                    && !self.funcs.contains_key(name) =>
            {
                let (a, b) = (go!(&args[0]), go!(&args[1]));
                let both3 = |v: &Val| v.items.iter().all(|i| matches!(i, Item::Point3(..)));
                if both3(&a) && both3(&b) && !a.items.is_empty() && !b.items.is_empty() {
                    self.broadcast(&[a, b], problems, |items| match (items[0], items[1]) {
                        (Item::Point3(a1, a2, a3), Item::Point3(b1, b2, b3)) => {
                            let m = |x: &Low, y: &Low| bin(BinOp::Mul, x.clone(), y.clone());
                            let d = |x: Low, y: Low| bin(BinOp::Sub, x, y);
                            Ok(Item::Point3(
                                d(m(a2, b3), m(a3, b2)),
                                d(m(a3, b1), m(a1, b3)),
                                d(m(a1, b2), m(a2, b1)),
                            ))
                        }
                        _ => Err("× takes two 3D points".into()),
                    })
                } else {
                    self.arithmetic(BinOp::Mul, a, b, problems)
                }
            }
            Expr::Apply(name, all) if name == crate::parser::PARTIAL_AT && !all.is_empty() => {
                // ∂F/∂x(a, b): F's partial derivative with F's variables set
                // to the point.
                let mut vars = Vec::new();
                let mut inner_e = &all[0];
                while let Expr::Derivative(v, b) = inner_e {
                    vars.push(v.clone());
                    inner_e = b;
                }
                let f = match inner_e {
                    Expr::Var(f) if self.funcs.contains_key(f) => Rc::clone(&self.funcs[f]),
                    _ => {
                        problems.error("A partial derivative at a point needs a defined function");
                        return Val::nan();
                    }
                };
                let params = f.params.clone();
                if params.len() != all.len() - 1 {
                    problems.error(format!("This function takes {} arguments", params.len()));
                    return Val::nan();
                }
                let map = |v: &String| -> String {
                    if params.contains(v) {
                        return v.clone();
                    }
                    match ["x", "y", "z"].iter().position(|w| w == v) {
                        Some(k) if k < params.len() => params[k].clone(),
                        _ => v.clone(),
                    }
                };
                let rebuilt = vars.iter().rev().fold(inner_e.clone(), |b, v| {
                    Expr::Derivative(map(v), Box::new(b))
                });
                let mut inner = bindings.clone();
                for (p, a) in params.iter().zip(&all[1..]) {
                    let v = go!(a);
                    inner.insert(p.clone(), v);
                }
                self.lower_with(&rebuilt, &inner, free, depth, problems, visiting)
            }
            Expr::Apply(name, args) => {
                let is_function = self.funcs.contains_key(name) && !bindings.contains_key(name);
                if is_function {
                    let f = Rc::clone(&self.funcs[name]);
                    self.record(Read::Func(name.clone(), Rc::clone(&f)));
                    let (params, body) = (&f.params, &f.body);
                    if params.len() != args.len() {
                        problems.error(format!(
                            "Function '{}' takes {} argument{}",
                            name,
                            params.len(),
                            if params.len() == 1 { "" } else { "s" }
                        ));
                        return Val::nan();
                    }
                    if let Some(v) =
                        self.recursive_call(name, args, bindings, free, depth, problems, visiting)
                    {
                        return v;
                    }
                    if depth >= MAX_INLINE_DEPTH {
                        problems.error(format!("'{name}' is defined in terms of itself"));
                        return Val::nan();
                    }
                    let mut lowered: HashMap<String, Val> = HashMap::new();
                    let mut key = Some(Vec::new());
                    for (p, a) in params.iter().zip(args) {
                        let value = go!(a);
                        if let Some(k) = key.as_mut() {
                            if constant_key(&value, k).is_none() {
                                key = None;
                            }
                        }
                        lowered.insert(p.clone(), value);
                    }
                    // With constant arguments the result depends only on
                    // which graph variables are in scope, so it is kept. A
                    // result that read none of them is kept for every scope
                    // (under `any`), as long as no name it read is one of
                    // the graph variables where it is used again.
                    let any = key.clone().map(|k| (name.clone(), k));
                    let key = key.map(|mut k| {
                        k.push(u64::MAX);
                        k.extend(
                            free.iter()
                                .flat_map(|(n, _)| n.bytes().map(u64::from).chain([0])),
                        );
                        (name.clone(), k)
                    });
                    if let Some((v, used)) =
                        self.remembered_call([any.as_ref(), key.as_ref()], free, visiting)
                    {
                        problems.used.extend(used);
                        return v;
                    }
                    self.recording.push(Vec::new());
                    // The result is remembered by what it read, its own
                    // definition included.
                    self.record(Read::Func(name.clone(), Rc::clone(&f)));
                    // Inside the function body only its parameters (and the
                    // caller's graph variables) are in scope. Its problems
                    // are gathered apart: the caller may already hold the
                    // same message, and a call that had one must not be
                    // remembered as clean.
                    let mut inner = Problems::default();
                    let v = self.lower_with(body, &lowered, free, depth + 1, &mut inner, visiting);
                    // A parameter named x or y stands for its argument, whose
                    // own graph variables were counted as it was read: f(t)
                    // with f(x) = x² reads t, not x.
                    inner.used.retain(|u| !params.iter().any(|p| p == u));
                    let clean = inner.errors.is_empty() && inner.missing.is_empty();
                    let used = inner.used.clone();
                    for e in inner.errors {
                        problems.error(e);
                    }
                    for m in &inner.missing {
                        problems.missing(m);
                    }
                    problems.used.extend(inner.used);
                    let deps = self.recording.pop().unwrap_or_default();
                    self.record_all(&deps);
                    if let (Some(k), Some(any)) = (key, any) {
                        if clean {
                            let k = if used.is_empty() { any } else { k };
                            self.remember_call(k, v.clone(), used, deps);
                        }
                    }
                    v
                } else if name.ends_with('_') {
                    problems.error(crate::subscripts::undefined(name));
                    Val::nan()
                } else if args.len() <= 2 {
                    // `a(x+1)` with `a` not a function is multiplication, and
                    // `a(1, 2)` scales a point.
                    let factor = self.resolve_name(name, bindings, free, problems, visiting);
                    let operand = if args.len() == 1 {
                        go!(&args[0])
                    } else {
                        go!(&Expr::Point(
                            Box::new(args[0].clone()),
                            Box::new(args[1].clone())
                        ))
                    };
                    self.arithmetic(BinOp::Mul, factor, operand, problems)
                } else {
                    problems.error(format!("Function '{name}' is not defined"));
                    Val::nan()
                }
            }
        }
    }

    /// A call to a function that calls itself, which can't be inlined:
    /// None for any other function.
    #[allow(clippy::too_many_arguments)]
    fn recursive_call(
        &mut self,
        name: &str,
        args: &[Expr],
        bindings: &HashMap<String, Val>,
        free: Free,
        depth: usize,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Option<Val> {
        let own = self
            .building
            .last()
            .and_then(|g| g.iter().position(|n| n == name));
        if own.is_none() && !self.recursive.contains(name) {
            return None;
        }
        let vals: Vec<Val> = args
            .iter()
            .map(|a| self.lower_with(a, bindings, free, depth, problems, visiting))
            .collect();
        let numbers = |items: &[&Item]| -> Result<Vec<Low>, String> {
            items
                .iter()
                .map(|i| match i {
                    Item::Num(l) => Ok(l.clone()),
                    _ => Err(format!("'{name}' calls itself, so it takes numbers only")),
                })
                .collect()
        };
        // Inside its own group's bodies, a call is left for the group to
        // work out when it runs.
        if let Some(i) = own {
            return Some(self.broadcast(&vals, problems, |items| {
                Ok(Item::Num(Low::SelfCall(i as u16, numbers(items)?)))
            }));
        }
        let (rec, i) = match self.recursion(name, depth, visiting) {
            Ok(found) => found,
            Err(e) => {
                problems.error(e);
                return Some(Val::nan());
            }
        };
        Some(self.broadcast(&vals, problems, |items| {
            let args = numbers(items)?;
            match crate::compile::constants(&args) {
                Some(values) => match rec.call_checked(i, &values) {
                    Ok(v) => Ok(Item::Num(Low::Const(v))),
                    Err(limit) => Err(limit.message(name)),
                },
                None => Ok(Item::Num(Low::Recur(Arc::clone(&rec), i, args))),
            }
        }))
    }

    /// The group of recursive functions `name` belongs to, lowered once,
    /// and its place in the group.
    fn recursion(
        &mut self,
        name: &str,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Result<(Arc<Recursion>, u16), String> {
        if let Some((rec, i, reads)) = self.recursions.get(name) {
            let (rec, i, reads) = (Arc::clone(rec), *i, Rc::clone(reads));
            self.record_all(&reads);
            return Ok((rec, i));
        }
        let group = recursive_group(name, &self.funcs);
        self.building.push(group.clone());
        self.recording.push(Vec::new());
        let mut problems = Problems::default();
        let mut bodies = Vec::new();
        let mut failed = None;
        for g in &group {
            let f = Rc::clone(&self.funcs[g]);
            self.record(Read::Func(g.clone(), Rc::clone(&f)));
            let holes: Vec<u32> = f.params.iter().map(|_| self.hole()).collect();
            let inner: HashMap<String, Val> = f
                .params
                .iter()
                .zip(&holes)
                .map(|(p, h)| (p.clone(), Val::num(Low::Hole(*h))))
                .collect();
            let v = self.lower_with(&f.body, &inner, NO_FREE, depth + 1, &mut problems, visiting);
            match (v.list, v.items.as_slice()) {
                (false, [Item::Num(low)]) => bodies.push(Body {
                    holes,
                    low: low.clone().fold(),
                }),
                _ => {
                    failed.get_or_insert(format!(
                        "'{g}' calls itself, so it must give a number, not a list or point"
                    ));
                }
            }
        }
        self.building.pop();
        let reads = Rc::new(self.recording.pop().unwrap_or_default());
        self.record_all(&reads);
        if let Some(e) = problems.first_message().or(failed) {
            return Err(e);
        }
        if let Some(i) = crate::recursion::without_base_case(&bodies) {
            return Err(crate::recursion::no_base_case_message(&group[i]));
        }
        let rec = Arc::new(Recursion::new(group.clone(), bodies));
        for (i, g) in group.iter().enumerate() {
            self.recursions
                .insert(g.clone(), (Arc::clone(&rec), i as u16, Rc::clone(&reads)));
        }
        let i = group.iter().position(|g| g == name).unwrap_or(0) as u16;
        Ok((rec, i))
    }

    /// `base[index]`: elements of a list, or a product when `base` is not
    /// one.
    fn index(&self, base: Val, index: Val, problems: &mut Problems) -> Val {
        if !base.list {
            // `a[1, 2]` with `a` a number is a product.
            return self.arithmetic(BinOp::Mul, base, index, problems);
        }
        let pick = |i: &Item| -> Result<Item, String> {
            let Item::Num(low) = i else {
                return Err("List indices must be numbers".into());
            };
            match low.clone().fold() {
                Low::Const(n) => {
                    let n = n.round();
                    if n >= 1.0 && (n as usize) <= base.items.len() {
                        Ok(base.items[n as usize - 1].clone())
                    } else {
                        Ok(Item::Num(Low::Const(f64::NAN)))
                    }
                }
                _ => Err("List indices can't depend on x or y yet".into()),
            }
        };
        let mut out = Vec::new();
        for i in &index.items {
            match pick(i) {
                Ok(item) => out.push(item),
                Err(e) => {
                    problems.error(e);
                    return Val::nan();
                }
            }
        }
        Val {
            items: out,
            list: index.list,
        }
    }

    /// The elements of `base` where `mask`, a condition worth 1 where it
    /// holds, is defined. A single condition keeps all or nothing; lists of
    /// different lengths stop at the shorter, as in Desmos.
    fn filter(&self, base: Val, mask: Val, problems: &mut Problems) -> Val {
        if !base.list {
            problems.error("Only lists can be filtered, like L[L > 0]");
            return Val::nan();
        }
        let n = if mask.list {
            base.items.len().min(mask.items.len())
        } else {
            base.items.len()
        };
        let mut out = Vec::new();
        for (i, item) in base.items.iter().take(n).enumerate() {
            let m = &mask.items[if mask.list { i } else { 0 }];
            let Item::Num(low) = m else {
                problems.error("A filter needs a condition, like L[L > 0]");
                return Val::nan();
            };
            match low.clone().fold() {
                Low::Const(v) if v.is_nan() => {}
                Low::Const(_) => out.push(item.clone()),
                _ => {
                    problems.error("Filters can't depend on x or y yet");
                    return Val::nan();
                }
            }
        }
        Val::list(out)
    }

    /// The elements of variable `name` at constant `index` positions, read
    /// without copying the variable's whole value. None when that shortcut
    /// does not apply.
    fn element_of(
        &mut self,
        name: &str,
        index: &Val,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Option<Val> {
        let positions = index
            .items
            .iter()
            .map(|i| match i {
                Item::Num(Low::Const(n)) => Some(n.round()),
                _ => None,
            })
            .collect::<Option<Vec<f64>>>()?;
        let read = self.value_of_ref(name, visiting);
        self.record(Read::Var(name.to_owned()));
        if let Err(e) = read {
            problems.error(e);
            return Some(Val::nan());
        }
        let value = self.values.get(name)?.as_ref().ok()?;
        let c = |v: f64| Low::Const(v);
        let len = match value {
            Value::Numbers(v) => v.len(),
            Value::Points(v) => v.len(),
            Value::Complexes(v) => v.len(),
            Value::Polygons(v) => v.len(),
            Value::Polygons3(v) => v.len(),
            _ => return None,
        };
        let items = positions
            .iter()
            .map(|&n| {
                if n < 1.0 || n as usize > len {
                    return Item::Num(c(f64::NAN));
                }
                let k = n as usize - 1;
                match value {
                    Value::Numbers(v) => Item::Num(c(v[k])),
                    Value::Points(v) => Item::Point(c(v[k][0]), c(v[k][1])),
                    Value::Complexes(v) => Item::complex(c(v[k][0]), c(v[k][1])),
                    Value::Polygons(v) => Item::Polygon(v[k].clone()),
                    Value::Polygons3(v) => Item::Polygon3(v[k].clone()),
                    _ => unreachable!("checked above"),
                }
            })
            .collect();
        Some(Val {
            items,
            list: index.list,
        })
    }

    /// `segment(A, B)`, `circle(C, r)`, `intersection(l, m)` and the
    /// other geometry functions, element by element over lists.
    fn geometry(&self, f: crate::geometry::GeoFn, args: Vec<Val>, problems: &mut Problems) -> Val {
        use crate::geometry::{apply, Arg, Out};
        let constant = |l: &Low| match l.clone().fold() {
            Low::Const(v) => Some(v),
            _ => None,
        };
        let fixed = "Geometry is built from points that don't depend on x, y or t";
        let arg = |i: &Item| -> Result<Arg, String> {
            Ok(match i {
                Item::Num(l) => Arg::Num(constant(l).ok_or(fixed)?),
                Item::Point(a, b) => {
                    Arg::Point([constant(a).ok_or(fixed)?, constant(b).ok_or(fixed)?])
                }
                Item::Geo(g) => Arg::Geo(g.clone()),
                Item::Polygon(p) => Arg::Polygon(p.clone()),
                _ => {
                    return Err(format!(
                        "Function '{}' takes points, numbers and geometric objects",
                        f.name()
                    ))
                }
            })
        };
        fn item(o: Out) -> Result<Item, String> {
            Ok(match o {
                Out::Num(v) => Item::Num(Low::Const(v)),
                Out::Point(p) => Item::Point(Low::Const(p[0]), Low::Const(p[1])),
                Out::Geo(g) => Item::Geo(g),
                Out::Polygon(p) => Item::Polygon(p),
                Out::List(_) => return Err("Lists of lists aren't supported".into()),
            })
        }
        let degrees = self.degrees;
        // A function that gives a list, or a list of meeting points, works
        // on single objects only.
        if !args.iter().any(|v| v.list) {
            let one: Result<Vec<Arg>, String> = args.iter().map(|v| arg(&v.items[0])).collect();
            let out = one.and_then(|a| apply(f, &a, degrees));
            return match out {
                Ok(Out::List(items)) => match items.into_iter().map(item).collect() {
                    Ok(items) => Val::list(items),
                    Err(e) => {
                        problems.error(e);
                        Val::nan()
                    }
                },
                Ok(o) => match item(o) {
                    Ok(i) => Val {
                        items: vec![i],
                        list: false,
                    },
                    Err(e) => {
                        problems.error(e);
                        Val::nan()
                    }
                },
                Err(e) => {
                    problems.error(e);
                    Val::nan()
                }
            };
        }
        self.broadcast(&args, problems, |items| {
            let a = items
                .iter()
                .map(|i| arg(i))
                .collect::<Result<Vec<_>, _>>()?;
            match apply(f, &a, degrees)? {
                // Meeting points of each pair: the first, as a list holds
                // one item per element.
                Out::List(l) => item(l.into_iter().next().unwrap_or(Out::Point([f64::NAN; 2]))),
                o => item(o),
            }
        })
    }

    /// `polygon`, `join`, `sort` and the other functions of whole lists
    /// and points.
    fn shape(&self, f: ShapeFn, args: Vec<Val>, problems: &mut Problems) -> Val {
        let constant = |l: &Low| match l.clone().fold() {
            Low::Const(v) => Some(v),
            _ => None,
        };
        let point_of = |item: &Item| match item {
            Item::Point(a, b) => Some([constant(a)?, constant(b)?]),
            _ => None,
        };
        let point3_of = |item: &Item| match item {
            Item::Point3(a, b, c) => Some([constant(a)?, constant(b)?, constant(c)?]),
            _ => None,
        };
        // A polygon from 3D points has 3D corners.
        let polygon_of = |items: &[&Item]| -> Option<Item> {
            if items.iter().any(|i| matches!(i, Item::Point3(..))) {
                items
                    .iter()
                    .map(|i| point3_of(i))
                    .collect::<Option<Vec<_>>>()
                    .map(Item::Polygon3)
            } else {
                items
                    .iter()
                    .map(|i| point_of(i))
                    .collect::<Option<Vec<_>>>()
                    .map(Item::Polygon)
            }
        };
        match f {
            ShapeFn::Join => {
                let items = args.into_iter().flat_map(|v| v.items).collect::<Vec<_>>();
                Val::list(items)
            }
            ShapeFn::Union | ShapeFn::Intersect | ShapeFn::SetMinus => {
                let symbol = match f {
                    ShapeFn::Union => "∪",
                    ShapeFn::Intersect => "∩",
                    _ => "∖",
                };
                let numbers = |v: &Val| {
                    v.items
                        .iter()
                        .map(|i| match i {
                            Item::Num(l) => constant(l),
                            _ => None,
                        })
                        .collect::<Option<Vec<f64>>>()
                };
                let (Some(a), Some(b)) = (
                    args.first().and_then(numbers),
                    args.get(1).and_then(numbers),
                ) else {
                    problems.error(format!(
                        "{symbol} works on lists of numbers that don't depend on x or y"
                    ));
                    return Val::nan();
                };
                let has = |l: &[f64], x: f64| l.contains(&x);
                let mut out: Vec<f64> = match f {
                    ShapeFn::Union => a.iter().chain(&b).copied().collect(),
                    ShapeFn::Intersect => a.iter().copied().filter(|x| has(&b, *x)).collect(),
                    _ => a.iter().copied().filter(|x| !has(&b, *x)).collect(),
                };
                out.retain(|x| !x.is_nan());
                out.sort_by(|x, y| x.total_cmp(y));
                out.dedup();
                Val::list(out.into_iter().map(|v| Item::Num(Low::Const(v))).collect())
            }
            ShapeFn::Member => {
                let [x, list] = args.as_slice() else {
                    problems.error("∈ needs a value and a list");
                    return Val::nan();
                };
                let Some(items) = list
                    .items
                    .iter()
                    .map(|i| match i {
                        Item::Num(l) => constant(l),
                        _ => None,
                    })
                    .collect::<Option<Vec<f64>>>()
                else {
                    problems.error("∈ needs a list of numbers that don't depend on x or y");
                    return Val::nan();
                };
                let one = |item: &Item| -> Item {
                    let Item::Num(l) = item else {
                        return Item::Num(Low::Const(f64::NAN));
                    };
                    match constant(l) {
                        Some(v) if v.is_nan() => Item::Num(Low::Const(f64::NAN)),
                        Some(v) => {
                            Item::Num(Low::Const(if items.contains(&v) { 1.0 } else { 0.0 }))
                        }
                        // x varies: 1 where it equals some element.
                        None => {
                            let mut sum = Low::Const(0.0);
                            for v in &items {
                                let eq = Low::Bin(
                                    BinOp::Eq,
                                    Box::new(l.clone()),
                                    Box::new(Low::Const(*v)),
                                );
                                sum = Low::Bin(BinOp::Add, Box::new(sum), Box::new(eq));
                            }
                            let any = Low::Bin(BinOp::Gt, Box::new(sum), Box::new(Low::Const(0.0)));
                            Item::Num(any)
                        }
                    }
                };
                Val {
                    items: x.items.iter().map(one).collect(),
                    list: x.list,
                }
            }
            ShapeFn::Polygon => {
                let polygon_error =
                    "A polygon's vertices must be points that don't depend on x, y or t";
                // polygon(xs, ys) pairs up two lists of numbers.
                let numbers = |v: &Val| v.items.iter().all(|i| matches!(i, Item::Num(_)));
                if args.len() == 2 && numbers(&args[0]) && numbers(&args[1]) {
                    let paired =
                        self.broadcast(&args, problems, |items| match (items[0], items[1]) {
                            (Item::Num(a), Item::Num(b)) => Ok(Item::Point(a.clone(), b.clone())),
                            _ => Err(polygon_error.into()),
                        });
                    return self.shape(ShapeFn::Polygon, vec![paired], problems);
                }
                // A single list is the vertices of one polygon.
                if args.len() == 1 {
                    let vertices: Vec<&Item> = args[0].items.iter().collect();
                    return match polygon_of(&vertices) {
                        Some(polygon) => Val {
                            items: vec![polygon],
                            list: false,
                        },
                        None => {
                            problems.error(polygon_error);
                            Val::nan()
                        }
                    };
                }
                // Several points, any of them lists, make one polygon per
                // element.
                self.broadcast(&args, problems, |items| {
                    polygon_of(items).ok_or_else(|| polygon_error.to_owned())
                })
            }
            ShapeFn::Sort | ShapeFn::Unique => {
                let name = if f == ShapeFn::Sort { "sort" } else { "unique" };
                let keys_given = f == ShapeFn::Sort && args.len() == 2;
                if args.is_empty() || args.len() > if f == ShapeFn::Sort { 2 } else { 1 } {
                    problems.error(format!("Function '{name}' takes a list"));
                    return Val::nan();
                }
                let list = &args[0];
                if f == ShapeFn::Unique {
                    let mut seen: Vec<Item> = Vec::new();
                    for item in &list.items {
                        let key = |i: &Item| match i {
                            Item::Num(l) => constant(l).map(|v| vec![v]),
                            Item::Point(..) => point_of(i).map(|p| p.to_vec()),
                            Item::Point3(a, b, c) => {
                                Some(vec![constant(a)?, constant(b)?, constant(c)?])
                            }
                            Item::Complex(a, b) => Some(vec![constant(a)?, constant(b)?]),
                            Item::Geo(g) => Some(g.numbers()),
                            Item::Polygon(_) | Item::Polygon3(_) | Item::Dist(..) => None,
                        };
                        let Some(k) = key(item) else {
                            problems.error("Function 'unique' needs numbers or points that don't depend on x or y");
                            return Val::nan();
                        };
                        let same = |a: &[f64], b: &[f64]| {
                            a.iter()
                                .zip(b)
                                .all(|(x, y)| x == y || (x.is_nan() && y.is_nan()))
                        };
                        if !seen.iter().any(|s| key(s).is_some_and(|sk| same(&sk, &k))) {
                            seen.push(item.clone());
                        }
                    }
                    return Val::list(seen);
                }
                let keys_val = if keys_given { &args[1] } else { list };
                let keys = keys_val
                    .items
                    .iter()
                    .map(|i| match i {
                        Item::Num(l) => constant(l),
                        _ => None,
                    })
                    .collect::<Option<Vec<f64>>>();
                let Some(keys) = keys else {
                    problems.error("Function 'sort' needs numbers that don't depend on x or y");
                    return Val::nan();
                };
                let n = list.items.len().min(keys.len());
                let mut order: Vec<usize> = (0..n).collect();
                // Undefined keys go last, and equal keys keep their order.
                order.sort_by(|&a, &b| match (keys[a].is_nan(), keys[b].is_nan()) {
                    (false, false) => keys[a].total_cmp(&keys[b]),
                    (x, y) => x.cmp(&y),
                });
                Val::list(order.into_iter().map(|i| list.items[i].clone()).collect())
            }
            ShapeFn::Real | ShapeFn::Imag | ShapeFn::Conj | ShapeFn::Arg => {
                if args.len() != 1 {
                    problems.error("This function takes 1 argument");
                    return Val::nan();
                }
                self.broadcast(&args, problems, |items| {
                    let (a, b) = items[0]
                        .parts()
                        .ok_or_else(|| "This function takes a number".to_owned())?;
                    Ok(match f {
                        ShapeFn::Real => Item::Num(a),
                        ShapeFn::Imag => Item::Num(b),
                        ShapeFn::Conj => Item::complex(a, shallow(Low::Neg(Box::new(b)))),
                        _ => Item::Num(shallow(Low::Call(Builtin::Arctan, vec![b, a]))),
                    })
                })
            }
            ShapeFn::Distance | ShapeFn::Midpoint => {
                let name = if f == ShapeFn::Distance {
                    "distance"
                } else {
                    "midpoint"
                };
                // midpoint(segment), as in Desmos.
                if args.len() == 1 {
                    return self.broadcast(&args, problems, |items| match items[0] {
                        Item::Geo(crate::geometry::Geo::Segment(p, q)) => {
                            Ok(if f == ShapeFn::Distance {
                                Item::Num(Low::Const((p[0] - q[0]).hypot(p[1] - q[1])))
                            } else {
                                Item::Point(
                                    Low::Const((p[0] + q[0]) / 2.0),
                                    Low::Const((p[1] + q[1]) / 2.0),
                                )
                            })
                        }
                        _ => Err(format!("Function '{name}' takes 2 points or a segment")),
                    });
                }
                if args.len() != 2 {
                    problems.error(format!("Function '{name}' takes 2 points"));
                    return Val::nan();
                }
                self.broadcast(&args, problems, |items| match (items[0], items[1]) {
                    (Item::Point(a, b), Item::Point(c, d)) => Ok(if f == ShapeFn::Distance {
                        let dx = bin(BinOp::Sub, a.clone(), c.clone());
                        let dy = bin(BinOp::Sub, b.clone(), d.clone());
                        let sq = |l: Low| bin(BinOp::Mul, l.clone(), l);
                        Item::Num(shallow(Low::Call(
                            Builtin::Sqrt,
                            vec![bin(BinOp::Add, sq(dx), sq(dy))],
                        )))
                    } else {
                        let half = |p: &Low, q: &Low| {
                            bin(
                                BinOp::Div,
                                bin(BinOp::Add, p.clone(), q.clone()),
                                Low::Const(2.0),
                            )
                        };
                        Item::Point(half(a, c), half(b, d))
                    }),
                    _ => Err(format!("Function '{name}' takes 2 points")),
                })
            }
            ShapeFn::Geo(g) => self.geometry(g, args, problems),
            ShapeFn::Mandelbrot | ShapeFn::Julia | ShapeFn::Cobweb | ShapeFn::Bifurcation => {
                problems.error(fractal::whole_row(f));
                Val::nan()
            }
            ShapeFn::Lyapunov | ShapeFn::Orbit => {
                problems.error(format!("'{}' draws on a row of its own", chaos::name(f)));
                Val::nan()
            }
            ShapeFn::Dist(kind) => self.distribution(kind, args, problems),
            ShapeFn::Method(m) => self.method(m, args, problems),
            ShapeFn::Random => self.random(args, problems),
            ShapeFn::Shuffle => self.shuffle(args, problems),
            ShapeFn::Freq => self.freq(args, problems),
            ShapeFn::StatRow(r) => {
                problems.error(format!("'{}' draws on a row of its own", r.name()));
                Val::nan()
            }
            // Read in `lower`, from the test's own expressions.
            ShapeFn::TestValue(_) => {
                problems.error("Try T.p, T.score or T.conf(0.95).lower, with T a test");
                Val::nan()
            }
            ShapeFn::Taylor
            | ShapeFn::Riemann
            | ShapeFn::Secant
            | ShapeFn::Newton
            | ShapeFn::EpsilonDelta
            | ShapeFn::Revolve => {
                problems.error(format!("'{}' draws on a row of its own", tools::name(f)));
                Val::nan()
            }
            ShapeFn::Spline | ShapeFn::CurveFit => {
                problems.error(format!("'{}' draws on a row of its own", curvefit::name(f)));
                Val::nan()
            }
            ShapeFn::BoxFold | ShapeFn::SphereFold | ShapeFn::QPow => {
                self.fold_move(f, args, problems)
            }
        }
    }

    /// Fits `lhs \sim rhs`: the names nothing defines become parameters,
    /// set by least squares (Levenberg-Marquardt) so the two sides agree as
    /// closely as they can. Also gives the residuals.
    fn fit(&mut self, lhs: &Expr, rhs: &Expr) -> Result<(Fit, Vec<f64>), String> {
        let mut params: Vec<String> = Vec::new();
        for side in [lhs, rhs] {
            side.visit_names(&mut |n, applied| {
                let free = !self.vars.contains_key(n)
                    && !self.funcs.contains_key(n)
                    && definable(n)
                    && !(applied && self.funcs.contains_key(n))
                    && n != "i"
                    && !params.iter().any(|p| p == n);
                if free {
                    params.push(n.to_owned());
                }
            });
        }
        let holes: Vec<u32> = params.iter().map(|_| self.hole()).collect();
        let bindings: HashMap<String, Val> = params
            .iter()
            .zip(&holes)
            .map(|(p, h)| (p.clone(), Val::num(Low::Hole(*h))))
            .collect();
        let mut problems = Problems::default();
        let observed = self.lower(lhs, &HashMap::new(), NO_FREE, &mut problems);
        let diff = Expr::Sub(Box::new(lhs.clone()), Box::new(rhs.clone()));
        let diff = self.lower(&diff, &bindings, NO_FREE, &mut problems);
        if let Some(e) = problems.first_message() {
            return Err(e);
        }
        let terms: Vec<Low> = diff
            .items
            .iter()
            .map(|i| match i {
                Item::Num(l) => Ok(l.clone()),
                _ => Err("Regressions fit numbers, not points".to_owned()),
            })
            .collect::<Result<_, _>>()?;
        let residuals = |p: &[f64]| -> Vec<f64> {
            terms
                .iter()
                .map(|t| {
                    let filled = t.map_leaves(&|leaf| match leaf {
                        Low::Hole(h) => holes.iter().position(|k| k == h).map(|k| Low::Const(p[k])),
                        _ => None,
                    });
                    match filled.fold() {
                        Low::Const(v) => v,
                        _ => f64::NAN,
                    }
                })
                .collect()
        };
        let values = least_squares(&residuals, params.len())
            .ok_or("These points can't be fitted to this model")?;
        let left_over = residuals(&values);
        let observed: Vec<f64> = observed
            .constant()
            .map(|v| match v {
                Value::Number(n) => vec![n],
                Value::Numbers(ns) => ns,
                _ => Vec::new(),
            })
            .unwrap_or_default();
        let r2 = (observed.len() == left_over.len() && observed.len() > 1)
            .then(|| {
                let mean = observed.iter().sum::<f64>() / observed.len() as f64;
                let total: f64 = observed.iter().map(|v| (v - mean).powi(2)).sum();
                let unexplained: f64 = left_over.iter().map(|r| r * r).sum();
                (total > 0.0).then(|| 1.0 - unexplained / total)
            })
            .flatten();
        let residuals = (1..)
            .map(|n| format!("e_{n}"))
            .find(|n| !self.vars.contains_key(n) && !self.funcs.contains_key(n));
        let fit = Fit {
            params: params.into_iter().zip(values).collect(),
            r2,
            residuals: diff.list.then_some(residuals).flatten(),
        };
        Ok((fit, left_over))
    }

    /// A regression's row: its fit, and the model drawn as a curve when the
    /// right side reads one list, which then stands for x (y_1 \sim m x_1 + b
    /// draws y = m x + b).
    fn regression_row(&mut self, id: u64, rhs: &Expr, fit: Result<Fit, String>) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Regression);
        let fit = match fit {
            Ok(fit) => fit,
            Err(e) => {
                row.error = Some(e);
                return row;
            }
        };
        let mut lists: Vec<String> = Vec::new();
        rhs.visit_names(&mut |n, applied| {
            if !applied && !lists.iter().any(|l| l == n) && self.vars.contains_key(n) {
                lists.push(n.to_owned());
            }
        });
        let mut visiting = HashSet::new();
        lists.retain(|n| {
            self.value_of_ref(n, &mut visiting).is_ok()
                && matches!(self.values.get(n), Some(Ok(Value::Numbers(_))))
        });
        if let [list] = &lists[..] {
            let mut bindings = HashMap::new();
            bindings.insert(list.clone(), Val::num(Low::Arg(Arg::X)));
            let mut problems = Problems::default();
            let val = self.lower(rhs, &bindings, &[("x", Arg::X)], &mut problems);
            if problems.first_message().is_none() && !val.list && !val.has_points() {
                let mut error = None;
                row.curves = curves_of(&val, Axis::X, &mut error);
            }
        }
        row.fit = Some(fit);
        row
    }

    fn hole(&mut self) -> u32 {
        self.next_hole += 1;
        self.next_hole
    }

    /// A condition such as `0 < x \le 2` as a value that is 1 where every
    /// comparison holds and 0 where one fails.
    fn condition(
        &mut self,
        c: &Condition,
        bindings: &HashMap<String, Val>,
        free: Free,
        depth: usize,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Val {
        let operands: Vec<Val> = c
            .operands
            .iter()
            .map(|e| self.lower_with(e, bindings, free, depth, problems, visiting))
            .collect();
        let mut result: Option<Val> = None;
        for (i, rel) in c.relations.iter().enumerate() {
            let op = match rel {
                Relation::Lt => BinOp::Lt,
                Relation::Le => BinOp::Le,
                Relation::Gt => BinOp::Gt,
                Relation::Ge => BinOp::Ge,
                Relation::Eq => BinOp::Eq,
            };
            let cmp = self.arithmetic(op, operands[i].clone(), operands[i + 1].clone(), problems);
            result = Some(match result {
                None => cmp,
                // Both must hold: the second comparison where the first
                // does, false where it does not.
                Some(acc) => {
                    self.broadcast(&[acc, cmp], problems, |items| match (items[0], items[1]) {
                        (Item::Num(a), Item::Num(b)) => Ok(Item::Num(shallow(Low::Select(
                            Box::new(a.clone()),
                            Box::new(b.clone()),
                            Box::new(Low::Const(0.0)),
                        )))),
                        _ => Err("Points can't be compared".into()),
                    })
                }
            });
        }
        result.unwrap_or_else(Val::nan)
    }

    fn call(&self, f: Builtin, args: Vec<Val>, problems: &mut Problems) -> Val {
        let point_error = || format!("Function '{}' can't take a point", f.name());
        // length(segment) is how long it is, as in Desmos.
        if f == Builtin::Length
            && args.len() == 1
            && args[0].items.iter().any(|i| matches!(i, Item::Geo(_)))
        {
            return self.broadcast(&args, problems, |items| match items[0] {
                Item::Geo(g) => g
                    .length()
                    .map(|l| Item::Num(Low::Const(l)))
                    .ok_or_else(|| format!("A {} has no length", g.kind())),
                _ => Err("length takes a segment, vector, arc or circle".into()),
            });
        }
        let args: Vec<Val> = args.into_iter().map(|v| self.numeric(v)).collect();
        // |p|: how far the point is from the origin, as in Desmos.
        if f == Builtin::Abs
            && args.len() == 1
            && args[0]
                .items
                .iter()
                .any(|i| matches!(i, Item::Point(..) | Item::Point3(..)))
        {
            return self.broadcast(&args, problems, |items| {
                let sq = |x: &Low| bin(BinOp::Mul, x.clone(), x.clone());
                let sum = match items[0] {
                    Item::Point(a, b) => bin(BinOp::Add, sq(a), sq(b)),
                    Item::Point3(a, b, c) => bin(BinOp::Add, bin(BinOp::Add, sq(a), sq(b)), sq(c)),
                    _ => return Err("|...| takes numbers or points, not both at once".into()),
                };
                Ok(Item::Num(Low::Call(Builtin::Sqrt, vec![sum])))
            });
        }
        if f == Builtin::Length {
            // Counts points and polygons as well as numbers.
            let n: usize = args.iter().map(|v| v.items.len()).sum();
            return Val::num(Low::Const(n as f64));
        }
        if args
            .iter()
            .any(|v| v.items.iter().any(|i| matches!(i, Item::Dist(..))))
        {
            return self.call_on_dist(f, args, problems);
        }
        if matches!(
            f,
            Builtin::Cov | Builtin::Covp | Builtin::Corr | Builtin::Spearman
        ) || (matches!(f, Builtin::Quantile | Builtin::Quartile | Builtin::TScore)
            && !args.is_empty())
        {
            return self.call_on_lists(f, args, problems);
        }
        let complex = args.iter().any(Val::has_complex);
        if complex && matches!(f, Builtin::Total | Builtin::Mean) {
            // Sums and means of complex numbers add up each part.
            let (mut res, mut ims) = (Vec::new(), Vec::new());
            for item in args.iter().flat_map(|v| &v.items) {
                match item.parts() {
                    Some((a, b)) => {
                        res.push(a);
                        ims.push(b);
                    }
                    None => {
                        problems.error(point_error());
                        return Val::nan();
                    }
                }
            }
            return Val {
                items: vec![Item::complex(
                    shallow(Low::Call(f, res)),
                    shallow(Low::Call(f, ims)),
                )],
                list: false,
            };
        }
        if complex && args.len() == 1 && has_complex_form(f) {
            return self.broadcast(&args, problems, |items| {
                let (a, b) = items[0].parts().ok_or_else(point_error)?;
                complex_call(f, a, b).expect("has a complex form")
            });
        }
        if complex {
            problems.error(format!(
                "Function '{}' doesn't take complex numbers yet",
                f.name()
            ));
            return Val::nan();
        }
        if f.takes_list() {
            // total([1, 2, 3]) and max(a, b) both reduce every element.
            let mut flat = Vec::new();
            for v in &args {
                for item in &v.items {
                    match item {
                        Item::Num(l) => flat.push(l.clone()),
                        _ => {
                            problems.error(point_error());
                            return Val::nan();
                        }
                    }
                }
            }
            if flat.is_empty() {
                return Val::num(Low::Const(f.eval(&[])));
            }
            return Val::num(shallow(Low::Call(f, flat)));
        }
        self.broadcast(&args, problems, |items| {
            let mut lows = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Item::Num(l) => lows.push(l.clone()),
                    _ => return Err(point_error()),
                }
            }
            Ok(Item::Num(shallow(Low::Call(f, lows))))
        })
    }

    fn resolve_name(
        &mut self,
        name: &str,
        bindings: &HashMap<String, Val>,
        free: Free,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Val {
        if let Some(v) = bindings.get(name) {
            // r and θ in a relation stand for expressions of x and y; a
            // function's parameter named x holding a number does not count.
            let reads_plane = v.items.iter().any(|i| match i {
                Item::Num(l) => l.uses_arg(),
                Item::Point(a, b) | Item::Complex(a, b) => a.uses_arg() || b.uses_arg(),
                Item::Point3(a, b, c) => a.uses_arg() || b.uses_arg() || c.uses_arg(),
                Item::Dist(_, ps) => ps.iter().any(Low::uses_arg),
                Item::Polygon(_) | Item::Polygon3(_) | Item::Geo(_) => false,
            });
            if let Some(g) = GRAPH_VARIABLES.iter().find(|g| **g == name) {
                if reads_plane {
                    problems.used.push(g);
                }
            }
            return v.clone();
        }
        if let Some((n, arg)) = free.iter().find(|(n, _)| *n == name) {
            problems.used.push(n);
            return Val::num(Low::Arg(*arg));
        }
        if let Some((_, v)) = CONSTANTS.iter().find(|(c, _)| *c == name) {
            return Val::num(Low::Const(*v));
        }
        if self.vars.contains_key(name) {
            let value = self.value_of(name, visiting);
            self.record(Read::Var(name.to_owned()));
            return match value {
                Ok(v) => Val::from_value(&v),
                Err(e) => {
                    problems.error(e);
                    Val::nan()
                }
            };
        }
        if let Some(f) = self.funcs.get(name).cloned() {
            // Worked out again if f stops being a function.
            self.record(Read::Func(name.to_owned(), f));
            problems.error(format!("'{name}' is a function; give it an argument"));
            return Val::nan();
        }
        self.record(Read::Missing(name.to_owned()));
        // i is the imaginary unit unless a row defines it.
        if name == "i" {
            return Val {
                items: vec![Item::Complex(Low::Const(0.0), Low::Const(1.0))],
                list: false,
            };
        }
        if GRAPH_VARIABLES.contains(&name) {
            problems.error(match name {
                "x" | "y" => "Variables can't depend on x or y".to_owned(),
                _ => format!("'{name}' can only be used in polar graphs, like r = 2θ"),
            });
            return Val::nan();
        }
        problems.missing(name);
        Val::nan()
    }
}

/// Compiles each number in `val`, recording the first failure.
fn compile_all<T>(val: &Val, error: &mut Option<String>, make: impl Fn(Program) -> T) -> Vec<T> {
    let mut out = Vec::new();
    for item in &val.items {
        if let Item::Num(low) = item {
            match Program::compile(low) {
                Ok(p) => out.push(make(p)),
                Err(e) => {
                    *error = Some(e);
                    return Vec::new();
                }
            }
        }
    }
    out
}

/// A table column's numbers: a list padded or cut to the table's length,
/// or one number repeated down it.
fn numbers_of(v: &Value, rows: usize, error: &mut Option<String>) -> Option<Vec<f64>> {
    match v {
        Value::Number(n) => Some(vec![*n; rows]),
        Value::Numbers(ns) => {
            let mut ns = ns.clone();
            ns.resize(rows, f64::NAN);
            Some(ns)
        }
        Value::Point(..) | Value::Points(_) | Value::Point3(_) | Value::Points3(_) => {
            *error = Some("Table cells hold numbers, not points".into());
            None
        }
        Value::Polygon(_) | Value::Polygons(_) | Value::Polygon3(_) | Value::Polygons3(_) => {
            *error = Some("Table cells hold numbers, not polygons".into());
            None
        }
        Value::Dist(_) => {
            *error = Some("Table cells hold numbers, not distributions".into());
            None
        }
        Value::Geo(_) | Value::Geos(_) => {
            *error = Some("Table cells hold numbers, not geometric objects".into());
            None
        }
        Value::Complex(..) | Value::Complexes(_) => {
            *error = Some("Table cells hold real numbers".into());
            None
        }
    }
}

fn points_of(v: &Value) -> Vec<[f64; 2]> {
    let finite = |p: &[f64; 2]| p[0].is_finite() && p[1].is_finite();
    match v {
        Value::Point(a, b) => [[*a, *b]].into_iter().filter(finite).collect(),
        Value::Points(ps) => ps.iter().copied().filter(finite).collect(),
        _ => Vec::new(),
    }
}

fn points3_of(v: &Value) -> Vec<[f64; 3]> {
    let finite = |p: &[f64; 3]| p.iter().all(|c| c.is_finite());
    match v {
        Value::Point3(p) => [*p].into_iter().filter(finite).collect(),
        Value::Points3(ps) => ps.iter().copied().filter(finite).collect(),
        _ => Vec::new(),
    }
}

fn polygons3_of(v: &Value) -> Vec<Vec<[f64; 3]>> {
    match v {
        Value::Polygon3(p) => vec![p.clone()],
        Value::Polygons3(ps) => ps.clone(),
        _ => Vec::new(),
    }
}

fn polygons_of(v: &Value) -> Vec<Vec<[f64; 2]>> {
    match v {
        Value::Polygon(p) => vec![p.clone()],
        Value::Polygons(ps) => ps.clone(),
        _ => Vec::new(),
    }
}

/// A list or point of plain numbers, which shows no value under its row.
fn is_literal(e: &Expr) -> bool {
    match e {
        Expr::List(items) => items.iter().all(is_literal),
        Expr::Point(a, b) => a.as_literal().is_some() && b.as_literal().is_some(),
        Expr::Point3(a, b, c) => [a, b, c].iter().all(|e| e.as_literal().is_some()),
        other => other.as_literal().is_some(),
    }
}

/// For a statement with derivatives of y in it, as `y'' = -y`, the
/// highest; 0 when it has only x' and y' as in a system. None when it is no
/// differential equation.
pub(crate) fn ode_order(statement: &Statement) -> Option<usize> {
    let mut order: Option<usize> = None;
    let mut see = |name: &str, _: bool| {
        if let Some(primes) = name.strip_prefix(['x', 'y', 'z']) {
            if !primes.is_empty() && primes.chars().all(|c| c == '\'') {
                let n = if name.starts_with('y') {
                    primes.len()
                } else {
                    0
                };
                order = Some(order.map_or(n, |o| o.max(n)));
            }
        }
    };
    match statement {
        Statement::Expr(e) => e.visit_names(&mut see),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            a.visit_names(&mut see);
            b.visit_names(&mut see);
        }
        Statement::Chain(c) => c.operands.iter().for_each(|e| e.visit_names(&mut see)),
    }
    // A system's y' counts as order 0, as its x' does.
    order.map(|o| if is_system_statement(statement) { 0 } else { o })
}

fn is_system_statement(statement: &Statement) -> bool {
    let Statement::Relation(a, _, b) = statement else {
        return false;
    };
    let is = |e: &Expr| matches!(e, Expr::Point(p, q) if is_var(p, "x'") && is_var(q, "y'"));
    is(a) || is(b) || is_system3(a) || is_system3(b)
}

fn is_system3_statement(statement: &Statement) -> bool {
    matches!(statement, Statement::Relation(a, _, b) if is_system3(a) || is_system3(b))
}

/// `(x', y', z')`, the left side of a system in three unknowns.
fn is_system3(e: &Expr) -> bool {
    matches!(e, Expr::Point3(p, q, r) if is_var(p, "x'") && is_var(q, "y'") && is_var(r, "z'"))
}

fn is_var(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Var(n) if n == name)
}

const SEEDS_HINT: &str = "Initial points are written like (0, 1) or [(0, 1), (2, -1)]";

/// Undefined names that Desmos would offer as sliders.
/// The values of `n` parameters that make the residuals smallest in the
/// least-squares sense, by Levenberg-Marquardt from a few starting points.
/// None when no start gets anywhere finite.
fn least_squares(residuals: &dyn Fn(&[f64]) -> Vec<f64>, n: usize) -> Option<Vec<f64>> {
    let cost = |p: &[f64]| -> f64 {
        let c: f64 = residuals(p).iter().map(|r| r * r).sum();
        if c.is_nan() {
            f64::INFINITY
        } else {
            c
        }
    };
    // The normal equations at `p`: J^T J and J^T r, with the Jacobian by
    // differences of step `h(p_k)`, forward or central.
    let normal = |p: &[f64], central: bool| -> (Vec<Vec<f64>>, Vec<f64>) {
        let r = residuals(p);
        let jacobian: Vec<Vec<f64>> = (0..n)
            .map(|k| {
                let h = if central { 1e-5 } else { 1e-7 } * p[k].abs().max(1.0);
                let mut q = p.to_vec();
                q[k] += h;
                let up = residuals(&q);
                let down = if central {
                    q[k] -= 2.0 * h;
                    residuals(&q)
                } else {
                    r.clone()
                };
                let width = if central { 2.0 * h } else { h };
                up.iter().zip(&down).map(|(a, b)| (a - b) / width).collect()
            })
            .collect();
        let mut a = vec![vec![0.0; n]; n];
        let mut g = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                a[i][j] = jacobian[i]
                    .iter()
                    .zip(&jacobian[j])
                    .map(|(x, y)| x * y)
                    .sum();
            }
            g[i] = jacobian[i].iter().zip(&r).map(|(x, y)| x * y).sum();
        }
        (a, g)
    };
    let solve = |start: f64| -> (Vec<f64>, f64) {
        let mut p = vec![start; n];
        let mut c = cost(&p);
        let mut lambda = 1e-3;
        for _ in 0..200 {
            let (a, g) = normal(&p, false);
            let mut improved = false;
            for _ in 0..30 {
                let mut damped = a.clone();
                for (i, row) in damped.iter_mut().enumerate() {
                    row[i] += lambda * a[i][i].max(1e-12);
                }
                let Some(step) = gauss(damped, g.iter().map(|v| -v).collect()) else {
                    lambda *= 10.0;
                    continue;
                };
                let q: Vec<f64> = p.iter().zip(&step).map(|(a, b)| a + b).collect();
                let cq = cost(&q);
                if cq < c {
                    let gain = c - cq;
                    p = q;
                    c = cq;
                    lambda = (lambda / 3.0).max(1e-12);
                    improved = gain > 1e-15 * c.max(1e-300);
                    break;
                }
                lambda *= 4.0;
            }
            if !improved {
                break;
            }
        }
        (p, c)
    };
    let mut best: Option<(Vec<f64>, f64)> = None;
    for start in [1.0, 0.1, -1.0, 10.0] {
        let (p, c) = solve(start);
        if c.is_finite() && best.as_ref().is_none_or(|b| c < b.1) {
            best = Some((p, c));
        }
        // A near-perfect fit needs no other start.
        if best.as_ref().is_some_and(|b| b.1 < 1e-20) {
            break;
        }
    }
    // Finish with plain Gauss-Newton steps on a central-difference Jacobian,
    // which land a model linear in its parameters on the exact answer.
    let (mut p, mut c) = best?;
    for _ in 0..8 {
        let (a, g) = normal(&p, true);
        let Some(step) = gauss(a, g.iter().map(|v| -v).collect()) else {
            break;
        };
        let q: Vec<f64> = p.iter().zip(&step).map(|(a, b)| a + b).collect();
        let cq = cost(&q);
        // Near the minimum the cost is flat to rounding, so a step that
        // leaves it the same to 12 digits still counts.
        if cq.is_nan() || cq > c * (1.0 + 1e-12) {
            break;
        }
        let settled = q == p;
        (p, c) = (q, cq);
        if settled {
            break;
        }
    }
    Some(p)
}

/// Solves `a x = b` by Gaussian elimination with partial pivoting.
fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs().is_nan() || a[pivot][col].abs() <= 1e-300 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            let (top, rest) = a.split_at_mut(row);
            for (x, &y) in rest[0][col..].iter_mut().zip(&top[col][col..]) {
                *x -= f * y;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| a[i][k] * x[k]).sum();
        x[i] = (b[i] - s) / a[i][i];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

fn slider_names(missing: &[String]) -> Vec<String> {
    missing.iter().filter(|m| definable(m)).cloned().collect()
}

/// Turns the shaded regions of an inequality analysed in space into
/// translucent solids.
fn solids(mut row: RowAnalysis) -> RowAnalysis {
    for region in std::mem::take(&mut row.regions) {
        row.implicits3.push(Implicit3 {
            program: region.program,
            shade: Some(region.compare),
        });
    }
    row
}

/// Whether a chain of comparisons runs upward (`<`, `≤`), downward, or
/// (None) both ways.
fn direction(c: &Condition) -> Option<bool> {
    if c.relations
        .iter()
        .all(|r| matches!(r, Relation::Lt | Relation::Le))
    {
        Some(true)
    } else if c
        .relations
        .iter()
        .all(|r| matches!(r, Relation::Gt | Relation::Ge))
    {
        Some(false)
    } else {
        None
    }
}

const EVERYWHERE: &str = "This is true everywhere, so there's nothing to draw.";

/// Whether an equation's left side minus its right is 0 wherever it's
/// defined, as `x^2 + y^2 = r^2` is (r is the distance from the origin):
/// there is no curve, and tracing one draws noise.
fn zero_everywhere(program: &Program) -> bool {
    let mut defined = 0;
    for i in 0..23 {
        let x = -9.3 + 0.83 * i as f64;
        let y = 7.1 - 0.61 * ((i * 7) % 23) as f64;
        let v = program.eval2(x, y);
        if v.is_nan() {
            continue;
        }
        if v.abs() > 1e-9 * (1.0 + x.abs() + y.abs()).powi(4) {
            return false;
        }
        defined += 1;
    }
    defined >= 8
}

/// What a comparison with nothing to plot comes to: `true` or `false`
/// (a list of them for a list), or undefined where a side is. Each constant
/// is the left side minus the right.
fn truth_latex(constants: &[Option<f64>], compare: Compare) -> String {
    let word = |c: &Option<f64>| match c {
        Some(v) if v.is_finite() => {
            // Rounding in the subtraction shouldn't make 0.1+0.2=0.3 false.
            let v = if v.abs() < 1e-12 { 0.0 } else { *v };
            if compare.holds(v) {
                "\\text{true}"
            } else {
                "\\text{false}"
            }
        }
        _ => "\\operatorname{undefined}",
    };
    match constants {
        [one] => word(one).to_owned(),
        many => format!(
            "\\left[{}\\right]",
            many.iter().map(word).collect::<Vec<_>>().join(",")
        ),
    }
}

/// Splits restrictions off an expression: `f\{0 \le x \le 1\}` is `f`
/// where `0 ≤ x ≤ 1`.
fn peel_restrictions(e: &Expr, conditions: &mut Vec<Condition>) -> Expr {
    // The parser writes `f\{c\}` as f times `\{c: 1\}`.
    let restriction = |e: &Expr| match e {
        Expr::Piecewise(branches, None)
            if branches.len() == 1 && matches!(branches[0].1, Expr::Num(n) if n == 1.0) =>
        {
            Some(branches[0].0.clone())
        }
        _ => None,
    };
    match e {
        Expr::Mul(a, b) if restriction(b).is_some() => {
            conditions.push(restriction(b).expect("checked"));
            peel_restrictions(a, conditions)
        }
        // Written last, a restriction binds to the last term, but in Desmos
        // it restricts the whole row.
        Expr::Add(a, b) => Expr::Add(a.clone(), Box::new(peel_restrictions(b, conditions))),
        Expr::Sub(a, b) => Expr::Sub(a.clone(), Box::new(peel_restrictions(b, conditions))),
        Expr::Piecewise(branches, None) if branches.len() == 1 => {
            conditions.push(branches[0].0.clone());
            peel_restrictions(&branches[0].1, conditions)
        }
        other => other.clone(),
    }
}

/// A number worked out while explaining an undefined answer, with the form
/// that first made it undefined, such as `\frac{1}{0}`.
type Traced = (f64, Option<String>);

/// How deep `Env::trace` follows function calls and variables.
const TRACE_DEPTH: usize = 32;

/// `\frac{n}{0}`.
fn over_zero(n: f64) -> String {
    let sign = if n < 0.0 { "-" } else { "" };
    format!(
        "{sign}\\frac{{{}}}{{0}}",
        crate::format::value_latex(n.abs())
    )
}

/// A call to a built-in function written as LaTeX, as in `\ln\left(0\right)`.
fn call_latex(f: Builtin, args: &[f64]) -> String {
    let parts: Vec<String> = args
        .iter()
        .map(|a| crate::format::value_latex(*a))
        .collect();
    let joined = parts.join(",");
    match f {
        Builtin::Sqrt => return format!("\\sqrt{{{joined}}}"),
        Builtin::Factorial => return format!("\\left({joined}\\right)!"),
        _ => {}
    }
    const COMMANDS: &[&str] = &[
        "sin", "cos", "tan", "csc", "sec", "cot", "arcsin", "arccos", "arctan", "sinh", "cosh",
        "tanh", "csch", "sech", "coth", "ln", "log", "exp",
    ];
    let name = f.name();
    let head = match name {
        "Γ" => "\\Gamma".to_owned(),
        "ψ" => "\\psi".to_owned(),
        "ζ" => "\\zeta".to_owned(),
        n if COMMANDS.contains(&n) => format!("\\{n}"),
        n if n.chars().count() == 1 => n.to_owned(),
        n => format!("\\operatorname{{{n}}}"),
    };
    format!("{head}\\left({joined}\\right)")
}

/// The form that makes a built-in function undefined at `args`, all of them
/// finite numbers, when its answer `v` is not a finite number. None when the
/// answer only overflowed, as e^1000 does.
fn call_form(f: Builtin, args: &[f64], v: f64) -> Option<String> {
    let x = args.first().copied().unwrap_or(f64::NAN);
    match f {
        // tan = sin/cos and cot = cos/sin, so at a pole they are ±1/0.
        Builtin::Tan => Some(over_zero(crate::builtins::sin(x))),
        Builtin::Cot => Some(over_zero(crate::builtins::cos(x))),
        Builtin::Sec | Builtin::Csc => Some(over_zero(1.0)),
        Builtin::Exp | Builtin::Sinh | Builtin::Cosh if v.is_infinite() => None,
        Builtin::Factorial | Builtin::Gamma if v.is_infinite() && x > 0.0 => None,
        _ => Some(call_latex(f, args)),
    }
}

/// A binary operation on traced numbers: the first form that went
/// undefined is carried along until the answer is a number again.
fn trace_op(op: BinOp, a: Traced, b: Traced) -> Traced {
    let v = op.apply(a.0, b.0);
    if v.is_finite() {
        return (v, None);
    }
    if let Some(form) = a.1.or(b.1) {
        return (v, Some(form));
    }
    if !(a.0.is_finite() && b.0.is_finite()) {
        return (v, None);
    }
    let form = match op {
        BinOp::Div if b.0 == 0.0 => Some(over_zero(a.0)),
        // 0^-n is 1/0^n.
        BinOp::Pow if a.0 == 0.0 && b.0 < 0.0 => Some(over_zero(1.0)),
        BinOp::Pow if v.is_nan() => Some(format!(
            "\\left({}\\right)^{{{}}}",
            crate::format::value_latex(a.0),
            crate::format::value_latex(b.0)
        )),
        _ => None,
    };
    (v, form)
}

impl Env {
    /// Why a row's number came out undefined: the form where it first went
    /// undefined, such as `\frac{1}{0}` for tan(π/2). None when the number
    /// only overflowed, or the row uses something this can't follow.
    fn undefined_form(&mut self, e: &Expr) -> Option<String> {
        let (v, form) = self.trace(e, &[], 0)?;
        if v.is_finite() {
            return None;
        }
        form
    }

    /// Works `e` out again as a plain number, noting the form of anything
    /// that goes undefined on the way. Only run on a row whose answer is
    /// already known to be undefined, so it favours being simple over fast.
    fn trace(&mut self, e: &Expr, scope: &[(String, Traced)], depth: usize) -> Option<Traced> {
        if depth > TRACE_DEPTH {
            return None;
        }
        if let Some(m) =
            e.product_power(&|n| self.funcs.contains_key(n) && !scope.iter().any(|(s, _)| s == n))
        {
            return self.trace(&m, scope, depth);
        }
        Some(match e {
            Expr::Num(v) => (*v, None),
            Expr::Var(name) => {
                if let Some((_, v)) = scope.iter().rev().find(|(n, _)| n == name) {
                    return Some(v.clone());
                }
                if let Some((_, v)) = CONSTANTS.iter().find(|(c, _)| c == name) {
                    return Some((*v, None));
                }
                if !self.vars.contains_key(name) {
                    return None;
                }
                let n = match self.value_of(name, &mut HashSet::new()).ok()? {
                    Value::Number(n) => n,
                    _ => return None,
                };
                if n.is_finite() {
                    (n, None)
                } else {
                    let body = self.vars.get(name)?.clone();
                    let form = self.trace(&body, &[], depth + 1).and_then(|t| t.1);
                    (n, form)
                }
            }
            Expr::Neg(a) => {
                let (v, form) = self.trace(a, scope, depth)?;
                (-v, form)
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b) => {
                let op = match e {
                    Expr::Add(..) => BinOp::Add,
                    Expr::Sub(..) => BinOp::Sub,
                    Expr::Mul(..) => BinOp::Mul,
                    Expr::Div(..) => BinOp::Div,
                    _ => BinOp::Pow,
                };
                let a = self.trace(a, scope, depth)?;
                let b = self.trace(b, scope, depth)?;
                trace_op(op, a, b)
            }
            Expr::Factorial(a) => {
                let a = self.trace(a, scope, depth)?;
                self.trace_call(Builtin::Factorial, vec![a])
            }
            Expr::Call(f, args) => {
                if f.reads_whole_list() {
                    return None;
                }
                let mut traced = Vec::with_capacity(args.len());
                for a in args {
                    traced.push(self.trace(a, scope, depth)?);
                }
                self.trace_call(*f, traced)
            }
            // A recursive function's calls aren't followed.
            Expr::Apply(name, _) if self.recursive.contains(name) => return None,
            Expr::Apply(name, args) => {
                if let Some(f) = self.funcs.get(name).cloned() {
                    if f.params.len() != args.len() {
                        return None;
                    }
                    let mut inner = Vec::with_capacity(args.len());
                    for (p, a) in f.params.iter().zip(args) {
                        inner.push((p.clone(), self.trace(a, scope, depth)?));
                    }
                    return self.trace(&f.body, &inner, depth + 1);
                }
                // `a(x+1)` with no function a is a product.
                let [arg] = &args[..] else {
                    return None;
                };
                let a = self.trace(&Expr::Var(name.clone()), scope, depth)?;
                let b = self.trace(arg, scope, depth)?;
                trace_op(BinOp::Mul, a, b)
            }
            Expr::Piecewise(branches, otherwise) => {
                for (condition, value) in branches {
                    let mut operands = Vec::with_capacity(condition.operands.len());
                    for o in &condition.operands {
                        operands.push(self.trace(o, scope, depth)?);
                    }
                    if let Some(bad) = operands.iter().find(|o| o.0.is_nan()) {
                        return Some((f64::NAN, bad.1.clone()));
                    }
                    let holds = condition.relations.iter().enumerate().all(|(i, r)| {
                        let op = match r {
                            Relation::Eq => BinOp::Eq,
                            Relation::Lt => BinOp::Lt,
                            Relation::Gt => BinOp::Gt,
                            Relation::Le => BinOp::Le,
                            Relation::Ge => BinOp::Ge,
                        };
                        op.apply(operands[i].0, operands[i + 1].0) == 1.0
                    });
                    if holds {
                        return self.trace(value, scope, depth);
                    }
                }
                match otherwise {
                    Some(o) => self.trace(o, scope, depth)?,
                    None => (f64::NAN, None),
                }
            }
            _ => return None,
        })
    }

    fn trace_call(&self, f: Builtin, args: Vec<Traced>) -> Traced {
        let values: Vec<f64> = args.iter().map(|a| a.0).collect();
        let v = f.eval(&values);
        if v.is_finite() {
            return (v, None);
        }
        if let Some(form) = args.into_iter().find_map(|a| a.1) {
            return (v, Some(form));
        }
        if !values.iter().all(|a| a.is_finite()) {
            return (v, None);
        }
        (v, call_form(f, &values, v))
    }
}
/// `e` with each `f(a)` whose `f` isn't a function (`is_product`) read as
/// the product f·a, as Desmos does.
fn products(e: &Expr, is_product: &dyn Fn(&str) -> bool) -> Expr {
    let b = |x: &Expr| Box::new(products(x, is_product));
    if let Some(m) = e.product_power(&|n| !is_product(n)) {
        return products(&m, is_product);
    }
    match e {
        Expr::Apply(name, args) if args.len() == 1 && is_product(name) => {
            Expr::Mul(Box::new(Expr::Var(name.clone())), b(&args[0]))
        }
        Expr::Apply(name, args) => Expr::Apply(
            name.clone(),
            args.iter().map(|a| products(a, is_product)).collect(),
        ),
        Expr::Neg(a) => Expr::Neg(b(a)),
        Expr::Factorial(a) => Expr::Factorial(b(a)),
        Expr::Add(x, y) => Expr::Add(b(x), b(y)),
        Expr::Sub(x, y) => Expr::Sub(b(x), b(y)),
        Expr::Mul(x, y) => Expr::Mul(b(x), b(y)),
        Expr::Div(x, y) => Expr::Div(b(x), b(y)),
        Expr::Pow(x, y) => Expr::Pow(b(x), b(y)),
        Expr::Call(f, args) => {
            Expr::Call(*f, args.iter().map(|a| products(a, is_product)).collect())
        }
        other => other.clone(),
    }
}
