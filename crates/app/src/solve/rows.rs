//! Reading other rows for Solve: nested definitions, coefficients and
//! regressions.

use super::*;

/// `rows` and row `id`'s LaTeX with each nest that repeats forever
/// (sin(sin(sin(…))), x^{x^{…}}) replaced by what it settles on, and the
/// working.
pub(super) fn unnest_rows(
    rows: &Value,
    id: u64,
    latex: &str,
) -> Result<(Value, String, Vec<symbolic::Step>), String> {
    let mut all = rows.as_array().cloned().unwrap_or_default();
    let texts: Vec<String> = all
        .iter()
        .filter_map(|r| r["latex"].as_str().map(str::to_owned))
        .collect();
    let mut steps = Vec::new();
    let mut own = latex.to_owned();
    let mut renamed: Vec<String> = Vec::new();
    // Integro-differential rows (a memory term ∫₀ˣe^{x−s}y(s)ds): an
    // ordinary equation one order higher, and the extra starting value.
    let mut extra_rows = Vec::new();
    let mut next_id = all
        .iter()
        .filter_map(|r| r["id"].as_u64())
        .max()
        .unwrap_or(0)
        + 1000;
    for r in all.iter_mut() {
        let Some(l) = r["latex"].as_str().map(str::to_owned) else {
            continue;
        };
        if r["id"].as_u64() == Some(id) {
            continue;
        }
        let others: Vec<String> = texts.iter().filter(|t| **t != l).cloned().collect();
        if let Some(Ok((row, extra, mut st))) = symbolic::feed::memory(&l, &others) {
            r["latex"] = Value::String(row);
            steps.append(&mut st);
            if let Some(x) = extra {
                extra_rows.push(json!({"id": next_id, "latex": x}));
                next_id += 1;
            }
        }
    }
    // The target row last, as the replies expect.
    let target = all.iter().position(|r| r["id"].as_u64() == Some(id));
    match target {
        Some(t) => {
            let at = t;
            for (k, x) in extra_rows.into_iter().enumerate() {
                all.insert(at + k, x);
            }
        }
        None => all.extend(extra_rows),
    }
    let texts: Vec<String> = all
        .iter()
        .filter_map(|r| r["latex"].as_str().map(str::to_owned))
        .collect();
    for r in all.iter_mut() {
        let Some(l) = r["latex"].as_str().map(str::to_owned) else {
            continue;
        };
        let others: Vec<String> = texts.iter().filter(|t| **t != l).cloned().collect();
        match symbolic::feed::unnest(&l, &others) {
            Some(Ok((row, mut st))) if row.starts_with(symbolic::feed::IMPLICIT) => {
                let Some((f, row)) = row[symbolic::feed::IMPLICIT.len()..].split_once('\u{1}')
                else {
                    continue;
                };
                renamed.push(f.to_owned());
                r["latex"] = Value::String(row.to_owned());
                steps.append(&mut st);
            }
            Some(Ok((row, mut st))) => {
                if r["id"].as_u64() == Some(id) {
                    own = row.clone();
                }
                r["latex"] = Value::String(row);
                steps.append(&mut st);
            }
            Some(Err(e)) if r["id"].as_u64() == Some(id) => return Err(e),
            _ => {}
        }
    }
    if own == latex {
        let others: Vec<String> = texts.iter().filter(|t| **t != latex).cloned().collect();
        match symbolic::feed::unnest(latex, &others) {
            Some(Ok((row, mut st))) => {
                own = row;
                steps.append(&mut st);
            }
            Some(Err(e)) => return Err(e),
            None => {}
        }
    }
    // f(1), f'(1) for an f now given implicitly by y = … : y(1), y'(1).
    for f in &renamed {
        let mut out = String::new();
        let b = own.as_bytes();
        let mut i = 0;
        while i < own.len() {
            let rest = &own[i..];
            let alone = i == 0 || !(b[i - 1] as char).is_ascii_alphabetic() && b[i - 1] != b'\\';
            if alone
                && rest.starts_with(f.as_str())
                && rest[f.len()..].starts_with(['(', '\'', '\\'])
                && (rest[f.len()..].starts_with("\\left") || !rest[f.len()..].starts_with('\\'))
            {
                out.push('y');
                i += f.len();
                continue;
            }
            let ch = rest.chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
        own = out;
        if let Some(r) = all.iter_mut().find(|r| r["id"].as_u64() == Some(id)) {
            r["latex"] = Value::String(own.clone());
        }
    }
    Ok((Value::Array(all), own, steps))
}

/// The pieces of a row split at its top-level commas.
pub(super) fn split_top(latex: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in latex.chars() {
        match ch {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    out.push(cur);
    out.into_iter()
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect()
}

/// A row `f(x) = …` whose right side has unknown coefficients (letters no
/// other row defines), and conditions on f on other rows (f(2) = 9,
/// f'(1) = 0, ∫₀¹ f(x) dx = 5/4, also several on one row with commas): each
/// condition becomes an equation in the coefficients, they are solved
/// together, and the values go in as rows `a = 1`. When row `id` is itself
/// the conditions, it becomes that system of equations.
pub(super) fn coefficient_rows(
    rows: &Value,
    id: u64,
    latex: &str,
    degrees: bool,
) -> (Value, String, Vec<symbolic::Step>) {
    use graph_expr::ast::{Expr, Relation, Statement};
    let none = || (rows.clone(), latex.to_owned(), Vec::new());
    let Some(all) = rows.as_array() else {
        return none();
    };
    let texts: Vec<(u64, String)> = all
        .iter()
        .filter_map(|r| Some((r["id"].as_u64()?, r["latex"].as_str()?.to_owned())))
        .collect();
    // Names other rows define as plain letters.
    let defined: Vec<String> = texts
        .iter()
        .filter_map(|(_, l)| match graph_expr::parse(l) {
            Ok(Statement::Relation(Expr::Var(n), Relation::Eq, _)) => Some(n),
            _ => None,
        })
        .collect();
    for (def_id, def) in &texts {
        if *def_id == id {
            continue;
        }
        let Ok(Statement::Relation(Expr::Apply(f, params), Relation::Eq, _)) =
            graph_expr::parse(def)
        else {
            continue;
        };
        let [Expr::Var(p)] = params.as_slice() else {
            continue;
        };
        let Some((_, body)) = def.split_once('=') else {
            continue;
        };
        let mut unknowns: Vec<String> = names_read(body)
            .into_iter()
            .filter(|n| {
                n != p
                    && n.chars().count() == 1
                    && n.chars().all(|c| c.is_ascii_alphabetic())
                    && !matches!(n.as_str(), "e" | "i" | "x" | "y" | "z" | "t")
                    && !defined.contains(n)
                    && n != &f
            })
            .collect();
        unknowns.sort();
        if unknowns.is_empty() || unknowns.len() > 6 {
            continue;
        }
        let calls = |piece: &str| {
            [format!("{f}\\left("), format!("{f}("), format!("{f}'")]
                .iter()
                .any(|c| piece.contains(c.as_str()))
        };
        // Condition rows: every piece an equation that reads f.
        let mut cond_rows: Vec<u64> = Vec::new();
        let mut pieces: Vec<String> = Vec::new();
        for (rid, l) in &texts {
            if rid == def_id {
                continue;
            }
            let ps = split_top(l);
            let all_conditions = !ps.is_empty()
                && ps.iter().all(|q| {
                    calls(q)
                        && matches!(
                            graph_expr::parse(q),
                            Ok(Statement::Relation(_, Relation::Eq, _))
                        )
                        && !q.starts_with(&format!("{f}\\left({p}\\right)"))
                });
            if all_conditions {
                cond_rows.push(*rid);
                pieces.extend(ps);
            }
        }
        if pieces.len() < unknowns.len() {
            continue;
        }
        // Each side with f's body put in, from Solve on the definition alone.
        let only_def = json!([{"id": *def_id, "latex": def}]);
        let side = |text: &str| -> Option<String> {
            let text = text.trim();
            if !calls(text) {
                return Some(text.to_owned());
            }
            let mut rows = only_def.as_array().cloned().unwrap_or_default();
            rows.push(json!({"id": 1_000_000u64, "latex": text}));
            let reply = reply_core(&Value::Array(rows), 1_000_000, text, None, degrees);
            if !reply["error"].is_null() {
                return None;
            }
            let r = reply["result"].as_str()?;
            let exact = r.split("\\approx").next().unwrap_or(r).trim();
            let v = exact.rsplit('=').next().unwrap_or(exact).trim().to_owned();
            (!v.is_empty() && !v.contains("\\text") && !calls(&v)).then_some(v)
        };
        let mut equations = Vec::new();
        let mut ok = true;
        for q in &pieces {
            let Some((l, r)) = q.split_once('=') else {
                ok = false;
                break;
            };
            match (side(l), side(r)) {
                (Some(a), Some(b)) => equations.push(format!("{a}={b}")),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        let system = equations.join(",");
        let letters = unknowns.join(", ");
        let mut steps = vec![symbolic::Step {
            note: format!(
                "Each condition on ${f}$ is an equation in its unknown coefficients ${letters}$: put ${f}$'s formula in"
            ),
            latex: equations.join(",\\quad "),
        }];
        if cond_rows.contains(&id) {
            // The conditions are what was asked: solve that system.
            let kept: Vec<Value> = all
                .iter()
                .filter(|r| r["id"].as_u64() != Some(*def_id))
                .map(|r| {
                    let mut r = r.clone();
                    if r["id"].as_u64() == Some(id) {
                        r["latex"] = Value::String(system.clone());
                    }
                    r
                })
                .collect();
            return (Value::Array(kept), system, steps);
        }
        let solved = reply_core(
            &json!([{"id": 1u64, "latex": system}]),
            1,
            &system,
            None,
            degrees,
        );
        let Some(result) = solved["result"]
            .as_str()
            .filter(|_| solved["error"].is_null())
        else {
            continue;
        };
        let mut values: Vec<(String, String)> = Vec::new();
        for part in result.split(',') {
            let part = part.trim().trim_start_matches("\\ ").trim();
            let Some((n, v)) = part.split_once('=') else {
                continue;
            };
            let (n, v) = (n.trim().to_owned(), v.trim().to_owned());
            if unknowns.contains(&n)
                && names_read(&v)
                    .iter()
                    .all(|m| matches!(m.as_str(), "e" | "pi" | "i"))
            {
                values.push((n, v));
            }
        }
        if values.len() != unknowns.len() {
            continue;
        }
        steps.push(symbolic::Step {
            note: "Solve these equations together".into(),
            latex: result.to_owned(),
        });
        let mut next = texts.iter().map(|(i, _)| *i).max().unwrap_or(0) + 2000;
        let mut out: Vec<Value> = all
            .iter()
            .filter(|r| !r["id"].as_u64().is_some_and(|i| cond_rows.contains(&i)))
            .cloned()
            .collect();
        let at = out
            .iter()
            .position(|r| r["id"].as_u64() == Some(id))
            .unwrap_or(out.len());
        for (k, (n, v)) in values.iter().enumerate() {
            out.insert(at + k, json!({"id": next, "latex": format!("{n}={v}")}));
            next += 1;
        }
        return (Value::Array(out), latex.to_owned(), steps);
    }
    none()
}

/// `rows` with each regression row `Y ~ f(X)` (X, Y list rows of numbers)
/// that row `id` reads the fitted letters of replaced by rows `m = …`, found
/// exactly: the sum of squared misses S is smallest where each ∂S/∂m is 0.
pub(super) fn regression_rows(
    rows: &Value,
    id: u64,
    latex: &str,
    degrees: bool,
) -> (Value, Vec<symbolic::Step>) {
    use graph_expr::ast::{Expr, Relation, Statement};
    let none = || (rows.clone(), Vec::new());
    let Some(all) = rows.as_array() else {
        return none();
    };
    let texts: Vec<(u64, String)> = all
        .iter()
        .filter_map(|r| Some((r["id"].as_u64()?, r["latex"].as_str()?.to_owned())))
        .collect();
    // List rows of plain numbers: their typed name and entries.
    let mut lists: Vec<(String, String, Vec<String>)> = Vec::new();
    for (_, l) in &texts {
        let Ok(Statement::Relation(Expr::Var(n), Relation::Eq, Expr::List(items))) =
            graph_expr::parse(l)
        else {
            continue;
        };
        let Some((typed, body)) = l.split_once('=') else {
            continue;
        };
        let body = body.trim();
        let inner = body
            .strip_prefix("\\left[")
            .and_then(|b| b.strip_suffix("\\right]"))
            .or_else(|| body.strip_prefix('[').and_then(|b| b.strip_suffix(']')));
        let Some(inner) = inner else {
            continue;
        };
        let entries: Vec<String> = split_top(inner)
            .into_iter()
            .map(|e| e.trim().to_owned())
            .collect();
        if entries.len() != items.len() || entries.iter().any(|e| e.parse::<f64>().is_err()) {
            continue;
        }
        lists.push((n, typed.trim().to_owned(), entries));
    }
    if lists.len() < 2 {
        return none();
    }
    let reads = names_read(latex);
    for (reg_id, l) in &texts {
        if *reg_id == id {
            continue;
        }
        let Ok(Statement::Regression(Expr::Var(yn), _)) = graph_expr::parse(l) else {
            continue;
        };
        let Some((_, rhs)) = l.split_once("\\sim") else {
            continue;
        };
        let rhs = rhs.trim();
        let Some((_, _, ys)) = lists.iter().find(|(n, ..)| *n == yn) else {
            continue;
        };
        let rhs_names = names_read(rhs);
        let used: Vec<&(String, String, Vec<String>)> = lists
            .iter()
            .filter(|(n, ..)| rhs_names.contains(n))
            .collect();
        if used.is_empty() || used.iter().any(|(_, _, v)| v.len() != ys.len()) {
            continue;
        }
        let mut params: Vec<String> = rhs_names
            .iter()
            .filter(|n| {
                n.chars().count() == 1
                    && n.chars().all(|c| c.is_ascii_alphabetic())
                    && !matches!(n.as_str(), "e" | "i")
                    && !lists.iter().any(|(m, ..)| m == *n)
            })
            .cloned()
            .collect();
        params.sort();
        if params.is_empty() || params.len() > 4 || !params.iter().any(|p| reads.contains(p)) {
            continue;
        }
        // S = Σ (y_k − f(x_k))², the data put in.
        let terms: Vec<String> = (0..ys.len())
            .map(|k| {
                let mut f = rhs.to_owned();
                for (_, typed, v) in &used {
                    f = f.replace(typed.as_str(), &format!("\\left({}\\right)", v[k]));
                }
                format!("\\left({}-\\left({f}\\right)\\right)^{{2}}", ys[k])
            })
            .collect();
        let sum = terms.join("+");
        let mut equations = Vec::new();
        for p in &params {
            let d = reply_core(
                &json!([{"id": 1u64, "latex": sum}]),
                1,
                &sum,
                Some(&format!("diff:{p}")),
                degrees,
            );
            let Some(r) = d["result"].as_str().filter(|_| d["error"].is_null()) else {
                return none();
            };
            let r = r.rsplit('=').next().unwrap_or(r).trim().to_owned();
            equations.push(format!("{r}=0"));
        }
        let letters = params.join(", ");
        let mut steps = vec![
            symbolic::Step {
                note: format!(
                    "${l}$ fits ${letters}$ by least squares: the sum of the squared misses at the data points is smallest"
                ),
                latex: format!("S={sum}"),
            },
            symbolic::Step {
                note: format!("At the smallest $S$ the derivative in each of ${letters}$ is $0$"),
                latex: equations.join(",\\quad "),
            },
        ];
        let system = equations.join(",");
        let solved = reply_core(
            &json!([{"id": 1u64, "latex": system}]),
            1,
            &system,
            None,
            degrees,
        );
        let Some(result) = solved["result"]
            .as_str()
            .filter(|_| solved["error"].is_null())
        else {
            continue;
        };
        let mut values: Vec<(String, String)> = Vec::new();
        for part in result.split(',') {
            let part = part.trim().trim_start_matches("\\ ").trim();
            let Some((n, v)) = part.split_once('=') else {
                continue;
            };
            let (n, v) = (n.trim().to_owned(), v.trim().to_owned());
            if params.contains(&n) && names_read(&v).is_empty() {
                values.push((n, v));
            }
        }
        if values.len() != params.len() {
            continue;
        }
        steps.push(symbolic::Step {
            note: "Solve these equations together".into(),
            latex: result.to_owned(),
        });
        let mut next = texts.iter().map(|(i, _)| *i).max().unwrap_or(0) + 3000;
        let mut out: Vec<Value> = all
            .iter()
            .filter(|r| r["id"].as_u64() != Some(*reg_id))
            .cloned()
            .collect();
        let at = out
            .iter()
            .position(|r| r["id"].as_u64() == Some(id))
            .unwrap_or(out.len());
        for (k, (n, v)) in values.iter().enumerate() {
            out.insert(at + k, json!({"id": next, "latex": format!("{n}={v}")}));
            next += 1;
        }
        return (Value::Array(out), steps);
    }
    none()
}

/// Replace every lone letter `from` (not part of a command or longer name)
/// with `to`.
fn swap_letter(s: &str, from: char, to: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (k, &c) in chars.iter().enumerate() {
        let before = k.checked_sub(1).map(|j| chars[j]);
        let after = chars.get(k + 1);
        if c == from
            && !before.is_some_and(|b| b.is_ascii_alphabetic() || b == '\\')
            && !after.is_some_and(|a| a.is_ascii_alphabetic())
        {
            out.push_str(to);
        } else {
            out.push(c);
        }
    }
    out
}

/// `f(x) = ∫ₐˣ g(t, f(t)) dt` on another row: an integral equation, which
/// the fundamental theorem of calculus turns into f′(x) = g(x, f(x)) with
/// f(a) = 0 (the integral from a to a). Those rows replace it, so f is
/// solved as a differential equation instead of calling itself forever.
pub(super) fn integral_equation_rows(rows: &Value, id: u64) -> (Value, Vec<symbolic::Step>) {
    let Some(all) = rows.as_array() else {
        return (rows.clone(), Vec::new());
    };
    let mut out = Vec::new();
    let mut steps = Vec::new();
    let mut next = all
        .iter()
        .filter_map(|r| r["id"].as_u64())
        .max()
        .unwrap_or(0)
        + 1000;
    for r in all {
        let rewritten = (r["id"].as_u64() != Some(id))
            .then(|| r["latex"].as_str().and_then(integral_equation))
            .flatten();
        match rewritten {
            Some((ode, start)) => {
                let typed = r["latex"].as_str().unwrap_or_default();
                steps.push(symbolic::Step {
                    note: format!(
                        "Differentiate both sides of ${typed}$ (fundamental theorem of calculus); at the lower limit the integral is 0"
                    ),
                    latex: format!("{ode},\\quad {start}"),
                });
                let mut row = r.clone();
                row["latex"] = Value::String(ode);
                out.push(row);
                out.push(json!({"id": next, "latex": start}));
                next += 1;
            }
            None => out.push(r.clone()),
        }
    }
    (Value::Array(out), steps)
}

/// (f′(x) = g(x, f(x)), f(a) = 0) for `f(x) = \int_{a}^{x} g(t, f(t)) dt`.
fn integral_equation(latex: &str) -> Option<(String, String)> {
    let s: String = latex.chars().filter(|c| !c.is_whitespace()).collect();
    let (left, right) = s.split_once('=')?;
    let inner = left.strip_suffix("\\right)")?;
    let (f, x) = inner.split_once("\\left(")?;
    let one = |v: &str| v.len() == 1 && v.chars().all(|c| c.is_ascii_alphabetic());
    if !one(f) || !one(x) {
        return None;
    }
    let rest = right.strip_prefix("\\int_{")?;
    // The lower limit, up to its closing brace.
    let mut depth = 1;
    let mut close = None;
    for (k, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(k);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let a = &rest[..close];
    let rest = rest[close + 1..].strip_prefix(&format!("^{{{x}}}"))?;
    let (body, t) = rest.rsplit_once('d')?;
    if !one(t) || t == x || body.is_empty() {
        return None;
    }
    let call = format!("{f}\\left({t}\\right)");
    if !body.contains(&call) {
        return None;
    }
    let tc = t.chars().next()?;
    let body = body.replace(&call, "\u{0}");
    let body = swap_letter(&body, tc, x).replace('\u{0}', &format!("{f}\\left({x}\\right)"));
    Some((
        format!("{f}'\\left({x}\\right)={body}"),
        format!("{f}\\left({a}\\right)=0"),
    ))
}
