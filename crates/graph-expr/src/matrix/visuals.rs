//! Linear algebra drawn on the graph: row reduction one step at a time,
//! with the rows of an augmented matrix drawn as lines (or planes in 3D)
//! that keep crossing at the same place, and `proj(u, v)`, the projection
//! of a vector onto another vector or onto a matrix's columns.

use super::{arrow, span, Ink, Matrix, Stroke};
use crate::format::matrix_entry_latex;

/// One step of row reduction: the row operation, as LaTeX, and the
/// matrix once it is done. The first step is the matrix as typed, with
/// no operation.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub op: String,
    pub matrix: Matrix,
}

/// The number in front of a row in a row operation: nothing for 1, a
/// minus sign for −1, and a fraction where the number is one.
fn coefficient(v: f64) -> String {
    if (v - 1.0).abs() < 1e-12 {
        String::new()
    } else if (v + 1.0).abs() < 1e-12 {
        "-".into()
    } else {
        matrix_entry_latex(v)
    }
}

/// Gauss–Jordan elimination worked as by hand, one row operation per
/// step: for each column, a row with a 1 there (or else the first with
/// anything there) is swapped up, scaled so its pivot is 1, and used to
/// clear the column in every other row. The last step is `rref`.
pub fn row_reduce_steps(m: &Matrix) -> Vec<Step> {
    let tol = m.tolerance();
    let scale = m.scale_of();
    let mut a = m.clone();
    let mut out = vec![Step {
        op: String::new(),
        matrix: a.clone(),
    }];
    // After the first step, only the row an operation changed needs
    // rounding off again: the others were rounded already, and rounding
    // twice changes nothing.
    let mut first = true;
    let mut push = |a: &mut Matrix, changed: Option<usize>, op: String| {
        match changed {
            _ if first => a.clean(scale),
            Some(r) => a.clean_row(r, scale),
            None => {}
        }
        first = false;
        out.push(Step {
            op,
            matrix: a.clone(),
        });
    };
    let mut r = 0;
    for c in 0..a.cols {
        if r == a.rows {
            break;
        }
        let candidates: Vec<usize> = (r..a.rows).filter(|&i| a.get(i, c).abs() > tol).collect();
        let one = candidates
            .iter()
            .copied()
            .find(|&i| (a.get(i, c) - 1.0).abs() <= tol);
        let Some(p) = one.or(candidates.first().copied()) else {
            continue;
        };
        if p != r {
            a.swap_rows(p, r);
            push(
                &mut a,
                None,
                format!("R_{{{}}}\\leftrightarrow R_{{{}}}", r + 1, p + 1),
            );
        }
        let pivot = a.get(r, c);
        if (pivot - 1.0).abs() > tol {
            for j in 0..a.cols {
                let v = a.get(r, j) / pivot;
                a.set(r, j, v);
            }
            a.set(r, c, 1.0);
            push(
                &mut a,
                Some(r),
                format!(
                    "R_{{{n}}}\\to {}R_{{{n}}}",
                    coefficient(1.0 / pivot),
                    n = r + 1
                ),
            );
        }
        for i in 0..a.rows {
            let f = a.get(i, c);
            if i == r || f.abs() <= tol {
                continue;
            }
            for j in 0..a.cols {
                let v = a.get(i, j) - f * a.get(r, j);
                a.set(i, j, v);
            }
            a.set(i, c, 0.0);
            let (sign, k) = if f > 0.0 { ("-", f) } else { ("+", -f) };
            push(
                &mut a,
                Some(i),
                format!(
                    "R_{{{i}}}\\to R_{{{i}}}{sign}{}R_{{{r}}}",
                    coefficient(k),
                    i = i + 1,
                    r = r + 1
                ),
            );
        }
        r += 1;
    }
    out
}

/// `row_reduce_steps`, remembered for the last few matrices: playing the
/// steps or dragging their slider analyses the graph every frame with
/// the same matrix, and a 20×20 one takes up to 400 steps.
pub fn row_reduce_steps_cached(m: &Matrix) -> std::rc::Rc<Vec<Step>> {
    use std::cell::RefCell;
    use std::rc::Rc;
    const KEPT: usize = 8;
    thread_local! {
        static DONE: RefCell<Vec<(Matrix, Rc<Vec<Step>>)>> = const { RefCell::new(Vec::new()) };
    }
    // Matrices with a NaN never compare equal, so they are never reused.
    DONE.with(|done| {
        let mut done = done.borrow_mut();
        if let Some(i) = done.iter().position(|(a, _)| a == m) {
            let hit = done.remove(i);
            let steps = hit.1.clone();
            done.push(hit);
            return steps;
        }
        let steps = Rc::new(row_reduce_steps(m));
        if done.len() == KEPT {
            done.remove(0);
        }
        done.push((m.clone(), steps.clone()));
        steps
    })
}

