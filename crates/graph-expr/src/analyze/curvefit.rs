//! Curves through a list of points, each a whole row:
//!
//! - `spline(P)`: the smooth curve (a cubic spline) through every point of
//!   P, in the order P lists them. When the last point is the first, the
//!   curve closes up smoothly.
//! - `curvefit(P, n)`: the polynomial curve of degree n that comes closest
//!   to the points, by least squares, for points with noise in them. The
//!   row shows its formula in t. Left out, n is chosen: the degree past
//!   which a higher one only follows the noise (by the Bayesian
//!   information criterion).
//!
//! P is a list of points, flat or in 3D. Both curves are traced by t from
//! 0 to 1, spaced by distance along the points (chord length), so t = 0.5
//! is about halfway along.

use super::*;

/// The most points a spline goes through. Every piece is worked out on
/// each evaluation, so far more would slow drawing.
const MAX_POINTS: usize = 5000;
/// The highest degree for `curvefit`; past it the fit only follows noise.
const MAX_DEGREE: usize = 12;

/// Whether `f` draws a whole row.
pub(super) fn draws_row(f: ShapeFn) -> bool {
    matches!(f, ShapeFn::Spline | ShapeFn::CurveFit)
}

pub(super) fn name(f: ShapeFn) -> &'static str {
    match f {
        ShapeFn::Spline => "spline",
        _ => "curvefit",
    }
}

/// The points as rows of 2 or 3 coordinates, with repeats in a row taken
/// out (they would make a piece of zero length).
fn points_from(v: &Value) -> Option<Vec<Vec<f64>>> {
    let raw: Vec<Vec<f64>> = match v {
        Value::Points(ps) => ps.iter().map(|p| p.to_vec()).collect(),
        Value::Points3(ps) => ps.iter().map(|p| p.to_vec()).collect(),
        _ => return None,
    };
    let mut out: Vec<Vec<f64>> = Vec::with_capacity(raw.len());
    for p in raw {
        if !p.iter().all(|c| c.is_finite()) {
            continue;
        }
        if out.last().is_some_and(|q| distance(q, &p) == 0.0) {
            continue;
        }
        out.push(p);
    }
    Some(out)
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y) * (x - y))
        .sum::<f64>()
        .sqrt()
}

/// Where each point sits along t from 0 to 1, by distance along the points.
fn chord_params(points: &[Vec<f64>]) -> Vec<f64> {
    let mut t = vec![0.0; points.len()];
    for i in 1..points.len() {
        t[i] = t[i - 1] + distance(&points[i - 1], &points[i]);
    }
    let total = *t.last().unwrap_or(&0.0);
    if total > 0.0 {
        t.iter_mut().for_each(|v| *v /= total);
    }
    t
}

/// One cubic piece on [t0, t0 + h]: y + b s + c s² + d s³ with s = t - t0.
#[derive(Clone, Copy, Debug)]
struct Piece {
    t0: f64,
    y: f64,
    b: f64,
    c: f64,
    d: f64,
}

/// The cubic spline through (t_i, y_i): natural (straight at the ends) when
/// open, periodic when the curve closes.
fn spline_pieces(t: &[f64], y: &[f64], closed: bool) -> Vec<Piece> {
    let n = t.len();
    let h: Vec<f64> = (0..n - 1).map(|i| t[i + 1] - t[i]).collect();
    let slope: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
    // Second derivatives at each point.
    let m = if n == 2 {
        vec![0.0; 2]
    } else if closed {
        // Points 0..n-1 with point n-1 the same as point 0: unknowns
        // M_0..M_{n-2}, wrapping round.
        let k = n - 1;
        let hp = |i: usize| h[(i + k - 1) % k];
        let sp = |i: usize| slope[(i + k - 1) % k];
        let sub: Vec<f64> = (0..k).map(hp).collect();
        let diag: Vec<f64> = (0..k).map(|i| 2.0 * (hp(i) + h[i])).collect();
        let sup: Vec<f64> = h[..k].to_vec();
        let rhs: Vec<f64> = (0..k).map(|i| 6.0 * (slope[i] - sp(i))).collect();
        let mut m = cyclic_solve(&sub, &diag, &sup, &rhs);
        m.push(m[0]);
        m
    } else {
        let k = n - 2;
        let sub: Vec<f64> = (0..k).map(|i| h[i]).collect();
        let diag: Vec<f64> = (0..k).map(|i| 2.0 * (h[i] + h[i + 1])).collect();
        let sup: Vec<f64> = (0..k).map(|i| h[i + 1]).collect();
        let rhs: Vec<f64> = (0..k).map(|i| 6.0 * (slope[i + 1] - slope[i])).collect();
        let inner = tridiagonal_solve(&sub, &diag, &sup, &rhs);
        let mut m = vec![0.0];
        m.extend(inner);
        m.push(0.0);
        m
    };
    (0..n - 1)
        .map(|i| Piece {
            t0: t[i],
            y: y[i],
            b: slope[i] - h[i] * (2.0 * m[i] + m[i + 1]) / 6.0,
            c: m[i] / 2.0,
            d: (m[i + 1] - m[i]) / (6.0 * h[i]),
        })
        .collect()
}

