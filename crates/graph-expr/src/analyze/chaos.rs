//! The chaos tools' rows and settings:
//!
//! - a Poincaré section on a differential equation's row: where each
//!   solution is every period T of a forced equation, or each time it
//!   crosses a surface such as z = 27, drawn as dots;
//! - trajectories of a system in x, y and z, drawn in a 3D graph;
//! - `lyapunov(f)`: the Lyapunov exponent of x → f(r, x) for each r along
//!   the x axis (positive where the map is chaotic), or of x → f(x) as a
//!   number with `lyapunov(f, x_0)`;
//! - `orbit(F, P_0, n)`: the points a map F(x, y) = (…, …) visits from
//!   P₀, or the values (n, xₙ) of x → f(x).

use super::*;
use crate::chaos::{self, Cut};

/// A differential equation's Poincaré section, as the panel sends it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionInput {
    /// Sample every period of the independent variable (`latex` is the
    /// period), rather than where `latex`, an equation in the row's
    /// quantities such as `z = 27`, is crossed.
    pub every: bool,
    pub latex: String,
    /// How many points to collect from each start; empty for the default.
    pub points: String,
}

/// What a differential equation's section came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionOut {
    /// Every point found, each all of the row's quantities (the
    /// independent variable, then the state), from every start.
    pub points: Vec<Vec<f64>>,
    pub error: Option<String>,
}

/// `lyapunov(f)`: the exponent of x → f(r, x) from x = `start`, for each r
/// along the x axis. The program reads r as `Arg::X` and x as `Arg::Y`.
#[derive(Clone, Debug, PartialEq)]
pub struct Lyapunov {
    pub program: Program,
    pub start: f64,
}

/// Whether `f` draws a whole row.
pub(super) fn draws_row(f: ShapeFn) -> bool {
    matches!(f, ShapeFn::Lyapunov | ShapeFn::Orbit)
}

pub(super) fn name(f: ShapeFn) -> &'static str {
    match f {
        ShapeFn::Lyapunov => "lyapunov",
        _ => "orbit",
    }
}

/// Where a lyapunov() orbit starts when the row doesn't say: not 0.5, which
/// the logistic map sends straight to its fixed point 0 at r = 4, nor a
/// short decimal like 0.3, which lands exactly on its unstable fixed point
/// at r = 10/3 and stays there (a false spike).
const LYAPUNOV_START: f64 = std::f64::consts::PI / 10.0;
/// The most points a trajectory in space is drawn with.
const MAX_TRAJECTORY: usize = 400_000;

impl Env {
    /// A differential equation's section, from its seeds: one set of points
    /// per start, none when the row asks for no section.
    pub(super) fn read_section(&mut self, input: &RowInput, row: &mut RowAnalysis) {
        let Some(section) = &input.section else {
            return;
        };
        let mut out = SectionOut::default();
        match self.section_points(section, row) {
            Ok(points) => out.points = points,
            Err(e) => out.error = Some(e),
        }
        row.section = Some(out);
    }

