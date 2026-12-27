//! The Solve button: runs symbolic algebra on one row when asked, never
//! while typing, and sends the working back to the panel.

use graph_expr::{cas, symbolic};
use serde_json::{json, Value};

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

/// `rows` and row `id`'s LaTeX with each nest that repeats forever
/// (sin(sin(sin(…))), x^{x^{…}}) replaced by what it settles on, and the
/// working.
fn unnest_rows(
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
fn split_top(latex: &str) -> Vec<String> {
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
fn coefficient_rows(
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
fn regression_rows(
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

/// A whole or fractional number, exactly.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Frac(i128, i128);

impl Frac {
    fn new(n: i128, d: i128) -> Option<Frac> {
        if d == 0 {
            return None;
        }
        fn gcd(a: i128, b: i128) -> i128 {
            if b == 0 {
                a.abs()
            } else {
                gcd(b, a % b)
            }
        }
        let g = gcd(n, d).max(1);
        let s = if d < 0 { -1 } else { 1 };
        Some(Frac(s * n / g, s * d / g))
    }
    fn add(self, o: Frac) -> Option<Frac> {
        Frac::new(
            self.0
                .checked_mul(o.1)?
                .checked_add(o.0.checked_mul(self.1)?)?,
            self.1.checked_mul(o.1)?,
        )
    }
    fn mul(self, o: Frac) -> Option<Frac> {
        Frac::new(self.0.checked_mul(o.0)?, self.1.checked_mul(o.1)?)
    }
    fn is_zero(self) -> bool {
        self.0 == 0
    }
    /// `-3`, `\frac{3}{2}`, `-\frac{3}{2}`.
    fn parse(t: &str) -> Option<Frac> {
        let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        let (sign, t) = match t.strip_prefix('-') {
            Some(r) => (-1, r.to_owned()),
            None => (1, t),
        };
        if let Ok(v) = t.parse::<i128>() {
            return Frac::new(sign * v, 1);
        }
        let inner = t.strip_prefix("\\frac{")?.strip_suffix('}')?;
        let (a, b) = inner.split_once("}{")?;
        Frac::new(sign * a.parse::<i128>().ok()?, b.parse::<i128>().ok()?)
    }
    fn latex(self) -> String {
        if self.1 == 1 {
            format!("{}", self.0)
        } else if self.0 < 0 {
            format!("-\\frac{{{}}}{{{}}}", -self.0, self.1)
        } else {
            format!("\\frac{{{}}}{{{}}}", self.0, self.1)
        }
    }
}

/// `latex` with each letter `from` that stands alone (not part of a
/// command such as \left) replaced by `to`; `U\left(t\right)` counts as `U`.
fn put_letter(latex: &str, from: char, to: &str) -> String {
    let call = format!("{from}\\left(t\\right)");
    let latex = latex.replace(&call, &from.to_string());
    let call = format!("{from}(t)");
    let latex = latex.replace(&call, &from.to_string());
    let mut out = String::new();
    let mut in_command = false;
    let mut after_sub = false;
    for c in latex.chars() {
        if c == '\\' {
            in_command = true;
            out.push(c);
            continue;
        }
        if in_command && c.is_ascii_alphabetic() {
            out.push(c);
            continue;
        }
        in_command = false;
        if c == from && !after_sub {
            out.push_str(to);
        } else {
            out.push(c);
        }
        after_sub = c == '_';
    }
    out
}

/// Rows `A′ = …, B′ = …, C′ = …` (three or more, linear with constant
/// coefficients, each starting at t = 0) replaced by `A(t) = …` rows: every
/// part of x′ = Mx solves p(D)u = 0 for the characteristic polynomial p of
/// M, starting from u⁽ᵏ⁾(0) = (Mᵏx(0))ᵤ.
fn linear_system_rows(rows: &Value, id: u64, degrees: bool) -> (Value, Vec<symbolic::Step>) {
    use graph_expr::ast::{Expr, Statement};
    let none = || (rows.clone(), Vec::new());
    let Some(all) = rows.as_array() else {
        return none();
    };
    struct Part {
        id: u64,
        name: char,
        rhs: String,
        start: Option<Frac>,
    }
    let mut parts: Vec<Part> = Vec::new();
    for r in all {
        let (Some(rid), Some(l)) = (r["id"].as_u64(), r["latex"].as_str()) else {
            continue;
        };
        let Some((lhs, rhs)) = l.split_once('=') else {
            continue;
        };
        let lhs = lhs.trim();
        let head = lhs
            .strip_suffix("\\left(t\\right)")
            .or_else(|| lhs.strip_suffix("(t)"))
            .unwrap_or(lhs);
        let Some(name) = head.strip_suffix('\'') else {
            continue;
        };
        let mut cs = name.chars();
        let (Some(c), None) = (cs.next(), cs.next()) else {
            continue;
        };
        if !c.is_ascii_alphabetic() || "xyte".contains(c) {
            continue;
        }
        let start = seeds_latex(&r["seeds"]).and_then(|seeds| {
            let Ok(Statement::Expr(Expr::Point(t0, _))) = graph_expr::parse(&seeds) else {
                return None;
            };
            if *t0 != Expr::Num(0.0) {
                return None;
            }
            let inner = seeds.trim();
            let inner = inner
                .strip_prefix("\\left(")
                .and_then(|s| s.strip_suffix("\\right)"))
                .or_else(|| inner.strip_prefix('(').and_then(|s| s.strip_suffix(')')))?;
            Frac::parse(inner.split_once(',')?.1)
        });
        parts.push(Part {
            id: rid,
            name: c,
            rhs: rhs.trim().to_owned(),
            start,
        });
    }
    // Starting values typed as rows of their own: A(0) = 1.
    let mut used_rows: Vec<u64> = Vec::new();
    for r in all {
        let (Some(rid), Some(l)) = (r["id"].as_u64(), r["latex"].as_str()) else {
            continue;
        };
        for p in parts.iter_mut() {
            for form in [
                format!("{}\\left(0\\right)=", p.name),
                format!("{}(0)=", p.name),
            ] {
                if let Some(v) = l.trim().strip_prefix(form.as_str()).and_then(Frac::parse) {
                    if p.start.is_none() && rid != id {
                        p.start = Some(v);
                        used_rows.push(rid);
                    }
                }
            }
        }
    }
    let n = parts.len();
    if !(3..=4).contains(&n)
        || parts.iter().any(|p| p.start.is_none() || p.id == id)
        || (1..n).any(|k| parts[..k].iter().any(|q| q.name == parts[k].name))
    {
        return none();
    }
    // M, one column at a time: put in 1 for one part and 0 for the rest.
    let value = |rhs: &str, at: &[Frac]| -> Option<Frac> {
        let mut text = rhs.to_owned();
        for (p, v) in parts.iter().zip(at) {
            text = put_letter(&text, p.name, &format!("\\left({}\\right)", v.latex()));
        }
        if text
            .chars()
            .any(|c| c.is_ascii_alphabetic() && !"leftrighfacdotsq".contains(c))
        {
            // Letters other than the parts (t, a parameter): not constant.
            let cleaned = text
                .replace("\\left", "")
                .replace("\\right", "")
                .replace("\\frac", "")
                .replace("\\cdot", "")
                .replace("\\sqrt", "");
            if cleaned.chars().any(|c| c.is_ascii_alphabetic()) {
                return None;
            }
        }
        let r = reply_core(
            &json!([{"id": 1u64, "latex": text}]),
            1,
            &text,
            None,
            degrees,
        );
        let got = r["result"].as_str().filter(|_| r["error"].is_null())?;
        let exact = got.split("\\approx").next().unwrap_or(got);
        Frac::parse(exact.rsplit('=').next().unwrap_or(exact))
    };
    let zero = Frac(0, 1);
    let one = Frac(1, 1);
    let mut m = vec![vec![zero; n]; n];
    for (i, p) in parts.iter().enumerate() {
        if value(&p.rhs, &vec![zero; n]) != Some(zero) {
            return none();
        }
        let mut sum = zero;
        for j in 0..n {
            let mut unit = vec![zero; n];
            unit[j] = one;
            let Some(v) = value(&p.rhs, &unit) else {
                return none();
            };
            m[i][j] = v;
            sum = sum.add(v).unwrap_or(zero);
        }
        // Linear: all ones gives the row sum.
        if value(&p.rhs, &vec![one; n]) != Some(sum) {
            return none();
        }
    }
    let matmul = |a: &Vec<Vec<Frac>>, b: &Vec<Vec<Frac>>| -> Option<Vec<Vec<Frac>>> {
        let mut c = vec![vec![zero; n]; n];
        for i in 0..n {
            for j in 0..n {
                let mut s = zero;
                for k in 0..n {
                    s = s.add(a[i][k].mul(b[k][j])?)?;
                }
                c[i][j] = s;
            }
        }
        Some(c)
    };
    // Faddeev–LeVerrier: λⁿ + c₁λⁿ⁻¹ + … + cₙ.
    let mut coeffs = vec![one];
    let mut mk = vec![vec![zero; n]; n];
    for k in 1..=n {
        let mut next = matmul(&m, &mk).unwrap_or_default();
        if next.is_empty() {
            return none();
        }
        let prev = coeffs[k - 1];
        for (i, row) in next.iter_mut().enumerate() {
            row[i] = row[i].add(prev).unwrap_or(zero);
        }
        let am = matmul(&m, &next).unwrap_or_default();
        if am.is_empty() {
            return none();
        }
        let mut tr = zero;
        for (i, row) in am.iter().enumerate() {
            tr = tr.add(row[i]).unwrap_or(zero);
        }
        let Some(c) = tr
            .mul(Frac(-1, k as i128))
            .and_then(|c| Frac::new(c.0, c.1))
        else {
            return none();
        };
        coeffs.push(c);
        mk = next;
    }
    // u⁽ᵏ⁾(0) = (Mᵏ x(0))ᵤ.
    let x0: Vec<Frac> = parts.iter().map(|p| p.start.unwrap_or(zero)).collect();
    let mut derivs = vec![x0.clone()];
    for k in 1..n {
        let prev = &derivs[k - 1];
        let mut v = vec![zero; n];
        for i in 0..n {
            for j in 0..n {
                v[i] = v[i]
                    .add(m[i][j].mul(prev[j]).unwrap_or(zero))
                    .unwrap_or(zero);
            }
        }
        derivs.push(v);
    }
    let term = |c: Frac, body: &str, first: bool| -> String {
        if c.is_zero() {
            return String::new();
        }
        let sign = if c.0 < 0 {
            "-"
        } else if first {
            ""
        } else {
            "+"
        };
        let abs = Frac(c.0.abs(), c.1);
        let k = if abs == one && !body.is_empty() {
            String::new()
        } else {
            abs.latex()
        };
        format!("{sign}{k}{body}")
    };
    let mut poly = String::new();
    let mut ode = String::new();
    for (k, c) in coeffs.iter().enumerate() {
        let power = n - k;
        let lam = match power {
            0 => String::new(),
            1 => "\\lambda".to_owned(),
            p => format!("\\lambda^{{{p}}}"),
        };
        poly.push_str(&term(*c, &lam, poly.is_empty()));
        let y = format!("y{}", "'".repeat(power));
        ode.push_str(&term(*c, &y, ode.is_empty()));
    }
    let names: Vec<String> = parts.iter().map(|p| p.name.to_string()).collect();
    let matrix_rows: Vec<String> = m
        .iter()
        .map(|r| r.iter().map(|v| v.latex()).collect::<Vec<_>>().join("&"))
        .collect();
    let mut steps = vec![
        symbolic::Step {
            note: format!(
                "These rows are a linear system $u'=Mu$ for $u=({})$ with constant coefficients",
                names.join(",")
            ),
            latex: format!(
                "M=\\begin{{bmatrix}}{}\\end{{bmatrix}}",
                matrix_rows.join("\\\\")
            ),
        },
        symbolic::Step {
            note: "Each part solves the ODE of the characteristic polynomial $\\det(\\lambda I-M)$ (Cayley–Hamilton: $p(M)=0$)".into(),
            latex: format!("{poly}=0\\quad\\Rightarrow\\quad {}=0", ode.replace('y', "u")),
        },
        symbolic::Step {
            note: "Its starting derivatives come from $u^{(k)}(0)=M^{k}u(0)$".into(),
            latex: (0..n)
                .map(|k| {
                    format!(
                        "u{}(0)=\\left({}\\right)",
                        "'".repeat(k),
                        derivs[k].iter().map(|v| v.latex()).collect::<Vec<_>>().join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join(",\\quad "),
        },
    ];
    let mut defs: Vec<(u64, String)> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let ds: Vec<String> = (1..n).map(|k| derivs[k][i].latex()).collect();
        let row = json!([{
            "id": 1u64,
            "latex": format!("{ode}=0"),
            "seeds": format!("\\left(0,{}\\right)", derivs[0][i].latex()),
            "derivs": ds,
        }]);
        let r = reply_core(&row, 1, &format!("{ode}=0"), None, degrees);
        let Some(got) = r["result"].as_str().filter(|_| r["error"].is_null()) else {
            return none();
        };
        let Some(body) = got.trim().strip_prefix("y=") else {
            return none();
        };
        if body.contains('C') {
            return none();
        }
        let body = put_letter(body, 'x', "t");
        steps.push(symbolic::Step {
            note: format!("Solve it with ${}(0)$ and its derivatives", p.name),
            latex: format!("{}(t)={body}", p.name),
        });
        defs.push((p.id, format!("{}\\left(t\\right)={body}", p.name)));
    }
    let out: Vec<Value> = all
        .iter()
        .filter(|r| !r["id"].as_u64().is_some_and(|i| used_rows.contains(&i)))
        .map(|r| {
            let rid = r["id"].as_u64();
            match defs.iter().find(|(i, _)| Some(*i) == rid) {
                Some((i, d)) => json!({"id": *i, "latex": d}),
                None => r.clone(),
            }
        })
        .collect();
    (Value::Array(out), steps)
}

/// The names a row reads.
fn names_read(latex: &str) -> Vec<String> {
    use graph_expr::ast::Statement;
    let mut out: Vec<String> = Vec::new();
    let mut add = |n: &str, _: bool| {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_owned());
        }
    };
    match graph_expr::parse(latex) {
        Ok(Statement::Expr(e)) => e.visit_names(&mut add),
        Ok(Statement::Relation(a, _, b)) => {
            a.visit_names(&mut add);
            b.visit_names(&mut add);
        }
        _ => {}
    }
    out
}

/// `rows` with each row `name = …` that row `id` reads (directly or
/// through other such rows) and whose right side is a constant worked out
/// from the other rows (not a plain number, which Solve already puts in)
/// replaced by `name = value`, and the steps that say so.
fn constant_rows(
    rows: &Value,
    id: u64,
    latex: &str,
    degrees: bool,
) -> (Value, Vec<symbolic::Step>) {
    use graph_expr::ast::{Expr, Relation, Statement};
    let Some(all) = rows.as_array() else {
        return (rows.clone(), Vec::new());
    };
    // Each candidate: (row index, name, right side).
    let mut candidates: Vec<(usize, String, String)> = Vec::new();
    for (k, r) in all.iter().enumerate() {
        if r["id"].as_u64() == Some(id) || r["matrix"].is_array() {
            continue;
        }
        let Some(l) = r["latex"].as_str() else {
            continue;
        };
        let Ok(Statement::Relation(Expr::Var(name), Relation::Eq, value)) = graph_expr::parse(l)
        else {
            continue;
        };
        if value.as_literal().is_some()
            || matches!(name.as_str(), "x" | "y" | "z" | "t" | "e" | "pi" | "i")
            || l.contains('\'') && symbolic::feed::is_ode(l)
        {
            continue;
        }
        let Some((_, rhs)) = l.split_once('=') else {
            continue;
        };
        candidates.push((k, name, rhs.trim().to_owned()));
    }
    if candidates.is_empty() {
        return (rows.clone(), Vec::new());
    }
    // The names row `id` needs, following the chain through candidates.
    let mut wanted = names_read(latex);
    let mut grew = true;
    while grew {
        grew = false;
        for (_, name, rhs) in &candidates {
            if wanted.contains(name) {
                for n in names_read(rhs) {
                    if !wanted.contains(&n) {
                        wanted.push(n);
                        grew = true;
                    }
                }
            }
        }
    }
    candidates.retain(|(_, name, _)| wanted.contains(name));
    // A name defined on two rows is ambiguous: leave it to Solve.
    let names: Vec<&String> = candidates.iter().map(|(_, n, _)| n).collect();
    if names
        .iter()
        .enumerate()
        .any(|(i, n)| names[..i].contains(n))
    {
        return (rows.clone(), Vec::new());
    }
    let mut current = all.clone();
    let mut steps = Vec::new();
    let mut left = candidates;
    // Work out those that read no other unresolved candidate first.
    for _ in 0..8 {
        if left.is_empty() {
            break;
        }
        let pending: Vec<String> = left.iter().map(|(_, n, _)| n.clone()).collect();
        let (ready, wait): (Vec<_>, Vec<_>) = left.into_iter().partition(|(_, name, rhs)| {
            names_read(rhs)
                .iter()
                .all(|n| n == name || !pending.contains(n))
        });
        if ready.is_empty() {
            break;
        }
        left = wait;
        for (k, name, _) in ready {
            let own = current[k].clone();
            let Some(row_id) = own["id"].as_u64() else {
                continue;
            };
            let Some(l) = own["latex"].as_str().map(str::to_owned) else {
                continue;
            };
            // Its value from the rows other than the one being solved.
            let without: Vec<Value> = current
                .iter()
                .filter(|r| r["id"].as_u64() != Some(id))
                .cloned()
                .collect();
            let reply = reply_core(&Value::Array(without), row_id, &l, None, degrees);
            // The value after the last `=` of the result: `√2c/2 = 5√2/2`
            // once the constants it reads are put in.
            let Some(result) = reply["result"]
                .as_str()
                .or(reply["answer"].as_str())
                .filter(|_| reply["error"].is_null())
            else {
                continue;
            };
            let exact = result.split("\\approx").next().unwrap_or(result).trim();
            let answer = exact.rsplit('=').next().unwrap_or(exact).trim().to_owned();
            if answer.is_empty() || answer.contains("\\text") {
                continue;
            }
            // Only a constant: no letters left.
            let Ok(Statement::Expr(e)) = graph_expr::parse(&answer) else {
                continue;
            };
            if !names_read(&answer)
                .iter()
                .all(|n| matches!(n.as_str(), "e" | "pi" | "i"))
            {
                continue;
            }
            let _ = e;
            steps.push(symbolic::Step {
                note: format!("Work out ${}$ on its row first", l),
                latex: format!(
                    "{}={answer}",
                    l.split_once('=').map_or("", |(a, _)| a).trim()
                ),
            });
            let mut row = own.clone();
            row["latex"] = Value::String(format!(
                "{}={answer}",
                l.split_once('=').map_or("", |(a, _)| a).trim()
            ));
            current[k] = row;
            let _ = &name;
        }
    }
    (Value::Array(current), steps)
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
    if let Some(e) = unsolved_unknown(&source, &others) {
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

/// `x' = f` (or `y' = g`) on row `id` with `y' = g` (or `x' = f`) on
/// another row: the system `(x', y') = (f, g)`, its start (x(0), y(0)) when
/// both rows start at t = 0, and the other row's LaTeX.
fn pair_system(rows: &Value, id: u64, latex: &str) -> Option<(String, Option<String>, String)> {
    use graph_expr::ast::{Expr, Relation, Statement};
    let side = |l: &str| -> Option<(char, String)> {
        let Ok(Statement::Relation(Expr::Var(v), Relation::Eq, _)) = graph_expr::parse(l) else {
            return None;
        };
        let which = match v.as_str() {
            "x'" => 'x',
            "y'" => 'y',
            _ => return None,
        };
        let (_, rhs) = l.split_once('=')?;
        Some((which, rhs.to_owned()))
    };
    let (mine, my_rhs) = side(latex)?;
    let list = rows.as_array()?;
    let other = list.iter().find(|r| {
        r["id"].as_u64() != Some(id)
            && row_latex(r)
                .and_then(|l| side(&l))
                .is_some_and(|(w, _)| w != mine)
    })?;
    let other_latex = row_latex(other)?;
    let (_, other_rhs) = side(&other_latex)?;
    let (f, g) = if mine == 'x' {
        (my_rhs, other_rhs)
    } else {
        (other_rhs, my_rhs)
    };
    let me = list.iter().find(|r| r["id"].as_u64() == Some(id));
    // Each row's point is (t₀, its value); both must start at t = 0.
    let start_of = |r: Option<&Value>| -> Option<String> {
        let seeds = seeds_latex(&r?["seeds"])?;
        let Ok(Statement::Expr(Expr::Point(t0, v0))) = graph_expr::parse(&seeds) else {
            return None;
        };
        if *t0 != Expr::Num(0.0) {
            return None;
        }
        let inner = seeds.trim();
        let inner = inner
            .strip_prefix("\\left(")
            .and_then(|s| s.strip_suffix("\\right)"))
            .or_else(|| inner.strip_prefix('(').and_then(|s| s.strip_suffix(')')))?;
        let _ = v0;
        Some(inner.split_once(',')?.1.trim().to_owned())
    };
    let (sx, sy) = if mine == 'x' {
        (start_of(me), start_of(Some(other)))
    } else {
        (start_of(Some(other)), start_of(me))
    };
    let start = sx.zip(sy).map(|(a, b)| format!("\\left({a},{b}\\right)"));
    Some((
        format!("\\left(x',y'\\right)=\\left({f},{g}\\right)"),
        start,
        other_latex,
    ))
}

/// The value of `u` at t = 0 typed as a row of its own (`x(0)=1`), for a
/// system x' = …, y' = …, with the rows it came from.
fn system_start(u: &str, others: &[String]) -> Option<(String, Vec<String>)> {
    let (given, rows) = symbolic::feed::conditions_in_rows(u, "t", others)?;
    let seeds = given.seeds?;
    use graph_expr::ast::{Expr, Statement};
    let Ok(Statement::Expr(Expr::Point(t0, _))) = graph_expr::parse(&seeds) else {
        return None;
    };
    if *t0 != Expr::Num(0.0) || !given.derivs.is_empty() {
        return None;
    }
    let inner = seeds.strip_prefix("\\left(")?.strip_suffix("\\right)")?;
    Some((inner.split_once(',')?.1.to_owned(), rows))
}

/// What a differential equation on another row gives the row being
/// solved.
enum Feed {
    /// Its solution, as a row defining y(x).
    Definition(String, Vec<symbolic::Step>),
    /// The row with its calls y(a), y'(a) worked out numerically, and
    /// whether each value was recognized as an exact number.
    Values(String, Vec<symbolic::Step>, bool),
    /// The row uses the solution, but there is none to use.
    Error(String),
}

/// Working in y and x shown in the letters typed.
fn typed_steps(
    steps: Vec<symbolic::Step>,
    letters: Option<&symbolic::feed::Letters>,
) -> Vec<symbolic::Step> {
    let Some(l) = letters else { return steps };
    let mut r = symbolic::Report {
        steps,
        ..Default::default()
    };
    symbolic::feed::back_to_typed(&mut r, l);
    r.steps
}

/// A definition in y and x shown in the letters typed.
fn typed(latex: &str, letters: Option<&symbolic::feed::Letters>) -> String {
    match letters {
        Some(l) => {
            let mut r = symbolic::Report {
                result: Some(latex.to_owned()),
                ..Default::default()
            };
            symbolic::feed::back_to_typed(&mut r, l);
            r.result.unwrap_or_default()
        }
        None => latex.to_owned(),
    }
}

/// The differential equation `ode` (in y and x) on another row, for
/// `wanted`, which may call its solution: exactly when Solve or Giac can
/// solve it through the row's starting point, otherwise numerically.
fn ode_feed(
    ode: &str,
    rest: &[String],
    initial: &symbolic::Initial,
    wanted: &str,
    giac: bool,
) -> Option<Feed> {
    if let Some((def, steps)) = symbolic::solution_definition(ode, rest, initial, wanted) {
        return Some(Feed::Definition(def, steps));
    }
    if !symbolic::feed::is_ode(ode) || !symbolic::feed::calls_unknown(wanted) {
        return None;
    }
    // Giac's general solution, fitted to the starting point.
    if giac && initial.given() {
        let theirs = with_giac(ode, rest, None, giac);
        if let (None, Some(answer)) = (&theirs.error, theirs.answer.clone()) {
            let checked = theirs
                .steps
                .last()
                .is_some_and(|s| s.note.starts_with("Checked numerically"));
            if answer.contains("c_{") {
                if let Some((fitted, mut steps)) =
                    symbolic::feed::fit_constants(&answer, ode, rest, initial)
                {
                    let mut all = theirs.steps.clone();
                    all.append(&mut steps);
                    let body = fitted.strip_prefix("y=").unwrap_or(&fitted);
                    return Some(Feed::Definition(format!("y\\left(x\\right)={body}"), all));
                }
            } else if checked && answer.starts_with("y=") {
                let body = &answer[2..];
                return Some(Feed::Definition(
                    format!("y\\left(x\\right)={body}"),
                    theirs.steps.clone(),
                ));
            }
        }
    }
    match symbolic::feed::numeric_calls(wanted, ode, rest, initial)? {
        Ok((row, steps, exact)) => Some(Feed::Values(row, steps, exact)),
        Err(e) => Some(Feed::Error(e)),
    }
}

/// When `source` calls u(…) for a letter u that another row primes (u′,
/// u″: the unknown of a differential equation there) and that no row
/// defines, the reason Solve can't use it: u isn't a number or a factor.
fn unsolved_unknown(source: &str, others: &[String]) -> Option<String> {
    let compact = |s: &str| -> String { s.chars().filter(|c| !c.is_whitespace()).collect() };
    let src = compact(source);
    let letter_at = |s: &str, k: usize| -> bool {
        // A lone letter: not part of a command or a longer name.
        let head = &s[..k];
        let run = head.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        !run.ends_with('\\') && !head.ends_with("_{") && !head.ends_with('_')
    };
    for o in others {
        // Only equations (a differential equation's row).
        if !o.contains('=') {
            continue;
        }
        let o = compact(o);
        let mut primed: Vec<char> = Vec::new();
        for (k, c) in o.char_indices() {
            if c.is_ascii_alphabetic() && o[k + 1..].starts_with('\'') && letter_at(&o, k) {
                primed.push(c);
            }
        }
        primed.dedup();
        for u in primed {
            let defined = std::iter::once(&source.to_owned())
                .chain(others.iter())
                .any(|d| {
                    let d = compact(d);
                    d.contains('=')
                        && (d.starts_with(&format!("{u}("))
                            || d.starts_with(&format!("{u}\\left(")))
                });
            if defined {
                continue;
            }
            let calls = src.char_indices().any(|(k, c)| {
                c == u && letter_at(&src, k) && {
                    let after = src[k + 1..].trim_start_matches('\'');
                    after.starts_with('(') || after.starts_with("\\left(")
                }
            });
            if calls {
                return Some(format!(
                    "{u} here is the solution of the differential equation on another row, which Solve couldn't solve exactly, and it can't work this out numerically from that row's starting point"
                ));
            }
        }
    }
    None
}

/// A row's initial point and derivatives, for a differential equation.
fn initial_of(row: Option<&Value>) -> symbolic::Initial {
    symbolic::Initial {
        seeds: row.and_then(|r| seeds_latex(&r["seeds"])),
        derivs: row
            .and_then(|r| r["derivs"].as_array())
            .into_iter()
            .flatten()
            .map(|d| match d.as_f64() {
                Some(v) => graph_expr::format::value_latex(v),
                None => d.as_str().unwrap_or("").to_owned(),
            })
            .collect(),
        axes: row.and_then(|r| ode_axes(&r["axes"])),
        start: row.map_or_else(Default::default, |r| ode_start(&r["start"])),
        at: Vec::new(),
    }
}

/// The initial point as LaTeX: typed as `(0,1)`, or given as numbers
/// `[[0, 1]]` (one point) by scripts.
fn seeds_latex(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.to_owned());
    }
    let point = v.as_array()?.first()?.as_array()?;
    let [x, y] = point.as_slice() else {
        return None;
    };
    let f = |c: &Value| c.as_f64().map(graph_expr::format::value_latex);
    Some(format!("\\left({},{}\\right)", f(x)?, f(y)?))
}

/// A row as LaTeX: a matrix row's grid becomes `A = [matrix]`, so Solve
/// can work with it.
fn row_latex(r: &Value) -> Option<String> {
    let latex = r["latex"].as_str()?;
    let Some(grid) = r["matrix"].as_array() else {
        if let Some(Ok((row, _))) = symbolic::feed::operator_series(latex, &[]) {
            return Some(row);
        }
        return Some(latex.to_owned());
    };
    let rows: Vec<String> = grid
        .iter()
        .map(|cells| {
            cells
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .map(|c| match c.as_str().unwrap_or("").trim() {
                    "" => "0".to_owned(),
                    t => t.to_owned(),
                })
                .collect::<Vec<_>>()
                .join("&")
        })
        .collect();
    Some(format!(
        "{latex}=\\begin{{bmatrix}}{}\\end{{bmatrix}}",
        rows.join("\\\\")
    ))
}

/// As `solve`, in degree mode when `degrees` is set. Solve's own algebra
/// works in radians, so a problem with trig in it goes to Giac, which
/// works in degrees, and its answer is checked in degrees.
fn solve_in(
    latex: &str,
    others: &[String],
    op: Option<&str>,
    initial: &symbolic::Initial,
    giac: bool,
    degrees: bool,
) -> symbolic::Report {
    let angles = cas::uses_angles(latex) || others.iter().any(|o| cas::uses_angles(o));
    if !degrees || !angles {
        return polished(solve(latex, others, op, initial, giac), others);
    }
    // sin x = 1/2 in degrees: solved in radians, where Solve's own algebra
    // gives every solution (with k), then turned into degrees.
    if op.is_none()
        && others.iter().all(|o| !cas::uses_angles(o))
        && cas::radians_then_degrees(latex)
    {
        let mut report = polished(solve(latex, others, op, initial, false), others);
        let numeric = report.steps.iter().any(|s| s.note.contains("numerically"));
        if report.error.is_none() && !numeric && symbolic::answers_to_degrees(&mut report) {
            // A list of radian values in degree mode would only confuse.
            report
                .steps
                .retain(|s| !s.note.starts_with("The solutions from"));
            if let Some(first) = report.steps.first_mut() {
                first.note = format!(
                    "{} (worked in radians, then turned into degrees)",
                    first.note
                );
            }
            return report;
        }
    }
    if !giac {
        return symbolic::Report {
            error: Some(
                "Solving trig in degree mode needs Giac, which isn't part of this build".into(),
            ),
            ..Default::default()
        };
    }
    let op = op.filter(|o| o.starts_with("giac:"));
    let mut report = cas::in_degrees(true, || with_giac(latex, others, op, giac));
    if let Some(first) = report.steps.first_mut() {
        first.note = format!("{} (angles in degrees)", first.note);
    }
    report
}

/// The answer in its simplest exact form, whichever way it was found.
fn polished(mut report: symbolic::Report, others: &[String]) -> symbolic::Report {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut copy = report.clone();
        symbolic::polish(&mut copy, others);
        copy
    }));
    if let Ok(r) = r {
        report = r;
    }
    report
}

/// Rust's own algebra first, then Giac (when `giac` is there) for what it
/// can't do or when one of Giac's choices is picked.
fn solve(
    latex: &str,
    others: &[String],
    op: Option<&str>,
    initial: &symbolic::Initial,
    giac: bool,
) -> symbolic::Report {
    if let Some(op) = op.filter(|o| o.starts_with("giac:")) {
        // The Laplace transform of f(t) = … or y = … is of its right side.
        let body;
        let latex = match (op, definition_body(latex)) {
            ("giac:laplace" | "giac:ilaplace", Some(b)) => {
                body = b;
                body.as_str()
            }
            _ => latex,
        };
        return with_giac(latex, others, Some(op), giac);
    }
    let ours = {
        let (latex, others, op, initial) = (
            latex.to_owned(),
            others.to_vec(),
            op.map(str::to_owned),
            initial.clone(),
        );
        // A bug in the algebra must not take the window down with it.
        std::panic::catch_unwind(move || {
            symbolic::run_row(&latex, &others, op.as_deref(), &initial)
        })
        .unwrap_or_else(|_| symbolic::Report {
            error: Some("Something went wrong while solving this".into()),
            ..Default::default()
        })
    };
    if !giac {
        return ours;
    }
    // Complex Solve's answers are its own: Giac takes letters as real.
    if symbolic::cplx::is_complex_op(&ours.op) || symbolic::vecalc::is_vector_op(&ours.op) {
        return ours;
    }
    if ours.error.is_some() && op.is_none() && !giac_hopeless(ours.error.as_deref(), latex) {
        let theirs = worked(with_giac(latex, others, None, giac), latex, others, giac);
        // Solve found the area never settles: the calculator's own number
        // for it would only look like an answer.
        let unsettled = ours
            .error
            .as_deref()
            .is_some_and(|e| e.contains("doesn't settle"));
        let guessed = theirs
            .steps
            .iter()
            .any(|s| s.note.starts_with("There's no closed form"));
        if unsettled && guessed {
            return ours;
        }
        if theirs.error.is_none() {
            return merge_choices(theirs, &ours.choices);
        }
        return ours;
    }
    let mut ours = ours;
    // Solve's own answer is only numeric: Giac may know an exact one.
    if ours.error.is_none() && op.is_none() && only_numeric(&ours) {
        let theirs = worked(with_giac(latex, others, None, giac), latex, others, giac);
        if theirs.error.is_none() && exact(&theirs) {
            return merge_choices(theirs, &ours.choices);
        }
    }
    if ours.error.is_none() && ours.op == "simplify" {
        ours = tidier(ours, latex, others);
    }
    // Giac's other ways of working on the row, after Solve's own.
    let ours = match cas::plan(latex, others, None) {
        Ok(plan) => merge_choices(ours, &plan.choices),
        Err(_) => ours,
    };
    // f(t) = … and y = …: the Laplace transforms of the right side.
    match definition_body(latex).and_then(|b| cas::plan(&b, others, None).ok()) {
        Some(plan) => {
            let laplace: Vec<symbolic::Choice> = plan
                .choices
                .into_iter()
                .filter(|c| c.op.contains("laplace"))
                .collect();
            merge_choices(ours, &laplace)
        }
        None => ours,
    }
}

/// The right side of `f(t) = …` or `y = …`, when the left is just that.
fn definition_body(latex: &str) -> Option<String> {
    use graph_expr::ast::{Expr, Relation, Statement};
    let defines = match graph_expr::parse(latex).ok()? {
        Statement::Relation(Expr::Apply(_, params), Relation::Eq, _) => {
            params.len() == 1 && matches!(params[0], Expr::Var(_))
        }
        Statement::Relation(Expr::Var(y), Relation::Eq, body) => {
            let mut uses_y = false;
            body.visit_names(&mut |n, _| uses_y |= n == "y");
            y == "y" && !uses_y
        }
        _ => false,
    };
    if !defines {
        return None;
    }
    let mut depth = 0i32;
    for (k, c) in latex.char_indices() {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            '=' if depth == 0 => return Some(latex[k + 1..].to_owned()),
            _ => {}
        }
    }
    None
}