/// How far drawn lines reach from where they pass nearest the origin.
const REACH: f64 = 120.0;

/// A subscript number, for labels drawn as plain text: R₁, R₂.
fn subscript(n: usize) -> String {
    n.to_string()
        .chars()
        .map(|d| char::from_u32(0x2080 + d.to_digit(10).unwrap_or(0)).unwrap_or(d))
        .collect()
}

/// The rows of an augmented matrix with three columns, `a x + b y = c`,
/// each drawn as a line in its own colour and labelled R₁, R₂, …. Row
/// operations move the lines but never where they all meet.
pub fn equation_lines(m: &Matrix) -> Vec<Stroke> {
    let mut out = Vec::new();
    if m.cols != 3 {
        return out;
    }
    let tol = m.tolerance();
    for i in 0..m.rows {
        let (a, b, c) = (m.get(i, 0), m.get(i, 1), m.get(i, 2));
        let n2 = a * a + b * b;
        if n2.sqrt() <= tol || !n2.is_finite() || !c.is_finite() {
            continue;
        }
        let len = n2.sqrt();
        let p0 = [a * c / n2, b * c / n2];
        let d = [-b / len, a / len];
        let points: Vec<[f64; 2]> = (-240..=240)
            .map(|k| {
                let t = REACH * k as f64 / 240.0;
                [p0[0] + d[0] * t, p0[1] + d[1] * t]
            })
            .collect();
        out.push(Stroke {
            points,
            ink: Ink::Equation(i as u8),
            dashed: false,
            filled: false,
            label: None,
        });
        // The label sits a little along the line from its nearest point
        // to the origin, so lines through one point don't share a label.
        let along = 1.0 + i as f64 * 1.5;
        out.push(Stroke {
            points: vec![[p0[0] + d[0] * along, p0[1] + d[1] * along]],
            ink: Ink::Equation(i as u8),
            dashed: false,
            filled: false,
            label: Some(format!("R{}", subscript(i + 1))),
        });
    }
    out
}

/// The rows of an augmented matrix with four columns, `a x + b y + c z
/// = d`, as the expressions `a x + b y + c z − d` whose zero set is each
/// row's plane.
pub fn equation_planes(m: &Matrix) -> Vec<crate::compile::Low> {
    use crate::compile::{Arg, BinOp, Low};
    if m.cols != 4 {
        return Vec::new();
    }
    let tol = m.tolerance();
    let term =
        |k: f64, arg: Arg| Low::Bin(BinOp::Mul, Box::new(Low::Const(k)), Box::new(Low::Arg(arg)));
    let add = |a: Low, b: Low| Low::Bin(BinOp::Add, Box::new(a), Box::new(b));
    (0..m.rows)
        .filter(|&i| (0..3).any(|j| m.get(i, j).abs() > tol))
        .map(|i| {
            let sum = add(
                add(term(m.get(i, 0), Arg::X), term(m.get(i, 1), Arg::Y)),
                term(m.get(i, 2), Arg::Z),
            );
            Low::Bin(BinOp::Sub, Box::new(sum), Box::new(Low::Const(m.get(i, 3))))
        })
        .collect()
}

// ---- Projections -----------------------------------------------------------