    fn section_points(
        &mut self,
        section: &SectionInput,
        row: &RowAnalysis,
    ) -> Result<Vec<Vec<f64>>, String> {
        if row.error.is_some() || row.odes.is_empty() {
            return Ok(Vec::new());
        }
        let points = match section.points.trim() {
            "" => chaos::SECTION_POINTS,
            latex => match self.setting_number(latex)? {
                Some(n) if n >= 1.0 => (n.round() as usize).min(chaos::MAX_SECTION_POINTS),
                Some(_) => return Err("A section needs 1 point or more".into()),
                None => return Ok(Vec::new()),
            },
        };
        let latex = section.latex.trim();
        let names = &row.ode_names;
        let mut period = None;
        let mut surface = None;
        if section.every {
            if latex.is_empty() {
                return Err(format!(
                    "Type the period: the section shows where each solution is every period in {}",
                    names[0]
                ));
            }
            match self.setting_number(latex)? {
                Some(t) if t.is_finite() && t > 0.0 => period = Some(t),
                Some(_) => return Err("The period must be more than 0".into()),
                None => return Ok(Vec::new()),
            }
        } else {
            if latex.is_empty() {
                let example = if names.len() == 4 { "z=27" } else { "y=0" };
                return Err(format!(
                    "Type the surface the solutions cross, such as {example}"
                ));
            }
            match self.surface(latex, names)? {
                Some(p) => surface = Some(p),
                None => return Ok(Vec::new()),
            }
        }
        let g = |q: &[f64]| {
            surface
                .as_ref()
                .map_or(f64::NAN, |p: &Program| p.eval_n(q[0], &q[1..]))
        };
        let cut = match period {
            Some(t) => Cut::Every(t),
            None => Cut::Where(&g),
        };
        let mut all = Vec::new();
        for ode in &row.odes {
            let Some(flow) = ode.flow() else {
                return Err("Sections need the equation solved for its highest derivative".into());
            };
            let found: Vec<Vec<Vec<f64>>> = std::thread::scope(|s| {
                let jobs: Vec<_> = row
                    .seeds
                    .iter()
                    .map(|seed| {
                        let flow = &flow;
                        let cut = &cut;
                        s.spawn(move || {
                            let q = &seed.state;
                            if q.iter().all(|v| v.is_finite()) {
                                chaos::section(flow.as_ref(), q[0], &q[1..], cut, points)
                            } else {
                                Vec::new()
                            }
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .map(|j| j.join().unwrap_or_default())
                    .collect()
            });
            all.extend(found.into_iter().flatten());
        }
        Ok(all)
    }

    /// A constant typed in a setting, or None when it reads an undefined
    /// name.
    fn setting_number(&mut self, latex: &str) -> Result<Option<f64>, String> {
        let Statement::Expr(e) = parse(latex)? else {
            return Err("Type a number".into());
        };
        let mut problems = Problems::default();
        let val = self.lower(&e, &HashMap::new(), NO_FREE, &mut problems);
        if !problems.missing.is_empty() {
            return Ok(None);
        }
        if let Some(m) = problems.first_message() {
            return Err(m);
        }
        match val.constant() {
            Some(Value::Number(v)) => Ok(Some(v)),
            _ => Err("Type a number".into()),
        }
    }

    /// The surface a section crosses, `lhs = rhs` in the row's quantities,
    /// as a program of them (left minus right) read in order as
    /// [`Program::eval_n`] passes them.
    fn surface(&mut self, latex: &str, names: &[String]) -> Result<Option<Program>, String> {
        let hint = "Write the surface as an equation, such as z = 27";
        let Statement::Relation(lhs, Relation::Eq, rhs) = parse(latex)? else {
            return Err(hint.into());
        };
        let args = [
            Arg::X,
            Arg::Y,
            Arg::Z,
            Arg::Extra(0),
            Arg::Extra(1),
            Arg::Extra(2),
            Arg::Extra(3),
            Arg::Extra(4),
        ];
        let mut bindings: HashMap<String, Val> = HashMap::new();
        // As typed (θ, θ′ in t), and as the parser reads an equation in
        // them (y, y′ in x).
        let internal: Vec<String> = match names.len() {
            _ if names[0] == "t" && names.len() >= 3 && names[1] == "x" => names.to_vec(),
            n => std::iter::once("x".to_owned())
                .chain((0..n - 1).map(|k| format!("y{}", "'".repeat(k))))
                .collect(),
        };
        for (name, arg) in names.iter().zip(args) {
            let plain = name.trim_start_matches('\\').replace(' ', "");
            bindings.insert(plain, Val::num(Low::Arg(arg)));
        }
        for (name, arg) in internal.iter().zip(args) {
            bindings
                .entry(name.clone())
                .or_insert(Val::num(Low::Arg(arg)));
        }
        let mut problems = Problems::default();
        let e = Expr::bin(Expr::Sub, lhs, rhs);
        let val = self.lower(&e, &bindings, NO_FREE, &mut problems);
        if !problems.missing.is_empty() {
            let known: Vec<String> = names.iter().map(|n| n.replace('\\', "")).collect();
            return Err(format!("A section's surface is in {}", known.join(", ")));
        }
        if let Some(m) = problems.first_message() {
            return Err(m);
        }
        match val.items.as_slice() {
            [Item::Num(low)] if !val.list => Program::compile(low).map(Some),
            _ => Err(hint.into()),
        }
    }

    /// A system in x, y and z in a 3D graph: each start's path through
    /// space over the row's t domain.
    pub(super) fn trajectories_3d(&mut self, row: &mut RowAnalysis) {
        let Some(parameter) = &row.parameter else {
            return;
        };
        let (t0, t1) = parameter.domain;
        if row.error.is_some() {
            return;
        }
        let per = MAX_TRAJECTORY / row.seeds.len().max(1) / row.odes.len().max(1);
        let mut paths = Vec::new();
        for ode in &row.odes {
            let Some(flow) = ode.flow() else { continue };
            let found: Vec<Vec<[f64; 3]>> = std::thread::scope(|s| {
                let jobs: Vec<_> = row
                    .seeds
                    .iter()
                    .map(|seed| {
                        let flow = &flow;
                        s.spawn(move || {
                            let q = &seed.state;
                            if !q.iter().all(|v| v.is_finite()) {
                                return Vec::new();
                            }
                            // The domain is measured from the start's t₀.
                            let (a, b) = (q[0] + t0, q[0] + t1);
                            let ahead = if b > q[0] {
                                chaos::trajectory(flow.as_ref(), q[0], b, &q[1..], per)
                            } else {
                                Vec::new()
                            };
                            let mut back = if a < q[0] {
                                chaos::trajectory(flow.as_ref(), q[0], a, &q[1..], per)
                            } else {
                                Vec::new()
                            };
                            back.reverse();
                            back.extend(ahead.into_iter().skip(usize::from(!back.is_empty())));
                            back.into_iter().map(|p| [p[1], p[2], p[3]]).collect()
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .map(|j| j.join().unwrap_or_default())
                    .collect()
            });
            paths.extend(found.into_iter().filter(|p| p.len() > 1));
        }
        row.paths3 = paths;
        row.points3 = row
            .seeds
            .iter()
            .map(|s| [s.state[1], s.state[2], s.state[3]])
            .collect();
    }

    pub(super) fn chaos_row(&mut self, id: u64, f: ShapeFn, args: &[Expr]) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let result = match f {
            ShapeFn::Lyapunov => self.lyapunov(args, &mut row, &mut problems),
            _ => self.orbit(args, &mut row, &mut problems),
        };
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if let Err(e) = result {
            row.error.get_or_insert(e);
        }
        if row.error.is_some() || !row.missing.is_empty() {
            row.points.clear();
            row.paths.clear();
            row.cloud.clear();
            row.lyapunov = None;
            row.value = None;
        }
        row
    }

    fn lyapunov(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try lyapunov(f): f(r, x) = … on its own row, with r along the x axis; or lyapunov(f, x_0) for f(x) = …";
        let (f, start) = match args {
            [f] => (f, None),
            [f, start] => (f, Some(start)),
            _ => return Err(usage.into()),
        };
        let arity = self.arity(f, usage)?;
        let start = match start {
            None => LYAPUNOV_START,
            Some(e) => match self.constant(e, problems) {
                Some(Value::Number(v)) => v,
                None => return Ok(()),
                _ => return Err("lyapunov's orbit starts at a number".into()),
            },
        };
        let Some(program) = self.function_program(f, arity, usage, problems)? else {
            return Ok(());
        };
        if arity == 1 {
            let value = chaos::lyapunov(
                &|x| program.eval(x),
                start,
                chaos::LYAPUNOV_SETTLE * 3,
                chaos::LYAPUNOV_STEPS * 20,
            );
            row.kind = RowKind::Value;
            row.value = Some(Value::Number(value));
        } else {
            row.lyapunov = Some(Lyapunov { program, start });
        }
        Ok(())
    }

    fn orbit(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try orbit(F, P_0, n): F(x, y) = (…, …) on its own row, from the point P_0, for n steps; or orbit(f, x_0, n) for f(x) = …";
        let (f, start, steps) = match args {
            [f, start] => (f, start, None),
            [f, start, n] => (f, start, Some(n)),
            _ => return Err(usage.into()),
        };
        let arity = self.arity(f, usage)?;
        let steps = match steps {
            None => chaos::ORBIT_POINTS,
            Some(n) => match self.constant(n, problems) {
                Some(Value::Number(n)) if n >= 0.0 => (n.round() as usize).min(chaos::MAX_ORBIT),
                None => return Ok(()),
                _ => return Err("An orbit's steps must be a number, 0 or more".into()),
            },
        };
        let starts = self.constant(start, problems);
        if arity == 1 {
            let starts = match starts {
                Some(Value::Number(v)) => vec![v],
                Some(Value::Numbers(v)) => v,
                None => return Ok(()),
                _ => return Err("orbit(f, x_0, n) starts at a number, for f(x) = …".into()),
            };
            let Some(program) = self.function_program(f, 1, usage, problems)? else {
                return Ok(());
            };
            for x in starts {
                let series = chaos::orbit1(&|x| program.eval(x), x, steps);
                row.points.extend_from_slice(&series);
                row.paths.push(series);
            }
            return Ok(());
        }
        let starts = match starts {
            Some(Value::Point(x, y)) => vec![[x, y]],
            Some(Value::Points(ps)) => ps,
            None => return Ok(()),
            _ => return Err("orbit(F, P_0, n) starts at a point, for F(x, y) = (…, …)".into()),
        };
        let Some([p, q]) = self.map_programs(f, usage, problems)? else {
            return Ok(());
        };
        let total = steps.saturating_mul(starts.len()).max(1);
        // Many starts share the most points one row may draw.
        let each = if total > chaos::MAX_ORBIT {
            chaos::MAX_ORBIT / starts.len().max(1)
        } else {
            steps
        };
        for start in starts {
            let map = |x: f64, y: f64| [p.eval2(x, y), q.eval2(x, y)];
            row.cloud.extend(chaos::orbit2(&map, start, each));
        }
        Ok(())
    }

    /// How many arguments the function a chaos row names takes.
    fn arity(&self, f: &Expr, usage: &str) -> Result<usize, String> {
        let Expr::Var(name) = f else {
            return Err(usage.into());
        };
        match self.funcs.get(name) {
            Some(def) if matches!(def.params.len(), 1 | 2) => Ok(def.params.len()),
            Some(_) => Err(format!(
                "'{name}' should take one or two arguments. {usage}"
            )),
            None => Err(format!("'{name}' isn't a function. {usage}")),
        }
    }

    /// A map of the plane F(x, y) = (P, Q), as its two programs of x and y.
    fn map_programs(
        &mut self,
        f: &Expr,
        usage: &str,
        problems: &mut Problems,
    ) -> Result<Option<[Program; 2]>, String> {
        let Expr::Var(name) = f else {
            return Err(usage.into());
        };
        let call = Expr::Apply(
            name.clone(),
            vec![Expr::Var("x".into()), Expr::Var("y".into())],
        );
        let before = problems.missing.len() + problems.errors.len();
        let val = self.lower(
            &call,
            &HashMap::new(),
            &[("x", Arg::X), ("y", Arg::Y)],
            problems,
        );
        if problems.missing.len() + problems.errors.len() > before {
            return Ok(None);
        }
        match val.items.as_slice() {
            [Item::Point(a, b)] if !val.list => {
                Ok(Some([Program::compile(a)?, Program::compile(b)?]))
            }
            [Item::Num(_)] if !val.list => Err(format!(
                "'{name}' must give a point, as in {name}(x, y) = (1 - 1.4x^2 + y, 0.3x)"
            )),
            _ => Err(format!("'{name}' must give one point")),
        }
    }
}
