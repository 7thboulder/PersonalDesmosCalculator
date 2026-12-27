//! Solving a problem's equations for its unknowns, one at a time, as it is
//! done by hand: take an equation with one unknown that appears simply (to
//! the first power), make that unknown the subject, put it into the rest.
//! An equation left with one unknown that is not simple (a time in a
//! quadratic, an angle) goes to the Solve button's equation solver; if
//! even that fails and every value is a number, Newton's method finishes.

use super::quantity::{Quantities, Unit};
use super::Step;
use crate::symbolic::latex::{latex, name as latex_name};
use crate::symbolic::poly::coeffs;
use crate::symbolic::solve::common_factor;
use crate::symbolic::solve::{solve, Outcome};
use crate::symbolic::sym::{add, div, expand, mul, neg, num_den, together, Sym};
use crate::symbolic::{nice, Steps};

/// One equation, `lhs = rhs`, with the words that say where it came from.
#[derive(Clone, Debug)]
pub struct Equation {
    pub label: String,
    pub lhs: Sym,
    pub rhs: Sym,
}

impl Equation {
    pub fn new(label: impl Into<String>, lhs: Sym, rhs: Sym) -> Equation {
        Equation {
            label: label.into(),
            lhs,
            rhs,
        }
    }

    fn zero(&self) -> Sym {
        add(vec![self.lhs.clone(), neg(self.rhs.clone())])
    }

    pub fn latex(&self) -> String {
        format!("{}={}", latex(&self.lhs), latex(&self.rhs))
    }
}

/// What solving gave: each unknown in terms of the given letters.
#[derive(Clone, Debug, Default)]
pub struct Solved {
    pub values: Vec<(String, Sym)>,
    /// Unknowns no equation fixes.
    pub free: Vec<String>,
    /// Found with numbers only (Newton's method).
    pub numeric: bool,
}