/// What a transform symbol typed before `\left\{…\right\}` asks for.
enum Transform {
    /// Solve the inside with this op.
    Op(String, String),
    /// Solve this integral instead, after a step saying what it is.
    Integral {
        latex: String,
        note: String,
        shown: String,
    },
    /// Not something Solve can do.
    No(String),
}

/// `\mathcal{F}\left\{…\right\}` and the like, typed or put in from the
/// reference panel: 𝓕, 𝓕⁻¹, 𝓕_c, 𝓕_s, 𝓛, 𝓛⁻¹, 𝒵, 𝒵⁻¹, ℋ (Hilbert),
/// ℳ (Mellin) and ℋ_ν (Hankel).
fn transform_request(latex: &str) -> Option<Transform> {
    let rest = latex.trim().strip_prefix("\\mathcal{")?;
    let (letter, rest) = (rest.get(..1)?, rest.get(1..)?.strip_prefix('}')?);
    let (kind, rest) = if let Some(r) = rest.strip_prefix("^{-1}") {
        ("inverse".to_owned(), r)
    } else if let Some(r) = rest.strip_prefix("_{") {
        let end = r.find('}')?;
        (r[..end].to_owned(), &r[end + 1..])
    } else if let Some(r) = rest.strip_prefix('_') {
        (r.get(..1)?.to_owned(), r.get(1..)?)
    } else {
        (String::new(), rest)
    };
    let inner = rest
        .trim()
        .strip_prefix("\\left\\{")?
        .strip_suffix("\\right\\}")?
        .to_owned();
    let letter_of = |default: &str| -> String {
        symbolic::fourier::main_letter(&inner).unwrap_or_else(|| default.to_owned())
    };
    let op = |o: &str| Some(Transform::Op(inner.clone(), o.to_owned()));
    match (letter, kind.as_str()) {
        ("F", "") => op("fourier:"),
        ("F", "inverse") => op("ifourier:"),
        ("F", "c") => op("fcos:"),
        ("F", "s") => op("fsin:"),
        ("L", "") => op("giac:laplace"),
        ("L", "inverse") => op("giac:ilaplace"),
        ("Z", "") => op("giac:ztrans"),
        ("Z", "inverse") => op("giac:iztrans"),
        ("H", "") => op("hilbert:"),
        ("M", "") => Some(mellin_integral(&inner, &letter_of("x"))),
        ("M", "inverse") => Some(Transform::No(
            "Solve can't take inverse Mellin transforms yet; the reference panel has the table"
                .into(),
        )),
        ("H", "inverse") => None,
        ("H", nu) => Some(hankel_integral(&inner, &letter_of("r"), nu)),
        _ => None,
    }
}

