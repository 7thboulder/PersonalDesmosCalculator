//! Visual calculus tools, each a whole row:
//!
//! - `taylor(f, a, n)`: the Taylor polynomial of f about a, of degree n,
//!   with the error between it and f shaded.
//! - `riemann(f, a, b, n)`: n rectangles (or trapezoids, or Simpson
//!   arcs, as the row's menu picks) under f from a to b, with the sum set
//!   against the integral. In a 3D graph `riemann(f, a, b, c, d, n)` stacks
//!   boxes under z = f(x, y).
//! - `secant(f, a, h)`: the secant line through x = a and a + h, which
//!   becomes the tangent as h shrinks.
//! - `newton(f, x_0, n)`: n steps of Newton's method, tangent by tangent.
//! - `epsilondelta(f, a, ε)`: the band f(a) ± ε, and the widest band
//!   a ± δ inside which f stays in it.
//! - `revolve(f, a, b)` or `revolve(f, g, a, b)` in a 3D graph: the solid
//!   made by turning the region under f (or between f and g) about an axis
//!   the row's menu sets, with disc, washer or shell slices and the exact
//!   volume.
//!
//! f is a function of one variable defined on its own row, or an
//! expression in x.

use super::*;
use crate::calculus::integrate;

/// What a tool row's menu sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolOptions {
    /// For `riemann`: left, right, mid, trap, simpson, upper or lower.
    pub method: Option<String>,
    /// For `revolve`: "x" for a horizontal axis y = `at`, "y" for a
    /// vertical axis x = `at`.
    pub axis: Option<String>,
    pub at: f64,
    /// For `revolve`: how far round, in degrees (360 when unset).
    pub angle: Option<f64>,
    /// For `revolve`: how many slices to show, 0 for none.
    pub slices: Option<usize>,
}

/// The Riemann sum methods, as the row's menu names them.
pub const RIEMANN_METHODS: [&str; 7] =
    ["left", "right", "mid", "trap", "simpson", "upper", "lower"];

/// Whether `f` draws a whole row.
pub(super) fn draws_row(f: ShapeFn) -> bool {
    matches!(
        f,
        ShapeFn::Taylor
            | ShapeFn::Riemann
            | ShapeFn::Secant
            | ShapeFn::Newton
            | ShapeFn::EpsilonDelta
            | ShapeFn::Revolve
    )
}

pub(super) fn name(f: ShapeFn) -> &'static str {
    match f {
        ShapeFn::Taylor => "taylor",
        ShapeFn::Riemann => "riemann",
        ShapeFn::Secant => "secant",
        ShapeFn::Newton => "newton",
        ShapeFn::EpsilonDelta => "epsilondelta",
        _ => "revolve",
    }
}

/// The highest Taylor degree; past it the derivatives grow too large.
const MAX_DEGREE: f64 = 30.0;
/// The most rectangles, Newton steps and slices.
const MAX_PIECES: f64 = 2000.0;
/// How far either side of a the Taylor error band reaches.
const BAND_REACH: f64 = 60.0;
/// Heights past this are cut off in the band.
const BAND_CLIP: f64 = 1e4;

/// p/q with q up to `max_q` within a relative 1e-11 of v, by continued
/// fractions.
fn rational(v: f64, max_q: i64) -> Option<(i64, i64)> {
    if !v.is_finite() || v.abs() > 1e9 {
        return None;
    }
    let (mut p0, mut q0, mut p1, mut q1) = (0i64, 1i64, 1i64, 0i64);
    let mut x = v.abs();
    for _ in 0..40 {
        let a = x.floor();
        if a > 1e12 {
            break;
        }
        let a = a as i64;
        let (p2, q2) = (
            a.checked_mul(p1)?.checked_add(p0)?,
            a.checked_mul(q1)?.checked_add(q0)?,
        );
        if q2 > max_q {
            break;
        }
        (p0, q0, p1, q1) = (p1, q1, p2, q2);
        if ((p1 as f64 / q1 as f64) - v.abs()).abs() <= 1e-11 * v.abs().max(1e-300) {
            return Some((if v < 0.0 { -p1 } else { p1 }, q1));
        }
        let frac = x - a as f64;
        if frac < 1e-15 {
            break;
        }
        x = 1.0 / frac;
    }
    None
}

/// v as p/q times π, e, √2 or √3 (or 1), with small q, when it is
/// one.
fn exact_parts(v: f64) -> Option<(i64, i64, &'static str, f64)> {
    if v == 0.0 {
        return Some((0, 1, "", 1.0));
    }
    for (unit, size) in [
        ("", 1.0),
        ("\\pi ", std::f64::consts::PI),
        ("e", std::f64::consts::E),
        ("\\sqrt{2}", std::f64::consts::SQRT_2),
        ("\\sqrt{3}", 3f64.sqrt()),
    ] {
        if let Some((p, q)) = rational(v / size, 10_000) {
            return Some((p, q, unit, size));
        }
    }
    None
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a.abs()
    } else {
        gcd(b, a % b)
    }
}

