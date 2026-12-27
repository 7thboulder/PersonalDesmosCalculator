//! The report: finishing an answer with its steps and checks.

use super::*;

// ---------------------------------------------------------------------------
// The report

/// An infinite sum or product from Giac's `[S, S_N, lim S_N]` (or `[S]`):
/// the exact value at once, or by the partial sum's limit, checked against
/// the engine's numeric value; or why it diverges.
pub(super) fn infinite_series(
    mut report: Report,
    plan: &Plan,
    text: &str,
    question: &str,
    product: bool,
    var: &str,
    partial: Option<&str>,
) -> Report {
    let what = if product { "product" } else { "sum" };
    let others = &plan.others;
    let p = Printer { names: &plan.names };
    let items: Vec<G> = match read_giac(text) {
        Ok(G::List(items)) => items,
        Ok(g) => vec![g],
        Err(e) => {
            report.error = Some(format!("Giac's answer couldn't be read: {e}"));
            return report;
        }
    };
    let outcome = crate::series::outcome_of(question, others);
    // Whether Giac's answer is a value: not unevaluated, undefined or a
    // bounded oscillation.
    let closed = |g: &G| -> Option<String> {
        let l = p.latex(g).ok()?;
        let bad = ["sum", "product", "undef", "bounded", "limit", "?"];
        (!bad.iter().any(|b| l.contains(b))).then_some(l)
    };
    let infinite = |l: &str| match l.trim() {
        "\\infty" | "+\\infty" => Some(1i8),
        "-\\infty" => Some(-1),
        _ => None,
    };
    let mut found: Option<String> = items.first().and_then(closed);
    if found.is_some() {
        report.steps.push(Step {
            note: format!("Giac finds the {what}"),
            latex: format!("{question}={}", found.as_deref().unwrap_or_default()),
        });
    } else if let (Some(n), Some(sn), Some(lim)) = (
        partial,
        items.get(1).and_then(closed),
        items.get(2).and_then(closed),
    ) {
        let nl = name_latex(n);
        let upto = question.replacen("^{\\infty}", &format!("^{{{nl}}}"), 1);
        report.steps.push(Step {
            note: format!("Work out the partial {what} up to ${nl}$"),
            latex: format!("{upto}={sn}"),
        });
        report.steps.push(Step {
            note: format!("Let ${nl}\\to\\infty$"),
            latex: format!("\\lim_{{{nl}\\to\\infty}}{}={lim}", paren_latex(&sn)),
        });
        found = Some(lim);
    }
    let Some(exact) = found else {
        // No exact form: the numeric value, or the reason it diverges.
        return match outcome {
            Some(o @ crate::series::Outcome::Converges { value, error }) => {
                let _ = o;
                let shown = crate::symbolic::infinite::shown(value, error);
                report.steps.push(Step {
                    note: format!(
                        "Giac has no closed form for this {what}, so it is worked out numerically: up to a million terms, with the rest estimated from how the partial {what}s settle"
                    ),
                    latex: format!("{question}\\approx {shown}"),
                });
                report.result = Some(format!("\\approx {shown}"));
                report.answer = Some(shown);
                report
            }
            Some(o) => match crate::symbolic::infinite::divergence(&o, product, var) {
                Some((note, result)) if !result.is_empty() => {
                    report.steps.push(Step {
                        note,
                        latex: String::new(),
                    });
                    report.result = Some(result);
                    report
                }
                Some((note, _)) => {
                    report.error = Some(note);
                    report
                }
                None => unreachable!(),
            },
            None => {
                report.error = Some(format!("Giac couldn't find this {what}"));
                report
            }
        };
    };
    // ±∞: it diverges, and the numbers must say so too.
    if let Some(sign) = infinite(&exact) {
        let inf = if sign > 0 { "\\infty" } else { "-\\infty" };
        report.steps.push(Step {
            note: format!("So the partial {what}s grow without bound: the {what} diverges"),
            latex: String::new(),
        });
        report.result = Some(format!("\\text{{diverges to }}{inf}"));
        let agrees = matches!(outcome, Some(crate::series::Outcome::Infinite(s)) if s == sign);
        report.steps.push(Step {
            note: if agrees {
                "Checked numerically".into()
            } else {
                "This answer couldn't be checked numerically".into()
            },
            latex: String::new(),
        });
        return report;
    }
    let value = number_of(&exact, others).filter(|v| v.is_finite());
    let mut result = exact.clone();
    if let Some(v) = value {
        if !is_decimal(&exact) && crate::format::value_latex(v) != exact {
            result = format!("{exact}\\approx {}", crate::format::value_latex(v));
        }
    }
    report.result = Some(result);
    report.answer = Some(exact.clone());
    let note = match (value, outcome) {
        (Some(v), Some(crate::series::Outcome::Converges { value: n, error })) => {
            if (v - n).abs() <= (10.0 * error).max(1e-9 * (1.0 + v.abs())) {
                "Checked numerically".to_owned()
            } else {
                "The numeric check doesn't agree with this answer, so treat it with care".to_owned()
            }
        }
        (Some(_), Some(o))
            if crate::symbolic::infinite::divergence(&o, product, var)
                .is_some_and(|d| !d.1.is_empty()) =>
        {
            // Giac gave a value, but the terms say it diverges.
            let (note, result) = crate::symbolic::infinite::divergence(&o, product, var).unwrap();
            report.steps.push(Step {
                note: format!("Giac gives ${exact}$, but numerically: {note}"),
                latex: String::new(),
            });
            report.result = Some(result);
            report.answer = None;
            "The numeric check doesn't agree with Giac's answer, so the numeric verdict is shown"
                .to_owned()
        }
        _ => "This answer couldn't be checked numerically".to_owned(),
    };
    report.steps.push(Step {
        note,
        latex: String::new(),
    });
    report
}

