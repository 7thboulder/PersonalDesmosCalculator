//! Working for answers that Giac finds: Solve takes Giac's antiderivative
//! and does the rest itself, so the steps show how the answer comes out of
//! it (a check by differentiating, the bounds or limits put in, and every
//! simplification), not just Giac's final value.

use super::convert::{to_sym, Defs};
use super::diff::derivative;
use super::latex::{latex, name};
use super::{integral_with, nice, read, tidy, Form, Report, Steps};
use crate::ast::Statement;

/// The definite (or indefinite) integral in `source`, worked from the
/// antiderivative `antiderivative` (LaTeX, as Giac gives it). None when it
/// can't be read, or isn't an antiderivative of the integrand.
pub fn integral_from(source: &str, others: &[String], antiderivative: &str) -> Option<Report> {
    super::DEADLINE.with(|d| d.set(Some(std::time::Instant::now() + super::BUDGET)));
    let out = integral_inner(source, others, antiderivative);
    super::DEADLINE.with(|d| d.set(None));
    out
}

/// The integrand of an integral row as a row of its own to integrate:
/// `\int f dx` with the bounds left out.
pub fn indefinite_of(source: &str, others: &[String]) -> Option<String> {
    let defs = Defs::from_rows(others);
    let Ok(Form::Integral { var: v, body, .. }) = read(source, &defs) else {
        return None;
    };
    Some(format!("\\int_{{ }}^{{ }}{}d{}", latex(&body), name(&v)))
}

fn integral_inner(source: &str, others: &[String], antiderivative: &str) -> Option<Report> {
    let defs = Defs::from_rows(others);
    let Ok(Form::Integral {
        var: v,
        body,
        bounds,
    }) = read(source, &defs)
    else {
        return None;
    };
    let f = match crate::parse(antiderivative) {
        Ok(Statement::Expr(e)) => to_sym(&e, &defs).ok()?,
        _ => return None,
    };
    if f.has("C") || f.size() > 400 {
        return None;
    }
    let mut st = Steps::new();
    let x = name(&v);
    let ii = super::integrate::ii(&body, &v);
    st.push(
        "Solve's own integration methods don't reach this one, so Giac finds an antiderivative",
        format!("{ii}={}+C", latex(&f)),
    );
    // Check it, so the rest stands on Solve's own algebra.
    let d = nice(&derivative(&f, &v));
    if !tidy::same(&d, &body) {
        return None;
    }
    st.push(
        format!("Check it: differentiate it in ${x}$ (chain, product and quotient rules) and simplify, which gives back the integrand"),
        format!("\\frac{{d}}{{d{x}}}\\left[{}\\right]={}", latex(&f), latex(&body)),
    );
    let f = tidy::final_form(&f, &mut st);
    let mut report = Report {
        op: "int".into(),
        ..Default::default()
    };
    match integral_with(&body, &v, bounds, Some(f), &mut st) {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(_) => return None,
    }
    if super::out_of_time() {
        return None;
    }
    report.steps = st.into_steps();
    Some(report)
}