/// Solves a tridiagonal system (`sub[0]` and the last `sup` unused) by the
/// Thomas algorithm. The spline's systems are diagonally dominant.
fn tridiagonal_solve(sub: &[f64], diag: &[f64], sup: &[f64], rhs: &[f64]) -> Vec<f64> {
    let n = diag.len();
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    for i in 0..n {
        let below = if i > 0 { sub[i] } else { 0.0 };
        let denom = diag[i] - if i > 0 { below * c[i - 1] } else { 0.0 };
        c[i] = sup[i] / denom;
        d[i] = (rhs[i] - if i > 0 { below * d[i - 1] } else { 0.0 }) / denom;
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        x[i] = d[i] - if i + 1 < n { c[i] * x[i + 1] } else { 0.0 };
    }
    x
}

/// Solves a tridiagonal system that wraps round (`sub[0]` links the first
/// row to the last, the last `sup` the last to the first), by
/// Sherman-Morrison.
fn cyclic_solve(sub: &[f64], diag: &[f64], sup: &[f64], rhs: &[f64]) -> Vec<f64> {
    let n = diag.len();
    if n == 1 {
        return vec![rhs[0] / (diag[0] + sub[0] + sup[0])];
    }
    if n == 2 {
        // [d0, s0+u0; s1+u1, d1]
        let (a, b, c, d) = (diag[0], sub[0] + sup[0], sub[1] + sup[1], diag[1]);
        let det = a * d - b * c;
        return vec![
            (rhs[0] * d - b * rhs[1]) / det,
            (a * rhs[1] - c * rhs[0]) / det,
        ];
    }
    let (alpha, beta) = (sup[n - 1], sub[0]);
    let gamma = -diag[0];
    let mut bb = diag.to_vec();
    bb[0] -= gamma;
    bb[n - 1] -= alpha * beta / gamma;
    let x = tridiagonal_solve(sub, &bb, sup, rhs);
    let mut u = vec![0.0; n];
    u[0] = gamma;
    u[n - 1] = alpha;
    let z = tridiagonal_solve(sub, &bb, sup, &u);
    let fact = (x[0] + beta * x[n - 1] / gamma) / (1.0 + z[0] + beta * z[n - 1] / gamma);
    x.iter().zip(&z).map(|(xi, zi)| xi - fact * zi).collect()
}

fn add(a: Low, b: Low) -> Low {
    Low::Bin(BinOp::Add, Box::new(a), Box::new(b))
}

fn mul(a: Low, b: Low) -> Low {
    Low::Bin(BinOp::Mul, Box::new(a), Box::new(b))
}

/// c_0 + c_1 x + … by Horner's rule.
fn horner(c: &[f64], x: &Low) -> Low {
    let mut out = Low::Const(*c.last().unwrap_or(&0.0));
    for &ck in c.iter().rev().skip(1) {
        out = add(mul(out, x.clone()), Low::Const(ck));
    }
    out
}

/// The pieces as one expression in t: a balanced tree of choices by which
/// piece t falls in, so each evaluation compares only a few times.
fn pieces_low(pieces: &[Piece]) -> Low {
    if pieces.len() == 1 {
        let p = pieces[0];
        let s = Low::Bin(
            BinOp::Sub,
            Box::new(Low::Arg(Arg::X)),
            Box::new(Low::Const(p.t0)),
        );
        return horner(&[p.y, p.b, p.c, p.d], &s);
    }
    let mid = pieces.len() / 2;
    Low::Select(
        Box::new(Low::Bin(
            BinOp::Lt,
            Box::new(Low::Arg(Arg::X)),
            Box::new(Low::Const(pieces[mid].t0)),
        )),
        Box::new(pieces_low(&pieces[..mid])),
        Box::new(pieces_low(&pieces[mid..])),
    )
}