/// LaTeX in brackets when it is more than one term.
pub(super) fn paren_latex(l: &str) -> String {
    if l.contains('+') || l.contains('-') {
        format!("\\left({l}\\right)")
    } else {
        l.to_owned()
    }
}

pub(super) fn decimal(latex: &str, others: &[String]) -> Option<String> {
    let mut rows = others.to_vec();
    rows.push(latex.to_owned());
    let v = values(&rows).last().copied().flatten()?;
    if v.1 != 0.0 {
        return None;
    }
    let shown = crate::format::value_latex(v.0);
    (shown != latex).then_some(shown)
}

/// Whether LaTeX is a plain decimal number, as Giac's numeric answers are.
pub(super) fn is_decimal(l: &str) -> bool {
    let t = l.trim().trim_start_matches('-');
    t.contains('.')
        && t.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == 'e' || c == '-')
}

/// A definite integral or sum with no closed form: its value from the
/// engine's own numeric work, marked as approximate.
pub(super) fn numeric_only(
    mut report: Report,
    q: &str,
    question: &str,
    others: &[String],
    what: &str,
) -> Report {
    match number_of(question, others).filter(|v| v.is_finite()) {
        Some(v) => {
            let shown = crate::format::value_latex(v);
            report.steps.push(Step {
                note: format!(
                    "There's no closed form for this {what}, so it is worked out numerically"
                ),
                latex: format!("{q}\\approx {shown}"),
            });
            report.result = Some(format!("\\approx {shown}"));
            report.answer = Some(shown);
        }
        None => report.error = Some(format!("Giac couldn't find this {what} exactly")),
    }
    report
}

