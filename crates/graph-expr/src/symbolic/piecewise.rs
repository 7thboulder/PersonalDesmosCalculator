//! Piecewise definitions in Solve, `{x<0: -x, x}` (typed in the row or in a
//! function another row defines): each piece is worked out by the rest of
//! Solve on its own, and the answers are put back together by where each
//! piece holds. As in Desmos, the first piece whose condition holds is the
//! one used, and the last piece without a condition covers the rest.
//!
//! - Equations: each piece's solutions, kept only where that piece holds.
//! - f(a): the piece that holds at a.
//! - f'(a): the piece's derivative, or both one-sided ones at a join.
//! - Limits: the piece on each side, compared at a join.
//! - Definite integrals: split where the pieces change, then added.
//! - Derivatives and antiderivatives: one per piece, in the same brace;
//!   antiderivatives get constants that join them up.
//! - The definition itself: whether it joins up (and smoothly) at each
//!   point where the pieces change.

use super::convert::{to_sym, Defs};
use super::latex::{latex, name};
use super::sym::*;
use super::{choice, nice, run_inner, with_approx, Choice, Initial, Report, Steps};
use crate::ast::{Condition, Expr, Relation, Statement};

/// A stacked brace in some LaTeX: where it is and its pieces.
#[derive(Clone, Debug)]
struct Brace {
    start: usize,
    end: usize,
    /// (condition, value) in order; a piece with no condition is the rest.
    lines: Vec<(Option<String>, String)>,
}

/// One piece: its value, the condition (None for "otherwise") and that
/// condition read.
struct Case {
    cond: Option<String>,
    val: String,
    read: Option<Condition>,
}

/// The piecewise definition being worked on.
struct Pieces {
    v: String,
    cases: Vec<Case>,
    /// Where the conditions change, in order: (value, LaTeX).
    joins: Vec<(f64, String)>,
    /// In a row of `others` (by index), or in the source itself.
    row: Option<usize>,
    brace: Brace,
    /// The function the row defines, as `f`, when it defines one.
    func: Option<String>,
    /// Where each piece is the one used, as inequalities, when that can be
    /// worked out from the joins (x > 2 for the last piece of f).
    regions: Vec<Option<String>>,
}

fn is_condition(latex: &str) -> bool {
    latex.contains('<')
        || latex.contains('>')
        || latex.contains('=')
        || ["\\le", "\\ge", "\\ne", "\\lt", "\\gt"]
            .iter()
            .any(|c| latex.contains(c))
}

/// Splits a brace's inside at its top-level commas, and each piece at its
/// first top-level colon.
fn lines_of(src: &str) -> Vec<(Option<String>, String)> {
    let mut lines = Vec::new();
    let (mut cond, mut start, mut depth, mut nest) = (None::<String>, 0usize, 0i32, 0i32);
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                let rest = &src[i + 1..];
                let word: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .collect();
                match word.as_str() {
                    "left" | "begin" => nest += 1,
                    "right" | "end" => nest -= 1,
                    _ => {}
                }
                i += 1 + word.len().max(1);
                continue;
            }
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b',' if depth == 0 && nest == 0 => {
                lines.push((cond.take(), src[start..i].trim().to_owned()));
                start = i + 1;
            }
            b':' if depth == 0 && nest == 0 && cond.is_none() => {
                cond = Some(src[start..i].trim().to_owned());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    lines.push((cond, src[start..].trim().to_owned()));
    lines
}

/// The first piecewise brace in `latex`, outermost first.
fn find_brace(latex: &str) -> Option<Brace> {
    let mut from = 0;
    while let Some(at) = latex[from..].find("\\left\\{").map(|k| k + from) {
        let inner_start = at + "\\left\\{".len();
        // The matching \right, counting \left and \right in between.
        let mut nest = 1;
        let mut j = inner_start;
        let mut close = None;
        while j < latex.len() {
            let rest = &latex[j..];
            if rest.starts_with("\\left")
                && !rest[5..].starts_with(|c: char| c.is_ascii_alphabetic())
            {
                nest += 1;
                j += 5;
            } else if rest.starts_with("\\right")
                && !rest[6..].starts_with(|c: char| c.is_ascii_alphabetic())
            {
                nest -= 1;
                if nest == 0 {
                    close = Some(j);
                    break;
                }
                j += 6;
            } else {
                j += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        let close = close?;
        let lines = lines_of(&latex[inner_start..close]);
        let tail = &latex[close..];
        if tail.starts_with("\\right\\}")
            && lines
                .iter()
                .any(|(c, _)| c.as_deref().is_some_and(is_condition))
        {
            return Some(Brace {
                start: at,
                end: close + "\\right\\}".len(),
                lines,
            });
        }
        from = inner_start;
    }
    None
}

/// `latex` with the number `arg` put in for the letter `v`: bare where that
/// reads the same (x<0 at −3 is −3<0), in brackets otherwise (2x, x^2).
fn put_in(latex: &str, v: &str, arg: &str) -> String {
    let bare = arg.trim();
    let number = !bare.is_empty()
        && bare
            .trim_start_matches('-')
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.');
    let letter = name(v);
    let safe = number
        && latex.match_indices(letter.as_str()).all(|(i, _)| {
            let before = latex[..i].chars().next_back();
            let after = latex[i + letter.len()..].chars().next();
            !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == ')' || c == '}' || c == '.')
                && !after.is_some_and(|c| c == '^' || c == '!' || c.is_ascii_alphanumeric())
                && !(bare.starts_with('-') && before.is_some_and(|c| c == '-'))
        });
    if safe {
        super::replace_letter(latex, v, bare)
    } else {
        super::replace_letter(latex, v, &format!("\\left({arg}\\right)"))
    }
}

fn read_expr(latex: &str, defs: &Defs) -> Option<Sym> {
    match crate::parse(latex) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs).ok(),
        _ => None,
    }
}

