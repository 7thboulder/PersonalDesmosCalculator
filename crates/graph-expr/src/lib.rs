//! The expression engine: reads each row's LaTeX the way Desmos does,
//! resolves names across rows, and compiles curves into fast programs.

pub mod analyze;
pub mod ast;
pub mod builtins;
pub mod calculus;
pub mod cas;
pub mod chaos;
pub mod check;
pub mod colors;
pub mod compile;
pub mod dots;
mod fastsum;
pub mod format;
pub mod geometry;
pub mod interval;
pub mod lexer;
pub mod limit;
pub mod logic;
pub mod matrix;
pub mod nbody;
pub mod parser;
pub mod physics;
pub mod practice;
pub mod recursion;
pub mod series;
pub mod special;
pub mod stats;
pub mod subscripts;
pub mod symbolic;
pub mod units;
pub mod wgsl;

pub use analyze::pdesim::{self, PdeSim};
pub use analyze::{
    analyze, analyze_angles, analyze_cached, analyze_mode, recurrence3_reads, recurrence_reads,
    set_random_seed, Axis, Bulb, Cache, ColumnAnalysis, ColumnInput, Compare, ComplexPlot, Curve,
    Curve3, Fit, Fractal, Implicit3, Lyapunov, Mode, Move, NewValue, Ode, ParamSurface, Parameter,
    Parametric, Power, Recurrence, Recurrence3, Region, RowAnalysis, RowInput, RowKind,
    SectionInput, SectionOut, Seed, Spike, StatKind, StatOptions, StatsOut, Surface, ToolOptions,
    Value, MAX_ODE_ORDER, RIEMANN_METHODS,
};
pub use compile::Program;
pub use interval::Interval;
pub use matrix::{Ink, Matrix, Stroke};
pub use parser::parse;
