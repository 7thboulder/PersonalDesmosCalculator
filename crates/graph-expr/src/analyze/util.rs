//! Helpers for reading values back out, least squares and small checks on
//! statements.

use super::*;

/// Compiles each number in `val`, recording the first failure.
pub(super) fn compile_all<T>(
    val: &Val,
    error: &mut Option<String>,
    make: impl Fn(Program) -> T,
) -> Vec<T> {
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
pub(super) fn numbers_of(v: &Value, rows: usize, error: &mut Option<String>) -> Option<Vec<f64>> {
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

pub(super) fn points_of(v: &Value) -> Vec<[f64; 2]> {
    let finite = |p: &[f64; 2]| p[0].is_finite() && p[1].is_finite();
    match v {
        Value::Point(a, b) => [[*a, *b]].into_iter().filter(finite).collect(),
        Value::Points(ps) => ps.iter().copied().filter(finite).collect(),
        _ => Vec::new(),
    }
}

pub(super) fn points3_of(v: &Value) -> Vec<[f64; 3]> {
    let finite = |p: &[f64; 3]| p.iter().all(|c| c.is_finite());
    match v {
        Value::Point3(p) => [*p].into_iter().filter(finite).collect(),
        Value::Points3(ps) => ps.iter().copied().filter(finite).collect(),
        _ => Vec::new(),
    }
}

pub(super) fn polygons3_of(v: &Value) -> Vec<Vec<[f64; 3]>> {
    match v {
        Value::Polygon3(p) => vec![p.clone()],
        Value::Polygons3(ps) => ps.clone(),
        _ => Vec::new(),
    }
}

pub(super) fn polygons_of(v: &Value) -> Vec<Vec<[f64; 2]>> {
    match v {
        Value::Polygon(p) => vec![p.clone()],
        Value::Polygons(ps) => ps.clone(),
        _ => Vec::new(),
    }
}

/// A list or point of plain numbers, which shows no value under its row.
pub(super) fn is_literal(e: &Expr) -> bool {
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

pub(super) fn is_system_statement(statement: &Statement) -> bool {
    let Statement::Relation(a, _, b) = statement else {
        return false;
    };
    let is = |e: &Expr| matches!(e, Expr::Point(p, q) if is_var(p, "x'") && is_var(q, "y'"));
    is(a) || is(b) || is_system3(a) || is_system3(b)
}

pub(super) fn is_system3_statement(statement: &Statement) -> bool {
    matches!(statement, Statement::Relation(a, _, b) if is_system3(a) || is_system3(b))
}

/// `(x', y', z')`, the left side of a system in three unknowns.
pub(super) fn is_system3(e: &Expr) -> bool {
    matches!(e, Expr::Point3(p, q, r) if is_var(p, "x'") && is_var(q, "y'") && is_var(r, "z'"))
}

pub(super) fn is_var(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Var(n) if n == name)
}

pub(super) const SEEDS_HINT: &str = "Initial points are written like (0, 1) or [(0, 1), (2, -1)]";

/// Undefined names that Desmos would offer as sliders.
/// The values of `n` parameters that make the residuals smallest in the
/// least-squares sense, by Levenberg-Marquardt from a few starting points.
/// None when no start gets anywhere finite.
pub(super) fn least_squares(residuals: &dyn Fn(&[f64]) -> Vec<f64>, n: usize) -> Option<Vec<f64>> {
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
pub(super) fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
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

pub(super) fn slider_names(missing: &[String]) -> Vec<String> {
    missing.iter().filter(|m| definable(m)).cloned().collect()
}

/// Turns the shaded regions of an inequality analysed in space into
/// translucent solids.
pub(super) fn solids(mut row: RowAnalysis) -> RowAnalysis {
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
pub(super) fn direction(c: &Condition) -> Option<bool> {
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

pub(super) const EVERYWHERE: &str = "This is true everywhere, so there's nothing to draw.";

/// Whether an equation's left side minus its right is 0 wherever it's
/// defined, as `x^2 + y^2 = r^2` is (r is the distance from the origin):
/// there is no curve, and tracing one draws noise.
pub(super) fn zero_everywhere(program: &Program) -> bool {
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
pub(super) fn truth_latex(constants: &[Option<f64>], compare: Compare) -> String {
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
pub(super) fn peel_restrictions(e: &Expr, conditions: &mut Vec<Condition>) -> Expr {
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
