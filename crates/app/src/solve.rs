//! The Solve button: runs symbolic algebra on one row when asked, never
//! while typing, and sends the working back to the panel.

use graph_expr::{cas, symbolic};
use serde_json::{json, Value};
mod feed;
mod routes;
mod rows;
mod systems;
use feed::*;
use routes::*;
use rows::*;
use systems::*;

/// The stack for a thread that runs Solve: its working recurses deeply on
/// big rows (sums of sums), past the 1 MB a Windows main thread has.
pub const STACK: usize = 512 << 20;

/// The panel's reply for row `id`, whose LaTeX is `latex`. The other rows
/// supply functions the row may use.
#[cfg_attr(not(gui), allow(dead_code))]
pub fn reply(rows: &Value, id: u64, latex: &str, op: Option<&str>) -> Value {
    reply_in(rows, id, latex, op, false)
}

/// As `reply`, with angles in degrees when `degrees` is set, as the graph's
/// degree mode has them.
pub fn reply_in(rows: &Value, id: u64, latex: &str, op: Option<&str>, degrees: bool) -> Value {
    // Rows that name a constant worked out from others (c = −F″(0) + F″(π/2),
    // β = f(−3), a = c/√2): their exact values, put in where this row reads them.
    // Nests that repeat forever, sin(sin(sin(…))), on this row or others.
    let (rows, latex, unnested) = match unnest_rows(rows, id, latex) {
        Ok(v) => v,
        Err(e) => {
            return json!({
                "id": id, "op": "", "choices": [], "steps": [],
                "result": null, "answer": null, "error": e,
            })
        }
    };
    let latex = latex.as_str();
    // f(x) = ∫₀ˣ 1/f(t) dt on another row: f′ = 1/f with f(0) = 0.
    let (rows, integral_steps) = integral_equation_rows(&rows, id);
    // f(x) = ax³ + bx² + cx + d with conditions on f on other rows: the
    // coefficients first.
    let (rows, latex, mut fitted) = coefficient_rows(&rows, id, latex, degrees);
    let latex = latex.as_str();
    // y₁ ~ mx₁ + b on list rows: the least-squares values of m and b.
    let (rows, regressed) = regression_rows(&rows, id, latex, degrees);
    fitted.splice(0..0, regressed);
    // A′ = B − A, B′ = C − B, C′ = A − C with starting values: each part
    // solved, so other rows can read A(t), B(t), C(t).
    let (rows, systemed) = linear_system_rows(&rows, id, degrees);
    fitted.extend(systemed);
    let (rows, mut worked) = constant_rows(&rows, id, latex, degrees);
    worked.splice(0..0, fitted.drain(..));
    worked.splice(0..0, unnested);
    worked.splice(0..0, integral_steps);
    let mut reply = reply_core(&rows, id, latex, op, degrees);
    if !worked.is_empty() && reply["error"].is_null() {
        if let Some(steps) = reply["steps"].as_array_mut() {
            let mut first: Vec<Value> = worked
                .iter()
                .map(|s| json!({"note": s.note, "latex": s.latex}))
                .collect();
            first.append(steps);
            *steps = first;
        }
    }
    reply
}

