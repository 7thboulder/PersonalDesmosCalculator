//! Rows that draw iteration rather than a relation: the Mandelbrot set
//! `mandelbrot()`, a Julia set `julia(c)`, a cobweb diagram
//! `cobweb(f, x_0, n)` and a bifurcation diagram `bifurcation(f, x_0)`.
//! Each takes a whole row, as `polygon` would if it could not be used in a
//! calculation. The sets and the bifurcation diagram depend on the view, so
//! the row only says what to draw and the renderer works out every pixel;
//! a cobweb is a fixed path, worked out here.

use super::*;

/// What a fractal row draws over the plane.
#[derive(Clone, Debug, PartialEq)]
pub enum Fractal {
    /// The c for which z → z² + c, from z = 0, stays bounded. With no
    /// iteration count, the renderer picks one from the zoom.
    Mandelbrot { iterations: Option<u32> },
    /// The z for which z → z² + c stays bounded, for one c (real, imaginary).
    Julia {
        c: [f64; 2],
        iterations: Option<u32>,
    },
    /// Where x → f(r, x) settles, from x = `start`, for each r along the x
    /// axis. The program reads r as `Arg::X` and x as `Arg::Y`.
    Bifurcation { program: Program, start: f64 },
    /// Any recurrence `z_{n+1} = f(z_n, c)`, colored by how fast each
    /// point of the plane escapes (or settles).
    Recurrence(Recurrence),
    /// A 3D fractal, `p_{n+1} = f(p_n, c)` on 3D points, drawn by
    /// marching rays through the box.
    Recurrence3(super::fractal3::Recurrence3),
}

/// A fractal typed as its recurrence, as in `z_{n+1} = z_n^2 + c`.
///
/// Its programs read z_n as `Arg::X` (real) and `Arg::Y` (imaginary), the
/// point of the plane as `Arg::Z` and `Arg::Extra(0)`, z_{n-1} as
/// `Arg::Extra(1)` and `Arg::Extra(2)`, and n as `Arg::Extra(3)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Recurrence {
    /// z_{n+1}: real part, imaginary part.
    pub step: [Program; 2],
    /// z_0, which may read the point.
    pub start: [Program; 2],
    /// Set when the recurrence is `z^d + c`, which can be drawn by
    /// perturbation and so zoomed in as far as f64 goes.
    pub power: Option<Power>,
    /// The formula reads z_{n-1}.
    pub uses_previous: bool,
    /// z_0 is 0 everywhere, so a pixel may move onto the start of another
    /// orbit (a perturbation renderer's rebasing).
    pub starts_at_zero: bool,
}

/// `z^d + c` from z = 0 with c the point (a multibrot set), or from z the
/// point with c fixed (`julia` holds c).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    pub d: u32,
    pub julia: Option<[f64; 2]>,
}

/// Arguments a recurrence's programs read; see [`Recurrence`].
pub mod reads {
    use crate::compile::Arg;
    pub const Z_RE: Arg = Arg::X;
    pub const Z_IM: Arg = Arg::Y;
    pub const P_RE: Arg = Arg::Z;
    pub const P_IM: Arg = Arg::Extra(0);
    pub const PREV_RE: Arg = Arg::Extra(1);
    pub const PREV_IM: Arg = Arg::Extra(2);
    pub const N: Arg = Arg::Extra(3);
}

impl Recurrence {
    /// The step on the CPU: z_{n+1} from z_n, the point p, z_{n-1} and n.
    pub fn next(&self, z: [f64; 2], p: [f64; 2], prev: [f64; 2], n: f64) -> [f64; 2] {
        let values = [z[1], p[0], p[1], prev[0], prev[1], n];
        [
            self.step[0].eval_n(z[0], &values),
            self.step[1].eval_n(z[0], &values),
        ]
    }

    /// z_0 at the point p.
    pub fn first(&self, p: [f64; 2]) -> [f64; 2] {
        let values = [0.0, p[0], p[1], 0.0, 0.0, 0.0];
        [
            self.start[0].eval_n(0.0, &values),
            self.start[1].eval_n(0.0, &values),
        ]
    }
}