/// ℳ{f}(s) = ∫₀^∞ x^{s−1} f(x) dx.
fn mellin_integral(inner: &str, x: &str) -> Transform {
    let xl = graph_expr::symbolic::latex::name(x);
    let integral = format!("\\int_{{0}}^{{\\infty}}{xl}^{{s-1}}\\left({inner}\\right)d{xl}");
    Transform::Integral {
        latex: integral.clone(),
        note: "The Mellin transform is this integral".into(),
        shown: format!("\\mathcal{{M}}\\left\\{{{inner}\\right\\}}\\left(s\\right)={integral}"),
    }
}

/// ℋ_ν{f}(k) = ∫₀^∞ f(r) J_ν(kr) r dr.
fn hankel_integral(inner: &str, r: &str, nu: &str) -> Transform {
    let rl = graph_expr::symbolic::latex::name(r);
    let integral = format!(
        "\\int_{{0}}^{{\\infty}}\\left({inner}\\right)J_{{{nu}}}\\left(k{rl}\\right){rl}d{rl}"
    );
    Transform::Integral {
        latex: integral.clone(),
        note: format!("The Hankel transform of order ${nu}$ is this integral"),
        shown: format!(
            "\\mathcal{{H}}_{{{nu}}}\\left\\{{{inner}\\right\\}}\\left(k\\right)={integral}"
        ),
    }
}

/// Giac's value for an integral, replaced by working: Giac's antiderivative,
/// checked by differentiating, then the bounds put in and the answer
/// simplified by Solve itself. Kept as it was when that can't be done or
/// doesn't give the same number.
fn worked(
    theirs: symbolic::Report,
    latex: &str,
    others: &[String],
    giac: bool,
) -> symbolic::Report {
    let giac_step = |r: &symbolic::Report| {
        r.steps
            .iter()
            .any(|s| s.note == "Giac evaluates the integral" || s.note == "Giac integrates it")
    };
    if theirs.error.is_some() || !giac_step(&theirs) {
        return theirs;
    }
    let attempt = std::panic::catch_unwind(|| -> Option<symbolic::Report> {
        let indefinite = symbolic::worked::indefinite_of(latex, others)?;
        let f = with_giac(&indefinite, others, None, giac);
        let f = f.answer.filter(|_| f.error.is_none())?;
        let mut ours = symbolic::worked::integral_from(latex, others, &f)?;
        // The same number as Giac's (an antiderivative that jumps inside
        // the interval would give another).
        let value = |r: &symbolic::Report| -> Option<f64> {
            let exact = r
                .result
                .as_deref()?
                .split("\\approx")
                .next()?
                .trim()
                .to_owned();
            if exact.ends_with("+C") {
                return Some(0.0);
            }
            cas::number_of_public(&exact, others)
        };
        let (a, b) = (value(&ours)?, value(&theirs)?);
        if !((a - b).abs() <= 1e-7 * a.abs().max(1.0)) {
            return None;
        }
        ours.op = theirs.op.clone();
        ours.choices = theirs.choices.clone();
        // Giac's closing check stays last.
        if let Some(last) = theirs
            .steps
            .last()
            .filter(|s| s.note.starts_with("Checked numerically"))
        {
            ours.steps.push(last.clone());
        }
        Some(ours)
    });
    attempt.ok().flatten().unwrap_or(theirs)
}

/// Whether a step (not the final check) says the answer was found
/// numerically.
fn only_numeric(r: &symbolic::Report) -> bool {
    let n = r.steps.len().saturating_sub(1);
    r.steps.iter().enumerate().any(|(k, s)| {
        s.note.contains("numerically") && !(k == n && s.note.contains("hecked numerically"))
    })
}

/// A Giac answer that is exact and passed its check.
fn exact(r: &symbolic::Report) -> bool {
    r.result.is_some()
        && !only_numeric(r)
        && r.steps
            .last()
            .is_some_and(|s| s.note.starts_with("Checked numerically"))
}

/// How long Giac may look for a tidier form of an answer Solve has.
const POLISH_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Simplify's answer, replaced by a tidier equivalent from Giac when there
/// is one, as one more step.
fn tidier(mut ours: symbolic::Report, latex: &str, others: &[String]) -> symbolic::Report {
    let Some(current) = ours.result.clone() else {
        return ours;
    };
    // `y = …` and `f(x) = …` are simplified on the right.
    let body = match crate_parse_is_relation(latex) {
        true => latex.split_once('=').map_or(latex, |(_, r)| r),
        false => latex,
    };
    let Ok(plan) = cas::plan(body, others, Some("giac:nicest")) else {
        return ours;
    };
    // Only polish: Solve has its answer, so a few seconds at most. Giac
    // works the problem out again from the start, and on one like
    // f^{(2026)}(π/6) it took the full 30 s for nothing.
    let answer = crate::giac::run_within(&plan, POLISH_LIMIT);
    let Ok(theirs) = std::panic::catch_unwind(|| cas::finish(&plan, answer)) else {
        return ours;
    };
    let (Some(form), None) = (theirs.result, theirs.error) else {
        return ours;
    };
    // Compare the exact forms: the result may end in ≈ and a decimal.
    let exact = current.split("\\approx").next().unwrap_or(&current).trim();
    let squash = |t: &str| t.replace([' ', '{', '}'], "");
    if squash(&form) != squash(exact) && form.len() + 2 < exact.len() {
        ours.steps.push(symbolic::Step {
            note: "Giac finds a tidier form, checked numerically".into(),
            latex: format!("={form}"),
        });
        ours.result = Some(form.clone());
        if ours.answer.is_some() {
            ours.answer = Some(match latex.split_once('=') {
                Some((lhs, _)) if crate_parse_is_relation(latex) => format!("{lhs}={form}"),
                _ => form,
            });
        }
    }
    ours
}

/// Solve's reasons for giving up that Giac can't get past either, so
/// asking it only waits out its 30 s: thousands of derivatives (Giac writes
/// each one out, as Solve won't), and a row that is a matrix.
fn giac_hopeless(error: Option<&str>, latex: &str) -> bool {
    error.is_some_and(|e| {
        e.contains("can only take this many derivatives")
            || (e.contains("not on lists, points") && latex.contains("\\begin{matrix}"))
            || many_derivatives(latex)
    })
}