impl Pieces {
    fn new(
        brace: Brace,
        row: Option<usize>,
        func: Option<String>,
        v: Option<String>,
        defs: &Defs,
    ) -> Option<Pieces> {
        let whole = format!("\\left\\{{{}\\right\\}}", {
            brace
                .lines
                .iter()
                .map(|(c, v)| match c {
                    Some(c) => format!("{c}:{v}"),
                    None => v.clone(),
                })
                .collect::<Vec<_>>()
                .join(",")
        });
        let Ok(Statement::Expr(Expr::Piecewise(branches, _))) = crate::parse(&whole) else {
            return None;
        };
        let mut reads = branches.into_iter().map(|(c, _)| c);
        let cases: Vec<Case> = brace
            .lines
            .iter()
            .map(|(c, val)| Case {
                cond: c.clone(),
                val: val.clone(),
                read: c.as_ref().and_then(|_| reads.next()),
            })
            .collect();
        // The variable: the function's own, or the one the conditions use.
        let v = v.or_else(|| {
            cases.iter().filter_map(|c| c.read.as_ref()).find_map(|c| {
                c.operands
                    .iter()
                    .filter_map(|o| to_sym(o, defs).ok())
                    .find_map(|s| s.names().into_iter().find(|n| !is_constant_name(n)))
            })
        })?;
        let mut joins: Vec<(f64, String)> = Vec::new();
        for c in cases.iter().filter_map(|c| c.read.as_ref()) {
            for o in &c.operands {
                let Ok(s) = to_sym(o, defs) else { continue };
                if !s.is_constant() {
                    continue;
                }
                let t = s.value();
                if t.is_finite() && !joins.iter().any(|(u, _)| (u - t).abs() < 1e-12) {
                    joins.push((t, latex(&nice(&s))));
                }
            }
        }
        joins.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut pw = Pieces {
            v,
            cases,
            joins,
            row,
            brace,
            func,
            regions: Vec::new(),
        };
        pw.regions = (0..pw.cases.len()).map(|k| pw.region(k, defs)).collect();
        Some(pw)
    }

    /// Where piece `k` is used, from which side of each join it holds on.
    fn region(&self, k: usize, defs: &Defs) -> Option<String> {
        let x = name(&self.v);
        let js = &self.joins;
        if js.is_empty() {
            return None;
        }
        // Open stretches and joins in order, as (join below, join above),
        // with whether piece k is used there. A join is (i, i).
        type Mark = (Option<usize>, Option<usize>, bool);
        let probe = |t: f64| self.active(t, defs) == Some(k);
        let mut marks: Vec<Mark> = vec![(None, Some(0), probe(js[0].0 - 1.0))];
        for i in 0..js.len() {
            marks.push((Some(i), Some(i), probe(js[i].0)));
            let hi = (i + 1 < js.len()).then_some(i + 1);
            let mid = match hi {
                Some(h) => (js[i].0 + js[h].0) / 2.0,
                None => js[i].0 + 1.0,
            };
            marks.push((Some(i), hi, probe(mid)));
        }
        let point = |m: Mark| m.0.is_some() && m.0 == m.1;
        // Each run of marks where k is used is one interval.
        let mut parts = Vec::new();
        let mut i = 0;
        while i < marks.len() {
            if !marks[i].2 {
                i += 1;
                continue;
            }
            let start = i;
            while i + 1 < marks.len() && marks[i + 1].2 {
                i += 1;
            }
            let (first, last) = (marks[start], marks[i]);
            let rel = |closed: bool| if closed { "\\le " } else { "<" };
            parts.push(match (first.0, last.1) {
                (None, None) => return Some(format!("\\text{{every }}{x}")),
                (Some(a), _) if start == i && point(first) => format!("{x}={}", js[a].1),
                (Some(a), None) => {
                    format!("{x}{}{}", if point(first) { "\\ge " } else { ">" }, js[a].1)
                }
                (None, Some(b)) => format!("{x}{}{}", rel(point(last)), js[b].1),
                (Some(a), Some(b)) => format!(
                    "{}{}{x}{}{}",
                    js[a].1,
                    rel(point(first)),
                    rel(point(last)),
                    js[b].1
                ),
            });
            i += 1;
        }
        (!parts.is_empty()).then(|| parts.join("\\text{ or }"))
    }

    /// Whether piece `k`'s condition holds at `t` (None if it can't be told).
    fn holds(&self, k: usize, t: f64, defs: &Defs) -> Option<bool> {
        let Some(c) = &self.cases[k].read else {
            return Some(true);
        };
        let vals: Vec<f64> = c
            .operands
            .iter()
            .map(|o| to_sym(o, defs).ok().map(|s| s.at(&self.v, t)))
            .collect::<Option<_>>()?;
        if vals.iter().any(|x| x.is_nan()) {
            return None;
        }
        let tol = 1e-12;
        Some(c.relations.iter().enumerate().all(|(i, r)| {
            let (a, b) = (vals[i], vals[i + 1]);
            match r {
                Relation::Lt => a < b - tol * b.abs().max(1.0),
                Relation::Gt => a > b + tol * b.abs().max(1.0),
                Relation::Le => a <= b + tol * b.abs().max(1.0),
                Relation::Ge => a >= b - tol * b.abs().max(1.0),
                Relation::Eq => (a - b).abs() <= 1e-9 * b.abs().max(1.0),
            }
        }))
    }

    /// The piece used at `t`: the first whose condition holds.
    fn active(&self, t: f64, defs: &Defs) -> Option<usize> {
        (0..self.cases.len()).find(|&k| self.holds(k, t, defs) == Some(true))
    }

    /// Piece `k` at the join `at` (LaTeX), exactly when it can be, and
    /// its slope there.
    fn exact_at(&self, k: usize, at: &str, defs: &Defs) -> Option<(Sym, Sym)> {
        let f = read_expr(&self.cases[k].val, defs)?;
        let c = read_expr(at, defs)?;
        let d = super::diff::derivative(&f, &self.v);
        Some((
            nice(&f.subs_var(&self.v, &c)),
            nice(&d.subs_var(&self.v, &c)),
        ))
    }

    fn value_at(&self, k: usize, t: f64, defs: &Defs) -> f64 {
        read_expr(&self.cases[k].val, defs).map_or(f64::NAN, |s| s.at(&self.v, t))
    }

    /// The LaTeX of `latex` (the source, or the row) with piece `k` in
    /// place of the brace.
    fn with_piece(&self, latex: &str, k: usize) -> String {
        format!(
            "{}\\left({}\\right){}",
            &latex[..self.brace.start],
            self.cases[k].val,
            &latex[self.brace.end..]
        )
    }

    /// What piece `k` looks like in place: the row that defines the
    /// function with it, or the source.
    fn shown(&self, source: &str, others: &[String], k: usize) -> String {
        let (latex, end) = match self.row {
            Some(i) => (
                others[i].as_str(),
                self.brace.end == others[i].trim_end().len(),
            ),
            None => (source, false),
        };
        if end {
            // The row's whole right side: no brackets needed.
            return format!("{}{}", &latex[..self.brace.start], self.cases[k].val);
        }
        self.with_piece(latex, k)
    }

    /// The source and rows with piece `k` in place of the brace.
    fn variant(&self, source: &str, others: &[String], k: usize) -> (String, Vec<String>) {
        match self.row {
            Some(i) => {
                let mut rows = others.to_vec();
                rows[i] = self.with_piece(&others[i], k);
                (source.to_owned(), rows)
            }
            None => (self.with_piece(source, k), others.to_vec()),
        }
    }