/// `z_{n+1}` on the left of a row: the letter (`z`) and the index (`n`).
pub fn recurrence_lhs(lhs: &Expr) -> Option<(String, String)> {
    let Expr::Apply(key, args) = lhs else {
        return None;
    };
    let letter = key.strip_suffix('_')?;
    if letter.is_empty() || letter.contains('_') {
        return None;
    }
    let index = match args.as_slice() {
        [Expr::Add(a, b)] => match (a.as_ref(), b.as_ref()) {
            (Expr::Var(k), Expr::Num(one)) | (Expr::Num(one), Expr::Var(k)) if *one == 1.0 => k,
            _ => return None,
        },
        _ => return None,
    };
    let one_letter = index.chars().count() == 1 || index.starts_with('\\');
    (one_letter && !index.contains('_')).then(|| (letter.to_owned(), index.clone()))
}

/// `z_{n-1}` (the term before z_n) in a recurrence's formula.
fn is_previous(e: &[Expr], index: &str) -> bool {
    match e {
        [Expr::Sub(a, b)] => matches!((a.as_ref(), b.as_ref()),
            (Expr::Var(k), Expr::Num(one)) if k == index && *one == 1.0),
        [Expr::Add(a, b)] => matches!((a.as_ref(), b.as_ref()),
            (Expr::Var(k), Expr::Num(m)) | (Expr::Num(m), Expr::Var(k)) if k == index && *m == -1.0),
        _ => false,
    }
}

/// The name the previous term is bound to while lowering.
const PREVIOUS: &str = "\u{0}previous";