/// Least squares: the coefficients c of the polynomial of degree `degree`
/// in t closest to y at the ts, worked out in Chebyshev polynomials of
/// s = 2t − 1 (well conditioned) by Householder QR, then turned back into
/// powers of t.
fn poly_fit(t: &[f64], y: &[f64], degree: usize) -> Vec<f64> {
    let m = t.len();
    let k = degree + 1;
    // Rows of the Chebyshev design matrix.
    let mut a: Vec<Vec<f64>> = t
        .iter()
        .map(|&ti| {
            let s = 2.0 * ti - 1.0;
            let mut row = vec![1.0; k];
            if k > 1 {
                row[1] = s;
            }
            for j in 2..k {
                row[j] = 2.0 * s * row[j - 1] - row[j - 2];
            }
            row
        })
        .collect();
    let mut b = y.to_vec();
    for j in 0..k {
        let norm = (j..m).map(|i| a[i][j] * a[i][j]).sum::<f64>().sqrt();
        if norm == 0.0 {
            continue;
        }
        let alpha = if a[j][j] > 0.0 { -norm } else { norm };
        let mut v: Vec<f64> = (j..m).map(|i| a[i][j]).collect();
        v[0] -= alpha;
        let vv = v.iter().map(|x| x * x).sum::<f64>();
        if vv == 0.0 {
            continue;
        }
        for col in j..k {
            let dot: f64 = (j..m).map(|i| v[i - j] * a[i][col]).sum();
            let f = 2.0 * dot / vv;
            for i in j..m {
                a[i][col] -= f * v[i - j];
            }
        }
        let dot: f64 = (j..m).map(|i| v[i - j] * b[i]).sum();
        let f = 2.0 * dot / vv;
        for i in j..m {
            b[i] -= f * v[i - j];
        }
    }
    let mut cheb = vec![0.0; k];
    for j in (0..k).rev() {
        let mut s = b[j];
        for col in j + 1..k {
            s -= a[j][col] * cheb[col];
        }
        cheb[j] = if a[j][j] == 0.0 { 0.0 } else { s / a[j][j] };
    }
    // Chebyshev in s to powers of s: T_{j+1} = 2 s T_j − T_{j−1}.
    let mut in_s = vec![0.0; k];
    let mut prev = vec![0.0; k];
    let mut cur = vec![0.0; k];
    cur[0] = 1.0;
    for (j, &cj) in cheb.iter().enumerate() {
        if j == 1 {
            prev = cur.clone();
            cur = vec![0.0; k];
            cur[1] = 1.0;
        } else if j > 1 {
            let mut next = vec![0.0; k];
            for p in 0..k - 1 {
                next[p + 1] += 2.0 * cur[p];
            }
            for p in 0..k {
                next[p] -= prev[p];
            }
            prev = std::mem::replace(&mut cur, next);
        }
        for p in 0..k {
            in_s[p] += cj * cur[p];
        }
    }
    // Powers of s = 2t − 1 to powers of t, by the binomial theorem.
    let mut in_t = vec![0.0; k];
    for (p, &cp) in in_s.iter().enumerate() {
        let mut binom = 1.0;
        for q in 0..=p {
            // C(p, q) (2t)^q (−1)^(p−q)
            let sign = if (p - q) % 2 == 0 { 1.0 } else { -1.0 };
            in_t[q] += cp * binom * 2f64.powi(q as i32) * sign;
            binom = binom * (p - q) as f64 / (q + 1) as f64;
        }
    }
    in_t
}

/// The squared distance from the points to the degree-n fit, summed.
fn residual(t: &[f64], points: &[Vec<f64>], n: usize) -> f64 {
    (0..points[0].len())
        .map(|d| {
            let y: Vec<f64> = points.iter().map(|p| p[d]).collect();
            let c = poly_fit(t, &y, n);
            t.iter()
                .zip(&y)
                .map(|(&ti, &yi)| (eval_poly(&c, ti) - yi).powi(2))
                .sum::<f64>()
        })
        .sum()
}