    /// "x<0" for a piece with a condition, and the words for the rest.
    fn where_text(&self, k: usize) -> String {
        match &self.cases[k].cond {
            Some(c) => format!("${c}$"),
            None if self.regions.get(k).is_some_and(Option::is_some) => {
                format!("${}$", self.regions[k].as_deref().unwrap_or(""))
            }
            None if self.cases.len() == 2 && self.cases[0].cond.is_some() => {
                format!("${}$ fails", self.cases[0].cond.as_deref().unwrap_or(""))
            }
            None => "no other condition holds".into(),
        }
    }

    fn f_name(&self) -> String {
        self.func.clone().unwrap_or_else(|| "f".into())
    }

    /// Nudges a little each side of `t`, short of any other join.
    fn eps(&self, t: f64) -> f64 {
        let mut gap = 1e-6 * t.abs().max(1.0);
        for (u, _) in &self.joins {
            let d = (u - t).abs();
            if d > 1e-12 {
                gap = gap.min(d / 4.0);
            }
        }
        gap
    }
}

/// The exact part of an answer: what is left of ≈.
fn exact_part(s: &str) -> String {
    s.split("\\approx").next().unwrap_or(s).trim().to_owned()
}

/// A report's answer as a number, when it is one.
fn number_of(report: &Report, defs: &Defs) -> Option<(f64, String)> {
    let text = report
        .answer
        .clone()
        .or_else(|| report.result.as_deref().map(exact_part))?;
    let text = text
        .rsplit_once('=')
        .map_or(text.as_str(), |(_, r)| r)
        .trim()
        .to_owned();
    let s = read_expr(&text, defs)?;
    s.is_constant().then(|| (s.value(), text))
}

fn sub_run(source: &str, rows: &[String], op: Option<&str>, initial: &Initial) -> Report {
    run_inner(source, rows, op, initial)
}

/// Finds the piecewise definition the source works on, if any.
fn locate(source: &str, others: &[String], defs: &Defs) -> Option<Pieces> {
    if let Some(brace) = find_brace(source) {
        // A row that defines the function or y: its own variable.
        let lhs = source[..brace.start].trim();
        let (func, v) = match lhs.strip_suffix('=').map(str::trim).map(crate::parse) {
            Some(Ok(Statement::Expr(Expr::Apply(f, args)))) => match args.as_slice() {
                [Expr::Var(x)] => (Some(f), Some(x.clone())),
                _ => (None, None),
            },
            _ => (None, None),
        };
        return Pieces::new(brace, None, func, v, defs);
    }
    // A function another row defines piecewise, used in the source.
    let used = |f: &str| match crate::parse(source) {
        Ok(st) => {
            let mut found = false;
            let mut look = |e: &Expr| {
                e.walk(&mut |t| match t {
                    Expr::Apply(g, _) | Expr::Prime(g, _, _) if g == f => found = true,
                    _ => {}
                })
            };
            match &st {
                Statement::Expr(e) => look(e),
                Statement::Relation(a, _, b) => {
                    look(a);
                    look(b);
                }
                _ => {}
            }
            found
        }
        Err(_) => source.contains(f),
    };
    for (i, row) in others.iter().enumerate() {
        let Ok(Statement::Relation(Expr::Apply(f, args), Relation::Eq, Expr::Piecewise(..))) =
            crate::parse(row)
        else {
            continue;
        };
        let [Expr::Var(x)] = args.as_slice() else {
            continue;
        };
        if !used(&f) {
            continue;
        }
        let brace = find_brace(row)?;
        return Pieces::new(brace, Some(i), Some(f), Some(x.clone()), defs);
    }
    None
}

/// Solve on a row with a piecewise definition in it, or using one.
pub(super) fn run(
    source: &str,
    others: &[String],
    defs: &Defs,
    op: Option<&str>,
    initial: &Initial,
) -> Option<Report> {
    if !source.contains("\\left\\{") && !others.iter().any(|r| r.contains("\\left\\{")) {
        return None;
    }
    // Transforms read pieces themselves.
    if op.is_some_and(super::fourier::is_fourier_op) {
        return None;
    }
    let pw = locate(source, others, defs)?;
    // A piecewise function only called at numbers, as f(−2): each call
    // takes the piece that holds there (see convert).
    if pw.row.is_some() && !source.contains("\\left\\{") {
        if let Ok(crate::ast::Statement::Expr(e)) = crate::parse(source) {
            if super::convert::to_sym(&e, defs).is_ok_and(|s| s.is_constant()) {
                return None;
            }
        }
    }
    // A function defined by itself, f(n) = {n=0: 1, 2f(n−1)+1}, is a
    // recurrence, which Solve reads on its own.
    if let Some(f) = &pw.func {
        if pw.cases.iter().any(|c| !find_calls(&c.val, f).is_empty()) {
            return None;
        }
    }
    // A brace on its own is offered its Fourier transform first, as before.
    if op.is_none()
        && pw.row.is_none()
        && source[..pw.brace.start].trim().is_empty()
        && pw.brace.end == source.trim_end().len()
    {
        return None;
    }
    let mut st = Steps::new();
    let mut report = Report::default();
    let done = if pw.row.is_none()
        && pw.brace.end == source.trim_end().len()
        && is_definition(source, &pw)
    {
        definition(source, others, defs, op, initial, &pw, &mut st, &mut report)
    } else if let Some(r) = calls(source, others, defs, op, initial, &pw, &mut st) {
        r.map(|r| {
            report.op = r.op.clone();
            report.choices = r.choices.clone();
            (r.result.unwrap_or_default(), r.answer)
        })
    } else if source.trim_start().starts_with("\\lim") {
        report.op = "limit".into();
        report.choices = vec![choice("limit", "Take the limit")];
        limit(source, others, defs, initial, &pw, &mut st)
    } else if let Some(bounds) = integral_bounds(source) {
        report.op = "calc".into();
        report.choices = vec![choice("calc", "Integrate")];
        definite(source, others, defs, initial, &pw, bounds, &mut st)
    } else {
        each_piece(source, others, defs, op, initial, &pw, &mut st, &mut report)
    };
    match done {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(e) => report.error = Some(e),
    }
    report.steps = st.into_steps();
    Some(report)
}

/// `f(x) = {…}` or `y = {…}`, or the brace alone.
fn is_definition(source: &str, pw: &Pieces) -> bool {
    let lhs = source[..pw.brace.start].trim();
    lhs.is_empty() || lhs == "y=" || pw.func.is_some()
}

fn piece_header(pw: &Pieces, k: usize) -> String {
    let what = match &pw.func {
        Some(f) => format!(
            "${}\\left({}\\right)={}$",
            name(f),
            name(&pw.v),
            pw.cases[k].val
        ),
        None => format!("the piece is ${}$", pw.cases[k].val),
    };
    format!("Where {}, {what}", pw.where_text(k))
}