/// p/q times a unit as LaTeX.
fn fraction(p: i64, q: i64, unit: &str) -> String {
    let g = gcd(p, q).max(1);
    let (p, q) = (p / g, q / g);
    let sign = if p < 0 { "-" } else { "" };
    let p = p.abs();
    match (p, q, unit) {
        (0, _, _) => "0".into(),
        (_, 1, "") => format!("{sign}{p}"),
        (1, 1, u) => format!("{sign}{u}"),
        (_, 1, u) => format!("{sign}{p}{u}"),
        (_, _, "") => format!("{sign}\\frac{{{p}}}{{{q}}}"),
        (1, _, u) => format!("{sign}\\frac{{{u}}}{{{q}}}"),
        (_, _, u) => format!("{sign}\\frac{{{p}{u}}}{{{q}}}"),
    }
}

/// A number as LaTeX: exact when it is a fraction, or a fraction of π,
/// e, √2 or √3, otherwise to Desmos's precision.
fn nice(v: f64) -> String {
    match exact_parts(v) {
        Some((p, q, unit, _)) => fraction(p, q, unit),
        None => crate::format::value_latex(v),
    }
}

/// A number to 6 significant figures, for sums and errors.
fn short(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return crate::format::value_latex(v);
    }
    let digits = 5 - v.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits.clamp(-300, 300));
    let rounded = if digits >= 0 {
        (v * scale).round() / scale
    } else {
        v
    };
    crate::format::value_latex(rounded)
}

/// A number with its decimal when the exact form isn't one.
fn nice_approx(v: f64) -> String {
    let Some((p, q, unit, _)) = exact_parts(v) else {
        return short(v);
    };
    let exact = fraction(p, q, unit);
    let decimal = short(v);
    if exact == decimal || exact == crate::format::value_latex(v) {
        exact
    } else {
        format!("{exact}\\approx {decimal}")
    }
}

/// A difference that is only rounding noise, as 0.
fn settle(diff: f64, size: f64) -> f64 {
    if diff.abs() <= 1e-12 * size.abs().max(1.0) {
        0.0
    } else {
        diff
    }
}

fn factorial(k: usize) -> f64 {
    (1..=k).map(|i| i as f64).product()
}

/// The Taylor polynomial Σ d_k/k! (x − a)^k as LaTeX, from the
/// derivatives d_k at a.
fn polynomial_latex(d: &[f64], a: f64) -> String {
    let base = if a == 0.0 {
        "x".to_owned()
    } else if a > 0.0 {
        format!("\\left(x-{}\\right)", nice(a))
    } else {
        format!("\\left(x+{}\\right)", nice(-a))
    };
    let mut out = String::new();
    for (k, &dk) in d.iter().enumerate() {
        let ck = dk / factorial(k);
        if ck.abs() < 1e-13 * d.iter().fold(1.0f64, |m, v| m.max(v.abs())) {
            continue;
        }
        let power = match k {
            0 => String::new(),
            1 => base.clone(),
            _ => format!("{base}^{{{k}}}"),
        };
        // Exact when the derivative is, divided by k! without rounding.
        let size = match exact_parts(dk.abs()) {
            Some((p, q, unit, _)) if (q as f64) * factorial(k) < 9e15 => {
                fraction(p, q * factorial(k) as i64, unit)
            }
            _ => crate::format::value_latex(ck.abs()),
        };
        let sign = if ck < 0.0 {
            "-"
        } else if out.is_empty() {
            ""
        } else {
            "+"
        };
        let coefficient = if k > 0 && size == "1" {
            String::new()
        } else {
            size
        };
        out.push_str(sign);
        out.push_str(&coefficient);
        out.push_str(&power);
    }
    if out.is_empty() {
        "0".into()
    } else {
        out
    }
}