impl Solved {
    pub fn get(&self, name: &str) -> Option<&Sym> {
        self.values.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
}

fn unknowns_in(s: &Sym, unknowns: &[String]) -> Vec<String> {
    unknowns.iter().filter(|u| s.has(u)).cloned().collect()
}

/// `eq` as c₁u + c₀ with c₁ free of every unknown, if it is that.
fn linear_in(eq: &Sym, u: &str, unknowns: &[String]) -> Option<(Sym, Sym)> {
    let c = coeffs(&expand(eq), u)?;
    if c.len() != 2 || c[1].is_zero() {
        return None;
    }
    if unknowns.iter().any(|o| c[1].has(o)) {
        return None;
    }
    Some((c[1].clone(), c[0].clone()))
}

/// The tidier of two forms of a value.
pub fn tidy(s: &Sym) -> Sym {
    let mut best = nice(&trig_merge(s));
    let merged = trig_merge(&best);
    if latex(&merged).len() < latex(&best).len() {
        best = merged;
    }
    let mut st = Steps::quiet();
    let f = crate::symbolic::tidy::final_form(&best, &mut st);
    if latex(&f).len() < latex(&best).len() {
        best = f;
    }
    let t = nice(&crate::symbolic::sym::together(&best));
    if latex(&t).len() < latex(&best).len() {
        best = t;
    }
    best
}

/// Square roots multiplied together as one, and sin·sec, sin/cos as tan
/// (cos·csc as cot): √22·√sec θ·√sin θ is √(22 tan θ).
pub fn trig_merge(s: &Sym) -> Sym {
    use crate::symbolic::sym::{func, mul, pow, Func};
    match s {
        Sym::Add(ts) => crate::symbolic::sym::add(ts.iter().map(trig_merge).collect()),
        Sym::Pow(b, e) => pow(trig_merge(b), (**e).clone()),
        Sym::Fn(f, a) => func(*f, trig_merge(a)),
        Sym::Mul(fs) => {
            let half = crate::symbolic::sym::frac(1, 2);
            let mut roots = Vec::new();
            let mut rest = Vec::new();
            for f in fs.iter().map(trig_merge) {
                match &f {
                    Sym::Pow(b, e) if **e == half => roots.push((**b).clone()),
                    _ => rest.push(f),
                }
            }
            if roots.len() > 1 {
                rest.push(pow(trig_merge(&mul(roots)), half));
            } else if let Some(r) = roots.pop() {
                rest.push(pow(r, half));
            }
            // Pairs of the same angle: (function, power).
            let as_fn = |f: &Sym| -> Option<(Func, Sym, Sym)> {
                match f {
                    Sym::Fn(k, a) => Some((*k, (**a).clone(), crate::symbolic::sym::n(1))),
                    Sym::Pow(b, e) => match &**b {
                        Sym::Fn(k, a) => Some((*k, (**a).clone(), (**e).clone())),
                        _ => None,
                    },
                    _ => None,
                }
            };
            let mut out: Vec<Sym> = Vec::new();
            let mut used = vec![false; rest.len()];
            for i in 0..rest.len() {
                if used[i] {
                    continue;
                }
                let Some((fi, ai, ei)) = as_fn(&rest[i]) else {
                    out.push(rest[i].clone());
                    continue;
                };
                let mut merged = None;
                for j in i + 1..rest.len() {
                    if used[j] {
                        continue;
                    }
                    let Some((fj, aj, ej)) = as_fn(&rest[j]) else {
                        continue;
                    };
                    if ai != aj {
                        continue;
                    }
                    let neg_e = crate::symbolic::sym::neg(ej.clone());
                    let pair = |a: Func, b: Func| (fi == a && fj == b) || (fi == b && fj == a);
                    // sin·sec, sin·cos⁻¹ → tan; cos·csc, cos·sin⁻¹ → cot.
                    let k = if pair(Func::Sin, Func::Sec) && ei == ej {
                        Some(Func::Tan)
                    } else if pair(Func::Cos, Func::Csc) && ei == ej {
                        Some(Func::Cot)
                    } else if pair(Func::Sin, Func::Cos) && ei == neg_e {
                        let sin_e = if fi == Func::Sin {
                            ei.clone()
                        } else {
                            ej.clone()
                        };
                        merged = Some(pow(func(Func::Tan, ai.clone()), sin_e));
                        used[j] = true;
                        break;
                    } else {
                        None
                    };
                    if let Some(k) = k {
                        merged = Some(pow(func(k, ai.clone()), ei.clone()));
                        used[j] = true;
                        break;
                    }
                }
                out.push(merged.unwrap_or_else(|| rest[i].clone()));
            }
            mul(out)
        }
        other => other.clone(),
    }
}

/// Mostly negative terms: worth a minus sign outside.
fn mostly_negative(s: &Sym) -> bool {
    match s {
        Sym::Add(ts) => ts.iter().filter(|t| t.is_negative()).count() * 2 > ts.len(),
        other => other.is_negative(),
    }
}

/// A sum with its shared factor taken out, and whether a minus sign
/// comes out in front: −gm₁μ − gm₁ is −(gm₁(μ + 1)).
fn factored(s: &Sym) -> (bool, Sym) {
    let s = expand(s);
    let flip = mostly_negative(&s);
    let s = if flip { expand(&neg(s)) } else { s };
    let out = if matches!(s, Sym::Add(_)) {
        let cf = common_factor(&s);
        if cf.is_one() || cf.is_num() {
            s
        } else if expand(&cf) == s {
            cf
        } else if !cf.factors().iter().any(|f| matches!(f, Sym::Add(_))) {
            mul(vec![cf.clone(), expand(&div(s, cf))])
        } else {
            s
        }
    } else {
        s
    };
    (flip, out)
}

/// The answer as it is best shown: over one denominator, shared factors
/// out, minus signs in front.
pub fn presentable(s: &Sym) -> Sym {
    let t = tidy(s);
    let (num, den) = num_den(&together(&t));
    let (fn_, num) = factored(&num);
    let (fd, den) = factored(&den);
    let body = if den.is_one() { num } else { div(num, den) };
    let c = if fn_ != fd {
        mul(vec![crate::symbolic::sym::n(-1), body])
    } else {
        body
    };
    if latex(&c).len() <= latex(&t).len() + 16 {
        c
    } else {
        t
    }
}

/// Solves `eqs` for `unknowns`, writing each step.
pub fn solve_system(
    eqs: &[Equation],
    unknowns: &[String],
    q: &Quantities,
    steps: &mut Vec<Step>,
) -> Result<Solved, String> {
    let mut left: Vec<Equation> = eqs.to_vec();
    let mut todo: Vec<String> = unknowns.to_vec();
    let mut found: Vec<(String, Sym)> = Vec::new();
    let mut guard = 0;
    while !todo.is_empty() && guard < 200 {
        guard += 1;
        // Equations with no unknown left say nothing new.
        left.retain(|e| !unknowns_in(&e.zero(), &todo).is_empty());
        if left.is_empty() {
            break;
        }
        // The equation with the fewest unknowns that has one simply.
        let mut best: Option<(usize, String, Sym, Sym, usize)> = None;
        for (i, e) in left.iter().enumerate() {
            let z = e.zero();
            let us = unknowns_in(&z, &todo);
            for u in &us {
                if let Some((c1, c0)) = linear_in(&z, u, &todo) {
                    let score = us.len() * 1000 + z.size();
                    if best.as_ref().is_none_or(|b| score < b.4) {
                        best = Some((i, u.clone(), c1, c0, score));
                    }
                }
            }
        }
        if let Some((i, u, c1, c0, _)) = best {
            let e = left.remove(i);
            let value = presentable(&div(neg(c0), c1));
            steps.push(Step::new(
                format!("From {}, make ${}$ the subject", e.label, latex_name(&u)),
                format!("{}={}", latex_name(&u), latex(&value)),
            ));
            substitute(&mut left, &mut found, &u, &value);
            found.push((u.clone(), value));
            todo.retain(|t| t != &u);
            continue;
        }
        // One equation in one unknown that is not linear.
        let single = left.iter().enumerate().find_map(|(i, e)| {
            let us = unknowns_in(&e.zero(), &todo);
            (us.len() == 1).then(|| (i, us[0].clone()))
        });
        if let Some((i, u)) = single {
            let e = left.remove(i);
            let mut st = Steps::quiet();
            let roots = match solve(e.lhs.clone(), e.rhs.clone(), &u, &mut st, 0) {
                Outcome::Roots(r) => r,
                _ => Vec::new(),
            };
            let Some(value) = pick_root(&roots, &u, q) else {
                // Put the numbers in and try once more.
                let lhs = q.put_values(&e.lhs);
                let rhs = q.put_values(&e.rhs);
                if q.has_letters(&add(vec![lhs.clone(), neg(rhs.clone())]))
                    && unknowns_in(&add(vec![lhs.clone(), neg(rhs.clone())]), &todo).len() == 1
                    && q.put_values(&add(vec![lhs.clone(), neg(rhs.clone())]))
                        .names()
                        .len()
                        > 1
                {
                    return Err(format!(
                        "${}$ could not be solved for in letters; give the other quantities numbers",
                        latex_name(&u)
                    ));
                }
                return numeric(&left, &e, &todo, &found, q, steps);
            };
            steps.push(Step::new(
                format!("Solve {} for ${}$", e.label, latex_name(&u)),
                format!("{}={}", latex_name(&u), latex(&value)),
            ));
            if roots.len() > 1 {
                steps.push(Step::new(
                    format!(
                        "Of the {} solutions, keep the one that makes sense here",
                        roots.len()
                    ),
                    String::new(),
                ));
            }
            substitute(&mut left, &mut found, &u, &value);
            found.push((u.clone(), value));
            todo.retain(|t| t != &u);
            continue;
        }
        // Several unknowns tangled together: numbers.
        let e = left.remove(0);
        return numeric(&left, &e, &todo, &found, q, steps);
    }
    Ok(Solved {
        values: found,
        free: todo,
        numeric: false,
    })
}

fn substitute(left: &mut [Equation], found: &mut [(String, Sym)], u: &str, value: &Sym) {
    for e in left.iter_mut() {
        if e.lhs.has(u) {
            e.lhs = e.lhs.subs_var(u, value);
        }
        if e.rhs.has(u) {
            e.rhs = e.rhs.subs_var(u, value);
        }
    }
    for (_, v) in found.iter_mut() {
        if v.has(u) {
            *v = tidy(&v.subs_var(u, value));
        }
    }
}

/// Of several roots, the one a physical answer can be: real, and positive
/// for a time, length, speed or mass (an angle between 0° and 90°).
fn pick_root(roots: &[Sym], u: &str, q: &Quantities) -> Option<Sym> {
    let unit = q.get(u).map_or(Unit::None, |x| x.unit);
    let mut best: Option<(Sym, f64)> = None;
    for r in roots {
        if r.has("i") {
            continue;
        }
        let v = q.guess(r);
        if !v.is_finite() {
            continue;
        }
        if unit.positive() && v <= 1e-12 {
            continue;
        }
        if unit == Unit::Angle && v > std::f64::consts::FRAC_PI_2 + 1e-9 {
            continue;
        }
        if r.has("k") && !q.list.iter().any(|x| x.name == "k") {
            // A general solution: the principal one is wanted.
            let r0 = r.subs_var("k", &crate::symbolic::sym::n(0));
            return Some(tidy(&r0));
        }
        // The smallest positive time is when it first happens; otherwise
        // the first.
        if best.as_ref().is_none_or(|b| unit.positive() && v < b.1) {
            best = Some((r.clone(), v));
        }
    }
    best.map(|b| b.0)
}

/// Newton's method on what is left, with every typed value in. Letters
/// without values make this impossible.
fn numeric(
    left: &[Equation],
    first: &Equation,
    todo: &[String],
    found: &[(String, Sym)],
    q: &Quantities,
    steps: &mut Vec<Step>,
) -> Result<Solved, String> {
    let mut eqs: Vec<Sym> = vec![q.put_values(&first.zero())];
    eqs.extend(left.iter().map(|e| q.put_values(&e.zero())));
    let letters: Vec<String> = eqs
        .iter()
        .flat_map(|e| e.names())
        .filter(|n| !todo.contains(n))
        .collect();
    if !letters.is_empty() {
        return Err(format!(
            "These equations can only be solved with numbers: give ${}$ a value",
            letters
                .iter()
                .map(|l| latex_name(l))
                .collect::<Vec<_>>()
                .join(",\\ ")
        ));
    }
    let names: Vec<String> = todo
        .iter()
        .filter(|u| eqs.iter().any(|e| e.has(u)))
        .cloned()
        .collect();
    let n = names.len();
    if eqs.len() < n {
        return Err(
            "There are more unknowns than equations: give more values, or set how the bodies move"
                .into(),
        );
    }
    // Starting guesses: 1 (angles 45°), tried at a few scales.
    let mut best: Option<(Vec<f64>, f64)> = None;
    for start in [1.0, 10.0, 0.1, 100.0, -1.0] {
        let mut x: Vec<f64> = names
            .iter()
            .map(|u| match q.get(u).map(|x| x.unit) {
                Some(Unit::Angle) => std::f64::consts::FRAC_PI_4,
                _ => start,
            })
            .collect();
        for _ in 0..100 {
            let f = residuals(&eqs, &names, &x);
            let norm: f64 = f.iter().map(|v| v * v).sum::<f64>().sqrt();
            if !norm.is_finite() {
                break;
            }
            if norm < 1e-12 {
                break;
            }
            // Jacobian by differences, then least squares (normal equations).
            let mut jac = vec![vec![0.0; n]; eqs.len()];
            for j in 0..n {
                let h = 1e-7 * x[j].abs().max(1.0);
                let mut xh = x.clone();
                xh[j] += h;
                let fh = residuals(&eqs, &names, &xh);
                for i in 0..eqs.len() {
                    jac[i][j] = (fh[i] - f[i]) / h;
                }
            }
            let Some(dx) = least_squares(&jac, &f) else {
                break;
            };
            for j in 0..n {
                x[j] -= dx[j];
            }
        }
        let f = residuals(&eqs, &names, &x);
        let norm: f64 = f.iter().map(|v| v * v).sum::<f64>().sqrt();
        let ok = names.iter().zip(&x).all(|(u, v)| {
            let unit = q.get(u).map_or(Unit::None, |x| x.unit);
            !unit.positive() || *v > 0.0
        });
        if norm.is_finite() && ok && best.as_ref().is_none_or(|b| norm < b.1) {
            best = Some((x, norm));
        }
    }
    let Some((x, norm)) = best.filter(|b| b.1 < 1e-6) else {
        return Err("These equations have no solution that makes sense here".into());
    };
    let _ = norm;
    steps.push(Step::new(
        "These equations are not linear in the unknowns, so they are solved numerically",
        String::new(),
    ));
    let mut values: Vec<(String, Sym)> = found.to_vec();
    for (u, v) in names.iter().zip(&x) {
        let value = Sym::Real(*v);
        for (_, f) in values.iter_mut() {
            if f.has(u) {
                *f = f.subs_var(u, &value);
            }
        }
        values.push((u.clone(), value));
    }
    // Earlier values may still hold the ones just found.
    let snapshot = values.clone();
    for (_, f) in values.iter_mut() {
        for (u, v) in &snapshot {
            if f.has(u) {
                *f = q.put_values(&f.subs_var(u, v));
            }
        }
    }
    Ok(Solved {
        values,
        free: todo
            .iter()
            .filter(|u| !names.contains(u))
            .cloned()
            .collect(),
        numeric: true,
    })
}

fn residuals(eqs: &[Sym], names: &[String], x: &[f64]) -> Vec<f64> {
    eqs.iter()
        .map(|e| e.eval(&|n| names.iter().position(|u| u == n).map(|i| x[i])))
        .collect()
}

/// Solves J dx = f in the least-squares sense.
fn least_squares(j: &[Vec<f64>], f: &[f64]) -> Option<Vec<f64>> {
    let n = j.first()?.len();
    let mut a = vec![vec![0.0; n + 1]; n];
    for r in 0..n {
        for c in 0..n {
            a[r][c] = j.iter().map(|row| row[r] * row[c]).sum::<f64>();
        }
        a[r][r] += 1e-12;
        a[r][n] = j.iter().zip(f).map(|(row, fi)| row[r] * fi).sum::<f64>();
    }
    for col in 0..n {
        let piv = (col..n).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        if a[piv][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, piv);
        for r in 0..n {
            if r != col {
                let k = a[r][col] / a[col][col];
                for c in col..=n {
                    a[r][c] -= k * a[col][c];
                }
            }
        }
    }
    Some((0..n).map(|r| a[r][n] / a[r][r]).collect())
}

/// `s` with typed values put in, tidied.
pub fn with_values(s: &Sym, q: &Quantities) -> Sym {
    tidy(&q.put_values(s))
}

/// A product as one Sym, for building terms.
pub fn times(a: Sym, b: Sym) -> Sym {
    mul(vec![a, b])
}