/// The brace again, with `vals` in place of the pieces' values.
fn brace_with(pw: &Pieces, vals: &[String]) -> String {
    let parts: Vec<String> = pw
        .cases
        .iter()
        .zip(vals)
        .map(|(c, v)| match &c.cond {
            Some(c) => format!("{c}:{v}"),
            None => v.clone(),
        })
        .collect();
    format!("\\left\\{{{}\\right\\}}", parts.join(","))
}

/// The definition row: how the pieces meet, or its derivative or integral.
#[allow(clippy::too_many_arguments)]
fn definition(
    source: &str,
    others: &[String],
    defs: &Defs,
    op: Option<&str>,
    initial: &Initial,
    pw: &Pieces,
    st: &mut Steps,
    report: &mut Report,
) -> super::Done {
    let x = name(&pw.v);
    let xv = pw.v.trim_start_matches('\\');
    report.choices = vec![
        choice("piecewise", "Check where it joins up"),
        choice(&format!("diff:{}", pw.v), &format!("d/d{xv}")),
        choice(&format!("int:{}", pw.v), &format!("∫ d{xv}")),
    ];
    report.choices.extend(super::fourier::choices(&pw.v));
    let op = op.unwrap_or("piecewise");
    report.op = op.to_owned();
    // Only joins, d/dx and ∫ are worked here: anything else (curve
    // analysis, say) must not come back as an integral.
    if !(op == "piecewise" || op.starts_with("diff") || op.starts_with("int")) {
        return Err(format!(
            "{} isn't worked out for piecewise definitions yet: choose d/d{xv}, \u{222b} d{xv} or Check where it joins up",
            if op == "analyze" { "Curve analysis" } else { "This" }
        ));
    }
    if op != "piecewise" {
        // Each piece on its own: d/dx (piece) or ∫ (piece) dx.
        let alone = source[pw.brace.start..pw.brace.end].to_owned();
        let x = name(&pw.v);
        let (src, end) = if op.starts_with("diff") {
            let head = format!("\\frac{{d}}{{d{x}}}");
            (format!("{head}{alone}"), head.len() + alone.len())
        } else {
            (format!("\\int {alone}d{x}"), "\\int ".len() + alone.len())
        };
        let moved = Pieces {
            brace: Brace {
                start: end - alone.len(),
                end,
                lines: pw.brace.lines.clone(),
            },
            v: pw.v.clone(),
            cases: pw
                .cases
                .iter()
                .map(|c| Case {
                    cond: c.cond.clone(),
                    val: c.val.clone(),
                    read: c.read.clone(),
                })
                .collect(),
            joins: pw.joins.clone(),
            row: None,
            func: pw.func.clone(),
            regions: pw.regions.clone(),
        };
        let mut sub = Report::default();
        let done = each_piece(&src, others, defs, None, initial, &moved, st, &mut sub);
        return done;
    }
    let f = pw.f_name();
    st.push("Start with", source.to_owned());
    let mut gaps = Vec::new();
    let mut corners = Vec::new();
    for (t, at) in &pw.joins {
        let e = pw.eps(*t);
        let (Some(left), Some(right)) = (pw.active(t - e, defs), pw.active(t + e, defs)) else {
            continue;
        };
        if left == right {
            continue;
        }
        let ex_l = pw.exact_at(left, at, defs);
        let ex_r = pw.exact_at(right, at, defs);
        let here_k = pw.active(*t, defs);
        let show = |k: usize, ex: &Option<(Sym, Sym)>| match ex {
            Some((v, _)) => latex(v),
            None => crate::format::value_latex(pw.value_at(k, *t, defs)),
        };
        let from_left = pw.value_at(left, *t, defs);
        let from_right = pw.value_at(right, *t, defs);
        let here = here_k.map(|k| pw.value_at(k, *t, defs));
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        let joined = same(from_left, from_right) && here.is_some_and(|h| same(h, from_left));
        st.push(
            format!(
                "At ${x}={at}$: from the left ${}$ tends to ${}$, from the right ${}$ tends to ${}${}",
                pw.cases[left].val,
                show(left, &ex_l),
                pw.cases[right].val,
                show(right, &ex_r),
                match here_k {
                    Some(k) => format!(
                        ", and ${}({at})={}$",
                        name(&f),
                        show(k, &pw.exact_at(k, at, defs))
                    ),
                    None => format!(", and ${}({at})$ is undefined", name(&f)),
                }
            ),
            "",
        );
        if !joined {
            st.push(
                format!("So ${}$ is not continuous at ${x}={at}$", name(&f)),
                "",
            );
            gaps.push(at.clone());
            continue;
        }
        // Slopes either side, to see a corner.
        let (Some((_, sl)), Some((_, sr))) = (&ex_l, &ex_r) else {
            continue;
        };
        let (dl, dr) = (sl.value(), sr.value());
        if same(dl, dr) {
            st.push(
                format!(
                    "Both pieces have slope ${}$ there, so ${}$ is continuous and smooth at ${x}={at}$",
                    latex(sl),
                    name(&f)
                ),
                "",
            );
        } else {
            st.push(
                format!(
                    "The pieces meet with slopes ${}$ and ${}$: continuous, but a corner, so ${}$ has no derivative at ${x}={at}$",
                    latex(sl),
                    latex(sr),
                    name(&f)
                ),
                "",
            );
            corners.push(at.clone());
        }
    }
    let list = |v: &[String]| {
        v.iter()
            .map(|a| format!("{x}={a}"))
            .collect::<Vec<_>>()
            .join(",\\ ")
    };
    let result = if !gaps.is_empty() {
        format!("\\text{{not continuous at }}{}", list(&gaps))
    } else if !corners.is_empty() {
        format!("\\text{{continuous; no derivative at }}{}", list(&corners))
    } else {
        "\\text{continuous where the pieces meet}".into()
    };
    st.push("So", result.clone());
    Ok((result, None))
}