fn reply_core(rows: &Value, id: u64, latex: &str, op: Option<&str>, degrees: bool) -> Value {
    // M dx + N dy = 0 rows are differential equations, dy/dx = −M/N.
    let as_ode = |l: String| symbolic::feed::differential_form(&l).unwrap_or(l);
    let mut others: Vec<String> = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["id"].as_u64() != Some(id))
        .filter_map(row_latex)
        .filter(|l| !l.is_empty())
        .map(as_ode)
        .collect();
    let own_form = symbolic::feed::differential_form(latex);
    let latex = own_form.as_deref().unwrap_or(latex);
    // A row relating two unknown functions (2f(x) = 2g(x) + 1): f in terms
    // of g everywhere.
    let related = symbolic::feed::relate_functions(latex, &others);
    let mut relation_step = None;
    let latex = match &related {
        Some((source, rest, step)) => {
            others = rest.clone();
            relation_step = Some(step.clone());
            source.as_str()
        }
        None => latex,
    };
    // A differential equation's initial point and derivatives.
    let row = rows
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["id"].as_u64() == Some(id));
    let mut initial = initial_of(row);
    let giac = crate::giac::available();
    // Σ y^{(n)} = g: an ordinary differential equation once 1 − D is
    // applied to both sides.
    let reduced;
    let mut operator_steps = Vec::new();
    let mut latex = latex;
    // 𝓕{…}, 𝓛{…} and the other transform symbols typed: the transform
    // of the inside. The Mellin transform (chosen or typed) is its integral.
    let requested: String;
    let wanted: String;
    let mut intro = None;
    let mut op = op;
    let request = transform_request(latex).or_else(|| {
        let x = op?.strip_prefix("mellin:")?;
        let x = if x.is_empty() { "x" } else { x };
        Some(mellin_integral(latex, x))
    });
    match request {
        Some(Transform::Op(inner, o)) => {
            requested = inner;
            latex = &requested;
            wanted = o;
            op = op.or(Some(wanted.as_str()));
        }
        Some(Transform::Integral {
            latex: l,
            note,
            shown,
        }) => {
            requested = l;
            latex = &requested;
            op = None;
            intro = Some(symbolic::Step { note, latex: shown });
        }
        Some(Transform::No(e)) => {
            return json!({
                "id": id, "op": "", "choices": [], "steps": [],
                "result": null, "answer": null, "error": e,
            });
        }
        None => {}
    }
    match symbolic::feed::operator_series(latex, &others) {
        // Σ from n = 0: no derivative is left, y is the answer.
        Some(Ok((row, steps))) if !row.contains('\'') => {
            return json!({
                "id": id, "op": "", "choices": [],
                "steps": steps.iter().map(|s| json!({"note": s.note, "latex": s.latex})).collect::<Vec<_>>(),
                "result": row, "answer": row, "error": null,
            });
        }
        Some(Ok((row, steps))) => {
            reduced = row;
            latex = &reduced;
            operator_steps = steps;
        }
        Some(Err(e)) => {
            return json!({
                "id": id, "op": "", "choices": [], "steps": [],
                "result": null, "answer": null, "error": e,
            });
        }
        None => {}
    }
    // x' = … on this row and y' = … on another (or the other way round)
    // are one system in t.
    let paired;
    let mut condition_rows = Vec::new();
    let mut system = false;
    if let Some((pair, start, partner)) = pair_system(rows, id, latex) {
        paired = pair;
        latex = &paired;
        others.retain(|o| *o != partner);
        // x(0) = 1 and y(0) = 0 typed as rows of their own.
        let start = start.or_else(|| {
            let (x0, xs) = system_start("x", &others)?;
            let (y0, ys) = system_start("y", &others)?;
            condition_rows = [xs, ys].concat();
            Some(format!("\\left({x0},{y0}\\right)"))
        });
        others.retain(|o| !condition_rows.contains(o));
        initial = symbolic::Initial {
            seeds: start,
            axes: Some([1, 2]),
            ..Default::default()
        };
        system = true;
    }
    // Conditions typed on rows of their own, y(0) = 1 and y'(0) = 2, as a
    // document has them: the row's starting point (or boundary values).
    if !initial.given() && !system {
        if let Some((given, rows)) = symbolic::feed::conditions_for(latex, &others) {
            initial = symbolic::Initial {
                axes: initial.axes,
                start: initial.start.clone(),
                ..given
            };
            others.retain(|o| !rows.contains(o));
            condition_rows = rows;
        }
    }
    // A differential equation in another letter, as x'' = -9x in t or
    // 2f'(x) + f(x) = x², is solved as one in y and x.
    let own_letters = symbolic::feed::letters_of(latex, &others);
    let mut source = match &own_letters {
        Some(l) => symbolic::feed::standard_form(latex, l),
        None => latex.to_owned(),
    };
    // A differential equation on another row: its solution, so y(2) or
    // lim y(x) here means the solution there.
    let mut solved_first = Vec::new();
    // (solution used, another solution through the same starting point).
    let mut second_solution: Option<(String, String)> = None;
    // Letters of differential equations the row calls, to show its
    // working in them.
    let mut called = Vec::new();
    let mut approximate = false;
    for r in rows.as_array().into_iter().flatten() {
        if r["id"].as_u64() == Some(id) {
            continue;
        }
        let Some(l) = row_latex(r).map(as_ode) else {
            continue;
        };
        if condition_rows.contains(&l) {
            continue;
        }
        let rest: Vec<String> = others.iter().filter(|o| **o != l).cloned().collect();
        let letters = symbolic::feed::letters_of(&l, &rest);
        let ode = match &letters {
            Some(lt) => {
                let renamed = symbolic::feed::calls_in_standard_form(&source, lt);
                if renamed != source {
                    called.push(lt.clone());
                }
                source = renamed;
                symbolic::feed::standard_form(&l, lt)
            }
            None => l.clone(),
        };
        // lim y(x) = b at an end, as the condition that fixes the constant.
        if !initial_of(Some(r)).given() {
            if let Some((def, steps, used)) = symbolic::feed::limit_condition(&ode, &rest) {
                solved_first.push(symbolic::Step {
                    note: format!("Solve the differential equation ${l}$ on its row first"),
                    latex: typed(&def, letters.as_ref()),
                });
                solved_first.append(&mut typed_steps(steps, letters.as_ref()));
                others.retain(|o| *o != l && *o != used);
                condition_rows.push(used);
                others.push(def);
                continue;
            }
        }
        // Its conditions may be rows of their own, as in a document.
        let mut its_initial = initial_of(Some(r));
        if !its_initial.given() {
            if let Some((given, rows)) = symbolic::feed::conditions_for(&l, &rest) {
                its_initial = given;
                others.retain(|o| !rows.contains(o));
                condition_rows.extend(rows);
            }
        }
        let rest: Vec<String> = rest
            .into_iter()
            .filter(|o| !condition_rows.contains(o))
            .collect();
        match ode_feed(&ode, &rest, &its_initial, &source, giac) {
            Some(Feed::Definition(def, steps)) => {
                // A singular solution through the same starting point is a
                // second solution there: the row is worked out with it too.
                if letters.is_none() {
                    let singular = steps.iter().find(|s| {
                        s.note
                            .starts_with("The singular solution passes through the same point")
                    });
                    if let Some(s) = singular {
                        let first = s
                            .latex
                            .split("\\quad\\text{or}")
                            .next()
                            .unwrap_or("")
                            .trim();
                        let negative = def
                            .split_once('=')
                            .is_some_and(|(_, b)| b.trim_start().starts_with('-'));
                        let alt = if let Some(b) = first.strip_prefix("y^{2}=") {
                            Some(format!(
                                "y\\left(x\\right)={}\\sqrt{{{b}}}",
                                if negative { "-" } else { "" }
                            ))
                        } else {
                            first
                                .strip_prefix("y=")
                                .map(|b| format!("y\\left(x\\right)={b}"))
                        };
                        if let Some(a) = alt {
                            second_solution = Some((def.clone(), a));
                        }
                    }
                }
                solved_first.push(symbolic::Step {
                    note: format!("Solve the differential equation ${l}$ on its row first"),
                    latex: typed(&def, letters.as_ref()),
                });
                solved_first.append(&mut typed_steps(steps, letters.as_ref()));
                others.retain(|o| *o != l);
                others.push(def);
            }
            Some(Feed::Values(row, steps, exact)) => {
                solved_first.push(symbolic::Step {
                    note: format!("The differential equation ${l}$ on its row has no exact solution Solve can find"),
                    latex: String::new(),
                });
                solved_first.append(&mut typed_steps(steps, letters.as_ref()));
                approximate |= !exact;
                others.retain(|o| *o != l);
                source = row;
            }
            Some(Feed::Error(e)) => {
                return json!({
                    "id": id, "op": "", "choices": [], "steps": [],
                    "result": null, "answer": null, "error": e,
                });
            }
            None => {
                // An equation in x and y defines y implicitly: y'(2) here
                // is found by implicit differentiation.
                match symbolic::feed::implicit_calls(&source, &l, &rest) {
                    Some(Ok((row, mut steps))) => {
                        solved_first.append(&mut steps);
                        others.retain(|o| *o != l);
                        source = row;
                    }
                    Some(Err(e)) => {
                        return json!({
                            "id": id, "op": "", "choices": [], "steps": [],
                            "result": null, "answer": null, "error": e,
                        });
                    }
                    // The row calls the unknown of a differential equation
                    // that wasn't solved: it must not be read as a letter
                    // or a product.
                    None if symbolic::feed::is_ode(&ode)
                        && symbolic::feed::calls_unknown(&source) =>
                    {
                        let unknown = letters.as_ref().map_or("y", |l| l.unknown.as_str());
                        let e = format!(
                            "{unknown} here is the solution of the differential equation on another row, which Solve couldn't solve exactly, and it can't work this out numerically from that row's starting point"
                        );
                        return json!({
                            "id": id, "op": "", "choices": [], "steps": [],
                            "result": null, "answer": null, "error": e,
                        });
                    }
                    None => {}
                }
            }
        }
    }
    if let Some(e) = unsolved_unknown(&source, &others).or_else(|| {
        (!system)
            .then(|| unsolved_system(&source, &others))
            .flatten()
    }) {
        return json!({
            "id": id, "op": "", "choices": [], "steps": [],
            "result": null, "answer": null, "error": e,
        });
    }
    let mut report = solve_in(&source, &others, op, &initial, giac, degrees);
    // The same row with the other solution through the starting point.
    if let Some((used, alt)) = &second_solution {
        if report.error.is_none() {
            let swapped: Vec<String> = others
                .iter()
                .map(|o| if o == used { alt.clone() } else { o.clone() })
                .collect();
            let other = solve_in(&source, &swapped, op, &initial, giac, degrees);
            if other.error.is_some() {
                report.steps.push(symbolic::Step {
                    note: format!(
                        "The other solution through the starting point, ${alt}$, would give a second value, but Solve couldn't work it out for that one"
                    ),
                    latex: String::new(),
                });
            }
            if let (Some(a), Some(b), None) = (&report.result, &other.result, &other.error) {
                if a != b {
                    report.steps.push(symbolic::Step {
                        note: format!(
                            "The other solution through the starting point, ${alt}$, gives a second value"
                        ),
                        latex: b.clone(),
                    });
                    report.result = Some(format!("{a}\\quad\\text{{or}}\\quad {b}"));
                }
            }
        }
    }
    // A general solution from Giac, with its constants fitted to the
    // row's starting point.
    if report.error.is_none() && initial.given() {
        let general = report.answer.clone().or_else(|| report.result.clone());
        if let Some(answer) = general.filter(|a| a.contains("c_{")) {
            if let Some((fitted, mut steps)) =
                symbolic::feed::fit_constants(&answer, &source, &others, &initial)
            {
                report.steps.append(&mut steps);
                report.result = Some(fitted.clone());
                report.answer = Some(fitted);
            }
        }
    }
    // Values from integrating numerically make the answer a decimal.
    if approximate && report.error.is_none() {
        let exact = report
            .answer
            .clone()
            .or_else(|| report.result.clone())
            .map(|r| {
                r.split("\\approx")
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            });
        if let Some(v) = exact.and_then(|e| cas::number_of_public(&e, &others)) {
            let shown = graph_expr::format::value_latex(v);
            report.steps.push(symbolic::Step {
                note: "The values came from integrating numerically, so the answer is a decimal"
                    .into(),
                latex: format!("\\approx {shown}"),
            });
            report.result = Some(format!("\\approx {shown}"));
            report.answer = Some(shown);
        }
    }
    if !approximate {
        symbolic::with_sliders(&mut report, &others);
    }
    for l in &called {
        let only_unknown = symbolic::feed::Letters {
            var: "x".into(),
            ..l.clone()
        };
        let mut steps = symbolic::Report {
            steps: std::mem::take(&mut report.steps),
            ..Default::default()
        };
        symbolic::feed::back_to_typed(&mut steps, &only_unknown);
        report.steps = steps.steps;
    }
    if !solved_first.is_empty() && report.error.is_none() {
        solved_first.append(&mut report.steps);
        report.steps = solved_first;
    }
    if !operator_steps.is_empty() && report.error.is_none() {
        operator_steps.append(&mut report.steps);
        report.steps = operator_steps;
    }
    // What the transform symbol means, even when the integral beats Solve.
    if let Some(step) = intro {
        report.steps.insert(0, step);
    }
    if let Some(step) = relation_step {
        report.steps.insert(0, step);
    }
    if let Some(l) = &own_letters {
        symbolic::feed::back_to_typed(&mut report, l);
    }
    symbolic::in_typed_letters(&mut report, latex);
    // A step that only repeats the line above it ("So", or "Take out x"
    // from what was already x(3 − x)) says nothing new.
    report.steps.dedup_by(|later, earlier| {
        !later.latex.is_empty()
            && later.latex == earlier.latex
            && !later.note.contains("already")
            && !later.note.starts_with("Check")
    });
    json!({
        "id": id,
        "op": report.op,
        "choices": report.choices.iter().map(|c| json!({"op": c.op, "label": c.label})).collect::<Vec<_>>(),
        "steps": report.steps.iter().map(|s| json!({"note": s.note, "latex": s.latex})).collect::<Vec<_>>(),
        "result": report.result,
        "answer": report.answer,
        "error": report.error,
        "summary": report.summary.iter().map(|l| json!({"label": l.label, "latex": l.latex, "row": l.row})).collect::<Vec<_>>(),
    })
}

