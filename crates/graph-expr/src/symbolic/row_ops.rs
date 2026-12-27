//! Operations: largest or smallest values, intervals, and simplifying.

use super::*;

// ---- Operations ------------------------------------------------------------------

/// The name a row gives its function: f in `f(x) = …`, y in `y = …`, and f
/// for a bare expression.
pub(super) fn function_name(source: &str) -> String {
    let Some(k) = top_level_eq(source) else {
        return "f".into();
    };
    let left = source[..k].trim();
    let left = left.split("\\left(").next().unwrap_or(left);
    let left = left.split('(').next().unwrap_or(left).trim();
    if !left.is_empty() && left.chars().count() <= 12 && !left.contains(['{', '^', '_', ' ']) {
        left.to_owned()
    } else {
        "f".into()
    }
}

/// `\max(…)` or `\min(…)` around a single expression in one letter.
pub(super) fn largest_or_smallest(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let t = source.trim();
    let (want, rest) = if let Some(r) = t
        .strip_prefix("\\max")
        .or_else(|| t.strip_prefix("\\operatorname{max}"))
    {
        (extrema::Want::Max, r)
    } else {
        let r = t
            .strip_prefix("\\min")
            .or_else(|| t.strip_prefix("\\operatorname{min}"))?;
        (extrema::Want::Min, r)
    };
    // An optional subscript: an interval a ≤ t ≤ b, or a condition |z| = r.
    let mut rest = rest.trim_start();
    let mut under: Option<String> = None;
    if let Some(r) = rest.strip_prefix("_{") {
        let close = parametric_close(r)?;
        under = Some(r[..close].to_owned());
        rest = r[close + 1..].trim_start();
    }
    let inner = match rest
        .strip_prefix("\\left(")
        .and_then(|r| r.strip_suffix("\\right)"))
    {
        Some(i) if split_top(i).len() == 1 && balanced(i) => i.to_owned(),
        _ if !rest.is_empty() && !rest.starts_with('(') && split_top(rest).len() == 1 => {
            rest.to_owned()
        }
        _ => return None,
    };
    let (op, label) = match want {
        extrema::Want::Max => ("max", "Largest value"),
        _ => ("min", "Smallest value"),
    };
    let mut st = Steps::new();
    st.push(label, source.to_owned());
    // |z| = r on another row (or under the max): z goes round that circle.
    let circle = under
        .iter()
        .chain(others.iter())
        .find_map(|row| modulus_row(row, defs));
    let mut inner = inner;
    let mut circle_letter = None;
    if let Some((z, r)) = &circle {
        if mentions_letter(&inner, z) {
            let theta = "\\theta";
            let on = format!(
                "\\left({}\\left(\\cos\\left({theta}\\right)+i\\sin\\left({theta}\\right)\\right)\\right)",
                latex(r)
            );
            inner = replace_letter(&inner, z, &on);
            st.push(
                format!(
                    "On $\\left|{z}\\right|={}$ write ${z}={}\\left(\\cos\\theta+i\\sin\\theta\\right)$, so $\\theta$ goes all the way round the circle",
                    latex(r),
                    latex(r)
                ),
                inner.clone(),
            );
            circle_letter = Some(z.clone());
        }
    }
    let Ok(Form::Expr(body)) = read(&inner, defs) else {
        return None;
    };
    if circle_letter.is_some() {
        let tidy_body = tidy::final_form(&nice(&expand(&body)), &mut Steps::quiet());
        st.push("Work out the real part", latex(&tidy_body));
    }
    let names = ordered_names(&body);
    let [v] = names.as_slice() else {
        return None;
    };
    // A bare letter (often the solution of a differential equation on
    // another row) is not a function to maximize here.
    if matches!(&body, Sym::Var(_)) {
        return None;
    }
    let interval = under
        .as_deref()
        .filter(|_| circle_letter.is_none())
        .and_then(|u| read_interval(u, v, defs));
    let done = match interval {
        Some((a, b)) => extrema::on_interval(&body, v, &a, &b, want, &mut st),
        None => extrema::extrema(&body, v, "f", want, &mut st),
    };
    let mut report = Report {
        op: op.into(),
        choices: vec![choice(op, label)],
        steps: st.list,
        ..Default::default()
    };
    match done {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(e) => report.error = Some(e),
    }
    Some(report)
}

