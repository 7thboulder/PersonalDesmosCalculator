//! Numeric checks of Giac's answers.

use super::*;

// ---------------------------------------------------------------------------
// Numeric checks

/// The values of `rows` (LaTeX), worked out together; the last `n` are
/// read.
/// The engine's analysis of `input`, in degrees in degree mode.
pub(super) fn analyze_inputs(input: &[RowInput]) -> Vec<crate::RowAnalysis> {
    let deg = degrees();
    std::panic::catch_unwind(|| analyze_angles(input, &mut Cache::default(), Mode::Flat, deg))
        .unwrap_or_default()
}

pub(super) fn analyze_rows(rows: &[String]) -> Vec<crate::RowAnalysis> {
    let input: Vec<RowInput> = rows
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.clone(),
            ..Default::default()
        })
        .collect();
    analyze_inputs(&input)
}

pub(super) fn values(rows: &[String]) -> Vec<Option<(f64, f64)>> {
    let input: Vec<RowInput> = rows
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.clone(),
            ..Default::default()
        })
        .collect();
    let out = analyze_inputs(&input);
    out.iter()
        .map(|r| match &r.value {
            Some(Value::Number(v)) if v.is_finite() => Some((*v, 0.0)),
            Some(Value::Complex(a, b)) if a.is_finite() && b.is_finite() => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// `question` with its upper bound ∞ replaced by `n`, when it has one.
pub(crate) fn with_upper(question: &str, n: u32) -> Option<String> {
    let q = question.replacen("^{\\infty}", &format!("^{{{n}}}"), 1);
    (q != question).then_some(q)
}

pub fn number_of_public(latex: &str, others: &[String]) -> Option<f64> {
    number_of(latex, others)
}

pub(super) fn number_of(latex: &str, others: &[String]) -> Option<f64> {
    let t = latex.trim();
    if t == "\\infty" || t == "+\\infty" {
        return Some(f64::INFINITY);
    }
    if t == "-\\infty" {
        return Some(f64::NEG_INFINITY);
    }
    let mut rows = others.to_vec();
    rows.push(latex.to_owned());
    values(&rows).last().copied().flatten().map(|v| v.0)
}

pub(super) fn close(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let m = (b.0.powi(2) + b.1.powi(2)).sqrt();
    d <= tol * (1.0 + m)
}

#[derive(Debug, PartialEq)]
pub(super) enum Check {
    Passed(usize),
    Failed,
    NotDone,
}

pub(super) const POINTS: [f64; 6] = [0.37, 1.13, 2.41, -0.58, 0.83, 3.7];

/// Compares `f` and `g` (LaTeX in `var`) at a few points.
pub(super) fn same_function(f: &str, g: &str, var: &str, others: &[String]) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({v}\\right)={f}"));
    rows.push(format!("G_{{chk}}\\left({v}\\right)={g}"));
    let base = rows.len();
    for p in POINTS {
        rows.push(format!("F_{{chk}}\\left({p}\\right)"));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..POINTS.len() {
        if let (Some(a), Some(b)) = (vals[base + 2 * k], vals[base + 2 * k + 1]) {
            if !close(a, b, 1e-6) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

/// Checks F' = f at a few points, F' by central differences.
pub(super) fn antiderivative_check(
    body: &str,
    result: &str,
    var: &str,
    others: &[String],
) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({v}\\right)={result}"));
    rows.push(format!("G_{{chk}}\\left({v}\\right)={body}"));
    let base = rows.len();
    let h = 1e-5;
    for p in POINTS {
        rows.push(format!("F_{{chk}}\\left({}\\right)", p + h));
        rows.push(format!("F_{{chk}}\\left({}\\right)", p - h));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..POINTS.len() {
        if let (Some(a), Some(b), Some(f)) = (
            vals[base + 3 * k],
            vals[base + 3 * k + 1],
            vals[base + 3 * k + 2],
        ) {
            let d = ((a.0 - b.0) / (2.0 * h), (a.1 - b.1) / (2.0 * h));
            if !close(d, f, 1e-4) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

pub(super) fn value_check(question: &str, result: &str, others: &[String], tol: f64) -> Check {
    let mut rows = others.to_vec();
    rows.push(question.to_owned());
    rows.push(result.to_owned());
    let vals = values(&rows);
    match (vals[vals.len() - 2], vals[vals.len() - 1]) {
        (Some(a), Some(b)) if close(a, b, tol) => Check::Passed(1),
        (Some(_), Some(_)) => Check::Failed,
        _ => Check::NotDone,
    }
}

/// An infinite sum's partial sums to N and 2N: the answer must lie about
/// as close to the second as the two are to each other, so slowly
/// converging sums such as 1/n² still check.
pub(super) fn infinite_sum_check(question: &str, result: &str, others: &[String]) -> Check {
    let upto = |n: u32| with_upper(question, n).unwrap_or_default();
    if with_upper(question, 1).is_none() {
        return Check::NotDone;
    }
    // Fewer terms when many overflow, as n! does.
    for n in [5000, 150, 30] {
        let mut rows = others.to_vec();
        rows.extend([upto(n), upto(2 * n), result.to_owned()]);
        let vals = values(&rows);
        let k = vals.len();
        let (Some(s1), Some(s2), Some(r)) = (vals[k - 3], vals[k - 2], vals[k - 1]) else {
            continue;
        };
        let step = ((s2.0 - s1.0).powi(2) + (s2.1 - s1.1).powi(2)).sqrt();
        let off = ((r.0 - s2.0).powi(2) + (r.1 - s2.1).powi(2)).sqrt();
        return if off <= 2.0 * step + 1e-9 * (1.0 + r.0.abs()) {
            Check::Passed(1)
        } else {
            Check::Failed
        };
    }
    Check::NotDone
}