/// Calls f(a), f'(a) with numbers: the piece that holds there.
#[allow(clippy::type_complexity)]
fn calls(
    source: &str,
    others: &[String],
    defs: &Defs,
    op: Option<&str>,
    initial: &Initial,
    pw: &Pieces,
    st: &mut Steps,
) -> Option<Result<Report, String>> {
    let f = pw.func.clone()?;
    pw.row?;
    // Each call: (start, end, primes, argument LaTeX).
    let found = find_calls(source, &f);
    if found.is_empty() {
        return None;
    }
    let mut points = Vec::new();
    for (_, _, _, arg) in &found {
        let s = read_expr(arg, defs)?;
        if !s.is_constant() {
            return None;
        }
        points.push(s.value());
    }
    let x = name(&pw.v);
    let fname = name(&f);
    let mut out = String::new();
    let mut last = 0;
    let mut prime_case: Option<usize> = None;
    for ((start, end, primes, arg), t) in found.iter().zip(&points) {
        out.push_str(&source[last..*start]);
        last = *end;
        let e = pw.eps(*t);
        let at_join = pw.joins.iter().any(|(u, _)| (u - t).abs() < 1e-12);
        if *primes == 0 {
            let Some(k) = pw.active(*t, defs) else {
                return Some(Err(format!(
                    "${fname}$ is undefined at ${x}={arg}$: no piece covers it"
                )));
            };
            let because = match &pw.cases[k].cond {
                Some(c) => format!("${}$ holds", put_in(c, &pw.v, arg)),
                None => format!("no condition holds at ${x}={arg}$"),
            };
            st.push(
                format!(
                    "Since {because}, ${fname}({arg})$ uses the piece ${}$",
                    pw.cases[k].val
                ),
                format!(
                    "{fname}\\left({arg}\\right)={}",
                    put_in(&pw.cases[k].val, &pw.v, arg)
                ),
            );
            out.push_str(&format!(
                "\\left({}\\right)",
                super::replace_letter(&pw.cases[k].val, &pw.v, &format!("\\left({arg}\\right)"))
            ));
            continue;
        }
        let (Some(left), Some(right)) = (pw.active(t - e, defs), pw.active(t + e, defs)) else {
            return Some(Err(format!("${fname}$ is undefined near ${x}={arg}$")));
        };
        if at_join && left != right {
            return Some(derivative_at_join(
                source, others, defs, initial, pw, &found[0], *t, left, right, st,
            ));
        }
        if prime_case.is_some_and(|k| k != left) {
            return None;
        }
        prime_case = Some(left);
        out.push_str(&source[*start..*end]);
    }
    out.push_str(&source[last..]);
    let rows = match prime_case {
        Some(k) => {
            st.push(piece_header(pw, k), "");
            pw.variant(source, others, k).1
        }
        None => others.to_vec(),
    };
    let r = sub_run(&out, &rows, op, initial);
    if let Some(e) = r.error.clone() {
        return Some(Err(e));
    }
    for s in &r.steps {
        st.push(s.note.clone(), s.latex.clone());
    }
    Some(Ok(r))
}