/// The letters Solve takes as complex, from a request's `complex`
/// ({letters: "z, w", all: false}); z and w when it has none.
#[cfg_attr(not(gui), allow(dead_code))]
pub fn complex_letters(v: &Value) -> symbolic::cplx::ComplexLetters {
    match v["letters"].as_str() {
        Some(text) => {
            symbolic::cplx::ComplexLetters::parse(text, v["all"].as_bool().unwrap_or(false))
        }
        None => symbolic::cplx::ComplexLetters {
            all: v["all"].as_bool().unwrap_or(false),
            ..Default::default()
        },
    }
}

/// The document's step check: for each group of lines, whether each line
/// follows from the one above, with the reason when it doesn't.
pub fn check_reply(request: &Value) -> Value {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    let context = strings(&request["context"]);
    let groups: Vec<Value> = request["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| {
            let lines = strings(g);
            let steps =
                std::panic::catch_unwind(|| graph_expr::check::check_steps(&lines, &context))
                    .unwrap_or_default();
            let mut first = true;
            Value::Array(
                (0..lines.len())
                    .map(|k| match steps.get(k) {
                        None => json!({ "status": "unknown" }),
                        Some(step) => step_json(step, &mut first),
                    })
                    .collect(),
            )
        })
        .collect();
    json!({ "seq": request["seq"], "groups": groups })
}