/// The formula with `z_{n-1}` written as [`PREVIOUS`]; any other subscript
/// of z is an error.
fn mark_previous(e: &Expr, key: &str, index: &str) -> Result<Expr, String> {
    let mut bad = None;
    let out = crate::units::rewrite(e.clone(), &mut |e| match e {
        Expr::Apply(name, args) if name == key => {
            if is_previous(&args, index) {
                Ok(Expr::Var(PREVIOUS.into()))
            } else {
                bad = Some(format!(
                    "A fractal's formula can use {l}_{index} and {l}_{{{index}-1}}, not other terms",
                    l = key.trim_end_matches('_')
                ));
                Ok(Expr::Num(0.0))
            }
        }
        e => Err(e),
    });
    match bad {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

/// `z^d + c` (either way round), with d a whole number from 2 to 12.
fn power_form(e: &Expr, z: &str) -> Option<u32> {
    let Expr::Add(a, b) = e else { return None };
    let (pow, c) = match (a.as_ref(), b.as_ref()) {
        (p @ Expr::Pow(..), c) | (c, p @ Expr::Pow(..)) => (p, c),
        _ => return None,
    };
    let Expr::Pow(base, d) = pow else { return None };
    let (Expr::Var(base), Expr::Num(d)) = (base.as_ref(), d.as_ref()) else {
        return None;
    };
    let whole = *d == d.trunc() && (2.0..=12.0).contains(d);
    (base == z && whole && matches!(c, Expr::Var(c) if c == "c")).then_some(*d as u32)
}

/// The most iterations a set can ask for; past this a frame takes seconds.
const MAX_ITERATIONS: f64 = 100_000.0;
/// The most steps a cobweb takes.
const MAX_STEPS: f64 = 10_000.0;
/// A cobweb's steps when the row doesn't say.
const COBWEB_STEPS: usize = 20;
/// Where a bifurcation diagram's orbits start when the row doesn't say.
const BIFURCATION_START: f64 = 0.5;

/// Whether `f` draws a whole row rather than giving a value.
pub(super) fn draws_row(f: ShapeFn) -> bool {
    matches!(
        f,
        ShapeFn::Mandelbrot | ShapeFn::Julia | ShapeFn::Cobweb | ShapeFn::Bifurcation
    )
}

/// The error for using one inside a calculation.
pub(super) fn whole_row(f: ShapeFn) -> String {
    format!("'{}' draws on a row of its own", name(f))
}

fn name(f: ShapeFn) -> &'static str {
    match f {
        ShapeFn::Mandelbrot => "mandelbrot",
        ShapeFn::Julia => "julia",
        ShapeFn::Cobweb => "cobweb",
        _ => "bifurcation",
    }
}

impl Env {
    pub(super) fn fractal_row(&mut self, id: u64, f: ShapeFn, args: &[Expr]) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let drawn = match f {
            ShapeFn::Mandelbrot => self.mandelbrot(args, &mut problems),
            ShapeFn::Julia => self.julia(args, &mut problems),
            ShapeFn::Cobweb => self.cobweb(args, &mut problems),
            _ => self.bifurcation(args, &mut problems),
        };
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        match drawn {
            _ if row.error.is_some() => {}
            Ok(Drawn::Fractal(fractal)) => row.fractals.push(fractal),
            Ok(Drawn::Paths(paths)) => row.paths = paths,
            Err(e) => row.error = Some(e),
        }
        row
    }

    fn mandelbrot(&mut self, args: &[Expr], problems: &mut Problems) -> Result<Drawn, String> {
        let iterations = match args {
            [] => None,
            [n] => self.iterations(n, problems)?,
            _ => return Err("Try mandelbrot() or mandelbrot(n), with n iterations".into()),
        };
        Ok(Drawn::Fractal(Fractal::Mandelbrot { iterations }))
    }

    fn julia(&mut self, args: &[Expr], problems: &mut Problems) -> Result<Drawn, String> {
        let (c, n) = match args {
            [c] => (c, None),
            [c, n] => (c, Some(n)),
            _ => return Err("Try julia(c), with c a complex number such as -0.8+0.156i".into()),
        };
        let c = match self.constant(c, problems) {
            Some(Value::Number(a)) => [a, 0.0],
            Some(Value::Complex(a, b) | Value::Point(a, b)) => [a, b],
            None => return Ok(Drawn::Paths(Vec::new())),
            _ => {
                return Err("julia(c) needs c to be one complex number, such as -0.8+0.156i".into())
            }
        };
        let iterations = match n {
            Some(n) => self.iterations(n, problems)?,
            None => None,
        };
        Ok(Drawn::Fractal(Fractal::Julia { c, iterations }))
    }

    fn cobweb(&mut self, args: &[Expr], problems: &mut Problems) -> Result<Drawn, String> {
        let usage = "Try cobweb(f, x_0, n): f defined as f(x) = …, starting at x_0, for n steps";
        let (f, start, steps) = match args {
            [f, start] => (f, start, None),
            [f, start, n] => (f, start, Some(n)),
            _ => return Err(usage.into()),
        };
        let program = self.function_program(f, 1, usage, problems)?;
        let starts = match self.constant(start, problems) {
            Some(Value::Number(v)) => vec![v],
            Some(Value::Numbers(v)) => v,
            None => return Ok(Drawn::Paths(Vec::new())),
            _ => return Err("A cobweb starts at a number".into()),
        };
        let steps = match steps {
            None => COBWEB_STEPS,
            Some(n) => match self.constant(n, problems) {
                Some(Value::Number(n)) if n >= 0.0 => n.round().min(MAX_STEPS) as usize,
                None => return Ok(Drawn::Paths(Vec::new())),
                _ => return Err("A cobweb's steps must be a number, 0 or more".into()),
            },
        };
        let Some(program) = program else {
            return Ok(Drawn::Paths(Vec::new()));
        };
        let paths = starts
            .into_iter()
            .map(|x| cobweb_path(&|x| program.eval(x), x, steps))
            .collect();
        Ok(Drawn::Paths(paths))
    }

    fn bifurcation(&mut self, args: &[Expr], problems: &mut Problems) -> Result<Drawn, String> {
        let usage = "Try bifurcation(f, x_0): f defined as f(r, x) = …, with r along the x axis";
        let (f, start) = match args {
            [f] => (f, None),
            [f, start] => (f, Some(start)),
            _ => return Err(usage.into()),
        };
        let program = self.function_program(f, 2, usage, problems)?;
        let start = match start {
            None => BIFURCATION_START,
            Some(e) => match self.constant(e, problems) {
                Some(Value::Number(v)) => v,
                None => return Ok(Drawn::Paths(Vec::new())),
                _ => return Err("A bifurcation diagram starts at a number".into()),
            },
        };
        let Some(program) = program else {
            return Ok(Drawn::Paths(Vec::new()));
        };
        if crate::wgsl::body(&program).is_none() {
            return Err(
                "This function can't run on the graphics card; use arithmetic and the usual functions"
                    .into(),
            );
        }
        Ok(Drawn::Fractal(Fractal::Bifurcation { program, start }))
    }

    /// The value of an argument that must not depend on anything, or
    /// `None` when it reads an undefined name (left in `problems`).
    pub(super) fn constant(&mut self, e: &Expr, problems: &mut Problems) -> Option<Value> {
        let before = problems.missing.len() + problems.errors.len();
        let val = self.lower(e, &HashMap::new(), NO_FREE, problems);
        if problems.missing.len() + problems.errors.len() > before {
            return None;
        }
        val.constant()
    }

    fn iterations(&mut self, n: &Expr, problems: &mut Problems) -> Result<Option<u32>, String> {
        match self.constant(n, problems) {
            Some(Value::Number(n)) if n >= 1.0 => Ok(Some(n.round().min(MAX_ITERATIONS) as u32)),
            None => Ok(None),
            _ => Err("The number of iterations must be 1 or more".into()),
        }
    }

    /// The function a row names, as in `cobweb(f, …)`, compiled with its
    /// parameters read as `Arg::X` and then `Arg::Y`. `None` when its body
    /// reads an undefined name (left in `problems`).
    pub(super) fn function_program(
        &mut self,
        f: &Expr,
        arity: usize,
        usage: &str,
        problems: &mut Problems,
    ) -> Result<Option<Program>, String> {
        let Expr::Var(name) = f else {
            return Err(usage.into());
        };
        let Some(def) = self.funcs.get(name) else {
            return Err(format!("'{name}' isn't a function. {usage}"));
        };
        if def.params.len() != arity {
            return Err(match arity {
                1 => format!("'{name}' needs one argument, as in {name}(x) = …"),
                _ => format!("'{name}' needs two arguments, as in {name}(r, x) = …"),
            });
        }
        let free: Free = if arity == 1 {
            &[("x", Arg::X)]
        } else {
            &[("x", Arg::X), ("y", Arg::Y)]
        };
        let call = Expr::Apply(
            name.clone(),
            free.iter()
                .map(|(v, _)| Expr::Var((*v).to_owned()))
                .collect(),
        );
        let before = problems.missing.len() + problems.errors.len();
        let val = self.lower(&call, &HashMap::new(), free, problems);
        if problems.missing.len() + problems.errors.len() > before {
            return Ok(None);
        }
        match val.items.as_slice() {
            [Item::Num(low)] if !val.list => Program::compile(low).map(Some),
            _ => Err(format!("'{name}' must give one number")),
        }
    }
}