/// Whether `latex` asks for a derivative of order 100 or more, as f^{(2026)}.
fn many_derivatives(latex: &str) -> bool {
    latex.match_indices("^{(").any(|(at, _)| {
        let digits: String = latex[at + 3..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse::<u64>().is_ok_and(|n| n >= 100)
    })
}

fn crate_parse_is_relation(latex: &str) -> bool {
    matches!(
        graph_expr::parse(latex),
        Ok(graph_expr::ast::Statement::Relation(..))
    )
}

fn with_giac(latex: &str, others: &[String], op: Option<&str>, giac: bool) -> symbolic::Report {
    if !giac {
        return symbolic::Report {
            error: Some("Giac isn't part of this build".into()),
            ..Default::default()
        };
    }
    let plan = match cas::plan(latex, others, op) {
        Ok(plan) => plan,
        Err(e) => {
            return symbolic::Report {
                error: Some(e),
                ..Default::default()
            }
        }
    };
    // Two equations in two unknowns that can be solved by hand.
    if let Some(eqs) = plan.system_equations() {
        let ours = symbolic::run(&eqs, others, None);
        if ours.error.is_none()
            && ours.op == "solve"
            && ours
                .steps
                .first()
                .is_some_and(|s| s.note == "Solve the equations together")
        {
            return ours;
        }
    }
    let answer = crate::giac::run(&plan);
    let mut report = std::panic::catch_unwind(|| cas::finish(&plan, answer)).unwrap_or_else(|_| {
        symbolic::Report {
            error: Some("Something went wrong while reading Giac's answer".into()),
            ..Default::default()
        }
    });
    // Giac's own unevaluated internals (function_diff(f)(1), …) are not
    // an answer.
    let junk = |s: &Option<String>| {
        s.as_deref().is_some_and(|r| {
            r.contains("function\\_diff")
                || r.contains("function_diff")
                || r.contains("\\operatorname{undef}")
        })
    };
    if report.error.is_none() && (junk(&report.result) || junk(&report.answer)) {
        report = symbolic::Report {
            error: Some(
                "Solve couldn't work this out: Giac left it undefined or unevaluated (a 0/0 point, or a function defined from a list or a sum Solve can't expand)"
                    .into(),
            ),
            ..Default::default()
        };
    }
    report
}

fn merge_choices(mut report: symbolic::Report, more: &[symbolic::Choice]) -> symbolic::Report {
    for c in more {
        if !report
            .choices
            .iter()
            .any(|d| d.op == c.op || d.label == c.label)
        {
            report.choices.push(c.clone());
        }
    }
    report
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
mod tests {
    use super::*;

    /// Derivatives in the thousands skip Giac, which would only wait out
    /// its time limit writing each one out.
    #[test]
    fn many_derivatives_skip_giac() {
        assert!(many_derivatives("\\frac{f^{(2026)}(1)}{f^{(2027)}(1)}"));
        assert!(!many_derivatives("f^{(12)}(1)"));
        assert!(!many_derivatives("x^{(2)}"));
        assert!(giac_hopeless(
            Some("f isn't defined as a function"),
            "f^{(500)}(0)"
        ));
        assert!(!giac_hopeless(
            Some("f isn't defined as a function"),
            "f'(0)"
        ));
    }

    /// 𝓕{…}, ℋ{…} and the rest typed as symbols: Solve works out the inside.
    #[test]
    fn transform_symbols() {
        let ask = |latex: &str| {
            let rows = json!([{ "id": 1, "latex": latex }]);
            reply(&rows, 1, latex, None)
        };
        let r = ask("\\mathcal{F}\\left\\{e^{-\\left|x\\right|}\\right\\}");
        assert!(
            r["result"]
                .as_str()
                .unwrap()
                .ends_with("\\frac{2}{\\omega ^{2}+1}"),
            "{r}"
        );
        let r = ask("\\mathcal{F}^{-1}\\left\\{\\frac{1}{1+i\\omega}\\right\\}");
        assert!(
            r["result"].as_str().unwrap().contains("u\\left(x\\right)"),
            "{r}"
        );
        let r = ask("\\mathcal{F}_c\\left\\{e^{-2x}\\right\\}");
        assert!(r["result"].as_str().unwrap().starts_with("F_c"), "{r}");
        let r = ask("\\mathcal{H}\\left\\{\\frac{1}{x^{2}+1}\\right\\}");
        assert!(
            r["result"]
                .as_str()
                .unwrap()
                .ends_with("\\frac{x}{x^{2}+1}"),
            "{r}"
        );
        // The Mellin transform is its integral, after a step saying so.
        let r = ask("\\mathcal{M}\\left\\{e^{-x}\\right\\}");
        assert_eq!(
            r["steps"][0]["note"], "The Mellin transform is this integral",
            "{r}"
        );
        assert!(matches!(
            transform_request("\\mathcal{H}_{0}\\left\\{e^{-r}\\right\\}"),
            Some(Transform::Integral { .. })
        ));
        assert!(matches!(
            transform_request("\\mathcal{L}\\left\\{t\\right\\}"),
            Some(Transform::Op(_, ref o)) if o == "giac:laplace"
        ));
    }

    #[test]
    fn letter_functions_stay_unknowns_in_odes() {
        // S, H and C are also the Fresnel integrals and the step, but an
        // equation in S(t) is still an equation for S.
        let ask = |latex: &str| {
            let rows = json!([{ "id": 1, "latex": latex }]);
            reply(&rows, 1, latex, None)["result"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        assert_eq!(
            ask("S'\\left(t\\right)=-S\\left(t\\right)"),
            "S\\left(t\\right)=\\frac{C}{e^{t}}"
        );
        assert_eq!(
            ask("H'\\left(t\\right)=2H\\left(t\\right)"),
            "H\\left(t\\right)=Ce^{2t}"
        );
        assert_eq!(
            ask("u''\\left(t\\right)+u\\left(t\\right)=0"),
            "u\\left(t\\right)=C_{1}\\cos\\left(t\\right)+C_{2}\\sin\\left(t\\right)"
        );
    }

    #[test]
    fn checks_documents_steps() {
        let r = check_reply(&json!({
            "seq": 7,
            "groups": [["x^2=3x", "x=3"], ["\\left(x+1\\right)^2", "=x^2+2x+1"]],
            "context": []
        }));
        assert_eq!(r["seq"], 7);
        assert_eq!(r["groups"][0][0]["status"], "unknown");
        assert_eq!(r["groups"][0][1]["status"], "bad");
        assert!(r["groups"][0][1]["reason"]
            .as_str()
            .unwrap()
            .starts_with("Lost the solution x = 0."));
        // The first wrong line can show the step it should have been.
        assert_eq!(r["groups"][0][1]["first"], true);
        assert_eq!(r["groups"][0][1]["source"], "x^2=3x");
        assert_eq!(r["groups"][0][1]["equation"], true);
        assert_eq!(r["groups"][1][1]["status"], "ok");
    }

    /// A document has no start-point box: Solve takes y(0) = 1 and
    /// y'(0) = 2 from live lines of their own.
    #[test]
    fn documents_give_conditions_on_lines() {
        let solve = |latex: &str, lines: &[&str]| -> String {
            let rows = doc_rows(&json!(lines));
            let r = reply(&rows, 0, latex, None);
            assert_eq!(r["error"], Value::Null, "{r:#}");
            r["result"].as_str().unwrap().to_owned()
        };
        assert_eq!(
            solve("y''+y=0", &["y\\left(0\\right)=1", "y'\\left(0\\right)=2"]),
            "y=\\cos\\left(x\\right)+2\\sin\\left(x\\right)"
        );
        assert_eq!(solve("\\frac{dy}{dx}=2y", &["y(0)=3"]), "y=3e^{2x}");
        assert_eq!(
            solve("x''=-9x", &["x(0)=1, x'(0)=0"]),
            "x=\\cos\\left(3t\\right)"
        );
        assert_eq!(
            solve("y''+y=0", &["y(0)=0", "y(\\frac{\\pi}{2})=2"]),
            "y=2\\sin\\left(x\\right)"
        );
        // f(L) = 0 with L a letter, and the eigenvalue problem it makes.
        assert_eq!(
            solve("X''(x)+\\lambda X(x)=0", &["X(0)=0", "X(L)=0"]),
            "X\\left(x\\right)=C_{2}\\sin\\left(\\frac{\\pi nx}{L}\\right)"
        );
        assert_eq!(
            solve("f''(x)+f(x)=0", &["f(0)=0", "f(\\pi)=0"]),
            "f\\left(x\\right)=C_{2}\\sin\\left(x\\right)"
        );
        // The solution through the conditions, used on another line.
        assert!(solve("y(1)", &["y'=2y", "y(0)=3"]).starts_with("3e^{2}"));
        // A system's starting values.
        assert_eq!(
            solve("x'=y", &["y'=-x", "x(0)=1", "y(0)=0"]),
            "\\left(x,y\\right)=\\left(\\cos\\left(t\\right),-\\sin\\left(t\\right)\\right)"
        );
    }

    #[test]
    fn replies_with_steps() {
        let rows = json!([{"id": 1, "latex": "f(x)=x^2-1"}, {"id": 2, "latex": "f(x)=3"}]);
        let r = reply(&rows, 2, "f(x)=3", None);
        assert_eq!(r["result"], "x=-2\\quad\\text{or}\\quad x=2");
        assert!(r["steps"].as_array().unwrap().len() > 1);
        assert_eq!(r["error"], Value::Null);
    }

    /// New kinds of problem: systems, inequalities, recurrences, matrices,
    /// Fourier transforms and assumptions. Needs the Giac worker.
    #[test]
    fn giac_problem_types() {
        if !crate::giac::available() {
            eprintln!("GRAPHCALC_GIAC isn't set; skipping");
            return;
        }
        let none = symbolic::Initial::default();
        let a = "A=\\begin{bmatrix}2&1\\\\1&2\\end{bmatrix}";
        let fact = "f\\left(n\\right)=\\left\\{n=0:1,2f\\left(n-1\\right)+1\\right\\}";
        let cases: &[(&str, &[&str], Option<&str>, &str)] = &[
            // Systems, in one row and with another row.
            ("x+y=3,x-y=1", &[], None, "x=2,\\ y=1"),
            ("x^{2}+y^{2}=25", &["y=x+1"], Some("giac:system"), "y=4"),
            // Inequalities Solve's own algebra can't do.
            ("-1<2x+1<5", &[], None, "-1<x<2"),
            (
                "\\sin\\left(x\\right)>2",
                &[],
                Some("giac:solve"),
                "No solutions",
            ),
            // Recurrences: a recursive function, and a subscript one.
            (fact, &[], None, "2^{n"),
            ("a_{n+1}=3a_{n}", &["a_{0}=2"], None, "3^{n}"),
            // Matrices.
            ("A", &[a], Some("giac:eigenvals"), "\\lambda="),
            ("A", &[a], Some("giac:eigenvects"), "P="),
            ("A", &[a], Some("giac:inv"), "\\frac{2}{3}"),
            ("A", &[a], Some("giac:det"), "3"),
            ("A", &[a], Some("giac:charpoly"), "\\lambda"),
            // Fourier.
            (
                "e^{-\\left|x\\right|}",
                &[],
                Some("giac:fourier"),
                "\\omega",
            ),
            // Exact where Solve's own answer was only numeric.
            ("e^{x}+x=5", &[], None, "W\\left(e^{5}\\right)"),
            // The tidiest form, from several of Giac's.
            ("\\frac{1}{x}+\\frac{1}{x+1}", &[], None, "\\frac{2x+1}"),
            (
                "\\frac{\\sin\\left(2x\\right)}{2\\cos\\left(x\\right)}",
                &[],
                None,
                "\\sin\\left(x\\right)",
            ),
            // Assumptions as a restriction.
            ("\\sqrt{x^{2}}\\left\\{x>0\\right\\}", &[], None, "x"),
            ("x^{2}=4\\left\\{x>0\\right\\}", &[], None, "x=2"),
        ];
        for (latex, others, op, want) in cases {
            let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
            let r = solve(latex, &others, *op, &none, true);
            let result = r.result.clone().unwrap_or_default();
            eprintln!(
                "{latex} -> {result:?} / {:?}",
                r.steps.last().map(|s| &s.note)
            );
            for st in &r.steps {
                eprintln!("    {} | {}", st.note, st.latex);
            }
            assert!(r.error.is_none(), "{latex}: {r:?}");
            assert!(result.contains(want), "{latex}: {result}");
            let last = &r.steps.last().unwrap().note;
            assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
        }
    }

    /// Runs with the real Giac worker when `GRAPHCALC_GIAC` names it (the
    /// Windows CI build does); skipped otherwise.
    #[test]
    fn giac_answers_are_checked() {
        if !crate::giac::available() {
            eprintln!("GRAPHCALC_GIAC isn't set; skipping");
            return;
        }
        let none = symbolic::Initial::default();
        let cases: &[(&str, &[&str], Option<&str>, &str)] = &[
            (
                "\\int_{ }^{ }e^{-x^{2}}dx",
                &[],
                Some("giac:integrate"),
                "erf",
            ),
            (
                "\\int_{0}^{\\infty}e^{-x^{2}}dx",
                &[],
                Some("giac:integrate"),
                "\\sqrt{\\pi}",
            ),
            ("\\lim_{x\\to0}\\frac{\\sin x}{x}", &[], None, "1"),
            (
                "\\sum_{n=1}^{\\infty}\\frac{1}{n^{2}}",
                &[],
                Some("giac:simplify"),
                "\\pi",
            ),
            ("x^{4}-1", &[], Some("giac:factor"), "x^{2}+1"),
            ("t^{2}", &[], Some("giac:laplace"), "s"),
            ("\\frac{1}{s^{2}+1}", &[], Some("giac:ilaplace"), "\\sin"),
            // Laplace from any variable and from f(t) = …; Z-transforms.
            ("x^{2}", &[], Some("giac:laplace"), "\\frac{2}{s^{3}}"),
            (
                "f\\left(t\\right)=e^{2t}",
                &[],
                Some("giac:laplace"),
                "\\frac{1}{s-2}",
            ),
            ("2^{n}", &[], Some("giac:ztrans"), "\\frac{z}{z-2}"),
            ("\\frac{z}{z-3}", &[], Some("giac:iztrans"), "3^{n}"),
            (
                "y''+y=\\sin\\left(x\\right)",
                &[],
                Some("giac:desolve"),
                "c_{0}",
            ),
            (
                "\\int_{0}^{a}f\\left(x\\right)dx",
                &["a=2", "f\\left(t\\right)=t^{2}"],
                Some("giac:integrate"),
                "8",
            ),
        ];
        for (latex, others, op, want) in cases {
            let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
            let r = solve(latex, &others, *op, &none, true);
            let result = r.result.clone().unwrap_or_default();
            eprintln!(
                "{latex} -> {result:?} {:?}",
                r.steps.last().map(|s| &s.note)
            );
            assert!(r.error.is_none(), "{latex}: {r:?}");
            assert!(result.contains(want), "{latex}: {result}");
            let last = &r.steps.last().unwrap().note;
            assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
        }
        // Degree mode: trig in degrees, checked in degrees.
        let deg: &[(&str, Option<&str>, &str)] = &[
            ("\\sin\\left(x\\right)=\\frac{1}{2}", None, "30"),
            ("\\frac{d}{dx}\\sin\\left(x\\right)", None, "180"),
            ("\\cos\\left(60\\right)", None, "\\frac{1}{2}"),
            ("\\arctan\\left(1\\right)", None, "45"),
        ];
        for (latex, op, want) in deg {
            let r = solve_in(latex, &[], *op, &none, true, true);
            let result = r.result.clone().unwrap_or_default();
            eprintln!("deg {latex} -> {result:?}");
            assert!(r.error.is_none(), "{latex}: {r:?}");
            assert!(result.contains(want), "{latex}: {result}");
            let last = &r.steps.last().unwrap().note;
            assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
        }
        // Infinite bounds and partial derivatives.
        let inf: &[(&str, &[&str], &str)] = &[
            (
                "\\prod_{n=2}^{\\infty}\\left(1-\\frac{1}{n^{2}}\\right)",
                &[],
                "\\frac{1}{2}",
            ),
            (
                "\\prod_{n=1}^{\\infty}\\frac{4n^{2}}{4n^{2}-1}",
                &[],
                "\\pi",
            ),
            ("\\sum_{n=0}^{\\infty}\\frac{1}{n!}", &[], "e"),
            (
                "\\sum_{n=1}^{\\infty}\\frac{1}{n}",
                &[],
                "\\text{diverges to }\\infty",
            ),
            (
                "\\sum_{n=0}^{\\infty}\\left(-1\\right)^{n}",
                &[],
                "\\text{diverges}",
            ),
            ("\\sum_{n=-\\infty}^{\\infty}e^{-n^{2}}", &[], "1.7726372"),
            (
                "\\prod_{n=1}^{\\infty}\\left(1+\\frac{1}{n}\\right)",
                &[],
                "\\text{diverges to }\\infty",
            ),
            (
                "\\int_{0}^{\\infty}\\frac{\\sin x}{x}dx",
                &[],
                "\\frac{\\pi }{2}",
            ),
            ("\\int_{0}^{\\infty}\\sin xdx", &[], "\\text{diverges}"),
            ("\\int_{-1}^{1}\\frac{1}{x}dx", &[], "\\text{diverges}"),
            ("\\lim_{x\\to\\infty}\\sin x", &[], "\\text{does not exist}"),
            (
                "\\frac{\\partial}{\\partial y}f\\left(x,y\\right)",
                &["f\\left(x,y\\right)=x^{2}y^{3}"],
                "3x^{2}y^{2}",
            ),
        ];
        for (latex, others, want) in inf {
            let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
            let r = solve(latex, &others, None, &none, true);
            let result = r.result.clone().unwrap_or_default();
            eprintln!("{latex} -> {result:?}");
            assert!(r.error.is_none(), "{latex}: {r:?}");
            assert!(result.contains(want), "{latex}: {result}");
            let last = &r.steps.last().unwrap().note;
            assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
        }
        // No trig: Solve's own algebra, as in radians.
        let r = solve_in("x^{2}=4", &[], None, &none, true, true);
        assert_eq!(r.result.as_deref(), Some("x=-2\\quad\\text{or}\\quad x=2"));
        // Something Rust can't do falls through to Giac by itself.
        let r = solve("\\lim_{x\\to0^{+}}x\\ln x", &[], None, &none, true);
        assert!(r.error.is_none(), "{r:?}");
        // Stopping a problem leaves Giac ready for the next.
        let started = std::thread::spawn(|| {
            let none = symbolic::Initial::default();
            solve(
                "\\sum_{n=1}^{100000000}\\frac{1}{n}",
                &[],
                Some("giac:simplify"),
                &none,
                true,
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(500));
        crate::giac::cancel();
        let _ = started.join();
        let r = solve("x^{2}-1", &[], Some("giac:factor"), &none, true);
        assert!(r.error.is_none(), "{r:?}");
    }
    /// Solves the last row of `rows` (with seeds on any row as (row, seeds)).
    fn solve_rows(rows: &[&str], seeds: &[(usize, &str)]) -> Value {
        symbolic::set_test_budget(30_000);
        let list: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let mut r = json!({"id": k + 1, "latex": l});
                if let Some((_, s)) = seeds.iter().find(|(i, _)| *i == k + 1) {
                    r["seeds"] = json!(s);
                }
                r
            })
            .collect();
        let id = rows.len() as u64;
        reply(&Value::Array(list), id, rows[rows.len() - 1], None)
    }

    fn notes(v: &Value) -> Vec<String> {
        v["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| s["note"].as_str().unwrap_or("").to_owned())
            .collect()
    }

    #[test]
    fn giac_answers_are_simplified_with_steps() {
        if !crate::giac::available() {
            eprintln!("GRAPHCALC_GIAC isn't set; skipping");
            return;
        }
        // (rows, simplified answer, before the ≈)
        let cases: &[(&[&str], &str)] = &[
            // Giac gives √(2/(2π²))(π/2+π/2)²π/8.
            (
                &["\\int_{-\\frac{\\pi}{2}}^{\\frac{\\pi}{2}}\\sqrt{\\frac{1}{4}-\\frac{u^{2}}{\\pi^{2}}}du"],
                "\\frac{\\pi ^{2}}{8}",
            ),
        ];
        for (rows, want) in cases {
            let r = solve_rows(rows, &[]);
            let result = r["result"].as_str().unwrap_or_default();
            assert!(result.starts_with(want), "{rows:?}: {r:#}");
            let n = notes(&r);
            assert!(
                n.iter().any(|s| s.starts_with("Checked numerically")),
                "{n:?}"
            );
        }
        // An antiderivative from Giac loses its x − −√3/2.
        let r = solve_rows(&["\\int\\frac{x^{6}}{(1-x^{2}+x^{4})^{2}}dx"], &[]);
        let result = r["result"].as_str().unwrap_or_default();
        assert!(!result.contains("--"), "{r:#}");
        // Worked from Giac's antiderivative, checked by differentiating.
        assert!(
            notes(&r)
                .iter()
                .any(|s| s.starts_with("Check it: differentiate")),
            "{r:#}"
        );
    }

    #[test]
    fn differential_equation_rows_feed_other_rows() {
        if !crate::giac::available() {
            eprintln!("GRAPHCALC_GIAC isn't set; skipping");
            return;
        }
        let r = solve_rows(&["y'+y-1=x", "y(2)"], &[(1, "(0,1)")]);
        assert!(
            r["result"]
                .as_str()
                .unwrap_or_default()
                .starts_with("\\frac{1}{e^{2}}+2"),
            "{r:#}"
        );
        let r = solve_rows(
            &["y'=\\frac{1+y}{1+x^2}", "\\lim_{x\\to\\infty}y(x)"],
            &[(1, "(0,0)")],
        );
        // Exact first, then ≈ and a decimal.
        assert!(
            r["result"]
                .as_str()
                .unwrap_or_default()
                .replace(' ', "")
                .starts_with("e^{\\frac{\\pi}{2}}-1\\approx"),
            "{r:#}"
        );
        let r = solve_rows(&["y''+4y'+5y=0", "y(\\pi)"], &[(1, "(0,1)")]);
        let n = notes(&r);
        assert!(n[0].contains("on its row first"), "{n:?}");
        // Giac's "Unable to solve" is a failure, not an answer.
        let r = solve_rows(&["-y''+(x^6-7x^2)y=Ey"], &[]);
        assert!(r["result"].is_null() && r["error"].is_string(), "{r:#}");
    }

    /// Solves the last of `rows`: (latex, seeds, derivs) like the panel sends them.
    fn solve_with(rows: &[(&str, Option<&str>, &[f64])]) -> Value {
        symbolic::set_test_budget(30_000);
        let list: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(k, (l, seeds, derivs))| {
                let mut r = json!({"id": k + 1, "latex": l});
                if let Some(s) = seeds {
                    r["seeds"] = json!(s);
                }
                if !derivs.is_empty() {
                    r["derivs"] = json!(derivs);
                }
                r
            })
            .collect();
        reply(
            &Value::Array(list),
            rows.len() as u64,
            rows[rows.len() - 1].0,
            None,
        )
    }

    fn result_of(v: &Value) -> String {
        v["result"].as_str().unwrap_or_default().replace(' ', "")
    }

    /// Checks the answer (exact part, before any ≈) and that each wanted note is a step.
    fn expect(v: &Value, answer: &str, wanted: &[&str]) {
        let got = result_of(v);
        let exact = got.split("\\approx").next().unwrap_or_default();
        assert_eq!(exact, answer.replace(' ', ""), "{v:#}");
        let n = notes(v);
        for w in wanted {
            assert!(n.iter().any(|s| s.contains(w)), "no step {w:?} in {n:#?}");
        }
    }

    #[test]
    fn implicit_rows_give_exact_derivatives() {
        // y⁵+y=x, so at x=2 y=1 and y''=−5/54.
        let r = solve_with(&[("y^{5}+y=x", None, &[]), ("y''(2)", None, &[])]);
        expect(
            &r,
            "-\\frac{5}{54}",
            &[
                "treating $y$ as a func",
                "Solve for $y'$",
                "find $y$ from the equation",
            ],
        );
        let r = solve_with(&[("ye^{y^{2}}=x", None, &[]), ("y''(e)", None, &[])]);
        expect(&r, "-\\frac{10}{27e^{2}}", &["Put in $x=e$, $y=1$"]);
        // A similar one: y³+y=x at x=10 (y=2), y'=1/13.
        let r = solve_with(&[("y^{3}+y=x", None, &[]), ("y'(10)", None, &[])]);
        expect(&r, "\\frac{1}{13}", &["Solve for $y'$"]);
    }

    #[test]
    fn differential_rows_in_other_letters() {
        // x'' = −9x is an equation in t, not x.
        let r = solve_with(&[
            ("x''=-9x", Some("(0,1)"), &[6.0]),
            ("x\\left(\\frac{\\pi}{12}\\right)", None, &[]),
        ]);
        expect(
            &r,
            "\\frac{3\\sqrt{2}}{2}",
            &["on its row first", "Put the constants back"],
        );
        let r = solve_with(&[("x''=-9x", Some("(0,1)"), &[6.0])]);
        assert_eq!(
            result_of(&r),
            "x=\\cos\\left(3t\\right)+2\\sin\\left(3t\\right)",
            "{r:#}"
        );
        // f(x) notation, and a separable equation that keeps its 5.
        let r = solve_with(&[("3f'(x)+(f(x))^{2}=f(x)", Some("(0,5)"), &[])]);
        expect(
            &r,
            "f\\left(x\\right)=\\frac{5e^{\\frac{x}{3}}}{5e^{\\frac{x}{3}}-4}",
            &["Separate the variables"],
        );
        let r = solve_with(&[("2f'(x)+f(x)=x^{2}", Some("(0,8)"), &[])]);
        expect(&r, "f\\left(x\\right)=x^{2}-4x+8", &[]);
        // No starting point: say so instead of answering with a bare 5y.
        let r = solve_with(&[("2y'+y=x^{2}", None, &[]), ("y(5)", None, &[])]);
        assert!(
            r["error"]
                .as_str()
                .unwrap_or_default()
                .contains("no starting point"),
            "{r:#}"
        );
    }

    #[test]
    fn spurious_constants_are_dropped() {
        // Squaring gives C = −2 or C = −62; only −2 satisfies y' = 4x√y.
        let r = solve_with(&[
            ("y'=4x\\sqrt{y}", Some("(4,225)"), &[]),
            (
                "\\sqrt{\\frac{y\\left(2\\right)y'\\left(3\\right)}{6}}",
                None,
                &[],
            ),
        ]);
        expect(&r, "12", &["Use the initial condition"]);
        let r = solve_with(&[("y'=4x\\sqrt{y}", Some("(4,225)"), &[])]);
        assert_eq!(result_of(&r), "y=x^{4}-2x^{2}+1", "{r:#}");
        assert!(
            notes(&r).iter().any(|s| s.starts_with("Drop")),
            "{:#?}",
            notes(&r)
        );
    }

    #[test]
    fn cauchy_euler_with_forcing() {
        let r = solve_with(&[
            (
                "x^{3}y'''+2x^{2}y''-4xy'+4y=\\frac{12\\ln(x)}{x}",
                Some("(1,2)"),
                &[1.0, 4.0],
            ),
            ("y(e)", None, &[]),
        ]);
        expect(
            &r,
            "\\frac{5e^{4}+10e+9}{6e^{2}}",
            &["Cauchy–Euler", "put $x=e^{t}$", "Put $t=\\ln x$ back"],
        );
        // A second-order one: x²y''−2y = x.
        let r = solve_with(&[
            ("x^{2}y''-2y=x", Some("(1,0)"), &[0.0]),
            ("y(2)", None, &[]),
        ]);
        expect(&r, "\\frac{5}{12}", &["Cauchy–Euler"]);
    }

    #[test]
    fn forced_linear_systems() {
        let r = solve_with(&[
            ("x'=-y+\\cos\\left(t\\right)", Some("(0,0)"), &[]),
            ("y'=x+\\sin\\left(t\\right)", Some("(0,0)"), &[]),
        ]);
        expect(
            &r,
            "\\left(x,y\\right)=\\left(t\\cos\\left(t\\right),t\\sin\\left(t\\right)\\right)",
            &["eliminate $y$"],
        );
        // The area from those, as a definite integral of x y' − y x'.
        let r = solve_with(&[
            ("x\\left(t\\right)=t\\cos\\left(t\\right)", None, &[]),
            ("y\\left(t\\right)=t\\sin\\left(t\\right)", None, &[]),
            (
                "\\frac{1}{2}\\int_{0}^{\\pi}\\left(x\\left(t\\right)y'\\left(t\\right)-y\\left(t\\right)x'\\left(t\\right)\\right)dt",
                None,
                &[],
            ),
        ]);
        expect(
            &r,
            "\\frac{\\pi^{3}}{6}",
            &[
                "Simplify the integrand first",
                "Take the constant $\\frac{1}{2}$ outside",
            ],
        );
    }

    #[test]
    fn floor_and_ceiling_integrals_split_at_whole_numbers() {
        let r = solve_with(&[(
            "\\int_{0}^{100}\\left\\lceil x\\right\\rceil\\left\\lfloor x\\right\\rfloor dx",
            None,
            &[],
        )]);
        expect(
            &r,
            "333300",
            &["the floor and ceiling are constant", "power-sum"],
        );
        // Few pieces are added one by one: ∫₀³ x⌊x⌋ = 0 + 3/2 + 5 = 13/2.
        let r = solve_with(&[(
            "\\int_{0}^{3}x\\left\\lfloor x\\right\\rfloor dx",
            None,
            &[],
        )]);
        expect(&r, "\\frac{13}{2}", &[]);
        // Bounds that aren't whole: ∫₀^{5/2} ⌊x⌋ = 1 + 1 = 2.
        let r = solve_with(&[(
            "\\int_{0}^{\\frac{5}{2}}\\left\\lfloor x\\right\\rfloor dx",
            None,
            &[],
        )]);
        expect(&r, "2", &[]);
    }

    #[test]
    fn improper_integrals_settle_and_simplify() {
        // Multiplied out first; was called divergent.
        let r = solve_with(&[(
            "\\int_{0}^{\\infty}\\frac{x^{2}\\left(e^{x}-e^{-x}\\right)}{e^{2x}}dx",
            None,
            &[],
        )]);
        expect(
            &r,
            "\\frac{52}{27}",
            &[
                "Multiply out and combine the powers of $e$",
                "Integrate by parts",
            ],
        );
        // A similar one: ∫₀^∞ x e^{−2x} = 1/4.
        let r = solve_with(&[("\\int_{0}^{\\infty}\\frac{x}{e^{2x}}dx", None, &[])]);
        expect(&r, "\\frac{1}{4}", &[]);
        // No antiderivative; the area settles with x = e^t and is recognized.
        let r = solve_with(&[(
            "\\int_{0}^{\\infty}\\frac{\\ln^{2}\\left(x\\right)}{\\sqrt{x}\\left(1+x\\right)}dx",
            None,
            &[],
        )]);
        expect(&r, "\\pi^{3}", &["matches $\\pi ^{3}$"]);
        // sin x / x through Si.
        let r = solve_with(&[(
            "\\int_{0}^{\\infty}\\frac{\\sin\\left(x\\right)}{x}dx",
            None,
            &[],
        )]);
        expect(&r, "\\frac{\\pi}{2}", &[]);
    }

    #[test]
    fn constants_from_rows_and_roots_of_fractions() {
        // f'(1/C) differentiates in x, with C put in from its row.
        let r = solve_with(&[
            ("f\\left(x\\right)=2e^{Cx}", None, &[]),
            ("C=\\sqrt{1-\\frac{1}{e}}", None, &[]),
            ("f'\\left(\\frac{1}{C}\\right)", None, &[]),
        ]);
        expect(
            &r,
            "2\\sqrt{e^{2}-e}",
            &[
                "Put in $C$ from its row",
                "Write what is under the root over one denominator",
            ],
        );
        let r = solve_with(&[
            ("g\\left(x\\right)=x^{2}+ax", None, &[]),
            ("a=3", None, &[]),
            ("g'\\left(a\\right)", None, &[]),
        ]);
        expect(&r, "9", &["Put in $a$ from its row"]);
    }

    #[test]
    fn numeric_values_are_recognized_exactly() {
        let r = solve_with(&[
            ("(3(y')^{2}+x+1)y''+y'=2", Some("(0,0)"), &[0.0]),
            ("y(2)", None, &[]),
        ]);
        expect(
            &r,
            "\\frac{25}{3}-10\\ln\\left(2\\right)",
            &["integrate it n", "recognized"],
        );
        let r = solve_with(&[
            (
                "y''+\\frac{8y}{\\left(1+x^{2}\\right)^{2}}=\\frac{1}{y^{3}}",
                Some("(0,1)"),
                &[1.0],
            ),
            ("y\\left(1\\right)", None, &[]),
        ]);
        expect(&r, "\\frac{\\sqrt{5}}{3}", &["recognized"]);
    }

    #[test]
    fn trig_of_inverse_trig_is_exact() {
        let r = solve_with(&[
            (
                "x\\left(\\theta\\right)=\\tan\\left(\\theta\\right)\\cos\\left(\\theta\\right)",
                None,
                &[],
            ),
            (
                "x'\\left(\\arcsin\\left(\\sqrt{1-\\frac{1}{\\sqrt{2}}}\\right)\\right)",
                None,
                &[],
            ),
        ]);
        expect(&r, "\\frac{\\sqrt[4]{8}}{2}", &["Simplify"]);
    }

    #[test]
    fn giac_solutions_are_fitted_and_simplified() {
        if !crate::giac::available() {
            eprintln!("GRAPHCALC_GIAC isn't set; skipping");
            return;
        }
        let r = solve_with(&[
            ("y'=2+\\left(2x-y+1\\right)^{2}", Some("(1,2)"), &[]),
            ("y\\left(2\\right)+y'\\left(2\\right)", None, &[]),
        ]);
        expect(&r, "\\frac{27}{4}", &[]);
        let r = solve_with(&[("y'=2+\\left(2x-y+1\\right)^{2}", Some("(1,2)"), &[])]);
        assert_eq!(result_of(&r), "y=2x-\\frac{1}{x}+1", "{r:#}");
        // arctan(√2±1) become exact angles (now worked natively, over the
        // two quadratic factors of 1 + x⁴).
        let r = solve_with(&[("\\int_{0}^{1}\\frac{1+x+x^{2}+x^{3}}{1+x^{4}}dx", None, &[])]);
        expect(
            &r,
            "\\frac{2\\ln\\left(2\\right)+2\\sqrt{2}\\pi+\\pi}{8}",
            &["Factor the bottom by completing the square"],
        );
    }

    // ---- Daily problems, week of 2026-12-07 ----------------------------------

    #[test]
    fn derivative_at_a_removable_point_is_a_limit() {
        // (The Li₂ series from the daily problems is in graph-expr's tests:
        // it needs more than the app's 2 s budget on slow CI machines.)
        let r = solve_with(&[
            ("f(x)=\\frac{\\sin(x)}{x}", None, &[]),
            ("f'(0)", None, &[]),
        ]);
        expect(&r, "0", &["the limit as", "Checked numerically"]);
    }

    #[test]
    fn euler_and_exact_numeric_roots() {
        // e^{iπ} = −1, so the equation has real roots; x = 1 is exact.
        let r = solve_with(&[
            (
                "f''\\left(x\\right)+2f\\left(x\\right)=f'\\left(x\\right)+1",
                Some("(0,0.5)"),
                &[0.5],
            ),
            (
                "-\\frac{f\\left(x\\right)}{e^{i\\pi}}=\\sqrt{\\frac{e}{7}}\\sin\\left(\\sqrt{\\frac{7}{4}}\\right)+\\frac{1}{2}",
                None,
                &[],
            ),
        ]);
        assert!(result_of(&r).starts_with("x=1\\quad"), "{r:#}");
        expect(&solve_with(&[("x+e^{i\\pi}=2", None, &[])]), "x=3", &[]);
        let r = solve_with(&[("e^{x}\\sin(x)=e\\sin(1)", None, &[])]);
        assert!(result_of(&r).starts_with("x=1\\quad"), "{r:#}");
        let r = solve_with(&[("x^{2}-2x-1=0", Some("x>0"), &[])]);
        assert!(!result_of(&r).is_empty(), "{r:#}");
    }

    #[test]
    fn unsolved_differential_unknowns_are_not_letters() {
        // y(1/2) is the ODE's solution, never the product y·½.
        let r = solve_with(&[
            (
                "\\left(1-x^{2}\\right)y'-2xy=K\\sum_{n=1}^{\\infty}\\frac{x^{n-1}}{n^{2}}",
                Some("(0,1)"),
                &[],
            ),
            ("y\\left(\\frac{1}{2}\\right)", None, &[]),
        ]);
        assert!(
            r["error"]
                .as_str()
                .is_some_and(|e| e.contains("solution of the differential equation")),
            "{r:#}"
        );
        let r = solve_with(&[
            (
                "xy'\\left(x\\right)=y\\left(\\frac{1}{x}\\right)+y\\left(-x\\right)",
                None,
                &[],
            ),
            ("y\\left(e^{\\frac{\\pi}{2}}\\right)", None, &[]),
        ]);
        assert!(r["error"].as_str().is_some(), "{r:#}");
        // u″ + u′/x = sinh u: lim u/(−ln x) isn't 0 with u a constant.
        let r = solve_with(&[
            ("u''+\\frac{1}{x}u'=\\sinh\\left(u\\right)", None, &[]),
            (
                "\\lim_{x\\to0^{+}}\\frac{u\\left(x\\right)}{-\\ln\\left(x\\right)}",
                None,
                &[],
            ),
        ]);
        assert!(r["error"].as_str().is_some(), "{r:#}");
        // A row that defines V is still fine with V' on another row.
        let r = solve_with(&[
            (
                "V\\left(h\\right)=\\frac{\\pi}{3}\\left(\\frac{h}{2}\\right)^{2}h",
                None,
                &[],
            ),
            ("V'\\left(h\\right)=0", None, &[]),
        ]);
        expect(&r, "h=0", &[]);
    }

    #[test]
    fn sums_of_derivatives_become_an_ode() {
        // Σ_{n≥1} y⁽ⁿ⁾ = 1 − x: (1 − D) gives y′ = 2 − x.
        let r = solve_with(&[(
            "\\sum_{n=1}^{\\infty}y^{\\left(n\\right)}=\\left(\\sum_{n=1}^{\\infty}x^{n}+1\\right)^{-1}",
            Some("(0,4)"),
            &[],
        )]);
        expect(&r, "y=-\\frac{x^{2}}{2}+2x+4", &["Apply $1-D$"]);
        let r = solve_with(&[("\\sum_{n=0}^{\\infty}y^{(n)}=x^{2}", None, &[])]);
        expect(&r, "y=x^{2}-2x", &["geometric series in $D$"]);
    }

    #[test]
    fn hyperbolic_and_imaginary_arguments() {
        let r = solve_with(&[
            ("f\\left(x\\right)=\\sinh\\left(\\ln\\left(x\\right)\\right)\\cosh\\left(\\ln\\left(x\\right)\\right)", None, &[]),
            ("f'\\left(2\\right)", None, &[]),
        ]);
        expect(&r, "\\frac{17}{16}", &["hyperbolic functions of a log"]);
        let r = solve_with(&[("f(x)=\\cosh(\\ln(x))", None, &[]), ("f'(3)", None, &[])]);
        expect(&r, "\\frac{4}{9}", &["hyperbolic functions of a log"]);
        let r = solve_with(&[("f(x)=\\cos(ix)", None, &[]), ("f''(0)", None, &[])]);
        expect(&r, "1", &["imaginary argument"]);
        // f = −sinh(3x/(1+x)): the second derivative is real.
        let r = solve_with(&[
            (
                "f\\left(x\\right)=\\frac{-i}{-1}\\sin\\left(-\\frac{3x}{i\\left(1+x\\right)}\\right)",
                None,
                &[],
            ),
            ("f''\\left(e^{\\frac{2\\pi}{11}}\\right)", None, &[]),
        ]);
        let got = result_of(&r);
        assert!(!got.contains('i') || got.contains("\\sinh"), "{r:#}");
        assert!(got.contains("\\sinh"), "{r:#}");
    }

    #[test]
    fn integrals_with_shifts_eighths_and_undefined_bounds() {
        let r = solve_with(&[(
            "\\int_{0}^{\\frac{\\pi}{2}}\\frac{2\\sec^{2}\\left(x\\right)\\tan\\left(x\\right)}{e^{\\sec^{2}\\left(x\\right)}}dx",
            None,
            &[],
        )]);
        expect(&r, "\\frac{1}{e}", &["limit from inside the interval"]);
        let r = solve_with(&[(
            "\\int_{0}^{\\frac{\\pi}{2}}\\sec^{2}(x)e^{-\\tan(x)}dx",
            None,
            &[],
        )]);
        expect(&r, "1", &["limit from inside the interval"]);
        let r = solve_with(&[(
            "\\int_{\\frac{\\pi}{2}}^{\\pi}-\\sin\\left(x\\right)\\left(\\sin\\left(x+\\frac{\\pi}{2}\\right)\\right)^{5}dx",
            None,
            &[],
        )]);
        expect(&r, "\\frac{1}{6}", &["Shift the angle"]);
        let n = notes(&r);
        assert!(!n.iter().any(|s| s.contains("Giac")), "{n:?}");
        let r = solve_with(&[("\\tan(\\frac{3\\pi}{8})", None, &[])]);
        expect(&r, "\\sqrt{2}+1", &["half-angle"]);
        let r = solve_with(&[(
            "\\int_{0}^{\\frac{\\pi}{4}}\\frac{1-\\tan\\left(x\\right)}{1-\\sin\\left(x\\right)}dx",
            None,
            &[],
        )]);
        assert!(!result_of(&r).contains("\\tan"), "{r:#}");
        // The sum's lower bound isn't cut at its = in the first step.
        let r = solve_with(&[(
            "\\sum_{k=1}^{3}\\int_{k-1}^{k}\\left(x-k\\right)^{2}dx",
            None,
            &[],
        )]);
        assert_eq!(
            r["steps"][0]["latex"].as_str().unwrap_or_default(),
            "\\sum_{k=1}^{3}\\int_{k-1}^{k}\\left(x-k\\right)^{2}dx",
            "{r:#}"
        );
    }

    #[test]
    fn first_order_odes_by_substitution_and_branches() {
        // y′ = 2 − 1/(4x − 2y − 1): v = 4x − 2y − 1.
        let r = solve_with(&[("\\frac{dy}{dx}=2-\\frac{1}{4x-2y-1}", Some("(1,1)"), &[])]);
        expect(
            &r,
            "y=2x-\\sqrt{x-\\frac{3}{4}}-\\frac{1}{2}",
            &["substitute $v=4x-2y-1$"],
        );
        let r = solve_with(&[
            ("\\frac{dy}{dx}=2-\\frac{1}{4x-2y-1}", Some("(1,1)"), &[]),
            ("y\\left(x\\right)=4", None, &[]),
        ]);
        expect(&r, "x=3", &[]);
        let r = solve_with(&[("y'=(x+y)^{2}", Some("(0,0)"), &[])]);
        expect(&r, "y=\\tan\\left(x\\right)-x", &["substitute $v=x+y$"]);
        // √y: native separation, no false warning.
        let r = solve_with(&[("y'=6x^{2}\\sqrt{y}", Some("(1,9)"), &[])]);
        expect(&r, "y=x^{6}+4x^{3}+4", &["Separate the variables"]);
        assert!(
            !notes(&r).iter().any(|s| s.contains("doesn't agree")),
            "{r:#}"
        );
        let r = solve_with(&[("y'=x\\sqrt{y}", Some("(0,4)"), &[])]);
        expect(
            &r,
            "y=\\frac{x^{4}}{16}+x^{2}+4",
            &["Separate the variables"],
        );
        // |x| comes off on the interval through the starting point.
        let r = solve_with(&[("y-xy'=y^{2}", Some("(1,\\frac{1}{2})"), &[])]);
        expect(&r, "y=\\frac{x}{x+1}", &["the bars come off"]);
        let r = solve_with(&[
            ("y-xy'=y^{2}", Some("(1,\\frac{1}{2})"), &[]),
            ("y\\left(x\\right)=\\frac{2}{3}", None, &[]),
        ]);
        expect(&r, "x=2", &[]);
    }

    // ---- Week of 2026-12-14 .. 12-20 -----------------------------------------

    #[test]
    fn maximum_and_minimum_of_one_variable() {
        // Daily 12-15: y = sin x cos x has largest value 1/2.
        let r = solve_rows(
            &["\\max\\left(\\sin\\left(x\\right)\\cos\\left(x\\right)\\right)"],
            &[],
        );
        assert_eq!(r["answer"], "\\frac{1}{2}", "{r:#}");
        let n = notes(&r);
        assert!(
            n.iter().any(|s| s.contains("Use $\\sin^2 u=1-\\cos^2 u$")),
            "{n:#?}"
        );
        assert!(
            n.iter().any(|s| s.contains("so it is the maximum value")),
            "{n:#?}"
        );
        // The critical-points choice on f(x) no longer crashes.
        let r = reply(
            &json!([{"id": 1, "latex": "f\\left(x\\right)=\\frac{2\\ln(x)}{x^{2}}"}]),
            1,
            "f\\left(x\\right)=\\frac{2\\ln(x)}{x^{2}}",
            Some("critical"),
        );
        assert_eq!(
            result_of(&r),
            "\\maxf=\\frac{1}{e}\\approx0.367879441171\\text{at}x=\\sqrt{e}",
            "{r:#}"
        );
        // Daily 12-19: a cos t + b sin t peaks at √(a² + b²) = 540.
        let row = "g(t)=324\\cos(t)-432\\sin(t)";
        let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
        let got = result_of(&r);
        assert!(
            got.starts_with("\\maxg=540") && got.contains("\\ming=-540"),
            "{r:#}"
        );
        assert!(notes(&r).iter().any(|s| s.contains("Take arctan")), "{r:#}");
        // Daily 12-20: the drug model peaks at 2^{-2/3} = ∛2/2.
        let row = "y(t)=\\frac{4}{3}\\left(e^{-0.05t}-e^{-0.2t}\\right)";
        let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
        assert!(
            result_of(&r).starts_with("\\maxy=\\frac{\\sqrt[3]{2}}{2}"),
            "{r:#}"
        );
        // Similar: x³ − 3x has a local max 2 and local min −2, no overall ones.
        let row = "f(x)=x^{3}-3x";
        let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
        let got = result_of(&r);
        assert!(
            got.contains("localminimum}-2") && got.contains("localmaximum}2"),
            "{r:#}"
        );
        let r = solve_rows(&["\\min\\left(x^{2}-4x+7\\right)"], &[]);
        assert_eq!(r["answer"], "3", "{r:#}");
    }

    #[test]
    fn parametric_second_derivative() {
        // Daily 12-14: x = tan t, y = sin t, d²y/dx² = −3cos⁴t sin t.
        let r = solve_rows(
            &[
                "x\\left(t\\right)=\\tan\\left(t\\right)",
                "y\\left(t\\right)=\\sin\\left(t\\right)",
                "\\frac{d^{2}y}{dx^{2}}",
            ],
            &[],
        );
        assert_eq!(
            result_of(&r),
            "\\frac{d^{2}y}{dx^{2}}=-3\\cos^{4}\\left(t\\right)\\sin\\left(t\\right)",
            "{r:#}"
        );
        let r = solve_rows(
            &[
                "x\\left(t\\right)=\\tan\\left(t\\right)",
                "y\\left(t\\right)=\\sin\\left(t\\right)",
                "\\frac{d^{2}y}{dx^{2}}|_{t=\\frac{\\pi}{6}}",
            ],
            &[],
        );
        expect(&r, "-\\frac{27}{32}", &["chain rule", "divided by"]);
        // Similar: the cycloid x = t − sin t, y = 1 − cos t.
        let r = solve_rows(
            &[
                "x(t)=t-\\sin(t)",
                "y(t)=1-\\cos(t)",
                "\\frac{dy}{dx}|_{t=\\frac{\\pi}{2}}",
            ],
            &[],
        );
        expect(&r, "1", &[]);
    }

    #[test]
    fn inverse_functions_are_not_division() {
        // Daily 12-15: g(t) = t + t³, f = g⁻¹, f″(2) = −3/32.
        let r = solve_rows(
            &[
                "g\\left(t\\right)=t+t^{3}",
                "f\\left(x\\right)=g^{-1}\\left(x\\right)",
                "f''\\left(2\\right)",
            ],
            &[],
        );
        expect(&r, "-\\frac{3}{32}", &["inverse of", "Checked numerically"]);
        // The same as f(g(t)) = t.
        let r = solve_rows(
            &[
                "g\\left(t\\right)=t+t^{3}",
                "f\\left(g\\left(t\\right)\\right)=t",
                "f'\\left(2\\right)",
            ],
            &[],
        );
        expect(&r, "\\frac{1}{4}", &[]);
        // Daily 12-16: only f(3) = 2 and f′(3) = 4 are known.
        let r = solve_rows(
            &[
                "f\\left(3\\right)=2",
                "f'\\left(3\\right)=4",
                "g\\left(x\\right)=f^{-1}\\left(x\\right)",
                "g'\\left(2\\right)",
            ],
            &[],
        );
        expect(&r, "\\frac{1}{4}", &["The row"]);
        // Similar: the inverse of eˣ + x at 1 (x = 0), derivative 1/2.
        let r = solve_rows(&["h(x)=e^{x}+x", "k(x)=h^{-1}(x)", "k'(1)"], &[]);
        expect(&r, "\\frac{1}{2}", &[]);
    }

    #[test]
    fn differential_forms_and_other_letters() {
        // Daily 12-18: M dx + N dy = 0 is a differential equation, so
        // y(16) is its value there, never 16·y.
        let r = solve_rows(
            &[
                "30y\\sqrt{5x}dx+\\left(x+4\\right)\\left(\\left(5x\\right)^{\\frac{3}{2}}-10y\\left(x+4\\right)^{\\frac{3}{2}}\\right)dy=0",
                "y\\left(1\\right)=1",
                "16+y\\left(16\\right)",
            ],
            &[],
        );
        assert!(result_of(&r).starts_with("18"), "{r:#}");
        // Similar, exact: y dx − x dy = 0 through (1, 2) is y = 2x.
        let r = solve_rows(&["y\\ dx-x\\ dy=0", "y(1)=2", "y(3)"], &[]);
        expect(&r, "6", &[]);
        // Daily 12-20: y′ with t and no x is an equation in t.
        let r = solve_rows(&["y(0)=0", "y'=0.2e^{-0.2t}-0.05y"], &[]);
        let got = result_of(&r);
        assert!(
            got.starts_with("y=") && got.contains("{20}") && !got.contains('x'),
            "{r:#}"
        );
        assert!(
            notes(&r).iter().any(|s| s.contains("linear in $y$")),
            "{r:#}"
        );
    }

    #[test]
    fn integrals_with_floors_bars_and_roots() {
        // Daily 12-20: ∫₀⁵ ⌊x⌋⌈x⌉/x² = 4 (the piece from 0 to 1 is 0).
        let r = solve_rows(
            &["\\int_{0}^{5}\\frac{\\lfloor x\\rfloor\\lceil x\\rceil}{x^{2}}dx"],
            &[],
        );
        expect(&r, "4", &["worked out on its own"]);
        let r = solve_rows(
            &["\\int_{0}^{100}\\lceil x\\rceil\\lfloor x\\rfloor dx"],
            &[],
        );
        expect(&r, "333300", &[]);
        // Daily 12-20: √(1 − sin²x) = |cos x|, split where cos x = 0.
        let r = solve_rows(&["\\int_{0}^{2\\pi}\\sqrt{1-\\sin^{2}(x)}dx"], &[]);
        expect(&r, "4", &["Pythagorean identity", "split the integral"]);
        // Daily 12-18: x sin(πx − π/2) − |x| on [−1, 1].
        let r = solve_rows(
            &["\\int_{-1}^{1}\\left(x\\sin\\left(\\pi x-\\frac{\\pi}{2}\\right)-\\left|x\\right|\\right)dx"],
            &[],
        );
        expect(&r, "-1", &["split the integral"]);
        // Similar: ∫₋₂³ |x − 1| dx = 9/2 + 2 = 13/2.
        let r = solve_rows(&["\\int_{-2}^{3}\\left|x-1\\right|dx"], &[]);
        expect(&r, "\\frac{13}{2}", &[]);
        // Daily 12-20: ∫ xˣ(1 + ln x) dx is xˣ, natively.
        let r = solve_rows(&["\\int x^{x}(1+\\ln(x))dx"], &[]);
        expect(&r, "x^{x}+C", &[]);
    }

    #[test]
    fn limit_conditions_on_differential_equations() {
        // Daily 12-20: y′ = xˣ(1 + ln x), y → 1 as x → 0⁺, y(e)/y′(e) = 1/2.
        let r = solve_rows(
            &[
                "y'=x^{x}(1+\\ln(x))",
                "\\lim_{x\\to0^{+}}y(x)=1",
                "\\frac{y(e)}{y'(e)}",
            ],
            &[],
        );
        expect(&r, "\\frac{1}{2}", &["Use the condition"]);
        // Similar: y′ = 1/(1 + x²) with y → 0 as x → 0⁺ is arctan x.
        let r = solve_rows(
            &["y'=\\frac{1}{1+x^{2}}", "\\lim_{x\\to0^{+}}y(x)=0", "y(1)"],
            &[],
        );
        expect(&r, "\\frac{\\pi}{4}", &[]);
    }

    #[test]
    fn final_answers_simplified_with_named_steps() {
        // Daily 12-14: arccosh 1 − arcsinh 1 + √2.
        let r = solve_rows(
            &["\\int_{1}^{\\infty}\\left(\\sinh^{-1}\\left(x\\right)-\\cosh^{-1}\\left(x\\right)\\right)dx"],
            &[],
        );
        expect(
            &r,
            "\\sqrt{2}-\\ln\\left(\\sqrt{2}+1\\right)",
            &["Inverse hyperbolic values as logarithms"],
        );
        // Daily 12-17: (−70π − 92)/4 shares a 2.
        let r = solve_rows(
            &[
                "f\\left(x\\right)=\\frac{3\\csc\\left(x\\right)\\sec\\left(x\\right)+14x}{10\\tan\\left(x\\right)-8}",
                "f'\\left(\\frac{\\pi}{4}\\right)",
            ],
            &[],
        );
        expect(
            &r,
            "\\frac{-35\\pi-46}{2}",
            &["Cancel the common factor $2$"],
        );
        // Daily 12-15: π² + 42π + 441 is (π + 21)², and (π + 21) comes out.
        let r = solve_rows(
            &[
                "f\\left(x\\right)=\\cosh\\left(i\\cdot\\frac{1+3x}{7-\\pi x}\\right)",
                "f''\\left(\\pi\\right)",
            ],
            &[],
        );
        let n = notes(&r);
        assert!(n.iter().any(|s| s.contains("perfect square")), "{n:#?}");
        assert!(!result_of(&r).contains("441"), "{r:#}");
        // Similar: (6√2 + 9)/12 and arcsinh(3/4) = ln 2.
        let r = solve_rows(&["\\frac{6\\sqrt{2}+9}{12}"], &[]);
        expect(&r, "\\frac{2\\sqrt{2}+3}{4}", &[]);
        let r = solve_rows(&["\\operatorname{arcsinh}\\left(\\frac{3}{4}\\right)"], &[]);
        expect(&r, "\\ln\\left(2\\right)", &[]);
    }

    #[test]
    fn recognized_constants() {
        // Daily 12-17: ∫₀^{π/2} arctan(sin x cos x)/(sin x cos x) = π ln φ.
        let r = solve_rows(
            &["\\int_{0}^{\\frac{\\pi}{2}}\\frac{\\tan^{-1}\\left(\\sin\\left(x\\right)\\cos\\left(x\\right)\\right)}{\\sin\\left(x\\right)\\cos\\left(x\\right)}dx"],
            &[],
        );
        expect(
            &r,
            "\\pi\\ln\\left(\\frac{\\sqrt{5}+1}{2}\\right)",
            &["recognized from the number"],
        );
        // Daily 12-14: ∫₀¹ arctan x / x = Catalan's G; the answer row stays a number.
        let r = solve_rows(&["\\int_{0}^{1}\\frac{\\arctan\\left(x\\right)}{x}dx"], &[]);
        expect(&r, "\\mathrm{G}", &["Catalan's constant"]);
        assert!(
            r["answer"]
                .as_str()
                .unwrap_or_default()
                .starts_with("0.9159"),
            "{r:#}"
        );
    }

    fn answer_of(v: &Value) -> String {
        v["answer"].as_str().unwrap_or_default().replace(' ', "")
    }

    #[test]
    fn sums_with_many_terms() {
        // Daily 12-20: I(k) = ∫₀ᵏ ⌊x⌋⌈x⌉/x² dx = k − 1, Σ to 2026.
        let r = solve_rows(
            &[
                "I(k)=\\int_{0}^{k}\\frac{\\lfloor x\\rfloor\\lceil x\\rceil}{x^{2}}dx",
                "\\sum_{k=1}^{2026}I(k)",
            ],
            &[],
        );
        expect(&r, "2051325", &["unit pieces", "power-sum"]);
        // The same written out (fewer terms), and a ⌊x⌋·x piece formula.
        let r = solve_rows(
            &[
                "I(k)=\\int_{0}^{k}\\frac{\\lfloor x\\rfloor\\lceil x\\rceil}{x^{2}}dx",
                "\\sum_{k=1}^{10}I(k)",
            ],
            &[],
        );
        expect(&r, "45", &[]);
        let r = solve_rows(
            &["J(m)=\\int_{1}^{m}\\lfloor x\\rfloor x\\ dx", "J(7)"],
            &[],
        );
        expect(&r, "\\frac{203}{2}", &[]);
        // Polynomial and geometric terms, kept exact.
        let r = solve_rows(&["\\sum_{k=1}^{2026}k^{2}"], &[]);
        expect(&r, "2774077201", &["power-sum"]);
        let r = solve_rows(&["\\sum_{k=1}^{120}\\left(\\frac{1}{2}\\right)^{k}"], &[]);
        expect(&r, "1-\\frac{1}{2^{120}}", &["geometric"]);
        let r = solve_rows(&["\\sum_{k=1}^{100}\\left(\\frac{1}{2}\\right)^{k}"], &[]);
        assert!(
            result_of(&r).starts_with("\\frac{1267650600228229401496703205375}"),
            "{r:#}"
        );
        // Daily 12-18: g(y) = Σ y^{2k} to 1013, g'(1) = Σ 2k = 1013·1014.
        let r = solve_rows(
            &[
                "g\\left(y\\right)=\\sum_{k=1}^{1013}y^{2k}",
                "g'\\left(1\\right)",
            ],
            &[],
        );
        expect(&r, "1027182", &["L'Hôpital's rule twice"]);
    }

    #[test]
    fn integro_differential_rows() {
        // Daily 12-26: a memory term ∫₀ˣe^{x−s}y(s)ds (was a wrong number).
        let r = solve_rows(
            &[
                "f\\left(x\\right)=\\left(\\frac{3}{2}x-\\frac{3}{8}\\right)e^{5x}+\\frac{32}{3}e^{4x}+\\left(2x+\\frac{713}{24}\\right)e^{x}",
                "y''-10y'+25y+\\int_{0}^{x}e^{x-s}y\\left(s\\right)ds=f\\left(x\\right)",
                "y\\left(0\\right)=10",
                "y'\\left(0\\right)=40",
                "y\\left(1\\right)",
            ],
            &[],
        );
        expect(
            &r,
            "8e^{4}+6e^{5}+2e",
            &["Differentiating under the integral sign"],
        );
    }

    #[test]
    fn double_and_triple_integrals() {
        let r = solve_rows(&["\\int_{0}^{1}\\int_{0}^{x}xy\\ dy\\ dx"], &[]);
        expect(&r, "\\frac{1}{8}", &["inside integral first"]);
        // No antiderivative of e^{x²} inside: swap the order.
        let r = solve_rows(&["\\int_{0}^{1}\\int_{y}^{1}e^{x^{2}}dxdy"], &[]);
        expect(&r, "\\frac{e-1}{2}", &["so swap the order"]);
        let r = solve_rows(
            &["\\int_{0}^{1}\\int_{x}^{1}\\sin\\left(y^{2}\\right)dydx"],
            &[],
        );
        expect(
            &r,
            "\\frac{1-\\cos\\left(1\\right)}{2}",
            &["so swap the order"],
        );
        let r = solve_rows(
            &["\\int_{0}^{2}\\int_{0}^{1}\\int_{0}^{3}xyz\\ dz\\ dy\\ dx"],
            &[],
        );
        expect(&r, "\\frac{9}{2}", &[]);
        // Daily 12-15: numerically, recognized as 7ζ(3)/8.
        let r = solve_rows(
            &["\\int_{0}^{1}\\int_{0}^{1}\\frac{1}{\\left(1-x\\right)\\left(1-y\\right)}\\ln\\left(\\frac{\\left(2-x\\right)\\left(2-y\\right)}{2-xy}\\right)dxdy"],
            &[],
        );
        expect(
            &r,
            "\\frac{7\\zeta\\left(3\\right)}{8}",
            &["recognized from the number"],
        );
    }

    #[test]
    fn regression_rows_give_exact_fitted_letters() {
        // Daily 11-25: the least-squares line through (1, 2), (3, 5), (4, 11)
        // is m = 39/14, b = −10/7, so f(12) = 32.
        let r = solve_rows(
            &[
                "x_{1}=\\left[1,3,4\\right]",
                "y_{1}=\\left[2,5,11\\right]",
                "y_{1}\\sim mx_{1}+b",
                "m\\cdot12+b",
            ],
            &[],
        );
        let got = result_of(&r);
        assert!(got.ends_with("=32"), "{r:#}");
        let n = notes(&r);
        assert!(n.iter().any(|s| s.contains("least squares")), "{n:#?}");
    }

    #[test]
    fn linear_systems_of_three_rows() {
        // Daily 12-12: A′ = B − A, B′ = C − B, C′ = A − C from (1, 0, 0);
        // B = C first again at t = 2π/√3.
        symbolic::set_test_budget(30_000);
        let rows = json!([
            {"id": 1, "latex": "A'\\left(t\\right)=B\\left(t\\right)-A\\left(t\\right)", "seeds": "(0,1)"},
            {"id": 2, "latex": "B'\\left(t\\right)=C\\left(t\\right)-B\\left(t\\right)", "seeds": "(0,0)"},
            {"id": 3, "latex": "C'\\left(t\\right)=A\\left(t\\right)-C\\left(t\\right)", "seeds": "(0,0)"},
            {"id": 4, "latex": "B\\left(t\\right)=C\\left(t\\right)"},
        ]);
        let r = reply(&rows, 4, "B\\left(t\\right)=C\\left(t\\right)", None);
        let n = notes(&r);
        assert!(
            n.iter().any(|s| s.contains("characteristic polynomial")),
            "{n:#?}"
        );
        let steps = r["steps"].to_string();
        assert!(steps.contains("\\\\frac{2\\\\sqrt{3}\\\\pi }{3}"), "{r:#}");
    }

    #[test]
    fn two_equations_solved_by_hand() {
        // Daily 12-09: a double root of 2x³ + ax + 3 needs p = 0 and p′ = 0.
        symbolic::set_test_budget(30_000);
        let rows = json!([
            {"id": 1, "latex": "2x^{3}+ax+3=0"},
            {"id": 2, "latex": "6x^{2}+a=0"},
        ]);
        let r = reply(&rows, 1, "2x^{3}+ax+3=0", Some("giac:system"));
        expect(
            &r,
            "x=\\frac{\\sqrt[3]{6}}{2},\\ a=-\\frac{3\\sqrt[3]{36}}{2}",
            &["Solve the first equation for $a$", "Put each value back"],
        );
    }

    #[test]
    fn identity_in_x_matches_coefficients() {
        // Daily 12-11: d/dx[(x − k)⁵(x + 3)⁷] = (x − k)⁴(x + 3)⁶(px + 1)
        // for every x gives k = 2 and p = 12.
        symbolic::set_test_budget(30_000);
        let latex = "\\frac{d}{dx}\\left(\\left(x-k\\right)^{5}\\left(x+3\\right)^{7}\\right)=\\left(x-k\\right)^{4}\\left(x+3\\right)^{6}\\left(px+1\\right)";
        let rows = json!([{"id": 1, "latex": latex}]);
        let r = reply(&rows, 1, latex, Some("solve:k"));
        expect(
            &r,
            "k=2",
            &["match power by power", "find the other letters"],
        );
    }

    #[test]
    fn clairaut_and_quadratic_in_the_derivative() {
        let r = solve_rows(&["y=xy'+(y')^{2}"], &[]);
        expect(
            &r,
            "y=C^{2}+Cx",
            &["Clairaut's equation", "singular solution"],
        );
        let r = solve_rows(&["(y')^{2}-3y'+2=0"], &[]);
        expect(
            &r,
            "y=C+x\\quad\\text{or}\\quad y=C_{2}+2x",
            &["quadratic in"],
        );
        // Daily 12-19: u = x², v = y² makes it Clairaut; the line through
        // (1, √3) gives y(2)² = 9 (the singular solution gives 8).
        let ode = "xy^{2}(y')^{2}-y(x^{2}+y^{2})y'+x(y^{2}+1)=0";
        let r = solve_rows(&[ode, "y(1)=\\sqrt{3}", "y(2)^{2}"], &[]);
        expect(
            &r,
            "9\\quad\\text{or}\\quad 8",
            &[
                "Change letters to $u=x^{2}$",
                "The other solution through the starting point",
            ],
        );
        let r = solve_rows(&["y(1)=\\sqrt{3}", ode], &[]);
        expect(
            &r,
            "y^{2}=2x^{2}+1\\quad\\text{or}\\quad y^{2}=x^{2}+2\\left|x\\right|",
            &["second solution through it"],
        );
    }

    #[test]
    fn hypergeometric_and_polynomial_solutions() {
        // Daily 12-16: ₂F₁(½, ½; 1; 16x) = (2/π)K(4√x), y(1/32) = Γ(¼)²/(2π^{3/2}).
        let r = solve_rows(
            &[
                "x\\left(1-16x\\right)y''+\\left(1-32x\\right)y'-4y=0",
                "y\\left(0\\right)=1",
                "y\\left(\\frac{1}{32}\\right)",
            ],
            &[],
        );
        expect(
            &r,
            "\\frac{\\left(\\Gamma\\left(\\frac{1}{4}\\right)\\right)^{2}}{2\\pi^{\\frac{3}{2}}}",
            &["Gauss's hypergeometric equation"],
        );
        let r = solve_rows(&["x\\left(1-x\\right)y''+\\left(2-3x\\right)y'-y=0"], &[]);
        expect(
            &r,
            "y=\\frac{C_{1}\\ln\\left(1-x\\right)}{x}",
            &["hypergeometric"],
        );
        // Daily 12-18: a polynomial y with y(y' − 1) = 8x³ + 34x² + 78x + 60.
        let r = solve_rows(
            &[
                "y\\left(\\frac{dy}{dx}-1\\right)=8x^{3}+34x^{2}+78x+60",
                "y\\left(2\\right)",
            ],
            &[],
        );
        expect(&r, "32", &["polynomial solution"]);
    }

    #[test]
    fn integrating_factor_for_differential_forms() {
        // Daily 12-18: μ = (x + 4)^{−5/2} makes it exact; y(16) = 2.
        let r = solve_rows(
            &[
                "30y\\sqrt{5x}dx+(x+4)\\left[(5x)^{\\frac{3}{2}}-10y(x+4)^{\\frac{3}{2}}\\right]dy=0",
                "y(1)=1",
                "16+y(16)",
            ],
            &[],
        );
        expect(
            &r,
            "18",
            &["multiplying by $\\mu", "The solution is $\\psi"],
        );
    }

    #[test]
    fn max_on_a_circle_or_interval() {
        // Daily 12-19: |z| = 4, max Re((75 + 117i)z + (96 + 144i)/z) = 540.
        let r = solve_rows(
            &[
                "\\left|z\\right|=4",
                "\\max\\operatorname{Re}\\left(\\left(75+117i\\right)z+\\frac{96+144i}{z}\\right)",
            ],
            &[],
        );
        assert_eq!(answer_of(&r), "540", "{r:#}");
        assert!(
            notes(&r)
                .iter()
                .any(|n| n.contains("goes all the way round")),
            "{r:#}"
        );
        let r = solve_rows(
            &["\\max_{0\\le t\\le 2\\pi}\\left(324\\cos(t)-432\\sin(t)\\right)"],
            &[],
        );
        assert_eq!(answer_of(&r), "540", "{r:#}");
        let r = solve_rows(&["\\min_{0\\le x\\le 3}\\left(x^{3}-3x\\right)"], &[]);
        assert_eq!(answer_of(&r), "-2", "{r:#}");
        assert!(
            notes(&r).iter().any(|n| n.contains("closed interval")),
            "{r:#}"
        );
    }

    #[test]
    fn rows_relating_two_functions() {
        // Daily 12-19: 2f = 2g + 1, f(0) = ½, g' = tan³x + tan x.
        let r = solve_rows(
            &[
                "2f(x)=2g(x)+1",
                "f(0)=\\frac{1}{2}",
                "g'(x)=\\tan^{3}(x)+\\tan(x)",
                "\\frac{f(\\frac{\\pi}{3})}{g(\\frac{\\pi}{3})}",
            ],
            &[],
        );
        expect(&r, "\\frac{4}{3}", &["so everything is about $g$"]);
    }

    #[test]
    fn differential_rows_in_any_letter() {
        // Daily 12-27: A' = A(1 − A), A(0) = 1/4, A(T) = 3/4 is a logistic
        // ODE in A, so T = 2 ln 3 (A(T) was read as A·T before).
        for ode in [
            "A'=A\\left(1-A\\right)",
            "\\frac{dA}{dt}=A\\left(1-A\\right)",
        ] {
            let r = solve_rows(
                &[
                    ode,
                    "A\\left(0\\right)=\\frac{1}{4}",
                    "A\\left(T\\right)=\\frac{3}{4}",
                ],
                &[],
            );
            expect(&r, "T=2\\ln\\left(3\\right)", &["Separate the variables"]);
        }
        // Similar: P' = 2P through (0, 3) gives P(1) = 3e².
        let r = solve_rows(&["P'=2P", "P(0)=3", "P(1)"], &[]);
        expect(&r, "3e^{2}", &[]);
    }

    #[test]
    fn critical_points_checked_restricted_and_at_corners() {
        // Daily 12-27: f = arcsin((sin x + cos x)/√2)/x for x > π/4. Squaring
        // gave x = −π/8 and 3π/8, which aren't critical; the extrema are
        // the corners x = π/4 + kπ.
        let row = "f\\left(x\\right)=\\frac{1}{x}\\sin^{-1}\\left(\\frac{1}{\\sqrt{2}}\\sin\\left(x\\right)+\\frac{1}{\\sqrt{2}}\\cos\\left(x\\right)\\right)\\left\\{x>\\frac{\\pi}{4}\\right\\}";
        let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
        let got = result_of(&r);
        assert!(
            got.contains("\\frac{2}{8k+1}")
                && got.contains("k\\ge1")
                && !got.contains("\\frac{3\\pi}{8}"),
            "{r:#}"
        );
        let n = notes(&r);
        assert!(n.iter().any(|s| s.contains("came from squaring")), "{n:#?}");
        assert!(n.iter().any(|s| s.contains("a corner")), "{n:#?}");
        // 1 − 2 sin x cos x = 0 only touches zero: it was "no real solution".
        let r = reply(
            &json!([{"id": 1, "latex": "1-2\\cos(x)\\sin(x)"}]),
            1,
            "1-2\\cos(x)\\sin(x)",
            Some("roots:x"),
        );
        expect(
            &r,
            "x=\\pi k+\\frac{\\pi}{4}",
            &["$2\\sin u\\cos u=\\sin 2u$"],
        );
    }

    #[test]
    fn alternating_sums_and_quartic_integrals() {
        // Daily 12-27: the sum of f at its extrema, Σ f(π/4 + nπ), is
        // Σ 2(−1)ⁿ/(4n+1) = π/(2√2) + ln(1+√2)/√2 − 2.
        let r = solve_rows(
            &[
                "f\\left(x\\right)=\\frac{1}{x}\\sin^{-1}\\left(\\frac{1}{\\sqrt{2}}\\sin\\left(x\\right)+\\frac{1}{\\sqrt{2}}\\cos\\left(x\\right)\\right)",
                "\\sum_{n=1}^{\\infty}f\\left(\\frac{\\pi}{4}+n\\pi\\right)",
            ],
            &[],
        );
        let got = result_of(&r);
        assert!(got.contains("\\approx-0.266054025"), "{r:#}");
        assert!(!got.starts_with("\\approx"), "{r:#}");
        let n = notes(&r);
        assert!(n.iter().any(|s| s.contains("is a whole number")), "{n:#?}");
        assert!(n.iter().any(|s| s.contains("geometric series")), "{n:#?}");
        // Similar: Σ (−1)ⁿ/(3n+1) = (3 ln 2 + √3π)/9, and Leibniz's π/4.
        let r = solve_rows(&["\\sum_{n=0}^{\\infty}\\frac{(-1)^{n}}{3n+1}"], &[]);
        expect(&r, "\\frac{3\\ln\\left(2\\right)+\\sqrt{3}\\pi}{9}", &[]);
        let r = solve_rows(&["\\sum_{n=0}^{\\infty}\\frac{(-1)^{n}}{2n+1}"], &[]);
        expect(&r, "\\frac{\\pi}{4}", &[]);
        // ∫₀¹ 1/(1+t⁴) natively: x⁴ + 1 = (x² + √2x + 1)(x² − √2x + 1), and
        // the logs combine to 2√2 ln(√2 + 1).
        let r = solve_rows(&["\\int_{0}^{1}\\frac{1}{1+t^{4}}dt"], &[]);
        expect(
            &r,
            "\\frac{2\\sqrt{2}\\ln\\left(\\sqrt{2}+1\\right)+\\sqrt{2}\\pi}{8}",
            &[
                "Factor the bottom by completing the square",
                "Combine the logs",
            ],
        );
        assert!(!notes(&r).iter().any(|s| s.contains("Giac")), "{r:#}");
        let r = solve_rows(
            &["\\sqrt{2}\\ln\\left(4\\sqrt{2}+8\\right)-\\sqrt{2}\\ln\\left(8-4\\sqrt{2}\\right)"],
            &[],
        );
        expect(
            &r,
            "2\\sqrt{2}\\ln\\left(\\sqrt{2}+1\\right)",
            &["write what is inside as a square"],
        );
    }

    #[test]
    fn wave_on_a_half_line_with_an_end_row() {
        // Daily 12-21: u_tt = u_xx for x ≥ 0 with u_tt + 12u = 7u_x at x = 0:
        // u(ln 2, 2 ln 2) = 155/64 (d'Alembert on the whole line gave 147/64).
        let r = solve_rows(
            &[
                "\\frac{\\partial^{2}u}{\\partial t^{2}}=\\frac{\\partial^{2}u}{\\partial x^{2}}",
                "u(x,0)=3(1-e^{-x})^{2}",
                "u_{t}(x,0)=6e^{-x}(1-e^{-x})",
                "u_{tt}(0,t)+12u(0,t)=7u_{x}(0,t)",
                "u(\\ln(2),2\\ln(2))",
            ],
            &[],
        );
        expect(&r, "\\frac{155}{64}", &["There is a row for the end"]);
        // Similar, speed 2 and a Robin end u_x = u: H' + 2H = −2e^{−2t}.
        let r = solve_rows(
            &[
                "\\frac{\\partial^{2}u}{\\partial t^{2}}=4\\frac{\\partial^{2}u}{\\partial x^{2}}",
                "u(x,0)=e^{-x}",
                "u_{t}(x,0)=0",
                "u_{x}(0,t)=u(0,t)",
                "u(1,1)",
            ],
            &[],
        );
        expect(&r, "\\frac{1-e^{2}}{2e^{3}}", &[]);
    }

    #[test]
    fn principal_logs_degrees_dots_and_pole_bounds() {
        // Daily 12-23: Log² of −e^{2πix}(1−uv)/(1+uv) over the unit cube is
        // −π⁴/48, never 0 (the antiderivative jumped a branch cut).
        let r = solve_rows(
            &["\\int_{0}^{1}\\int_{0}^{1}\\int_{0}^{1}\\frac{\\ln\\left(-e^{2\\pi ix}\\frac{1-uv}{1+uv}\\right)^{2}}{1-u^{2}v^{2}}dxdudv"],
            &[],
        );
        expect(&r, "-\\frac{\\pi^{4}}{48}", &["principal logarithm"]);
        // Daily 12-27: the degree sign.
        let r = solve_rows(&["\\int_{0}^{180}\\sin\\left(x^{\\circ}\\right)dx"], &[]);
        expect(&r, "\\frac{360}{\\pi}", &[]);
        let r = solve_rows(&["\\sin\\left(30^{\\circ}\\right)"], &[]);
        expect(&r, "\\frac{1}{2}", &[]);
        // Daily 12-27: 1 + x + x² + … + x²⁰²⁶ reads, and the common factor
        // x²⁰²⁷ − 1 cancels: 2 − e.
        let r = solve_rows(
            &["\\int_{1}^{e}\\frac{x^{-1}-x^{2026}}{1+x+x^{2}+...+x^{2026}}dx"],
            &[],
        );
        expect(&r, "2-e", &["Cancel the common factor $x^{2027}-1$"]);
        let r = solve_rows(&["1+x+x^{2}+...+x^{5}"], &[]);
        expect(&r, "x^{5}+x^{4}+x^{3}+x^{2}+x+1", &[]);
        // Daily 12-21 and 12-27: tan(π/2) at a bound is a limit, giving 1.
        let r = solve_rows(
            &["\\int_{0}^{\\frac{\\pi}{2}}\\frac{\\ln\\left(1+\\tan\\left(x\\right)\\right)}{1+\\sin\\left(2x\\right)}dx"],
            &[],
        );
        expect(&r, "1", &["use its limit from inside the interval"]);
    }
}
