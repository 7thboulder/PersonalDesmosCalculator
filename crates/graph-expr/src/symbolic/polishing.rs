//! Polishing a finished report: simplest forms, degrees and slider values.

use super::*;

/// The final answer of any Solve (Giac's included) in its simplest exact
/// form: each answer `lhs = value` (or a bare value) run through the
/// final-form rules, the working added as steps, and ≈ with a decimal
/// after any answer that isn't a whole number or fraction.
pub fn polish(report: &mut Report, others: &[String]) {
    let Some(result) = report.result.clone() else {
        return;
    };
    if report.error.is_some()
        || result.contains("\\text{every")
        || cplx::is_complex_op(&report.op)
        || vecalc::is_vector_op(&report.op)
        || fourier::is_fourier_op(&report.op)
        || matches!(report.op.as_str(), "max" | "min" | "critical" | "analyze")
    {
        return;
    }
    let defs = Defs::from_rows(others);
    let shape = requested_shape(&report.op);
    let parts: Vec<&str> = result.split("\\quad\\text{or}\\quad").collect();
    let mut out = Vec::new();
    let mut changed = false;
    let mut steps = Steps::new();
    for part in &parts {
        let part = part.trim();
        // A numeric-only answer stays as it is.
        let exact_text = part.split("\\approx").next().unwrap_or(part).trim();
        let (lhs, rhs) = match exact_text.rsplit_once('=') {
            Some((l, r)) if !l.contains('<') && !l.contains('>') => (Some(l.trim()), r.trim()),
            _ => (None, exact_text),
        };
        // x ≈ 0.5719 (a numeric root) and anything with decimals in it
        // stays as found.
        let has_decimal = rhs
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'.' && w[1].is_ascii_digit());
        // Whole numbers past 15 digits would read back rounded (as f64).
        let long_number = rhs
            .split(|c: char| !c.is_ascii_digit())
            .any(|d| d.len() > 15);
        // Catalan's G would read back as the gravitational constant.
        if has_decimal || long_number || rhs.is_empty() || rhs.contains("\\mathrm{G}") {
            out.push(part.to_owned());
            continue;
        }
        let plus_c = rhs.ends_with("+C") && lhs.is_none();
        let rhs_body = if plus_c { &rhs[..rhs.len() - 2] } else { rhs };
        let parsed = match crate::parse(rhs_body) {
            Ok(Statement::Expr(e)) => to_sym(&e, &defs).ok(),
            _ => None,
        };
        let Some(value) = parsed.filter(|v| !matches!(v, Sym::Real(_)) && v.size() < 300) else {
            out.push(part.to_owned());
            continue;
        };
        // x ≈ 0.57 names a letter, not an exact value: it stays.
        if lhs.is_none() && part.contains("\\approx") && !value.is_constant() {
            out.push(part.to_owned());
            continue;
        }
        let mut quiet = Steps::new();
        let best = match shape {
            Some(shape) => tidy::final_form_in(&value, shape, &mut quiet),
            None => tidy::final_form(&value, &mut quiet),
        };
        let shown_lhs = lhs.map(|l| format!("{l}=")).unwrap_or_default();
        for step in quiet.into_steps() {
            steps.push(step.note, format!("{shown_lhs}{}", step.latex));
        }
        // Giac writes ½/(x − 1) as a fraction over a fraction: one bar
        // reads better, 1/(2(x − 1)).
        let nested = |t: &str| t.contains("\\frac{\\frac") || t.contains("}{\\frac");
        let flatten = nested(rhs_body) && !nested(&latex(&best));
        if flatten && best == value {
            steps.push(
                "Write each fraction with a single fraction bar",
                format!("{shown_lhs}{}", latex(&best)),
            );
        }
        let tail = if plus_c { "+C" } else { "" };
        let rewritten = format!("{shown_lhs}{}{tail}", with_approx(&best));
        if best != value || rewritten != part {
            changed = true;
        }
        out.push(
            if best == value && !flatten && !part.contains("\\approx") && approx(&best).is_none() {
                part.to_owned()
            } else {
                rewritten
            },
        );
    }
    if !changed {
        return;
    }
    let new_result = out.join("\\quad\\text{or}\\quad ");
    let mut added = steps.into_steps();
    if added.is_empty() && new_result == result {
        return;
    }
    // Before a closing numeric check, so it stays last.
    let at = match report.steps.last() {
        Some(s)
            if s.note.starts_with("Checked numerically")
                || s.note.contains("couldn't be checked") =>
        {
            report.steps.len() - 1
        }
        _ => report.steps.len(),
    };
    let tail = report.steps.split_off(at);
    report.steps.append(&mut added);
    report.steps.extend(tail);
    // The row to add to the graph: one answer, in its new form.
    if parts.len() == 1 {
        if let Some(a) = &report.answer {
            let exact = new_result
                .split("\\approx")
                .next()
                .unwrap_or(&new_result)
                .trim();
            let exact = exact.strip_suffix("+C").unwrap_or(exact);
            if !a.contains('=') || a.split_once('=').is_some_and(|(l, _)| exact.starts_with(l)) {
                report.answer = Some(exact.to_owned());
            }
        }
    }
    report.result = Some(new_result);
}