/// The degree a fit with none given uses: the one with the lowest
/// Bayesian information criterion, which weighs how close the curve comes
/// against how many coefficients it takes.
fn best_degree(t: &[f64], points: &[Vec<f64>]) -> usize {
    let m = points.len();
    let samples = (m * points[0].len()) as f64;
    let top = MAX_DEGREE.min(m.saturating_sub(2)).max(1);
    let size = points
        .iter()
        .flat_map(|p| p.iter())
        .fold(0.0f64, |a, v| a.max(v.abs()))
        .max(1e-300);
    // Below this the points are on the curve up to rounding.
    let floor = samples * (1e-12 * size).powi(2);
    let mut best = (f64::INFINITY, 1);
    for n in 1..=top {
        let rss = residual(t, points, n).max(floor);
        let params = (n + 1) as f64 * points[0].len() as f64;
        let bic = samples * (rss / samples).ln() + params * samples.ln();
        if bic < best.0 - 1e-9 {
            best = (bic, n);
        }
    }
    best.1
}

fn eval_poly(c: &[f64], t: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, &ck| acc * t + ck)
}

/// v to 4 significant figures, as LaTeX.
fn sig4(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return crate::format::value_latex(v);
    }
    let scale = 10f64.powi(3 - v.abs().log10().floor() as i32);
    crate::format::value_latex((v * scale).round() / scale)
}

/// A polynomial in t as LaTeX, its coefficients to 4 significant figures,
/// leaving out those too small to matter.
fn poly_latex(c: &[f64]) -> String {
    let big = c.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let mut out = String::new();
    for (k, &ck) in c.iter().enumerate() {
        if ck == 0.0 || ck.abs() < 1e-9 * big {
            continue;
        }
        let size = sig4(ck.abs());
        let power = match k {
            0 => String::new(),
            1 => "t".into(),
            _ => format!("t^{{{k}}}"),
        };
        let size = if k > 0 && size == "1" {
            String::new()
        } else {
            size
        };
        let sign = if ck < 0.0 {
            "-"
        } else if out.is_empty() {
            ""
        } else {
            "+"
        };
        out.push_str(&format!("{sign}{size}{power}"));
    }
    if out.is_empty() {
        "0".into()
    } else {
        out
    }
}

impl Env {
    pub(super) fn curve_fit_row(
        &mut self,
        input: &RowInput,
        f: ShapeFn,
        args: &[Expr],
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, RowKind::Curve);
        let mut problems = Problems::default();
        let result = self.curve_through(f, args, &mut row, &mut problems);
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