/// One step's check for the panel: ok, unknown, carried (follows only a
/// wrong line), or bad with the reason and, for the first wrong line, what
/// the correct step is worked out from.
pub fn step_json(step: &graph_expr::check::StepCheck, first: &mut bool) -> Value {
    use graph_expr::check::Verdict;
    match &step.verdict {
        Verdict::Unknown => json!({ "status": "unknown" }),
        Verdict::Follows => json!({ "status": "ok" }),
        Verdict::Carried => json!({ "status": "carried" }),
        Verdict::Wrong(reason) => json!({
            "status": "bad",
            "reason": reason,
            "first": std::mem::replace(first, false),
            "source": step.source,
            "equation": step.equation,
        }),
    }
}

#[cfg_attr(not(gui), allow(dead_code))]
/// The correct step for a wrong line, worked out by Solve: `request` has
/// the source, whether it is an equation, and the definitions it may use.
pub fn fix_reply(request: &Value) -> Value {
    let context: Vec<String> = request["context"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let source = request["source"].as_str().unwrap_or_default().to_owned();
    let equation = request["equation"].as_bool().unwrap_or(false);
    let fix =
        std::panic::catch_unwind(|| graph_expr::check::correct_step(&source, equation, &context))
            .ok()
            .flatten();
    json!({ "token": request["token"], "fix": fix })
}

/// A document's live lines as rows for `reply`, numbered from 1 so the
/// line being solved can be row 0.
#[cfg_attr(not(gui), allow(dead_code))]
pub fn doc_rows(lines: &Value) -> Value {
    Value::Array(
        lines
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .enumerate()
            .map(|(i, latex)| json!({ "id": i + 1, "latex": latex }))
            .collect(),
    )
}

/// Which quantities a differential equation row plots, as the panel sends
/// them: `[across, up]`.
pub fn ode_axes(v: &serde_json::Value) -> Option<[usize; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_u64()? as usize, a.get(1)?.as_u64()? as usize])
}

/// The starting values of a differential equation row's first two
/// quantities, when its axes leave them off.
pub fn ode_start(v: &serde_json::Value) -> [String; 2] {
    let at = |i: usize| v.get(i).and_then(|s| s.as_str()).unwrap_or("").to_owned();
    [at(0), at(1)]
}

#[cfg(test)]
mod tests;