/// Where f(x) − g(x) changes sign, splitting `xs` into stretches where
/// one stays above the other.
fn stretches(xs: &[f64], f: &dyn Fn(f64) -> f64, g: &dyn Fn(f64) -> f64) -> Vec<Vec<[f64; 3]>> {
    let mut out: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut current: Vec<[f64; 3]> = Vec::new();
    let mut last_sign = 0.0;
    for &x in xs {
        let (fx, gx) = (f(x), g(x));
        if !fx.is_finite() || !gx.is_finite() {
            if current.len() > 1 {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
            last_sign = 0.0;
            continue;
        }
        let clip = |v: f64| v.clamp(-BAND_CLIP, BAND_CLIP);
        let sign = (fx - gx).signum();
        if last_sign != 0.0 && sign != last_sign && sign != 0.0 {
            current.push([x, clip(fx), clip(gx)]);
            if current.len() > 1 {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
        }
        current.push([x, clip(fx), clip(gx)]);
        if sign != 0.0 {
            last_sign = sign;
        }
    }
    if current.len() > 1 {
        out.push(current);
    }
    out
}

/// The polygon between two curves over a stretch: along f, back along g.
fn band(stretch: &[[f64; 3]]) -> Vec<[f64; 2]> {
    let mut poly: Vec<[f64; 2]> = stretch.iter().map(|p| [p[0], p[1]]).collect();
    poly.extend(stretch.iter().rev().map(|p| [p[0], p[2]]));
    poly
}

/// Adaptive Simpson integration, trusted for smooth integrands.
fn integral(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    let mut g = |x: f64| f(x);
    integrate(&mut g, a, b)
}

/// A Riemann sum's rectangles (or trapezoids, or Simpson pieces) and its
/// value.
fn riemann_pieces(
    f: &dyn Fn(f64) -> f64,
    a: f64,
    b: f64,
    n: usize,
    method: &str,
) -> (Vec<Vec<[f64; 2]>>, f64) {
    let h = (b - a) / n as f64;
    let mut pieces = Vec::with_capacity(n);
    let mut sum = 0.0;
    let extreme = |lo: f64, hi: f64, upper: bool| {
        let mut best = if upper {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
        for i in 0..=32 {
            let v = f(lo + (hi - lo) * i as f64 / 32.0);
            if v.is_finite() {
                best = if upper { best.max(v) } else { best.min(v) };
            }
        }
        best
    };
    if method == "simpson" {
        // Pairs of strips, each under the parabola through three points.
        let pairs = n.div_ceil(2).max(1);
        let h = (b - a) / (2 * pairs) as f64;
        for i in 0..pairs {
            let x0 = a + 2.0 * i as f64 * h;
            let (y0, y1, y2) = (f(x0), f(x0 + h), f(x0 + 2.0 * h));
            sum += h / 3.0 * (y0 + 4.0 * y1 + y2);
            let mut poly = vec![[x0, 0.0]];
            for k in 0..=16 {
                let t = k as f64 / 16.0 * 2.0;
                // Lagrange through t = 0, 1, 2.
                let y = y0 * (t - 1.0) * (t - 2.0) / 2.0 - y1 * t * (t - 2.0)
                    + y2 * t * (t - 1.0) / 2.0;
                poly.push([x0 + t * h, y]);
            }
            poly.push([x0 + 2.0 * h, 0.0]);
            pieces.push(poly);
        }
        return (pieces, sum);
    }
    for i in 0..n {
        let (lo, hi) = (a + i as f64 * h, a + (i + 1) as f64 * h);
        if method == "trap" {
            let (l, r) = (f(lo), f(hi));
            sum += h * (l + r) / 2.0;
            pieces.push(vec![[lo, 0.0], [lo, l], [hi, r], [hi, 0.0]]);
            continue;
        }
        let height = match method {
            "right" => f(hi),
            "mid" => f((lo + hi) / 2.0),
            "upper" => extreme(lo, hi, true),
            "lower" => extreme(lo, hi, false),
            _ => f(lo),
        };
        sum += h * height;
        pieces.push(vec![[lo, 0.0], [lo, height], [hi, height], [hi, 0.0]]);
    }
    (pieces, sum)
}

/// The largest δ (up to `reach`) for which every sampled x with
/// |x − a| < δ has |f(x) − L| < ε.
fn find_delta(f: &dyn Fn(f64) -> f64, a: f64, limit: f64, eps: f64, reach: f64) -> f64 {
    let holds = |d: f64| {
        (1..=400).all(|i| {
            let t = d * i as f64 / 400.0;
            [a - t, a + t].iter().all(|&x| {
                let v = f(x);
                // A hole at a itself doesn't count.
                (x == a) || (v.is_finite() && (v - limit).abs() < eps)
            })
        })
    };
    if holds(reach) {
        return reach;
    }
    let (mut lo, mut hi) = (0.0, reach);
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if holds(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

impl Env {
    pub(super) fn tool_row(&mut self, input: &RowInput, f: ShapeFn, args: &[Expr]) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, RowKind::Curve);
        let mut problems = Problems::default();
        let result = match f {
            ShapeFn::Taylor => self.taylor(args, &mut row, &mut problems),
            ShapeFn::Riemann if self.mode == Mode::ThreeD => {
                self.riemann_3d(input, args, &mut row, &mut problems)
            }
            ShapeFn::Riemann => self.riemann(input, args, &mut row, &mut problems),
            ShapeFn::Secant => self.secant(args, &mut row, &mut problems),
            ShapeFn::Newton => self.newton(args, &mut row, &mut problems),
            ShapeFn::EpsilonDelta => self.epsilon_delta(args, &mut row, &mut problems),
            _ => self.revolve(input, args, &mut row, &mut problems),
        };
        row.tool = Some(name(f));
        row.missing = slider_names(&problems.missing);
        if let Some(e) = problems.first_message() {
            row.error = Some(e);
        } else if let Err(e) = result {
            row.error = Some(e);
        }
        if row.error.is_some() {
            let tool = row.tool;
            let missing = std::mem::take(&mut row.missing);
            let error = row.error.take();
            row = RowAnalysis::new(input.id, RowKind::Curve);
            row.tool = tool;
            row.missing = missing;
            row.error = error;
        }
        row
    }

    /// f as an expression in x: `f(x)` for a function defined on its own
    /// row, or the expression itself.
    fn tool_body(&self, e: &Expr, usage: &str) -> Result<Expr, String> {
        if let Expr::Var(name) = e {
            if let Some(def) = self.funcs.get(name) {
                if def.params.len() != 1 {
                    return Err(format!("'{name}' needs one variable here. {usage}"));
                }
                return Ok(Expr::Apply(name.clone(), vec![Expr::Var("x".into())]));
            }
            if name != "x" {
                return Err(format!("'{name}' isn't a function. {usage}"));
            }
        }
        Ok(e.clone())
    }

    /// An expression in x compiled, reading x as `Arg::X`, with its
    /// lowered form. `None` when it reads an undefined name.
    fn in_x(
        &mut self,
        body: &Expr,
        problems: &mut Problems,
    ) -> Result<Option<(Low, Program)>, String> {
        let before = problems.missing.len() + problems.errors.len();
        let val = self.lower(body, &HashMap::new(), &[("x", Arg::X)], problems);
        if problems.missing.len() + problems.errors.len() > before {
            return Ok(None);
        }
        match val.items.as_slice() {
            [Item::Num(low)] if !val.list => Ok(Some((low.clone(), Program::compile(low)?))),
            _ => Err("The function must give one number".into()),
        }
    }

    fn number(
        &mut self,
        e: &Expr,
        what: &str,
        problems: &mut Problems,
    ) -> Result<Option<f64>, String> {
        match self.constant(e, problems) {
            Some(Value::Number(v)) if v.is_finite() => Ok(Some(v)),
            None => Ok(None),
            _ => Err(format!("{what} must be one number")),
        }
    }

    fn count(
        &mut self,
        e: &Expr,
        what: &str,
        max: f64,
        problems: &mut Problems,
    ) -> Result<Option<usize>, String> {
        Ok(match self.number(e, what, problems)? {
            Some(v) if v >= 0.0 => Some(v.round().min(max) as usize),
            Some(_) => return Err(format!("{what} must be 0 or more")),
            None => None,
        })
    }

    fn taylor(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try taylor(f, a, n): the degree-n Taylor polynomial of f about x = a";
        let [f, a, n] = args else {
            return Err(usage.into());
        };
        let body = self.tool_body(f, usage)?;
        let (Some((low, program)), Some(a), Some(n)) = (
            self.in_x(&body, problems)?,
            self.number(a, "The centre a", problems)?,
            self.count(n, "The degree n", MAX_DEGREE, problems)?,
        ) else {
            return Ok(());
        };
        // Each derivative symbolically from the last, read at a.
        let mut d = low;
        let mut c = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let value = Program::compile(&d)?.eval(a);
            if !value.is_finite() {
                return Err(format!(
                    "f's derivative {k} is undefined at x = {}",
                    nice(a)
                ));
            }
            c.push(value);
            if k < n {
                d = derivative(&d, &Low::Arg(Arg::X));
                if format!("{d:?}").len() > 4_000_000 {
                    return Err(format!("f's derivatives grow too large past degree {k}"));
                }
            }
        }
        // T(x) by Horner's rule in (x − a).
        let shift = Low::Bin(
            BinOp::Sub,
            Box::new(Low::Arg(Arg::X)),
            Box::new(Low::Const(a)),
        );
        let mut poly = Low::Const(c[n] / factorial(n));
        for (k, &dk) in c[..n].iter().enumerate().rev() {
            let ck = dk / factorial(k);
            poly = Low::Bin(
                BinOp::Add,
                Box::new(Low::Bin(
                    BinOp::Mul,
                    Box::new(poly),
                    Box::new(shift.clone()),
                )),
                Box::new(Low::Const(ck)),
            );
        }
        let t = Program::compile(&poly)?;
        let xs: Vec<f64> = (0..=4000)
            .map(|i| a - BAND_REACH + 2.0 * BAND_REACH * i as f64 / 4000.0)
            .collect();
        row.polygons = stretches(&xs, &|x| program.eval(x), &|x| t.eval(x))
            .iter()
            .map(|s| band(s))
            .collect();
        row.curves.push(Curve {
            axis: Axis::X,
            program: t,
            spikes: Vec::new(),
        });
        row.verdict = Some(polynomial_latex(&c, a));
        Ok(())
    }

    fn riemann(
        &mut self,
        input: &RowInput,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try riemann(f, a, b, n): n strips under f from x = a to b";
        let [f, a, b, n] = args else {
            return Err(usage.into());
        };
        let body = self.tool_body(f, usage)?;
        let (Some((_, program)), Some(a), Some(b), Some(n)) = (
            self.in_x(&body, problems)?,
            self.number(a, "a", problems)?,
            self.number(b, "b", problems)?,
            self.count(n, "The number of strips n", MAX_PIECES, problems)?,
        ) else {
            return Ok(());
        };
        if n == 0 {
            return Err("Use 1 strip or more".into());
        }
        let method = input.tool.method.as_deref().unwrap_or("left");
        let f = |x: f64| program.eval(x);
        let (pieces, sum) = riemann_pieces(&f, a, b, n, method);
        let exact = integral(&f, a, b);
        row.polygons = pieces;
        let label = match method {
            "right" => "R",
            "mid" => "M",
            "trap" => "T",
            "simpson" => "S",
            "upper" => "U",
            "lower" => "L",
            _ => "L",
        };
        let label = if method == "left" || method == "lower" {
            if method == "lower" {
                "\\underline{S}"
            } else {
                "L"
            }
        } else if method == "upper" {
            "\\overline{S}"
        } else {
            label
        };
        let n_shown = if method == "simpson" {
            n.div_ceil(2) * 2
        } else {
            n
        };
        row.verdict = Some(format!(
            "{}\\ \\left({label}_{{{n_shown}}}\\right)\\ \\ \\ \\int_{{{}}}^{{{}}}={}\\ \\ \\ \\text{{error}}\\ {}",
            short(sum),
            nice(a),
            nice(b),
            nice_approx(exact),
            short(settle(sum - exact, exact)),
        ));
        Ok(())
    }

    fn riemann_3d(
        &mut self,
        input: &RowInput,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try riemann(f, a, b, c, d, n): n by n boxes under z = f(x, y) over a ≤ x ≤ b, c ≤ y ≤ d";
        let [f, a, b, c, d, n] = args else {
            return Err(usage.into());
        };
        let Expr::Var(name) = f else {
            return Err(usage.into());
        };
        if self.funcs.get(name).map(|def| def.params.len()) != Some(2) {
            return Err(format!(
                "'{name}' needs two variables, as in {name}(x, y) = …"
            ));
        }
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
        let (Some(a), Some(b), Some(c), Some(d), Some(n)) = (
            self.number(a, "a", problems)?,
            self.number(b, "b", problems)?,
            self.number(c, "c", problems)?,
            self.number(d, "d", problems)?,
            self.count(n, "n", 60.0, problems)?,
        ) else {
            return Ok(());
        };
        if problems.missing.len() + problems.errors.len() > before {
            return Ok(());
        }
        let [Item::Num(low)] = val.items.as_slice() else {
            return Err(format!("'{name}' must give one number"));
        };
        let program = Program::compile(low)?;
        let n = n.max(1);
        let method = input.tool.method.as_deref().unwrap_or("mid");
        let (hx, hy) = ((b - a) / n as f64, (d - c) / n as f64);
        let mut sum = 0.0;
        for i in 0..n {
            for j in 0..n {
                let (x0, y0) = (a + i as f64 * hx, c + j as f64 * hy);
                let corners = [
                    program.eval2(x0, y0),
                    program.eval2(x0 + hx, y0),
                    program.eval2(x0, y0 + hy),
                    program.eval2(x0 + hx, y0 + hy),
                ];
                let h = match method {
                    "left" => corners[0],
                    "right" => corners[3],
                    "upper" => corners.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                    "lower" => corners.iter().cloned().fold(f64::INFINITY, f64::min),
                    "trap" => corners.iter().sum::<f64>() / 4.0,
                    _ => program.eval2(x0 + hx / 2.0, y0 + hy / 2.0),
                };
                if !h.is_finite() {
                    continue;
                }
                sum += h * hx * hy;
                row.boxes3
                    .push([[x0, x0 + hx], [y0, y0 + hy], [h.min(0.0), h.max(0.0)]]);
            }
        }
        let inner = |x: f64| integral(&|y| program.eval2(x, y), c, d);
        let exact = integral(&inner, a, b);
        row.verdict = Some(format!(
            "{}\\ \\left({n}\\times{n}\\text{{ boxes}}\\right)\\ \\ \\ \\iint={}\\ \\ \\ \\text{{error}}\\ {}",
            short(sum),
            nice_approx(exact),
            short(settle(sum - exact, exact)),
        ));
        Ok(())
    }

    fn secant(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try secant(f, a, h): the line through x = a and x = a + h on f";
        let [f, a, h] = args else {
            return Err(usage.into());
        };
        let body = self.tool_body(f, usage)?;
        let slope_body = Expr::Derivative("x".into(), Box::new(body.clone()));
        let (Some((_, program)), Some((_, slope)), Some(a), Some(h)) = (
            self.in_x(&body, problems)?,
            self.in_x(&slope_body, problems)?,
            self.number(a, "a", problems)?,
            self.number(h, "h", problems)?,
        ) else {
            return Ok(());
        };
        let (fa, fb) = (program.eval(a), program.eval(a + h));
        let tangent = slope.eval(a);
        let m = if h == 0.0 { tangent } else { (fb - fa) / h };
        if !m.is_finite() || !fa.is_finite() {
            return Err(format!("f has no secant at x = {}", nice(a)));
        }
        let line = Low::Bin(
            BinOp::Add,
            Box::new(Low::Const(fa)),
            Box::new(Low::Bin(
                BinOp::Mul,
                Box::new(Low::Const(m)),
                Box::new(Low::Bin(
                    BinOp::Sub,
                    Box::new(Low::Arg(Arg::X)),
                    Box::new(Low::Const(a)),
                )),
            )),
        );
        row.curves.push(Curve {
            axis: Axis::X,
            program: Program::compile(&line)?,
            spikes: Vec::new(),
        });
        row.points.push([a, fa]);
        if h != 0.0 {
            row.points.push([a + h, fb]);
        }
        row.verdict = Some(format!(
            "{}\\ \\text{{(slope)}}\\ \\ \\ f'\\left({}\\right)={}",
            short(m),
            nice(a),
            nice_approx(tangent),
        ));
        Ok(())
    }

    fn newton(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try newton(f, x_0, n): n steps of Newton's method on f from x_0";
        let (f, x0, n) = match args {
            [f, x0] => (f, x0, None),
            [f, x0, n] => (f, x0, Some(n)),
            _ => return Err(usage.into()),
        };
        let body = self.tool_body(f, usage)?;
        let slope_body = Expr::Derivative("x".into(), Box::new(body.clone()));
        let steps = match n {
            Some(n) => self.count(n, "The number of steps n", MAX_PIECES, problems)?,
            None => Some(5),
        };
        let (Some((_, program)), Some((_, slope)), Some(mut x), Some(steps)) = (
            self.in_x(&body, problems)?,
            self.in_x(&slope_body, problems)?,
            self.number(x0, "x_0", problems)?,
            steps,
        ) else {
            return Ok(());
        };
        let mut path = vec![[x, 0.0]];
        row.points.push([x, 0.0]);
        let mut stopped = None;
        for k in 0..steps {
            let (y, m) = (program.eval(x), slope.eval(x));
            if !y.is_finite() || !m.is_finite() {
                stopped = Some(format!("f is undefined at step {k}"));
                break;
            }
            if m == 0.0 {
                stopped = Some(format!("the tangent is flat at step {k}"));
                break;
            }
            let next = x - y / m;
            path.push([x, y]);
            path.push([next, 0.0]);
            row.points.push([next, 0.0]);
            x = next;
            if y == 0.0 {
                break;
            }
        }
        row.paths.push(path);
        let fx = program.eval(x);
        row.verdict = Some(match stopped {
            Some(why) => format!(
                "{}\\ \\text{{(stopped: {why})}}",
                crate::format::value_latex(x)
            ),
            None => format!(
                "{}\\ \\left(x_{{{steps}}}\\right)\\ \\ \\ f\\left(x_{{{steps}}}\\right)={}",
                crate::format::value_latex(x),
                short(fx)
            ),
        });
        Ok(())
    }

    fn epsilon_delta(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try epsilondelta(f, a, ε): the band f(a) ± ε and the δ that keeps f inside it";
        let [f, a, eps] = args else {
            return Err(usage.into());
        };
        let body = self.tool_body(f, usage)?;
        let (Some((_, program)), Some(a), Some(eps)) = (
            self.in_x(&body, problems)?,
            self.number(a, "a", problems)?,
            self.number(eps, "ε", problems)?,
        ) else {
            return Ok(());
        };
        if eps <= 0.0 {
            return Err("ε must be more than 0".into());
        }
        let f = |x: f64| program.eval(x);
        // The limit: f(a), or where f heads from both sides at a hole.
        let limit = {
            let at = f(a);
            if at.is_finite() {
                at
            } else {
                let h = 1e-7 * a.abs().max(1.0);
                let (l, r) = (f(a - h), f(a + h));
                if !(l.is_finite() && r.is_finite()) || (l - r).abs() > 1e-4 * l.abs().max(1.0) {
                    return Err(format!("f has no limit at x = {}", nice(a)));
                }
                (l + r) / 2.0
            }
        };
        let reach = 1e3 * a.abs().max(1.0);
        let delta = find_delta(&f, a, limit, eps, reach);
        let wide = 1e6 * (a.abs() + limit.abs() + 1.0);
        // The ε band across the plane and the δ band up it.
        row.polygons.push(vec![
            [a - wide, limit - eps],
            [a + wide, limit - eps],
            [a + wide, limit + eps],
            [a - wide, limit + eps],
        ]);
        if delta > 0.0 {
            row.polygons.push(vec![
                [a - delta, -wide],
                [a + delta, -wide],
                [a + delta, wide],
                [a - delta, wide],
            ]);
        }
        row.points.push([a, limit]);
        row.verdict = Some(format!(
            "{}\\ \\text{{(limit)}}\\ \\ \\ \\delta={}\\ \\text{{for}}\\ \\varepsilon={}",
            nice_approx(limit),
            short(delta),
            nice(eps)
        ));
        Ok(())
    }

    fn revolve(
        &mut self,
        input: &RowInput,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try revolve(f, a, b), or revolve(f, g, a, b) for the region between f and g";
        if self.mode != Mode::ThreeD {
            return Err("revolve draws a solid: switch this graph to 3D".into());
        }
        let (f, g, a, b) = match args {
            [f, a, b] => (f, None, a, b),
            [f, g, a, b] => (f, Some(g), a, b),
            _ => return Err(usage.into()),
        };
        let fb = self.tool_body(f, usage)?;
        let outer = self.in_x(&fb, problems)?;
        let inner = match g {
            Some(g) => {
                let gb = self.tool_body(g, usage)?;
                match self.in_x(&gb, problems)? {
                    Some(p) => Some(Some(p)),
                    None => None,
                }
            }
            None => Some(None),
        };
        let (Some((f_low, f)), Some(g), Some(a), Some(b)) = (
            outer,
            inner,
            self.number(a, "a", problems)?,
            self.number(b, "b", problems)?,
        ) else {
            return Ok(());
        };
        let options = &input.tool;
        let vertical = options.axis.as_deref() == Some("y");
        let k = options.at;
        let angle = options
            .angle
            .unwrap_or(360.0)
            .clamp(0.0, 360.0)
            .to_radians();
        // The region's lower edge: g, or the axis itself (or y = 0 when
        // turning about a vertical axis).
        let g_low = g.as_ref().map(|(l, _)| l.clone());
        let base = if vertical { 0.0 } else { k };
        let lower = g_low.unwrap_or(Low::Const(base));
        let g_eval = |x: f64| match &g {
            Some((_, p)) => p.eval(x),
            None => base,
        };
        let c = Low::Const;
        let bx = |o: BinOp, l: Low, r: Low| Low::Bin(o, Box::new(l), Box::new(r));
        let u = || Low::Arg(Arg::X);
        let v = || Low::Arg(Arg::Y);
        let cos = || Low::Call(Builtin::Cos, vec![v()]);
        let sin = || Low::Call(Builtin::Sin, vec![v()]);
        // Each edge curve swept round the axis.
        for edge in [Some(f_low.clone()), g.as_ref().map(|_| lower.clone())]
            .into_iter()
            .flatten()
        {
            let (x, y, z) = if vertical {
                // (u, edge(u), 0) about x = k, which runs up the y axis.
                let r = bx(BinOp::Sub, u(), c(k));
                (
                    bx(BinOp::Add, c(k), bx(BinOp::Mul, r.clone(), cos())),
                    edge,
                    bx(BinOp::Mul, r, sin()),
                )
            } else {
                let r = bx(BinOp::Sub, edge, c(k));
                (
                    u(),
                    bx(BinOp::Add, c(k), bx(BinOp::Mul, r.clone(), cos())),
                    bx(BinOp::Mul, r, sin()),
                )
            };
            row.param_surfaces.push(ParamSurface {
                x: Program::compile(&x)?,
                y: Program::compile(&y)?,
                z: Program::compile(&z)?,
                u: (a, b),
                v: (0.0, angle),
            });
        }
        // The flat region itself, at angle 0.
        let mut region: Vec<[f64; 3]> = (0..=64)
            .map(|i| {
                let x = a + (b - a) * i as f64 / 64.0;
                [x, f.eval(x), 0.0]
            })
            .collect();
        region.extend((0..=64).rev().map(|i| {
            let x = a + (b - a) * i as f64 / 64.0;
            [x, g_eval(x), 0.0]
        }));
        if region.iter().all(|p| p[1].is_finite()) {
            row.facets3.push(region);
        }
        // Volume, scaled by how far round it turns.
        let share = angle / std::f64::consts::TAU;
        let volume = if vertical {
            integral(
                &|x: f64| std::f64::consts::TAU * (x - k).abs() * (f.eval(x) - g_eval(x)).abs(),
                a,
                b,
            )
        } else {
            integral(
                &|x: f64| {
                    let (r1, r2) = ((f.eval(x) - k).abs(), (g_eval(x) - k).abs());
                    std::f64::consts::PI * (r1 * r1 - r2 * r2).abs()
                },
                a,
                b,
            )
        } * share;
        // Slices: discs or washers across a horizontal axis, shells round
        // a vertical one.
        let n = options.slices.unwrap_or(0).min(40);
        let mut slice_sum = 0.0;
        if n > 0 {
            let h = (b - a) / n as f64;
            for i in 0..n {
                let (x0, x1) = (a + i as f64 * h, a + (i + 1) as f64 * h);
                let mid = (x0 + x1) / 2.0;
                let (top, bottom) = (f.eval(mid), g_eval(mid));
                if !top.is_finite() || !bottom.is_finite() {
                    continue;
                }
                if vertical {
                    let (r0, r1) = ((x0 - k).abs(), (x1 - k).abs());
                    let (r0, r1) = (r0.min(r1), r0.max(r1));
                    slice_sum +=
                        std::f64::consts::PI * (r1 * r1 - r0 * r0) * (top - bottom).abs() * share;
                    shell_facets(
                        &mut row.facets3,
                        k,
                        r0,
                        r1,
                        bottom.min(top),
                        bottom.max(top),
                        angle,
                    );
                } else {
                    let (r1, r0) = ((top - k).abs(), (bottom - k).abs());
                    let (r0, r1) = (r0.min(r1), r0.max(r1));
                    slice_sum += std::f64::consts::PI * (r1 * r1 - r0 * r0) * h * share;
                    washer_facets(&mut row.facets3, k, r0, r1, x0, x1, angle);
                }
            }
        }
        let kind = if vertical {
            "shells"
        } else if g.is_some() {
            "washers"
        } else {
            "discs"
        };
        let mut verdict = format!("{}\\ \\text{{(volume)}}", nice_approx(volume));
        if n > 0 {
            verdict.push_str(&format!(
                "\\ \\ \\ \\text{{{n} {kind}}}\\ {}",
                short(slice_sum)
            ));
        }
        row.verdict = Some(verdict);
        Ok(())
    }
}

/// Sides of a polygon round a circle, for slices.
const SLICE_SIDES: usize = 32;

/// A washer (a disc when r0 is 0) across a horizontal axis y = k, from
/// x0 to x1, turned through `angle`, as flat facets.
fn washer_facets(
    out: &mut Vec<Vec<[f64; 3]>>,
    k: f64,
    r0: f64,
    r1: f64,
    x0: f64,
    x1: f64,
    angle: f64,
) {
    let at = |x: f64, r: f64, t: f64| [x, k + r * t.cos(), r * t.sin()];
    let sides = ((SLICE_SIDES as f64 * angle / std::f64::consts::TAU).ceil() as usize).max(2);
    for s in 0..sides {
        let (t0, t1) = (
            angle * s as f64 / sides as f64,
            angle * (s + 1) as f64 / sides as f64,
        );
        for r in [r0, r1] {
            if r > 0.0 {
                out.push(vec![
                    at(x0, r, t0),
                    at(x1, r, t0),
                    at(x1, r, t1),
                    at(x0, r, t1),
                ]);
            }
        }
        for x in [x0, x1] {
            out.push(vec![
                at(x, r0, t0),
                at(x, r1, t0),
                at(x, r1, t1),
                at(x, r0, t1),
            ]);
        }
    }
}

/// A shell round a vertical axis x = k, between radii r0 and r1 and
/// heights y0 and y1, turned through `angle`, as flat facets.
fn shell_facets(
    out: &mut Vec<Vec<[f64; 3]>>,
    k: f64,
    r0: f64,
    r1: f64,
    y0: f64,
    y1: f64,
    angle: f64,
) {
    let at = |r: f64, y: f64, t: f64| [k + r * t.cos(), y, r * t.sin()];
    let sides = ((SLICE_SIDES as f64 * angle / std::f64::consts::TAU).ceil() as usize).max(2);
    for s in 0..sides {
        let (t0, t1) = (
            angle * s as f64 / sides as f64,
            angle * (s + 1) as f64 / sides as f64,
        );
        for r in [r0, r1] {
            if r > 0.0 {
                out.push(vec![
                    at(r, y0, t0),
                    at(r, y1, t0),
                    at(r, y1, t1),
                    at(r, y0, t1),
                ]);
            }
        }
        for y in [y0, y1] {
            out.push(vec![
                at(r0, y, t0),
                at(r1, y, t0),
                at(r1, y, t1),
                at(r0, y, t1),
            ]);
        }
    }
}