/// Turns a report whose answers are angles in radians into degrees: each
/// `x = θ` becomes `x = 180θ/π`, with a step saying so. False (and the report
/// unchanged) when an answer isn't a plain `name = value`.
pub fn answers_to_degrees(report: &mut Report) -> bool {
    let Some(result) = report.result.clone() else {
        return false;
    };
    let defs = Defs::from_rows(&[]);
    let mut out = Vec::new();
    for part in result.split("\\quad\\text{or}\\quad") {
        let exact = part.split("\\approx").next().unwrap_or(part).trim();
        let Some((lhs, rhs)) = exact.rsplit_once('=') else {
            return false;
        };
        let lhs = lhs.trim();
        if lhs.is_empty() || lhs.contains('<') || lhs.contains('>') || lhs.contains('=') {
            return false;
        }
        let value = match crate::parse(rhs.trim()) {
            Ok(Statement::Expr(e)) => match to_sym(&e, &defs) {
                Ok(v) => v,
                Err(_) => return false,
            },
            _ => return false,
        };
        let scaled = mul(vec![value, div(n(180), pi())]);
        let best = tidy::final_form(&scaled, &mut Steps::quiet());
        out.push(format!("{lhs}={}", with_approx(&best)));
    }
    let new_result = out.join("\\quad\\text{or}\\quad ");
    let periodic = new_result.contains('k');
    report.steps.push(Step {
        note: format!(
            "Degree mode: multiply by $\\frac{{180}}{{\\pi}}$ to turn radians into degrees{}",
            if periodic {
                ", for any integer $k$"
            } else {
                ""
            }
        ),
        latex: new_result.clone(),
    });
    if report.answer.is_some() {
        report.answer = (out.len() == 1).then(|| {
            out[0]
                .split("\\approx")
                .next()
                .unwrap_or(&out[0])
                .trim()
                .to_owned()
        });
    }
    report.result = Some(new_result);
    true
}

/// Answers in terms of a slider (`x = √a` with `a = 9` on the graph) get
/// the slider's value put in too, as a last step: `x = √a = 3`. The answer
/// row keeps the letter, so the graph follows the slider.
pub fn with_sliders(report: &mut Report, others: &[String]) {
    let Some(result) = report.result.clone() else {
        return;
    };
    if report.error.is_some()
        || result.replace("\\text{or}", "").contains("\\text")
        || result.contains('k') && result.contains("\\pi")
    {
        return;
    }
    let defs = Defs::from_rows(&[]);
    let mut sliders: Vec<(String, Sym, String)> = Vec::new();
    for o in others {
        if let Ok(Statement::Relation(Expr::Var(name), Relation::Eq, value)) = crate::parse(o) {
            if value.as_literal().is_some() || name != "x" && name != "y" {
                if let Ok(v) = to_sym(&value, &defs)
                    .ok()
                    .filter(|v| v.names().is_empty() && v.value().is_finite())
                    .ok_or(())
                {
                    let shown = o
                        .split_once('=')
                        .map(|(_, r)| r.trim().to_owned())
                        .unwrap_or_default();
                    sliders.push((name, v, shown));
                }
            }
        }
    }
    if sliders.is_empty() {
        return;
    }
    let mut used: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for part in result.split("\\quad\\text{or}\\quad") {
        let part = part.trim();
        let exact = part.split("\\approx").next().unwrap_or(part).trim();
        let (lhs, rhs) = match exact.rsplit_once('=') {
            Some((l, r)) if !l.contains('<') && !l.contains('>') => (Some(l.trim()), r.trim()),
            Some(_) => return,
            None => (None, exact),
        };
        let plus_c = rhs.ends_with("+C");
        let body = rhs.strip_suffix("+C").unwrap_or(rhs);
        let Ok(Statement::Expr(e)) = crate::parse(body) else {
            return;
        };
        let Ok(mut value) = to_sym(&e, &defs) else {
            return;
        };
        let names = value.names();
        let mut hit = false;
        for (name, v, _) in &sliders {
            if names.iter().any(|n| n == name) && lhs != Some(name.as_str()) {
                value = value.subs_var(name, v);
                hit = true;
                if !used.contains(name) {
                    used.push(name.clone());
                }
            }
        }
        if !hit {
            out.push(part.to_owned());
            continue;
        }
        let best = tidy::final_form(&value, &mut Steps::quiet());
        let shown_lhs = lhs.map(|l| format!("{l}=")).unwrap_or_default();
        let tail = if plus_c { "+C" } else { "" };
        out.push(format!("{shown_lhs}{rhs}={}{tail}", with_approx(&best)));
    }
    if used.is_empty() {
        return;
    }
    let values: Vec<String> = sliders
        .iter()
        .filter(|(n, _, _)| used.contains(n))
        .map(|(n, _, shown)| format!("${}={shown}$", name(n)))
        .collect();
    let new_result = out.join("\\quad\\text{or}\\quad ");
    report.steps.push(Step {
        note: format!("Put in {} from the graph", values.join(", ")),
        latex: new_result.clone(),
    });
    report.result = Some(new_result);
}