/// The projection of `u` onto the span of the columns of `onto`.
#[derive(Clone, Debug, PartialEq)]
pub struct Projection {
    pub u: Vec<f64>,
    /// Independent columns spanning what `u` is projected onto.
    pub basis: Vec<Vec<f64>>,
    /// Set when projecting onto one vector, which is then drawn.
    pub onto: Option<Vec<f64>>,
    pub p: Vec<f64>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Projects `u` onto the column space of `onto` (n rows): onto its pivot
/// columns `B`, `p = B (BᵀB)⁻¹ Bᵀ u`.
pub fn project(u: &[f64], onto: &Matrix, single: bool) -> Result<Projection, String> {
    if onto.rows != u.len() {
        return Err(format!(
            "proj needs vectors of the same size: this one has {} entries and what it projects onto has {}",
            u.len(),
            onto.rows
        ));
    }
    let (_, pivots) = onto.rref_with(onto.tolerance());
    let basis: Vec<Vec<f64>> = pivots
        .iter()
        .map(|&c| (0..onto.rows).map(|r| onto.get(r, c)).collect())
        .collect();
    if basis.is_empty() {
        return Err("Can't project onto the zero vector".into());
    }
    let k = basis.len();
    let mut gram = Matrix::new(k, k, vec![0.0; k * k]);
    for i in 0..k {
        for j in 0..k {
            gram.set(i, j, dot(&basis[i], &basis[j]));
        }
    }
    let coeffs = gram.inverse()?.mul(&Matrix::new(
        k,
        1,
        basis.iter().map(|b| dot(b, u)).collect(),
    ))?;
    let mut p = vec![0.0; u.len()];
    for (i, b) in basis.iter().enumerate() {
        for (pj, bj) in p.iter_mut().zip(b) {
            *pj += coeffs.get(i, 0) * bj;
        }
    }
    let scale = u.iter().chain(&p).fold(1.0f64, |m, v| m.max(v.abs()));
    for v in &mut p {
        if v.abs() < 1e-12 * scale {
            *v = 0.0;
        } else {
            *v = super::significant(*v);
        }
    }
    Ok(Projection {
        u: u.to_vec(),
        onto: single.then(|| basis[0].clone()),
        basis,
        p,
    })
}

impl Projection {
    /// The picture in the plane: the line projected onto (dashed), the
    /// vector projected onto, u in the row's colour, its projection in
    /// orange, and the dashed drop from u to it with a right-angle mark.
    pub fn strokes(&self) -> Vec<Stroke> {
        let mut out = Vec::new();
        if self.u.len() != 2 {
            return out;
        }
        let (u, p) = ([self.u[0], self.u[1]], [self.p[0], self.p[1]]);
        if self.basis.len() == 1 {
            span(
                [self.basis[0][0], self.basis[0][1]],
                Ink::Subspace,
                &mut out,
            );
        }
        if let Some(v) = &self.onto {
            arrow([v[0], v[1]], Ink::IHat, &mut out);
        }
        arrow(u, Ink::Row, &mut out);
        arrow(p, Ink::Projection, &mut out);
        let drop = [u[0] - p[0], u[1] - p[1]];
        let (dl, pl) = (drop[0].hypot(drop[1]), p[0].hypot(p[1]));
        if dl > 1e-9 {
            out.push(Stroke {
                points: vec![u, p],
                ink: Ink::Subspace,
                dashed: true,
                filled: false,
                label: None,
            });
            if pl > 1e-9 {
                // The right angle where the drop meets the line, drawn
                // on the side towards the origin.
                let s = 0.25f64.min(dl / 3.0).min(pl / 3.0);
                let a = [-p[0] / pl * s, -p[1] / pl * s];
                let b = [drop[0] / dl * s, drop[1] / dl * s];
                out.push(Stroke {
                    points: vec![
                        [p[0] + a[0], p[1] + a[1]],
                        [p[0] + a[0] + b[0], p[1] + a[1] + b[1]],
                        [p[0] + b[0], p[1] + b[1]],
                    ],
                    ink: Ink::Subspace,
                    dashed: false,
                    filled: false,
                    label: None,
                });
            }
        }
        if pl > 1e-9 {
            out.push(Stroke {
                points: vec![p],
                ink: Ink::Projection,
                dashed: false,
                filled: false,
                label: Some("proj".into()),
            });
        }
        out
    }