/// The Report for `plan`, given Giac's answer: its own syntax and its
/// LaTeX, or what went wrong.
/// Giac's answer for a number, simplified by Solve's own algebra when that
/// makes it shorter (2π/4 is π/2, √(1/4) is 1/2), with the working as steps.
/// Checked against Giac's form numerically.
pub(super) fn simplified(shown: &str, others: &[String]) -> Option<(String, Vec<Step>)> {
    let Ok(Statement::Expr(e)) = crate::parse(shown) else {
        return None;
    };
    let defs = crate::symbolic::convert::Defs::from_rows(others);
    let s = crate::symbolic::convert::to_sym(&e, &defs).ok()?;
    let mut st = crate::symbolic::Steps::new();
    // −i erf(ix)·√π/2 is √π/2 erfi(x): erf(iu) = i erfi(u).
    let s = match real_erf(&s) {
        Some(r) if r != s && !r.has("i") => {
            st.push(
                "Use $\\operatorname{erf}(iu)=i\\operatorname{erfi}(u)$",
                format!("={}", crate::symbolic::latex::latex(&r)),
            );
            r
        }
        _ => s,
    };
    let names = s.names();
    if names.len() > 1 || s.has("i") {
        return None;
    }
    let nice = crate::symbolic::nice(&s);
    let tidy_note = |a: &str| {
        a.replace("\\left", "")
            .replace("\\right", "")
            .replace(' ', "")
    };
    let first = crate::symbolic::latex::latex(&nice);
    if tidy_note(&first) != tidy_note(shown) {
        st.push("Simplify Giac's answer", format!("={first}"));
    }
    let best = crate::symbolic::tidy::final_form(&nice, &mut st);
    let out = crate::symbolic::latex::latex(&best);
    let (o, w) = (tidy_note(&out), tidy_note(shown));
    if o == w || o.len() + usize::from(!names.is_empty()) * 2 > w.len() {
        return None;
    }
    if let Some(v) = names.first() {
        // The same function: compare at a few points.
        let mut same = 0;
        for t in [0.37, 1.3, 2.2, 3.1] {
            let (a, b) = (best.at(v, t), s.at(v, t));
            if a.is_finite() && b.is_finite() {
                if (a - b).abs() > 1e-9 * b.abs().max(1.0) {
                    return None;
                }
                same += 1;
            }
        }
        if same < 2 {
            return None;
        }
    } else {
        let (a, b) = (best.value(), number_of(shown, others)?);
        if !close((a, 0.0), (b, 0.0), 1e-9) {
            return None;
        }
    }
    Some((out, st.into_steps()))
}

