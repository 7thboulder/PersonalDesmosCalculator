//! Pure graphing math with no GPU or window dependencies, so it can be unit
//! tested anywhere and reused by every backend.

pub mod controls;
pub mod grid;
pub mod implicit;
pub mod loggrid;
pub mod ode;
pub mod poi;
pub mod sample;
pub mod scene;
pub mod shader;
pub mod tess;
pub mod text;
pub mod three;
pub mod vector;
pub mod viewport;

pub use grid::{AxisSteps, AxisText, GridSettings, NormalText};
pub use implicit::{trace_implicit, Field};
pub use ode::{Axes, Equation};
pub use poi::{
    curve_pois, implicit_intersections, implicit_pois, intersections, parametric_intersections,
    parametric_pois, point_text, Poi, PoiKind,
};
pub use sample::{sample_parametric, Axis};
pub use scene::{
    build_scene, build_scene_cached, ColorMap, Curve, Implicit, LineCache, Mark, MarkKind,
    Parametric, Plot, PointStyle, Points, Polygon, Scene, SlopeField,
};
pub use tess::{LineStyle, Vertex};
pub use text::TextAtlas;
pub use three::{Mesh, View3};
pub use viewport::Viewport;
