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

mod calls;
mod chaos;
mod curvefit;
mod fast;
mod fractal;
mod fractal3;
mod lower;
mod optics;
pub mod pdesim;
mod pipeline;
mod probability;
mod row_kinds;
mod rows;
mod shapes;
mod statistics;
mod tools;
mod trace;
mod util;
mod values;
pub use chaos::{Lyapunov, SectionInput, SectionOut};
pub use fractal::{reads as recurrence_reads, Fractal, Power, Recurrence};
pub use fractal3::{reads3 as recurrence3_reads, Bulb, Recurrence3};
pub use optics::OpticsFn;
pub(crate) use pipeline::kronecker_parts;
use pipeline::*;
pub use statistics::{set_random_seed, StatKind, StatOptions, StatsOut};
pub use tools::{ToolOptions, RIEMANN_METHODS};
use trace::*;
pub(crate) use util::ode_order;
use util::*;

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
    /// For `rref(A)`: each row operation of the reduction, as LaTeX (the
    /// first, before any, is empty), and the one whose matrix is shown.
    pub steps: Vec<String>,
    pub step: usize,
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
            steps: Vec::new(),
            step: 0,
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
}