/// f(…), f'(…) and f''(…) calls in the LaTeX: (start, end, primes, argument).
fn find_calls(latex: &str, f: &str) -> Vec<(usize, usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(at) = latex[i..].find(f).map(|k| k + i) {
        i = at + f.len();
        let before = latex[..at].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphabetic() || c == '\\') {
            continue;
        }
        let mut j = i;
        let mut primes = 0;
        while latex[j..].starts_with('\'') {
            primes += 1;
            j += 1;
        }
        if !latex[j..].starts_with("\\left(") {
            continue;
        }
        let open = j + "\\left(".len();
        let mut nest = 1;
        let mut k = open;
        while k < latex.len() {
            let rest = &latex[k..];
            if rest.starts_with("\\left") {
                nest += 1;
                k += 5;
            } else if rest.starts_with("\\right") {
                nest -= 1;
                if nest == 0 {
                    break;
                }
                k += 6;
            } else {
                k += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        if k >= latex.len() || !latex[k..].starts_with("\\right)") {
            continue;
        }
        let end = k + "\\right)".len();
        out.push((at, end, primes, latex[open..k].to_owned()));
        i = end;
    }
    out
}

/// f'(a) where two pieces meet: both one-sided derivatives.
#[allow(clippy::too_many_arguments)]
fn derivative_at_join(
    source: &str,
    others: &[String],
    defs: &Defs,
    initial: &Initial,
    pw: &Pieces,
    call: &(usize, usize, usize, String),
    t: f64,
    left: usize,
    right: usize,
    st: &mut Steps,
) -> Result<Report, String> {
    let x = name(&pw.v);
    let f = name(&pw.f_name());
    let arg = &call.3;
    st.push(
        format!("${x}={arg}$ is where two pieces meet, so take the derivative from each side"),
        "",
    );
    // Continuous there first: no derivative across a jump.
    let l0 = pw.value_at(left, t, defs);
    let r0 = pw.value_at(right, t, defs);
    let here = pw.active(t, defs).map(|k| pw.value_at(k, t, defs));
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
    let mut report = Report {
        op: "calc".into(),
        choices: vec![choice("calc", "Work it out")],
        ..Report::default()
    };
    if !(same(l0, r0) && here.is_some_and(|h| same(h, l0))) {
        st.push(
            format!(
                "The pieces give ${}$ and ${}$ there: ${f}$ jumps, so it has no derivative at ${x}={arg}$",
                crate::format::value_latex(l0),
                crate::format::value_latex(r0)
            ),
            "",
        );
        report.result = Some(format!("{f}'\\left({arg}\\right)\\text{{ does not exist}}"));
        return Ok(report);
    }
    let mut sides = Vec::new();
    for (k, side) in [(left, "left"), (right, "right")] {
        st.push(format!("From the {side}, use ${}$", pw.cases[k].val), "");
        let (src, rows) = pw.variant(source, others, k);
        let r = sub_run(&src, &rows, None, initial);
        if let Some(e) = r.error {
            return Err(e);
        }
        for s in &r.steps {
            st.push(s.note.clone(), s.latex.clone());
        }
        let Some((v, text)) = number_of(&r, defs) else {
            return Err("Solve couldn't work out the one-sided derivatives".into());
        };
        sides.push((v, text));
    }
    if same(sides[0].0, sides[1].0) {
        let result = sides[0].1.clone();
        st.push(
            format!("Both sides give ${}$, so the derivative exists", result),
            format!("{f}'\\left({arg}\\right)={result}"),
        );
        report.result = Some(result.clone());
        report.answer = Some(result);
    } else {
        st.push(
            format!(
                "The sides give ${}$ and ${}$, which differ: a corner",
                sides[0].1, sides[1].1
            ),
            "",
        );
        report.result = Some(format!("{f}'\\left({arg}\\right)\\text{{ does not exist}}"));
    }
    Ok(report)
}

/// `\lim_{x\to a}` of something with pieces.
fn limit(
    source: &str,
    others: &[String],
    defs: &Defs,
    initial: &Initial,
    pw: &Pieces,
    st: &mut Steps,
) -> super::Done {
    let (var, target, side, sub_end) =
        limit_parts(source).ok_or("Solve couldn't read this limit")?;
    if var != pw.v && name(&var) != name(&pw.v) {
        return Err("Solve takes limits of piecewise definitions in their own variable".into());
    }
    st.push("Take the limit", source.to_owned());
    let x = name(&pw.v);
    let t = if target == "\\infty" || target == "+\\infty" {
        f64::INFINITY
    } else if target == "-\\infty" {
        f64::NEG_INFINITY
    } else {
        read_expr(&target, defs)
            .filter(Sym::is_constant)
            .map(|s| s.value())
            .ok_or("Solve couldn't read the point of the limit")?
    };
    let run_case = |k: usize, src: &str, st: &mut Steps| -> Result<(f64, String, String), String> {
        let (s, rows) = match pw.row {
            Some(_) => (src.to_owned(), pw.variant(src, others, k).1),
            None => pw.variant(src, others, k),
        };
        let r = sub_run(&s, &rows, None, initial);
        if let Some(e) = r.error {
            return Err(e);
        }
        for s in r.steps.iter().skip(1) {
            st.push(s.note.clone(), s.latex.clone());
        }
        let result = r.result.unwrap_or_default();
        let exact = exact_part(&result);
        let value = match exact.as_str() {
            "\\infty" => f64::INFINITY,
            "-\\infty" => f64::NEG_INFINITY,
            e => read_expr(e, defs)
                .filter(Sym::is_constant)
                .map_or(f64::NAN, |s| s.value()),
        };
        Ok((value, exact, result))
    };
    if t.is_infinite() {
        let far = pw.joins.iter().map(|j| j.0.abs()).fold(1.0, f64::max) * 10.0 + 1e3;
        let k = pw
            .active(far * t.signum(), defs)
            .ok_or("No piece covers that far out")?;
        st.push(format!("Far out, {}", lower(&piece_header(pw, k))), "");
        let (_, _, result) = run_case(k, source, st)?;
        return Ok((result, None));
    }
    let e = pw.eps(t);
    let left = pw.active(t - e, defs);
    let right = pw.active(t + e, defs);
    match side {
        Some('+') | Some('-') => {
            let k =
                if side == Some('+') { right } else { left }.ok_or("No piece covers that side")?;
            st.push(
                format!(
                    "Near ${x}={target}$ on that side, {}",
                    lower(&piece_header(pw, k))
                ),
                "",
            );
            let (_, _, result) = run_case(k, source, st)?;
            Ok((result, None))
        }
        _ => {
            let (Some(l), Some(r)) = (left, right) else {
                return Err("No piece covers both sides of the point".into());
            };
            if l == r {
                st.push(
                    format!("Near ${x}={target}$, {}", lower(&piece_header(pw, l))),
                    "",
                );
                let (_, _, result) = run_case(l, source, st)?;
                return Ok((result, None));
            }
            st.push(
                format!(
                    "${x}={target}$ is where two pieces meet, so take the limit from each side"
                ),
                "",
            );
            let one_sided = |c: char| format!("{}^{c}{}", &source[..sub_end], &source[sub_end..]);
            st.push(format!("From the left, use ${}$", pw.cases[l].val), "");
            let (lv, lt, _) = run_case(l, &one_sided('-'), st)?;
            st.push(format!("From the right, use ${}$", pw.cases[r].val), "");
            let (rv, rt, _) = run_case(r, &one_sided('+'), st)?;
            let same = lv == rv || (lv - rv).abs() <= 1e-9 * lv.abs().max(rv.abs()).max(1.0);
            if same {
                st.push(
                    format!("Both sides give ${lt}$, so the limit is ${lt}$"),
                    "",
                );
                let v = read_expr(&lt, defs).map_or(lt.clone(), |s| with_approx(&s));
                Ok((v, None))
            } else {
                st.push(
                    format!("The left gives ${lt}$ and the right ${rt}$, which differ"),
                    "",
                );
                Ok(("\\text{the limit does not exist}".into(), None))
            }
        }
    }
}

fn lower(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// `\lim_{x\to a}`: the variable, the point, which side, and where the
/// point ends (to add ^+ or ^-).
fn limit_parts(source: &str) -> Option<(String, String, Option<char>, usize)> {
    let s = source.trim_start();
    let lead = source.len() - s.len();
    let rest = s.strip_prefix("\\lim_")?;
    if !rest.starts_with('{') {
        return None;
    }
    let (inner, _) = group(rest)?;
    let inner = inner.as_str();
    let start = lead + "\\lim_{".len();
    let arrow = ["\\to", "\\rightarrow", "\\longrightarrow"]
        .iter()
        .find_map(|a| inner.find(a).map(|i| (i, a.len())))?;
    let var = inner[..arrow.0].trim().to_owned();
    let mut target = inner[arrow.0 + arrow.1..].trim().to_owned();
    let mut side = None;
    for (suffix, c) in [("^{+}", '+'), ("^+", '+'), ("^{-}", '-'), ("^-", '-')] {
        if let Some(t) = target.strip_suffix(suffix) {
            target = t.trim().to_owned();
            side = Some(c);
            break;
        }
    }
    let var = match crate::parse(&var) {
        Ok(Statement::Expr(Expr::Var(v))) => v,
        _ => var,
    };
    Some((var, target, side, start + inner.len()))
}

/// `\int_{a}^{b}`: the bounds' LaTeX and where they end.
fn integral_bounds(source: &str) -> Option<(String, String, usize, usize)> {
    let s = source.trim_start();
    let lead = source.len() - s.len();
    let rest = s.strip_prefix("\\int_")?;
    let (lo, used) = group(rest)?;
    let after = rest[used..].strip_prefix('^')?;
    let (hi, used2) = group(after)?;
    let start = lead + "\\int_".len();
    let end = start + used + 1 + used2;
    Some((lo, hi, start, end))
}

/// A braced group or one character: its inside and its length.
fn group(s: &str) -> Option<(String, usize)> {
    if let Some(r) = s.strip_prefix('{') {
        let mut depth = 1;
        for (i, c) in r.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((r[..i].to_owned(), i + 2));
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    if let Some(r) = s.strip_prefix('\\') {
        let word: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        return Some((format!("\\{word}"), word.len() + 1));
    }
    let c = s.chars().next()?;
    Some((c.to_string(), c.len_utf8()))
}

fn bound_value(latex: &str, defs: &Defs) -> Option<f64> {
    match latex.trim() {
        "\\infty" | "+\\infty" => Some(f64::INFINITY),
        "-\\infty" => Some(f64::NEG_INFINITY),
        l => read_expr(l, defs)
            .filter(Sym::is_constant)
            .map(|s| s.value()),
    }
}

/// A definite integral: split where the pieces change, then added.
fn definite(
    source: &str,
    others: &[String],
    defs: &Defs,
    initial: &Initial,
    pw: &Pieces,
    (lo, hi, start, end): (String, String, usize, usize),
    st: &mut Steps,
) -> super::Done {
    let a =
        bound_value(&lo, defs).ok_or("Solve needs number bounds to split a piecewise integral")?;
    let b =
        bound_value(&hi, defs).ok_or("Solve needs number bounds to split a piecewise integral")?;
    if a >= b {
        return Err("Solve splits piecewise integrals with the lower bound first".into());
    }
    // The stretches between joins, each with its piece.
    let mut cuts: Vec<(f64, String)> = vec![(a, lo.clone())];
    for (t, l) in &pw.joins {
        if *t > a && *t < b {
            cuts.push((*t, l.clone()));
        }
    }
    cuts.push((b, hi.clone()));
    let mut parts: Vec<(String, String, usize)> = Vec::new();
    for w in cuts.windows(2) {
        let (p, q) = (w[0].0, w[1].0);
        let mid = match (p.is_finite(), q.is_finite()) {
            (true, true) => (p + q) / 2.0,
            (false, true) => q - 1.0,
            (true, false) => p + 1.0,
            _ => 0.0,
        };
        let k = pw.active(mid, defs).ok_or_else(|| {
            format!(
                "No piece covers ${}$ near ${}$",
                name(&pw.v),
                crate::format::value_latex(mid)
            )
        })?;
        match parts.last_mut() {
            Some(last) if last.2 == k => last.1 = w[1].1.clone(),
            _ => parts.push((w[0].1.clone(), w[1].1.clone(), k)),
        }
    }
    // The bounds come before any brace, so their place is the same once a
    // piece is put in.
    let rebound_in = |latex: &str, p: &str, q: &str| {
        format!("{}{{{p}}}^{{{q}}}{}", &latex[..start], &latex[end..])
    };
    let rebound = |p: &str, q: &str| rebound_in(source, p, q);
    st.push("Start with", source.to_owned());
    if parts.len() > 1 {
        let split: Vec<String> = parts.iter().map(|(p, q, _)| rebound(p, q)).collect();
        st.push(
            "Split the integral where the pieces change",
            format!("{}={}", source, split.join("+")),
        );
    }
    let mut values = Vec::new();
    for (p, q, k) in &parts {
        st.push(
            format!("From ${p}$ to ${q}$, {}", lower(&piece_header(pw, *k))),
            "",
        );
        let (src, rows) = pw.variant(source, others, *k);
        let src = rebound_in(&src, p, q);
        let r = sub_run(&src, &rows, None, initial);
        if let Some(e) = r.error {
            return Err(e);
        }
        for s in &r.steps {
            st.push(s.note.clone(), s.latex.clone());
        }
        let value = r
            .answer
            .clone()
            .or_else(|| r.result.as_deref().map(exact_part))
            .ok_or("Solve couldn't work out one of the pieces")?;
        values.push(value);
    }
    if values.len() == 1 {
        let v = values.remove(0);
        let shown = read_expr(&v, defs).map_or(v.clone(), |s| with_approx(&s));
        return Ok((shown, Some(v)));
    }
    let sum = values
        .iter()
        .map(|v| format!("\\left({v}\\right)"))
        .collect::<Vec<_>>()
        .join("+");
    let total = sub_run(&sum, others, Some("simplify"), initial);
    let exact = total
        .answer
        .clone()
        .or_else(|| total.result.as_deref().map(exact_part))
        .unwrap_or_else(|| sum.clone());
    st.push("Add the pieces", format!("{}={}", values.join("+"), exact));
    let shown = read_expr(&exact, defs).map_or(exact.clone(), |s| with_approx(&s));
    Ok((shown, Some(exact)))
}

/// Anything else: each piece on its own. Equations keep the solutions in
/// their own piece; expressions in the variable go back in the brace.
#[allow(clippy::too_many_arguments)]
fn each_piece(
    source: &str,
    others: &[String],
    defs: &Defs,
    op: Option<&str>,
    initial: &Initial,
    pw: &Pieces,
    st: &mut Steps,
    report: &mut Report,
) -> super::Done {
    let x = name(&pw.v);
    let mut reports = Vec::new();
    for k in 0..pw.cases.len() {
        let (src, rows) = pw.variant(source, others, k);
        let r = sub_run(&src, &rows, op, initial);
        reports.push((k, src, rows, r));
    }
    // A piece with no unknown left, as 4 = 1, holds everywhere or nowhere.
    let solving_any = reports
        .iter()
        .any(|(_, _, _, r)| r.error.is_none() && r.op.starts_with("solve"));
    for (_, src, rows, r) in reports.iter_mut() {
        if r.error.is_none() || !solving_any {
            continue;
        }
        if let Some(holds) = constant_equation(src, &Defs::from_rows(rows), pw) {
            r.error = None;
            r.op = "solve".into();
            r.answer = None;
            r.result = Some(if holds {
                format!("\\text{{every }}{}", name(&pw.v))
            } else {
                "\\text{no solution}".into()
            });
            r.steps = vec![];
        }
    }
    if let Some(e) = reports.iter().find_map(|(_, _, _, r)| r.error.clone()) {
        return Err(e);
    }
    let (_, _, first) = reports
        .iter()
        .map(|(k, s, _, r)| (k, s, r))
        .find(|(_, _, r)| r.op.len() > "solve".len() || !r.op.starts_with("solve"))
        .unwrap_or((&reports[0].0, &reports[0].1, &reports[0].3));
    report.op = first.op.clone();
    report.choices = first.choices.clone();
    if !report.choices.iter().any(|c| c.op == report.op) && !report.op.is_empty() {
        report.choices.insert(
            0,
            Choice {
                op: report.op.clone(),
                label: "Solve".into(),
            },
        );
    }
    let results: Vec<String> = reports
        .iter()
        .map(|(_, _, _, r)| r.result.clone().unwrap_or_default())
        .collect();
    let solving = report.op.starts_with("solve");
    if solving {
        if results
            .iter()
            .any(|r| r.contains('<') || r.contains('>') || r.contains("\\le") || r.contains("\\ge"))
        {
            return Err("Solve can't do inequalities with piecewise definitions yet; it can solve equations with them".into());
        }
        st.push(format!("Solve for ${x}$ in each piece"), source.to_owned());
        let mut kept: Vec<(f64, String)> = Vec::new();
        let mut regions: Vec<String> = Vec::new();
        for (k, _, _, r) in &reports {
            st.push(piece_header(pw, *k), pw.shown(source, others, *k));
            for s in r.steps.iter().skip(1) {
                st.push(s.note.clone(), s.latex.clone());
            }
            let result = r.result.clone().unwrap_or_default();
            if result.contains("\\text{every") {
                st.push(format!("Every ${x}$ in this piece works"), "");
                regions.push(match (&pw.regions[*k], &pw.cases[*k].cond) {
                    (Some(r), _) => r.clone(),
                    (None, Some(c)) => c.clone(),
                    (None, None) => {
                        format!("\\text{{where {}}}", pw.where_text(*k).replace('$', ""))
                    }
                });
                continue;
            }
            let Some(answer) = r.answer.clone() else {
                if !result.contains("no") {
                    return Err(
                        "Solve couldn't check this piece's solutions against its condition".into(),
                    );
                }
                continue;
            };
            let values = answer
                .rsplit_once('=')
                .map_or(answer.as_str(), |(_, v)| v)
                .trim();
            let list = match values
                .strip_prefix("\\left[")
                .and_then(|s| s.strip_suffix("\\right]"))
            {
                Some(inner) => super::split_top(inner),
                None => vec![values.to_owned()],
            };
            for v in list {
                let Some(t) = read_expr(&v, defs)
                    .filter(Sym::is_constant)
                    .map(|s| s.value())
                else {
                    continue;
                };
                if pw.active(t, defs) == Some(*k) {
                    st.push(format!("${x}={v}$ is in this piece, so keep it"), "");
                    if !kept.iter().any(|(u, _)| (u - t).abs() < 1e-12) {
                        kept.push((t, v));
                    }
                } else {
                    let why = match (pw.holds(*k, t, defs), pw.active(t, defs)) {
                        (Some(true), Some(j)) => {
                            format!("is covered by the earlier piece for {}", pw.where_text(j))
                        }
                        _ => format!("isn't where this piece holds ({})", pw.where_text(*k)),
                    };
                    st.push(format!("${x}={v}$ {why}, so drop it"), "");
                }
            }
        }
        kept.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut shown: Vec<String> = kept
            .iter()
            .map(|(_, v)| {
                let s = read_expr(v, defs).map_or(v.clone(), |s| with_approx(&s));
                format!("{x}={s}")
            })
            .collect();
        shown.extend(regions.iter().cloned());
        if shown.is_empty() {
            st.push("So there is no real solution", "");
            return Ok(("\\text{no real solution}".into(), None));
        }
        let result = shown.join("\\quad\\text{or}\\quad ");
        st.push("So", result.clone());
        let answer = (regions.is_empty()).then(|| {
            let vals: Vec<String> = kept.iter().map(|(_, v)| v.clone()).collect();
            if vals.len() == 1 {
                format!("{x}={}", vals[0])
            } else {
                format!("{x}=\\left[{}\\right]", vals.join(","))
            }
        });
        return Ok((result, answer));
    }
    // Expressions: each piece's answer, back in the brace.
    let mut vals = Vec::new();
    let mut plus_c = false;
    for (k, _, _, r) in &reports {
        st.push(piece_header(pw, *k), pw.shown(source, others, *k));
        for s in &r.steps {
            st.push(s.note.clone(), s.latex.clone());
        }
        let result = exact_part(&r.result.clone().unwrap_or_default());
        let v = match result.strip_suffix("+C") {
            Some(body) => {
                plus_c = true;
                body.to_owned()
            }
            None => result,
        };
        vals.push(r.answer.clone().filter(|_| !plus_c).unwrap_or(v));
    }
    if plus_c {
        vals = joined_constants(pw, &vals, defs, st);
    }
    let all_same = vals.iter().all(|v| *v == vals[0]);
    let body = if all_same {
        vals[0].clone()
    } else {
        brace_with(pw, &vals)
    };
    let result = if plus_c {
        format!("{body}+C")
    } else {
        body.clone()
    };
    if !plus_c && report.op.starts_with("diff")
        || report.op == "calc" && source.contains("\\frac{d}")
    {
        // Where pieces meet with different slopes there is no derivative.
        let mut corners = Vec::new();
        for (t, at) in &pw.joins {
            let e = pw.eps(*t);
            let (Some(l), Some(r)) = (pw.active(t - e, defs), pw.active(t + e, defs)) else {
                continue;
            };
            if l == r {
                continue;
            }
            let dl = read_expr(&vals[l], defs).map_or(f64::NAN, |s| s.at(&pw.v, *t));
            let dr = read_expr(&vals[r], defs).map_or(f64::NAN, |s| s.at(&pw.v, *t));
            let fl = pw.value_at(l, *t, defs);
            let fr = pw.value_at(r, *t, defs);
            let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
            if !(near(fl, fr) && near(dl, dr)) {
                corners.push(format!("{x}={at}"));
            }
        }
        if !corners.is_empty() {
            st.push(
                format!(
                    "Where the pieces meet at ${}$ they don't join smoothly, so there is no derivative there",
                    corners.join(",\\ ")
                ),
                "",
            );
        }
    }
    st.push("So", result.clone());
    Ok((result, Some(body)))
}

/// Whether an equation with no unknown in a piece holds (the piece is a
/// constant): None when it isn't such an equation.
fn constant_equation(src: &str, defs: &Defs, pw: &Pieces) -> Option<bool> {
    let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(src) else {
        return None;
    };
    // The piece itself in place of the function, if the row defines it.
    let side = |e: &Expr| -> Option<Sym> {
        let s = to_sym(e, defs).ok()?;
        Some(s)
    };
    let (a, b) = (side(&l)?, side(&r)?);
    let d = nice(&sub(a, b));
    if d.has(&pw.v) || !d.is_constant() {
        return None;
    }
    Some(d.value().abs() < 1e-12)
}

/// Antiderivatives of the pieces, shifted by constants so that they join
/// up, from the left: F is then one antiderivative of the whole thing.
fn joined_constants(pw: &Pieces, vals: &[String], defs: &Defs, st: &mut Steps) -> Vec<String> {
    let mut vals = vals.to_vec();
    // Which piece holds on each stretch between joins, left to right.
    let mut order: Vec<(usize, Option<(f64, String)>)> = Vec::new();
    let mut probes: Vec<f64> = Vec::new();
    let js = &pw.joins;
    if js.is_empty() {
        return vals;
    }
    probes.push(js[0].0 - 1.0);
    for w in js.windows(2) {
        probes.push((w[0].0 + w[1].0) / 2.0);
    }
    probes.push(js[js.len() - 1].0 + 1.0);
    for (i, p) in probes.iter().enumerate() {
        let Some(k) = pw.active(*p, defs) else {
            return vals;
        };
        let join = (i > 0).then(|| js[i - 1].clone());
        if order.last().is_some_and(|(last, _)| *last == k) {
            continue;
        }
        if order.iter().any(|(seen, _)| *seen == k) {
            // A piece on two stretches can't take one constant for both.
            return vals;
        }
        order.push((k, join));
    }
    let v = pw.v.clone();
    for w in 1..order.len() {
        let (prev, _) = order[w - 1];
        let (k, Some((_, at))) = &order[w] else {
            continue;
        };
        let (Some(fp), Some(fk), Some(c)) = (
            read_expr(&vals[prev], defs),
            read_expr(&vals[*k], defs),
            read_expr(at, defs),
        ) else {
            return vals;
        };
        let shift = nice(&sub(fp.subs_var(&v, &c), fk.subs_var(&v, &c)));
        if shift.is_zero() {
            continue;
        }
        let shifted = nice(&add(vec![fk, shift.clone()]));
        st.push(
            format!(
                "Add ${}$ to the piece where {} so the antiderivative joins up at ${}={at}$",
                latex(&shift),
                pw.where_text(*k),
                name(&v)
            ),
            latex(&shifted),
        );
        vals[*k] = latex(&shifted);
    }
    vals
}