impl Env {
    /// A row `z_{n+1} = f(z_n, c)`. With no row defining c, c is each
    /// point of the plane and z starts at `start` (a row `z_0 = …`) or 0;
    /// otherwise z starts at each point. x and y read the point too.
    pub(super) fn recurrence_row(
        &mut self,
        id: u64,
        letter: &str,
        index: &str,
        rhs: &Expr,
        start: Option<&Expr>,
    ) -> RowAnalysis {
        use reads::*;
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let key = format!("{letter}_");
        let rhs = match mark_previous(rhs, &key, index) {
            Ok(e) => e,
            Err(e) => return RowAnalysis::error(id, e),
        };
        let num = |a: Arg| Val::num(Low::Arg(a));
        let complex = |a: Arg, b: Arg| Val {
            items: vec![Item::Complex(Low::Arg(a), Low::Arg(b))],
            list: false,
        };
        let c_is_point = !self.vars.contains_key("c");
        let mut point: HashMap<String, Val> = HashMap::new();
        if c_is_point {
            point.insert("c".into(), complex(P_RE, P_IM));
        }
        for (name, arg) in [("x", P_RE), ("y", P_IM)] {
            if !self.vars.contains_key(name) {
                point.insert(name.into(), num(arg));
            }
        }
        let mut step_bindings = point.clone();
        let z_n = format!("{letter}_{index}");
        step_bindings.insert(z_n.clone(), complex(Z_RE, Z_IM));
        if !self.vars.contains_key(letter) {
            step_bindings.insert(letter.to_owned(), complex(Z_RE, Z_IM));
        }
        step_bindings.insert(PREVIOUS.into(), complex(PREV_RE, PREV_IM));
        if !self.vars.contains_key(index) {
            step_bindings.insert(index.to_owned(), num(N));
        }
        let mut problems = Problems::default();
        let step = self.lower(&rhs, &step_bindings, NO_FREE, &mut problems);
        let start_val = match start {
            Some(e) => Some(self.lower(e, &point, NO_FREE, &mut problems)),
            None => None,
        };
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        let parts = |v: &Val, what: &str| match v.items.as_slice() {
            [item] if !v.list => item
                .parts()
                .ok_or_else(|| format!("{what} must be one number, real or complex")),
            _ => Err(format!("{what} must be one number, not a list")),
        };
        let compiled = (|| {
            let (re, im) = parts(&step, &format!("{letter}_{{{index}+1}}"))?;
            let step = [Program::compile(&re)?, Program::compile(&im)?];
            let reads_point = |l: &Low| l.uses(P_RE) || l.uses(P_IM);
            // A formula without c, like Newton's method, starts at the point.
            let step_reads_point = reads_point(&re) || reads_point(&im);
            let (start_re, start_im) = match &start_val {
                Some(v) => parts(v, &format!("{letter}_0"))?,
                None if c_is_point && step_reads_point => (Low::Const(0.0), Low::Const(0.0)),
                None => (Low::Arg(P_RE), Low::Arg(P_IM)),
            };
            if !(step_reads_point || reads_point(&start_re) || reads_point(&start_im)) {
                return Err(format!(
                    "Nothing here changes across the plane: leave c undefined so c is each point, or start {letter}_0 at x + iy"
                ));
            }
            let start = [Program::compile(&start_re)?, Program::compile(&start_im)?];
            let zero = matches!(
                (start_re.clone().fold(), start_im.clone().fold()),
                (Low::Const(a), Low::Const(b)) if a == 0.0 && b == 0.0
            );
            let previous = [&re, &im]
                .iter()
                .any(|l| l.uses(PREV_RE) || l.uses(PREV_IM));
            Ok::<_, String>((
                step,
                start,
                (start_val.is_none() && step_reads_point) || zero,
                zero,
                previous,
            ))
        })();
        let (step, start, mandelbrot_like, zero, uses_previous) = match compiled {
            Ok(v) => v,
            Err(e) => {
                row.error = Some(e);
                return row;
            }
        };
        let power = power_form(&rhs, &z_n)
            .or_else(|| power_form(&rhs, letter).filter(|_| !self.vars.contains_key(letter)))
            .and_then(|d| {
                if c_is_point {
                    mandelbrot_like.then_some(Power { d, julia: None })
                } else if start_val.is_none() {
                    let mut p = Problems::default();
                    match self.constant(&Expr::Var("c".into()), &mut p) {
                        Some(Value::Number(a)) => Some(Power {
                            d,
                            julia: Some([a, 0.0]),
                        }),
                        Some(Value::Complex(a, b)) => Some(Power {
                            d,
                            julia: Some([a, b]),
                        }),
                        _ => None,
                    }
                } else {
                    None
                }
            });
        let recurrence = Recurrence {
            step,
            start,
            power,
            uses_previous,
            starts_at_zero: zero,
        };
        if crate::wgsl::recurrence_body(&recurrence).is_none() {
            row.error = Some(
                "This formula can't run on the graphics card; use arithmetic and the usual functions"
                    .into(),
            );
            return row;
        }
        row.fractals.push(Fractal::Recurrence(recurrence));
        row
    }
}

enum Drawn {
    Fractal(Fractal),
    Paths(Vec<Vec<[f64; 2]>>),
}

/// The cobweb of x → f(x) from `x`: up (or down) from the x axis to the
/// curve, across to the line y = x, and again, `steps` times. Stops early
/// where f is undefined.
pub fn cobweb_path(f: &dyn Fn(f64) -> f64, mut x: f64, steps: usize) -> Vec<[f64; 2]> {
    let mut path = vec![[x, 0.0]];
    for _ in 0..steps {
        let y = f(x);
        if !y.is_finite() {
            break;
        }
        path.push([x, y]);
        path.push([y, y]);
        x = y;
    }
    path
}
