//! Choosing how to solve: transforms, worked answers, and when to ask Giac.

use super::*;

/// Rust's own algebra first, then Giac (when `giac` is there) for what it
/// can't do or when one of Giac's choices is picked.
pub(super) fn solve(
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
pub(super) fn definition_body(latex: &str) -> Option<String> {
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
pub(super) enum Transform {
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
pub(super) fn transform_request(latex: &str) -> Option<Transform> {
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
pub(super) fn mellin_integral(inner: &str, x: &str) -> Transform {
    let xl = graph_expr::symbolic::latex::name(x);
    let integral = format!("\\int_{{0}}^{{\\infty}}{xl}^{{s-1}}\\left({inner}\\right)d{xl}");
    Transform::Integral {
        latex: integral.clone(),
        note: "The Mellin transform is this integral".into(),
        shown: format!("\\mathcal{{M}}\\left\\{{{inner}\\right\\}}\\left(s\\right)={integral}"),
    }
}

/// ℋ_ν{f}(k) = ∫₀^∞ f(r) J_ν(kr) r dr.
pub(super) fn hankel_integral(inner: &str, r: &str, nu: &str) -> Transform {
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
pub(super) fn worked(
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
pub(super) fn only_numeric(r: &symbolic::Report) -> bool {
    let n = r.steps.len().saturating_sub(1);
    r.steps.iter().enumerate().any(|(k, s)| {
        s.note.contains("numerically") && !(k == n && s.note.contains("hecked numerically"))
    })
}

/// A Giac answer that is exact and passed its check.
pub(super) fn exact(r: &symbolic::Report) -> bool {
    r.result.is_some()
        && !only_numeric(r)
        && r.steps
            .last()
            .is_some_and(|s| s.note.starts_with("Checked numerically"))
}

/// How long Giac may look for a tidier form of an answer Solve has.
pub(super) const POLISH_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Simplify's answer, replaced by a tidier equivalent from Giac when there
/// is one, as one more step.
pub(super) fn tidier(
    mut ours: symbolic::Report,
    latex: &str,
    others: &[String],
) -> symbolic::Report {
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
pub(super) fn giac_hopeless(error: Option<&str>, latex: &str) -> bool {
    error.is_some_and(|e| {
        e.contains("can only take this many derivatives")
            || (e.contains("not on lists, points") && latex.contains("\\begin{matrix}"))
            || many_derivatives(latex)
    })
}

/// Whether `latex` asks for a derivative of order 100 or more, as f^{(2026)}.
pub(super) fn many_derivatives(latex: &str) -> bool {
    latex.match_indices("^{(").any(|(at, _)| {
        let digits: String = latex[at + 3..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse::<u64>().is_ok_and(|n| n >= 100)
    })
}

pub(super) fn crate_parse_is_relation(latex: &str) -> bool {
    matches!(
        graph_expr::parse(latex),
        Ok(graph_expr::ast::Statement::Relation(..))
    )
}

pub(super) fn with_giac(
    latex: &str,
    others: &[String],
    op: Option<&str>,
    giac: bool,
) -> symbolic::Report {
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

pub(super) fn merge_choices(
    mut report: symbolic::Report,
    more: &[symbolic::Choice],
) -> symbolic::Report {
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