    /// The picture in space, as lines in the row's colour: the line
    /// projected onto (or a mesh over the plane), u, its projection, and
    /// the drop from u to it.
    pub fn space(&self) -> Vec<Vec<[f64; 3]>> {
        let mut paths = Vec::new();
        if self.u.len() != 3 {
            return paths;
        }
        let v3 = |v: &[f64]| [v[0], v[1], v[2]];
        let (u, p) = (v3(&self.u), v3(&self.p));
        let o = [0.0; 3];
        match self.basis.len() {
            1 => {
                paths.push(line3(v3(&self.basis[0])));
            }
            2 => {
                // Square axes in the plane, then lines one unit apart
                // along each, so the plane shows without hiding u.
                let a = v3(&self.basis[0]);
                let la = dot(&a, &a).sqrt();
                let e1 = [a[0] / la, a[1] / la, a[2] / la];
                let b = v3(&self.basis[1]);
                let k = dot(&b, &e1);
                let w = [b[0] - k * e1[0], b[1] - k * e1[1], b[2] - k * e1[2]];
                let lw = dot(&w, &w).sqrt();
                let e2 = [w[0] / lw, w[1] / lw, w[2] / lw];
                let at = |s: f64, t: f64| [0, 1, 2].map(|i| e1[i] * s + e2[i] * t);
                for i in -5..=5 {
                    let i = i as f64;
                    paths.push(vec![at(i, -5.0), at(i, 5.0)]);
                    paths.push(vec![at(-5.0, i), at(5.0, i)]);
                }
            }
            _ => {}
        }
        if let Some(v) = &self.onto {
            paths.push(vec![o, v3(v)]);
        }
        paths.push(vec![o, u]);
        paths.push(vec![o, p]);
        paths.push(vec![u, p]);
        paths
    }
}

/// The line through the origin along `v`, in short pieces reaching past
/// the usual 3D box, so clipping to the box keeps the part inside.
fn line3(v: [f64; 3]) -> Vec<[f64; 3]> {
    let len = dot(&v, &v).sqrt();
    (-60..=60)
        .map(|k| {
            let t = 30.0 * k as f64 / 60.0 / len;
            [v[0] * t, v[1] * t, v[2] * t]
        })
        .collect()
}

/// The lines along each eigenvector of a 3×3 matrix, and the
/// eigenvector itself from the origin, for a 3D graph.
pub fn eigen_space(vectors: &Matrix) -> Vec<Vec<[f64; 3]>> {
    let mut out = Vec::new();
    if vectors.rows != 3 {
        return out;
    }
    for c in 0..vectors.cols {
        let v = [vectors.get(0, c), vectors.get(1, c), vectors.get(2, c)];
        let len = dot(&v, &v).sqrt();
        if len == 0.0 || !len.is_finite() {
            continue;
        }
        out.push(line3(v));
        out.push(vec![[0.0; 3], v]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(rows: &[&[f64]]) -> Matrix {
        Matrix::from_rows(&rows.iter().map(|r| r.to_vec()).collect::<Vec<_>>())
    }

    #[test]
    fn steps_end_at_rref_and_name_each_operation() {
        let a = m(&[&[2.0, 4.0, 6.0], &[1.0, 3.0, 5.0]]);
        let steps = row_reduce_steps(&a);
        assert_eq!(steps[0].matrix, a);
        assert_eq!(steps.last().unwrap().matrix, a.rref());
        let ops: Vec<&str> = steps[1..].iter().map(|s| s.op.as_str()).collect();
        // Row 2 already has a 1 in the first column, so it comes up first.
        assert_eq!(
            ops,
            [
                "R_{1}\\leftrightarrow R_{2}",
                "R_{2}\\to R_{2}-2R_{1}",
                "R_{2}\\to -\\frac{1}{2}R_{2}",
                "R_{1}\\to R_{1}-3R_{2}",
            ]
        );
        let b = m(&[
            &[3.0, 1.0, 1.0, 2.0],
            &[0.0, 0.0, 2.0, 4.0],
            &[6.0, 2.0, 0.0, 1.0],
        ]);
        assert_eq!(row_reduce_steps(&b).last().unwrap().matrix, b.rref());
    }

    #[test]
    fn row_lines_keep_their_crossing() {
        let a = m(&[&[1.0, 1.0, 3.0], &[1.0, -1.0, 1.0]]);
        for step in row_reduce_steps(&a) {
            let lines = equation_lines(&step.matrix);
            assert_eq!(lines.len(), 4);
            // (2, 1) is on every line at every step.
            for i in 0..2 {
                let r = |j| step.matrix.get(i, j);
                assert!((r(0) * 2.0 + r(1) - r(2)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn projections() {
        let p = project(&[3.0, 4.0], &m(&[&[1.0], &[0.0]]), true).unwrap();
        assert_eq!(p.p, vec![3.0, 0.0]);
        assert!(p.strokes().iter().any(|s| s.ink == Ink::Projection));
        let p = project(&[1.0, 2.0], &m(&[&[1.0], &[1.0]]), true).unwrap();
        assert_eq!(p.p, vec![1.5, 1.5]);
        // Onto the xy plane, spanned by two columns (and a dependent third).
        let a = m(&[&[1.0, 0.0, 1.0], &[0.0, 1.0, 1.0], &[0.0, 0.0, 0.0]]);
        let p = project(&[1.0, 2.0, 3.0], &a, false).unwrap();
        assert_eq!(p.p, vec![1.0, 2.0, 0.0]);
        assert!(p
            .space()
            .iter()
            .flatten()
            .all(|q| q[2] == 0.0 || q == &[1.0, 2.0, 3.0]));
        assert!(project(&[1.0, 2.0], &m(&[&[0.0], &[0.0]]), true).is_err());
    }
}