    fn curve_through(
        &mut self,
        f: ShapeFn,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = match f {
            ShapeFn::Spline => {
                "Try spline(P) for a list of points P: the smooth curve through every point"
            }
            _ => "Try curvefit(P, n) for a list of points P: the degree-n curve closest to them",
        };
        let (list, degree) = match (f, args) {
            (ShapeFn::Spline, [p]) => (p, None),
            (ShapeFn::CurveFit, [p]) => (p, Some(None)),
            (ShapeFn::CurveFit, [p, n]) => (p, Some(Some(n))),
            _ => return Err(usage.into()),
        };
        let Some(value) = self.constant(list, problems) else {
            if problems.missing.is_empty() && problems.errors.is_empty() {
                return Err(usage.into());
            }
            return Ok(());
        };
        let Some(points) = points_from(&value) else {
            return Err(usage.into());
        };
        let degree = match degree {
            None => None,
            Some(None) => Some(0),
            Some(Some(n)) => match self.constant(n, problems) {
                None => return Ok(()),
                Some(Value::Number(n)) if n.is_finite() && n >= 1.0 => {
                    Some((n.round() as usize).min(MAX_DEGREE))
                }
                Some(_) => return Err("The degree n must be a whole number, 1 or more".into()),
            },
        };
        if points.len() < 2 {
            return Err("Give at least 2 different points".into());
        }
        if points.len() > MAX_POINTS {
            return Err(format!("Use at most {MAX_POINTS} points"));
        }
        let dims = points[0].len();
        let t = chord_params(&points);
        let coord = |d: usize| points.iter().map(|p| p[d]).collect::<Vec<f64>>();
        let mut lows: Vec<Low> = Vec::with_capacity(dims);
        match degree {
            None => {
                // Closed when it comes back to where it started.
                let span = t.len();
                let closed = span >= 4 && {
                    let size = points
                        .iter()
                        .flat_map(|p| p.iter())
                        .fold(0.0f64, |m, v| m.max(v.abs()))
                        .max(1.0);
                    distance(&points[0], &points[span - 1]) <= 1e-9 * size
                };
                for d in 0..dims {
                    let mut y = coord(d);
                    if closed {
                        y[span - 1] = y[0];
                    }
                    lows.push(pieces_low(&spline_pieces(&t, &y, closed)));
                }
            }
            Some(n) => {
                let chosen = n == 0;
                let n = if chosen {
                    best_degree(&t, &points)
                } else {
                    n.min(points.len() - 1)
                };
                let mut formulas = Vec::with_capacity(dims);
                let mut squared = 0.0;
                for d in 0..dims {
                    let y = coord(d);
                    let c = poly_fit(&t, &y, n);
                    squared += t
                        .iter()
                        .zip(&y)
                        .map(|(&ti, &yi)| (eval_poly(&c, ti) - yi).powi(2))
                        .sum::<f64>();
                    formulas.push(poly_latex(&c));
                    lows.push(horner(&c, &Low::Arg(Arg::X)));
                }
                let rms = (squared / points.len() as f64).sqrt();
                let degree = if chosen {
                    format!(",\\ \\operatorname{{degree}}\\ {n}")
                } else {
                    String::new()
                };
                row.verdict = Some(format!(
                    "\\left({}\\right),\\ 0\\le t\\le1,\\ \\operatorname{{RMS}}\\ \\operatorname{{error}}={}{degree}",
                    formulas.join(",\\ "),
                    sig4(rms)
                ));
            }
        }
        let programs = lows
            .iter()
            .map(Program::compile)
            .collect::<Result<Vec<_>, _>>()?;
        match programs.as_slice() {
            [x, y] => row.parametrics.push(Parametric {
                x: x.clone(),
                y: y.clone(),
                domain: (0.0, 1.0),
            }),
            [x, y, z] => row.curves3.push(Curve3 {
                x: x.clone(),
                y: y.clone(),
                z: z.clone(),
                domain: (0.0, 1.0),
            }),
            _ => return Err(usage.into()),
        }
        // Points written out in the row are drawn too; a list named on its
        // own row is drawn there already.
        if !matches!(list, Expr::Var(_)) {
            match points[0].len() {
                2 => row.points = points.iter().map(|p| [p[0], p[1]]).collect(),
                _ => row.points3 = points.iter().map(|p| [p[0], p[1], p[2]]).collect(),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_spline_goes_through_every_point() {
        let t = [0.0, 0.2, 0.5, 1.0];
        let y = [1.0, 3.0, -2.0, 4.0];
        let pieces = spline_pieces(&t, &y, false);
        let p = Program::compile(&pieces_low(&pieces)).unwrap();
        for (ti, yi) in t.iter().zip(&y) {
            assert!((p.eval(*ti) - yi).abs() < 1e-12, "{ti}");
        }
    }

    #[test]
    fn closed_spline_matches_slopes_at_the_join() {
        let n = 9;
        let t: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64).collect();
        let y: Vec<f64> = t
            .iter()
            .map(|t| (std::f64::consts::TAU * t).cos())
            .collect();
        let pieces = spline_pieces(&t, &y, true);
        let p = Program::compile(&pieces_low(&pieces)).unwrap();
        let h = 1e-6;
        let start = (p.eval(h) - p.eval(0.0)) / h;
        let end = (p.eval(1.0) - p.eval(1.0 - h)) / h;
        assert!((start - end).abs() < 1e-3, "{start} {end}");
        // And it is close to the cosine it samples.
        assert!((p.eval(0.0625) - (std::f64::consts::TAU * 0.0625).cos()).abs() < 1e-2);
    }

    #[test]
    fn polynomial_fit_recovers_a_cubic() {
        let t: Vec<f64> = (0..20).map(|i| i as f64 / 19.0).collect();
        let y: Vec<f64> = t.iter().map(|t| 2.0 - 3.0 * t + 0.5 * t * t * t).collect();
        let c = poly_fit(&t, &y, 3);
        for (got, want) in c.iter().zip([2.0, -3.0, 0.0, 0.5]) {
            assert!((got - want).abs() < 1e-9, "{c:?}");
        }
        assert_eq!(poly_latex(&c), "2-3t+0.5t^{3}");
    }
}