pub fn finish(plan: &Plan, answer: Result<(String, String), String>) -> Report {
    let mut report = Report {
        op: plan.op.clone(),
        choices: plan.choices.clone(),
        ..Default::default()
    };
    let (text, tex) = match answer {
        Ok(a) => a,
        Err(e) => {
            report.error = Some(format!("Giac couldn't do this: {e}"));
            return report;
        }
    };
    let others = &plan.others;
    // Giac's integer parameters n_0, n_1, ... are any integer: k.
    let mut names = plan.names.clone();
    let k_name = names.var("k");
    let periodic = matches!(plan.kind, Kind::Solve { .. }) && has_integer_parameter(&text);
    let text = if periodic {
        integer_parameters_as(&text, &k_name)
    } else {
        text
    };
    let ours = latex_of(&text, &names);
    let shown = match &ours {
        Ok(l) => l.clone(),
        Err(_) => tidy_tex(&tex, &plan.names),
    };
    let readable = ours.is_ok();
    let q = &plan.question;
    let mut check = Check::NotDone;
    let mut note = "Giac works it out".to_owned();
    if let Some(a) = &plan.assumed {
        report.steps.push(Step {
            note: "Giac takes the restriction as given".into(),
            latex: a.clone(),
        });
    }
    let mut more = None;
    match &plan.kind {
        Kind::System { .. }
        | Kind::Inequality { .. }
        | Kind::Recurrence { .. }
        | Kind::Matrix { .. }
        | Kind::Fourier { .. }
        | Kind::Nicest { .. } => match extra::finish(plan, &text, &shown, readable, &mut report) {
            Some(c) => more = Some(c),
            None => return report,
        },
        Kind::Antiderivative { var, body } => {
            if text.contains("integrate(") {
                report.error =
                    Some("Giac found no antiderivative in terms of the functions it knows".into());
                return report;
            }
            report.steps.push(Step {
                note: "Giac integrates it".into(),
                latex: format!("{q}={shown}+C"),
            });
            let mut shown = shown.clone();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.extend(steps);
                shown = tidier;
            }
            report.result = Some(format!("{shown}+C"));
            if readable {
                report.answer = Some(shown.clone());
                check = antiderivative_check(body, &shown, var, others);
            }
        }
        Kind::Definite { question } => {
            if text.contains("integrate(") {
                // No closed form: the engine's own numeric value.
                return numeric_only(report, q, question, others, "integral");
            }
            report.steps.push(Step {
                note: "Giac evaluates the integral".into(),
                latex: format!("{q}={shown}"),
            });
            let mut shown = shown.clone();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.extend(steps);
                shown = tidier;
            }
            let mut result = shown.clone();
            if readable {
                if let Some(d) = decimal(&shown, others) {
                    result = format!("{shown}\\approx {d}");
                }
                check = value_check(question, &shown, others, 1e-6);
                // A wrong closed form is worse than none: give the number.
                if matches!(check, Check::Failed) {
                    report.steps.clear();
                    return numeric_only(report, q, question, others, "integral");
                }
            }
            report.result = Some(result);
        }
        Kind::Sum {
            question,
            infinite: Some((product, var, partial)),
        } => {
            return infinite_series(
                report,
                plan,
                &text,
                question,
                *product,
                var,
                partial.as_deref(),
            );
        }
        Kind::Sum { question, .. } if text.contains("sum(") || text.contains("product(") => {
            return numeric_only(report, q, question, others, "sum");
        }
        Kind::Sum { question, .. } => {
            let mut shown = shown.clone();
            let mut tidy_steps = Vec::new();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.push(Step {
                    note: "Giac finds the sum".into(),
                    latex: format!("{q}={shown}"),
                });
                tidy_steps = steps;
                shown = tidier;
            }
            let mut result = shown.clone();
            if readable {
                if let Some(d) = decimal(&shown, others) {
                    result = format!("{shown}\\approx {d}");
                }
                check = if question.contains("\\infty") {
                    infinite_sum_check(question, &shown, others)
                } else {
                    value_check(question, &shown, others, 1e-9)
                };
            }
            if tidy_steps.is_empty() {
                report.steps.push(Step {
                    note: "Giac finds the sum".into(),
                    latex: format!("{q}={shown}"),
                });
            }
            report.steps.extend(tidy_steps);
            report.result = Some(result);
        }
        Kind::Limit {
            var,
            body,
            point,
            dir,
            both: Some(point_latex),
        } => {
            let p = Printer { names: &plan.names };
            let sides: Vec<String> = match read_giac(&text) {
                Ok(G::List(items)) if items.len() == 2 => {
                    items.iter().filter_map(|g| p.latex(g).ok()).collect()
                }
                _ => Vec::new(),
            };
            if sides.len() != 2 {
                report.error = Some("Giac couldn't take this limit from both sides".into());
                return report;
            }
            let v = name_latex(var);
            let one = |sign: &str, value: &str| {
                format!("\\lim_{{{v}\\to {point_latex}^{sign}}}{body}={value}")
            };
            report.steps.push(Step {
                note: "Giac takes the limit from the left".into(),
                latex: one("-", &sides[0]),
            });
            report.steps.push(Step {
                note: "and from the right".into(),
                latex: one("+", &sides[1]),
            });
            if sides[0] != sides[1] {
                report.steps.push(Step {
                    note: "The two sides disagree, so the limit doesn't exist".into(),
                    latex: format!("{q}\\ \\text{{does not exist}}"),
                });
                report.result = Some("\\text{does not exist}".into());
                return report;
            }
            let shown = sides[1].clone();
            report.steps.push(Step {
                note: "The two sides agree".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if !shown.contains("infty") {
                check = limit_check(var, body, *point, *dir, &shown, others);
            }
        }
        Kind::Limit {
            var,
            body,
            point,
            dir,
            both: None,
        } => {
            // Bounded but never settling, as sin x does at ∞; or undefined.
            if text.contains("bounded_function") || text.trim() == "undef" {
                let v = name_latex(var);
                let gone = number_of(q, others).is_none_or(|n| n.is_nan());
                report.steps.push(Step {
                    note: if text.contains("bounded_function") {
                        format!("Giac finds the function stays bounded but keeps oscillating as ${v}$ goes there, so it never settles on a value")
                    } else {
                        "Giac finds no single value it approaches".into()
                    },
                    latex: format!("{q}\\ \\text{{does not exist}}"),
                });
                report.result = Some("\\text{does not exist}".into());
                report.steps.push(Step {
                    note: if gone {
                        "Checked numerically".into()
                    } else {
                        "The numeric check doesn't agree with this answer, so treat it with care"
                            .into()
                    },
                    latex: String::new(),
                });
                return report;
            }
            note = "Giac takes the limit".into();
            report.steps.push(Step {
                note: note.clone(),
                latex: format!("{q}={shown}"),
            });
            let mut shown = shown.clone();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.extend(steps);
                shown = tidier;
            }
            report.result = Some(shown.clone());
            if readable {
                check = limit_check(var, body, *point, *dir, &shown, others);
            }
        }
        Kind::Solve { var, lhs, rhs } => {
            let v = name_latex(var);
            let items: Vec<G> = match read_giac(&text) {
                Ok(G::List(items)) => items,
                Ok(other) => vec![other],
                Err(_) => Vec::new(),
            };
            let p = Printer { names: &plan.names };
            let sols: Vec<String> = items
                .iter()
                .filter_map(|g| p.latex(g).ok())
                .map(|s| plain_decimal(&s))
                // A numeric root within 10⁻⁹ of 0 (2.35×10⁻¹² for s = sin s)
                // is the root 0 missed by rounding.
                .map(|s| {
                    let t = s.replace("\\times10^{", "e").replace('}', "");
                    match t.parse::<f64>() {
                        Ok(v) if v != 0.0 && v.abs() < 1e-9 => "0".to_owned(),
                        _ => s,
                    }
                })
                .collect();
            if readable && sols.is_empty() {
                report.steps.push(Step {
                    note: "Giac solves it".into(),
                    latex: q.clone(),
                });
                report.result = Some(format!("\\text{{No solutions for }}{v}"));
                return report;
            }
            // Decimals mean Giac found no exact form and solved numerically.
            let numeric = sols.iter().all(|s| is_decimal(s));
            if numeric && readable {
                report.steps.push(Step {
                    note: "There's no exact form for these, so Giac finds them numerically".into(),
                    latex: String::new(),
                });
            }
            let joined = if readable {
                sols.iter()
                    .map(|s| {
                        if is_decimal(s) {
                            format!("{v}\\approx {s}")
                        } else {
                            format!("{v}={s}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\\quad\\text{or}\\quad ")
            } else {
                format!("{v}\\in {shown}")
            };
            report.steps.push(Step {
                note: if periodic {
                    "Giac solves it, for any integer $k$".into()
                } else {
                    "Giac solves it".into()
                },
                latex: joined.clone(),
            });
            report.result = Some(joined);
            // Checked at k = 1, one of the solutions.
            let others = &if periodic && var != "k" {
                [others.clone(), vec!["k=1".to_owned()]].concat()
            } else {
                others.clone()
            };
            if readable {
                if !periodic {
                    report.answer = Some(format!("{v}=\\left[{}\\right]", sols.join(",")));
                }
                let mut all = Check::NotDone;
                for s in &sols {
                    match value_check(
                        &format!("L_{{chk}}\\left({s}\\right)"),
                        "0",
                        &[
                            others.clone(),
                            vec![format!(
                                "L_{{chk}}\\left({v}\\right)={lhs}-\\left({rhs}\\right)"
                            )],
                        ]
                        .concat(),
                        1e-6,
                    ) {
                        Check::Failed => {
                            all = Check::Failed;
                            break;
                        }
                        Check::Passed(_) => {
                            all = Check::Passed(match all {
                                Check::Passed(n) => n + 1,
                                _ => 1,
                            })
                        }
                        Check::NotDone => {}
                    }
                }
                check = all;
            }
        }
        Kind::Ode {
            dep,
            var,
            sides,
            dep_giac,
        } => {
            let d = name_latex(dep);
            let items: Vec<String> = match read_giac(&text) {
                Ok(G::List(items)) => {
                    let p = Printer { names: &plan.names };
                    items.iter().filter_map(|g| p.latex(g).ok()).collect()
                }
                _ => vec![shown.clone()],
            };
            // Giac says it failed in words, or with an empty list.
            let failed = text.contains("Unable to solve")
                || items
                    .iter()
                    .all(|s| s.trim().is_empty() || s.contains("Unable"));
            if failed {
                report.error = Some(
                    "Neither Solve nor Giac could solve this differential equation exactly".into(),
                );
                return report;
            }
            let joined = items
                .iter()
                .map(|s| format!("{d}={s}"))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad ");
            report.steps.push(Step {
                note: "Giac solves the differential equation; $c_{0}$, $c_{1}$, … are constants"
                    .into(),
                latex: joined.clone(),
            });
            report.result = Some(joined);
            if readable && items.len() == 1 && !items[0].contains('=') {
                check = ode_check(&items[0], var, sides, dep_giac, &plan.names, others);
            }
        }
        Kind::Derivative { var, question } => {
            report.steps.push(Step {
                note: "Giac differentiates it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                report.answer = Some(shown.clone());
                check = same_function(question, &shown, var, others);
            }
        }
        Kind::Rewrite { var, original } => {
            report.steps.push(Step {
                note: "Giac rewrites it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if let (Some(var), true) = (var, readable) {
                check = same_function(original, &shown, var, others);
            } else if readable {
                check = value_check(original, &shown, others, 1e-9);
            }
        }
        Kind::Series { var, original } => {
            report.steps.push(Step {
                note: "Giac's series, to order 6".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                let poly = shown.split("+O\\left(").next().unwrap_or(&shown);
                report.answer = Some(poly.to_owned());
                check = series_check(original, poly, var, others);
            }
        }
        Kind::ZTransform {
            inverse,
            var,
            original,
        } => {
            if !*inverse {
                let v = name_latex(var);
                report.steps.push(Step {
                    note: "The Z-transform is this sum".into(),
                    latex: format!(
                        "\\mathcal{{Z}}\\left\\{{{original}\\right\\}}=\\sum_{{{v}=0}}^{{\\infty}}\\left({original}\\right)z^{{-{v}}}"
                    ),
                });
            }
            report.steps.push(Step {
                note: "Giac transforms it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                report.answer = Some(shown.clone());
                check = if *inverse {
                    z_check(&shown, "n", original, var, others)
                } else {
                    z_check(original, var, &shown, "z", others)
                };
            }
        }
        Kind::Laplace {
            inverse,
            var,
            original,
        } => {
            if !*inverse {
                let v = name_latex(var);
                report.steps.push(Step {
                    note: "The Laplace transform is this integral".into(),
                    latex: format!(
                        "\\mathcal{{L}}\\left\\{{{original}\\right\\}}=\\int_{{0}}^{{\\infty}}\\left({original}\\right)e^{{-s{v}}}d{v}"
                    ),
                });
            }
            report.steps.push(Step {
                note: "Giac transforms it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                report.answer = Some(shown.clone());
                check = if *inverse {
                    laplace_check(&shown, "t", original, var, others)
                } else {
                    laplace_check(original, var, &shown, "s", others)
                };
            }
        }
    }
    let _ = note;
    if let Some(c) = more {
        check = c;
    }
    report.steps.push(Step {
        note: match check {
            Check::Passed(n) if n > 1 => format!("Checked numerically at {n} points"),
            Check::Passed(_) => "Checked numerically".into(),
            Check::Failed => {
                "The numeric check doesn't agree with this answer, so treat it with care".into()
            }
            Check::NotDone => "This answer couldn't be checked numerically".into(),
        },
        latex: String::new(),
    });
    report
}

/// A series agrees with its function close to 0: their difference shrinks
/// like a high power of x.
pub(super) fn series_check(f: &str, poly: &str, var: &str, others: &[String]) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({v}\\right)={f}"));
    rows.push(format!("G_{{chk}}\\left({v}\\right)={poly}"));
    let at = [0.01, -0.013, 0.007];
    let base = rows.len();
    for p in at {
        rows.push(format!("F_{{chk}}\\left({p}\\right)"));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..at.len() {
        if let (Some(a), Some(b)) = (vals[base + 2 * k], vals[base + 2 * k + 1]) {
            // Terms from x^6 on are left out: under 1e-12 here, times the
            // size of the coefficients.
            if !close(a, b, 1e-8) {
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

/// Compares the transform of `f` (in `t`) worked out numerically with `big`
/// (in `s`) at a few values of s. Values where the integral doesn't settle
/// (s too small for f's growth) are skipped.
pub(super) fn laplace_check(f: &str, t: &str, big: &str, s: &str, others: &[String]) -> Check {
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({}\\right)={f}", name_latex(t)));
    rows.push(format!("G_{{chk}}\\left({}\\right)={big}", name_latex(s)));
    let at = [4.3, 6.1, 8.7];
    let base = rows.len();
    for p in at {
        // e^{-pu} is below 1e-30 long before u = 80/p.
        let end = crate::format::value_latex(80.0 / p);
        rows.push(format!(
            "\\int_{{0}}^{{{end}}}e^{{-{p}u_{{chk}}}}F_{{chk}}\\left(u_{{chk}}\\right)du_{{chk}}"
        ));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..at.len() {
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

/// Σ f(n) z⁻ⁿ added up to n = 400 against F(z), at z well outside every
/// pole; a sum that grows too fast is skipped.
pub(super) fn z_check(f: &str, n: &str, big: &str, z: &str, others: &[String]) -> Check {
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({}\\right)={f}", name_latex(n)));
    rows.push(format!("G_{{chk}}\\left({}\\right)={big}", name_latex(z)));
    let at = [7.3, 11.9];
    let base = rows.len();
    for p in at {
        rows.push(format!(
            "\\sum_{{k_{{chk}}=0}}^{{400}}F_{{chk}}\\left(k_{{chk}}\\right){p}^{{-k_{{chk}}}}"
        ));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..at.len() {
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

/// Puts `solution` (LaTeX in `var`, with constants c₀, c₁, …) into both
/// sides of the equation (Giac text, `dep` written `dep_giac`) and compares
/// them at a few points, with the constants given values.
pub(super) fn ode_check(
    solution: &str,
    var: &str,
    sides: &(String, String),
    dep_giac: &str,
    names: &Names,
    others: &[String],
) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    for (k, c) in [0.7, -0.4, 0.3, 0.55, -0.25].iter().enumerate() {
        rows.push(format!("c_{{{k}}}={c}"));
    }
    rows.push(format!("Y_{{chk}}\\left({v}\\right)={solution}"));
    let side = |giac: &str| -> Option<String> {
        let (text, most) = mark_dep(giac, dep_giac);
        let mut latex = latex_of(&text, names).ok()?;
        for k in 0..=most {
            latex = latex.replace(
                &format!("\\Q{k}chk"),
                &format!("Y_{{chk}}{}\\left({v}\\right)", "'".repeat(k)),
            );
        }
        Some(latex)
    };
    let (Some(lhs), Some(rhs)) = (side(&sides.0), side(&sides.1)) else {
        return Check::NotDone;
    };
    same_function(&lhs, &rhs, var, &rows)
}

/// `giac` with each `dep`, `dep'`, `dep''`, … written `QQQ0chk`,
/// `QQQ1chk`, …, and the most primes seen.
pub(super) fn mark_dep(giac: &str, dep: &str) -> (String, usize) {
    let b = giac.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = String::new();
    let mut most = 0;
    let mut i = 0;
    while i < b.len() {
        let starts = giac[i..].starts_with(dep)
            && (i == 0 || !ident(b[i - 1]))
            && !b.get(i + dep.len()).is_some_and(|&c| ident(c));
        if starts {
            let mut j = i + dep.len();
            while b.get(j) == Some(&b'\'') {
                j += 1;
            }
            let k = j - i - dep.len();
            most = most.max(k);
            out.push_str(&format!("QQQ{k}chk"));
            i = j;
        } else {
            let c = giac[i..].chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
        }
    }
    (out, most)
}

pub(super) fn limit_check(
    var: &str,
    body: &str,
    point: Option<f64>,
    dir: i8,
    result: &str,
    others: &[String],
) -> Check {
    let Some(point) = point else {
        return Check::NotDone;
    };
    let mut rows = others.to_vec();
    let v = name_latex(var);
    rows.push(format!("L_{{chk}}\\left({v}\\right)={body}"));
    rows.push(result.to_owned());
    let base = rows.len();
    let near: Vec<f64> = if point.is_infinite() {
        vec![1e6 * point.signum(), 1e7 * point.signum()]
    } else {
        match dir {
            1 => vec![point + 1e-6, point + 1e-7],
            -1 => vec![point - 1e-6, point - 1e-7],
            _ => vec![point + 1e-6, point - 1e-6],
        }
    };
    for p in &near {
        rows.push(format!(
            "L_{{chk}}\\left({}\\right)",
            crate::format::value_latex(*p)
        ));
    }
    let vals = values(&rows);
    let target = vals[base - 1];
    let Some(target) = target else {
        // An infinite limit: the values should grow.
        return Check::NotDone;
    };
    let mut passed = 0;
    for k in 0..near.len() {
        if let Some(v) = vals[base + k] {
            if !close(v, target, 1e-3) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed > 0 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}
