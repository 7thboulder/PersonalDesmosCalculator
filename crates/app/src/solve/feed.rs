//! Feeding a row to the solver: systems, ODE conditions and the rows it
//! reads.

use super::*;

/// `x' = f` (or `y' = g`) on row `id` with `y' = g` (or `x' = f`) on
/// another row: the system `(x', y') = (f, g)`, its start (x(0), y(0)) when
/// both rows start at t = 0, and the other row's LaTeX.
pub(super) fn pair_system(
    rows: &Value,
    id: u64,
    latex: &str,
) -> Option<(String, Option<String>, String)> {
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
pub(super) fn system_start(u: &str, others: &[String]) -> Option<(String, Vec<String>)> {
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
pub(super) enum Feed {
    /// Its solution, as a row defining y(x).
    Definition(String, Vec<symbolic::Step>),
    /// The row with its calls y(a), y'(a) worked out numerically, and
    /// whether each value was recognized as an exact number.
    Values(String, Vec<symbolic::Step>, bool),
    /// The row uses the solution, but there is none to use.
    Error(String),
}

/// Working in y and x shown in the letters typed.
pub(super) fn typed_steps(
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
pub(super) fn typed(latex: &str, letters: Option<&symbolic::feed::Letters>) -> String {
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
pub(super) fn ode_feed(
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
pub(super) fn unsolved_unknown(source: &str, others: &[String]) -> Option<String> {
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
                    // u(x) = … with a letter inside: a value row u(0) = 1
                    // or a piece u(t) = 1{−1 ≤ t ≤ 0} doesn't define u.
                    let d = compact(d).replace("\\left(", "(").replace("\\right)", ")");
                    let Some((left, right)) = d.split_once('=') else {
                        return false;
                    };
                    let arg = left
                        .strip_prefix(&format!("{u}("))
                        .and_then(|a| a.strip_suffix(')'));
                    arg.is_some_and(|a| a.len() == 1 && a.chars().all(|c| c.is_ascii_alphabetic()))
                        && !right.contains("\\{")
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
                if let Some(at) = shifted_call(&o, u) {
                    return Some(format!(
                        "The differential equation on another row takes {u} at ${at}$ as well as at its own point (a delay or functional equation), and Solve can't solve those yet"
                    ));
                }
                return Some(format!(
                    "{u} here is the solution of the differential equation on another row, which Solve couldn't solve exactly, and it can't work this out numerically from that row's starting point"
                ));
            }
        }
    }
    None
}

/// A row's initial point and derivatives, for a differential equation.
pub(super) fn initial_of(row: Option<&Value>) -> symbolic::Initial {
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
pub(super) fn seeds_latex(v: &Value) -> Option<String> {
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
pub(super) fn row_latex(r: &Value) -> Option<String> {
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
pub(super) fn solve_in(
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
pub(super) fn polished(mut report: symbolic::Report, others: &[String]) -> symbolic::Report {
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

/// In a compact differential equation row, a call of `u` at something other
/// than a lone letter, as y(t−1) or y(1/x): that argument.
fn shifted_call(row: &str, u: char) -> Option<String> {
    let r = row.replace("\\left(", "(").replace("\\right)", ")");
    let mut from = 0;
    while let Some(k) = r[from..].find(u).map(|k| k + from) {
        from = k + u.len_utf8();
        let lone = !r[..k].ends_with(|c: char| c.is_ascii_alphabetic() || c == '\\');
        let Some(rest) = r[from..].strip_prefix('(') else {
            continue;
        };
        if !lone {
            continue;
        }
        // The bracket's contents, nested brackets included.
        let mut depth = 1;
        let mut end = None;
        for (i, c) in rest.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let arg = &rest[..end?];
        if !(arg.len() == 1 && arg.chars().all(|c| c.is_ascii_alphabetic())) {
            return Some(arg.to_owned());
        }
    }
    None
}

/// x′ = …, y′ = … still on other rows (a system Solve didn't solve), and
/// this row uses x or y: they are the system's solution x(t), y(t), not
/// constants, so the row can't be worked out.
pub(super) fn unsolved_system(source: &str, others: &[String]) -> Option<String> {
    use graph_expr::ast::{Expr, Relation, Statement};
    let primed = |w: &str| {
        others.iter().any(|o| {
            matches!(graph_expr::parse(o), Ok(Statement::Relation(Expr::Var(v), Relation::Eq, _)) if v == w)
        })
    };
    if !(primed("x'") && primed("y'")) {
        return None;
    }
    let plain: String = source
        .replace("\\left(", "(")
        .replace("\\right)", ")")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let uses = plain.char_indices().any(|(k, c)| {
        (c == 'x' || c == 'y')
            && !plain[..k].ends_with(|p: char| p.is_ascii_alphabetic() || p == '\\')
            && !plain[k + 1..].starts_with(|p: char| p.is_ascii_alphabetic())
    });
    uses.then(|| {
        "x and y here are the solution x(t), y(t) of the system on the other rows, which Solve couldn't solve exactly, so this can't be worked out (they aren't constants)".to_owned()
    })
}