/// The index of the `}` that closes a group whose `{` came just before `s`.
pub(super) fn parametric_close(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// A row `|z| = r` with r a positive number: the letter and r.
pub(super) fn modulus_row(row: &str, defs: &Defs) -> Option<(String, Sym)> {
    let compact: String = row.chars().filter(|c| !c.is_whitespace()).collect();
    let body = compact
        .strip_prefix("\\left|")
        .and_then(|r| r.split_once("\\right|="))
        .or_else(|| compact.strip_prefix('|').and_then(|r| r.split_once("|=")))?;
    let (z, r) = body;
    if z.chars().count() != 1 || !z.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let Ok(Statement::Expr(e)) = crate::parse(r) else {
        return None;
    };
    let r = to_sym(&e, defs).ok()?;
    (r.is_constant() && r.value() > 0.0).then(|| (z.to_owned(), r))
}

/// Whether the single letter `z` appears in `latex` on its own (not inside
/// a command name such as \zeta).
pub(super) fn mentions_letter(latex: &str, z: &str) -> bool {
    replace_letter(latex, z, "\u{1}") != latex
}

pub(super) fn replace_letter(latex: &str, z: &str, with: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = latex.chars().collect();
    let zc = z.chars().next().unwrap_or(' ');
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            // Copy the whole command name.
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        if c == zc {
            out.push_str(with);
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// `a \le t \le b` (or < ) under a max or min, for the letter `v`.
pub(super) fn read_interval(u: &str, v: &str, defs: &Defs) -> Option<(Sym, Sym)> {
    let parts: Vec<&str> = u
        .split("\\le")
        .flat_map(|p| p.split('<'))
        .map(|p| p.trim().trim_start_matches("q").trim())
        .collect();
    let [a, mid, b] = parts.as_slice() else {
        return None;
    };
    if mid.trim() != v {
        return None;
    }
    let num = |s: &str| -> Option<Sym> {
        let Ok(Statement::Expr(e)) = crate::parse(s) else {
            return None;
        };
        to_sym(&e, defs).ok().filter(Sym::is_constant)
    };
    Some((num(a)?, num(b)?))
}

/// Whether `\left(` and `\right)` pair up all the way through `s`, so a
/// bracket opened at the start isn't closed before the end.
pub(super) fn balanced(s: &str) -> bool {
    let mut depth = 0i32;
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with("\\left") {
            depth += 1;
            i += 5;
        } else if s[i..].starts_with("\\right") {
            depth -= 1;
            if depth < 0 {
                return false;
            }
            i += 6;
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    depth == 0
}

pub(crate) type Done = Result<(String, Option<String>), String>;

/// Where the `=` outside every brace and bracket is in `latex`.
pub(crate) fn top_level_eq(latex: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (k, c) in latex.char_indices() {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            '=' if depth == 0 => return Some(k),
            _ => {}
        }
    }
    None
}

pub(super) fn simplify(s: &Sym, original: &str, st: &mut Steps) -> Done {
    st.push("Start with", original.to_owned());
    let mut best = s.clone();
    let sorted = |t: &str| {
        let mut c: Vec<char> = normalized(t).chars().collect();
        c.sort_unstable();
        c
    };
    // Only when something changed, not just the order of the terms.
    if sorted(&latex(&best)) != sorted(original) {
        st.push("Combine like terms and work out the numbers", latex(&best));
    }
    let x = expand(&best);
    if latex(&x).len() < latex(&best).len() {
        st.push("Multiply out and collect like terms", latex(&x));
        best = x;
    }
    let t = together(&best);
    if latex(&t).len() < latex(&best).len() {
        st.push("Combine into one fraction", latex(&t));
        best = t;
    }
    if let Some(v) = main_var(&best) {
        if let Some((c, g)) = cancel(&best, &v) {
            st.push(
                format!(
                    "Cancel the common factor ${}$ (the original is undefined where it is zero)",
                    latex(&g)
                ),
                latex(&c),
            );
            best = c;
        }
    }
    best = tidy::final_form(&best, st);
    let result = with_approx(&best);
    let answer = (!best.has("i")).then(|| latex(&best));
    Ok((result, answer))
}

/// `s` in its simplest form before Solve works on it, with the working
/// under a heading: what is being simplified, then one line per rule.
pub(crate) fn simplify_first(s: &Sym, what: &str, st: &mut Steps) -> Sym {
    if !st.on() || s.size() > 200 {
        return s.clone();
    }
    if let Some(r) = tidy::imaginary_arguments(s) {
        st.push(format!("Simplify the {what} first"), latex(s));
        st.push(
            "Trig of an imaginary argument is hyperbolic: $\\sin(iz)=i\\sinh z$, $\\cos(iz)=\\cosh z$",
            latex(&r),
        );
        return simplify_first(&r, what, st);
    }
    // x²(eˣ − e⁻ˣ)/e²ˣ is x²e⁻ˣ − x²e⁻³ˣ: terms of xᵏeᵃˣ (times sin or
    // cos), each done by parts on its own.
    let vars: Vec<String> = s
        .names()
        .into_iter()
        .filter(|n| !is_constant_name(n))
        .collect();
    if let [v] = vars.as_slice() {
        let mut has_exp = false;
        trigint::walk(s, &mut |t| {
            has_exp |= matches!(t, Sym::Pow(b, e) if **b == var("e") && e.has(v));
        });
        let e = expand(s);
        let terms = e.terms();
        if has_exp
            && e != *s
            && terms.len() <= 8
            && terms.iter().all(|t| ode::uc_shape(t, v).is_some())
            && !(matches!(s, Sym::Add(_))
                && s.terms().iter().all(|t| ode::uc_shape(t, v).is_some()))
        {
            st.push(format!("Simplify the {what} first"), latex(s));
            st.push("Multiply out and combine the powers of $e$", latex(&e));
            return e;
        }
    }
    let mut quiet = Steps::new();
    let out = tidy::final_form(s, &mut quiet);
    let (new_len, old_len) = (latex(&out).len(), latex(s).len());
    // As long, but with a root gone (√(1 − sin²x) = |cos x|), is simpler.
    let roots = |t: &str| t.matches("\\sqrt").count();
    let fewer_roots = roots(&latex(&out)) < roots(&latex(s));
    if out == *s || new_len > old_len || (new_len == old_len && !fewer_roots) {
        return s.clone();
    }
    st.push(format!("Simplify the {what} first"), latex(s));
    for step in quiet.into_steps() {
        st.push(step.note, step.latex);
    }
    out
}
