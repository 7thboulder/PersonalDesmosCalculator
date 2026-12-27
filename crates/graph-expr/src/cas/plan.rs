//! Planning a Giac run: what to ask Giac for a row and the setup lines.

use super::*;

// ---------------------------------------------------------------------------
// Planning

pub(super) fn choice(op: &str, label: &str) -> Choice {
    Choice {
        op: op.into(),
        label: label.into(),
    }
}

/// The names an expression reads, without constants.
pub(super) fn free_names(e: &Expr) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    e.visit_names(&mut |n, function| {
        let n = n.trim_end_matches('\'');
        if !function
            && !matches!(n, "pi" | "e" | "i" | "infty")
            && n != crate::ast::INDEFINITE
            && !out.iter().any(|o| o == n)
        {
            out.push(n.to_owned());
        }
    });
    out
}

/// The variable to work in: x if it's there, then t, then the only one.
pub(super) fn main_var(names: &[String]) -> String {
    for v in ["x", "t", "s", "n", "y", "z"] {
        if names.iter().any(|n| n == v) {
            return v.into();
        }
    }
    names.first().cloned().unwrap_or_else(|| "x".into())
}

/// `\lim_{x\to a}` at the start of `latex`: the variable, the point (with
/// ^{+} or ^{-} for one side) and the rest.
pub(crate) fn split_limit(latex: &str) -> Option<(String, String, i8, String)> {
    let rest = latex.trim_start().strip_prefix("\\lim_")?;
    let inner = rest.strip_prefix('{')?;
    let (sub, body) = {
        let mut depth = 1;
        let mut end = None;
        for (i, c) in inner.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        (&inner[..end], &inner[end + 1..])
    };
    let at = sub.find("\\to")?;
    let var = sub[..at].trim().to_owned();
    let mut point = sub[at + 3..].trim().to_owned();
    let mut dir = 0;
    for (suffix, d) in [("^{+}", 1), ("^+", 1), ("^{-}", -1), ("^-", -1)] {
        if let Some(p) = point.strip_suffix(suffix) {
            point = p.trim().to_owned();
            dir = d;
            break;
        }
    }
    Some((var, point, dir, body.trim().to_owned()))
}

/// What to ask Giac for `latex`, given the other rows and the operation
/// asked for (an `op` of `giac:…`), if any.
pub fn plan(latex: &str, others: &[String], op: Option<&str>) -> Result<Plan, String> {
    let mut names = Names::default();
    // Definitions in the other rows: values and functions.
    let mut defs: Vec<Statement> = others.iter().filter_map(|o| crate::parse(o).ok()).collect();
    // `H_n = …` also defines H with any subscript, as the function `H_`.
    let indexed =
        crate::subscripts::functions(defs.iter().filter_map(crate::subscripts::var_definition));
    for (name, (param, body)) in indexed {
        defs.push(Statement::Relation(
            Expr::Apply(name, vec![Expr::Var(param)]),
            Relation::Eq,
            body,
        ));
    }
    let vars: HashSet<String> = defs
        .iter()
        .filter_map(|d| crate::subscripts::var_definition(d).map(|(n, _)| n.to_owned()))
        .collect();
    let funcs: HashSet<String> = defs
        .iter()
        .filter_map(|d| match d {
            Statement::Relation(Expr::Apply(f, _), Relation::Eq, _) => Some(f.clone()),
            _ => None,
        })
        .collect();

    let mut question = latex.trim().to_owned();
    let mut conditions = Vec::new();
    let kind;
    let command;
    let mut choices = Vec::new();
    let mut chosen = op.and_then(|o| o.strip_prefix("giac:")).map(str::to_owned);
    let used: Vec<String>;

    if let Some(system) = extra::plan_system(
        latex,
        others,
        chosen.as_deref(),
        &extra::Context {
            defs: &defs,
            funcs: &funcs,
            vars: &vars,
            conditions: &[],
        },
    ) {
        return system;
    }
    if let Some((var_latex, point_latex, dir, body_latex)) = split_limit(latex) {
        let var = match crate::parse(&var_latex) {
            Ok(Statement::Expr(Expr::Var(v))) => v,
            _ => return Err("A limit needs a variable, like \\lim_{x\\to 0}".into()),
        };
        let point = match crate::parse(&point_latex) {
            Ok(Statement::Expr(e)) => e,
            _ => return Err("A limit needs a point it goes to".into()),
        };
        let body = match crate::parse(&body_latex) {
            Ok(Statement::Expr(e)) => e,
            Ok(_) => return Err("Take the limit of an expression".into()),
            Err(e) => return Err(e),
        };
        used = free_names(&body);
        let mut w = Writer {
            names: &mut names,
            funcs: &funcs,
            vars: &vars,
        };
        let v = w.names.var(&var);
        let p = w.expr(&point)?;
        let b = w.expr(&body)?;
        let point_value = number_of(&point_latex, others);
        // Both sides of a finite point, so a limit whose sides disagree
        // can say so and give each one.
        let both = dir == 0
            && !point_latex.contains("\\infty")
            && point_value.is_none_or(|v| v.is_finite());
        command = if both {
            format!("[limit({b},{v},{p},-1),limit({b},{v},{p},1)]")
        } else if dir == 0 {
            format!("limit({b},{v},{p})")
        } else {
            format!("limit({b},{v},{p},{dir})")
        };
        kind = Kind::Limit {
            var,
            body: body_latex,
            point: point_value,
            dir,
            both: both.then_some(point_latex),
        };
        chosen = Some("limit".into());
    } else {
        let statement = crate::parse(latex)?;
        let (statement, found) = extra::take_restriction(statement);
        conditions = found;
        if let Some(special) = extra::plan(
            &statement,
            latex,
            others,
            chosen.as_deref(),
            &extra::Context {
                defs: &defs,
                funcs: &funcs,
                vars: &vars,
                conditions: &conditions,
            },
        ) {
            return special;
        }
        match statement {
            Statement::Expr(e) => {
                used = free_names(&e);
                let var = main_var(&used);
                let mut w = Writer {
                    names: &mut names,
                    funcs: &funcs,
                    vars: &vars,
                };
                let g = w.expr(&e)?;
                let v = w.names.var(&var);
                // Integrating an integral, or simplifying a sum, is working
                // it out.
                if matches!(
                    (&e, chosen.as_deref()),
                    (Expr::Integral(..), Some("integrate" | "simplify"))
                        | (Expr::Derivative(..), Some("diff" | "simplify"))
                        | (Expr::Repeat(..), Some("sum" | "simplify"))
                ) {
                    chosen = None;
                }
                match (&e, chosen.as_deref()) {
                    (Expr::Integral(iv, lo, ..), None) => {
                        if matches!(&**lo, Expr::Var(n) if n == crate::ast::INDEFINITE) {
                            let Expr::Integral(_, _, _, body) = &e else {
                                unreachable!()
                            };
                            kind = Kind::Antiderivative {
                                var: iv.clone(),
                                body: w.latex(body)?,
                            };
                        } else {
                            kind = Kind::Definite {
                                question: latex.into(),
                            };
                        }
                        command = g;
                        chosen = Some("integrate".into());
                    }
                    (Expr::Derivative(dv, _), None) => {
                        kind = Kind::Derivative {
                            var: dv.clone(),
                            question: latex.into(),
                        };
                        command = format!("simplify({g})");
                        chosen = Some("diff".into());
                    }
                    (Expr::Repeat(rk, rv, lo, hi, body), None) => {
                        let inf = |e: &Expr| crate::symbolic::convert::infinity(e);
                        let product = *rk == Repeat::Product;
                        if inf(lo).is_some() || inf(hi).is_some() {
                            // To ∞ from a finite start: also the partial sum
                            // up to N, and its limit, for when Giac can't do
                            // the infinite one at once (as for products).
                            let partial = (inf(hi) == Some(f64::INFINITY) && inf(lo).is_none())
                                .then(|| {
                                    let n = ["N", "M", "K"]
                                        .into_iter()
                                        .find(|n| !used.iter().any(|u| u == n))
                                        .unwrap_or("N");
                                    let gn = w.names.var(n);
                                    let op = if product { "product" } else { "sum" };
                                    let (b, gv, a) = (w.expr(body), w.names.var(rv), w.expr(lo));
                                    match (b, a) {
                                        (Ok(b), Ok(a)) => Some((n.to_owned(), b, gv, a, op, gn)),
                                        _ => None,
                                    }
                                })
                                .flatten();
                            command = match &partial {
                                // Each part on its own, so one that fails
                                // leaves the others.
                                Some((_, b, gv, a, op, gn)) => format!(
                                    "[try{{simplify({g})}}catch(e){{undef}},try{{simplify({op}({b},{gv},{a},{gn}))}}catch(e){{undef}},try{{limit(simplify({op}({b},{gv},{a},{gn})),{gn},inf)}}catch(e){{undef}}]"
                                ),
                                None => format!("[try{{simplify({g})}}catch(e){{undef}}]"),
                            };
                            kind = Kind::Sum {
                                question: latex.into(),
                                infinite: Some((product, rv.clone(), partial.map(|p| p.0))),
                            };
                        } else {
                            kind = Kind::Sum {
                                question: latex.into(),
                                infinite: None,
                            };
                            command = format!("simplify({g})");
                        }
                        chosen = Some("sum".into());
                    }
                    (_, what) => {
                        let what = what.unwrap_or("simplify").to_owned();
                        command = match what.as_str() {
                            "factor" => format!("factor({g})"),
                            "expand" => format!("expand({g})"),
                            "partfrac" => format!("partfrac({g},{v})"),
                            "series" => format!("series({g},{v},0,6)"),
                            // The transform works in plain t and s, so the
                            // answer is in s (or t) whatever the row's
                            // variable was called.
                            "laplace" => {
                                let from = if used.iter().any(|n| n == "t") {
                                    w.names.var("t")
                                } else {
                                    v.clone()
                                };
                                format!("laplace(subst({g},{from}=t),t,s)")
                            }
                            "ilaplace" => format!("ilaplace(subst({g},{v}=s),s,t)"),
                            "ztrans" => {
                                let from = if used.iter().any(|n| n == "n") {
                                    w.names.var("n")
                                } else {
                                    v.clone()
                                };
                                format!("ztrans(subst({g},{from}=n),n,z)")
                            }
                            "iztrans" => {
                                let from = if used.iter().any(|n| n == "z") {
                                    w.names.var("z")
                                } else {
                                    v.clone()
                                };
                                format!("invztrans(subst({g},{from}=z),z,n)")
                            }
                            "integrate" => format!("integrate({g},{v})"),
                            "nicest" => format!(
                                "[simplify({g}),factor({g}),normal({g}),partfrac({g},{v}),expand({g}),tcollect({g}),simplify(texpand({g}))]"
                            ),
                            "diff" => format!("diff({g},{v})"),
                            _ => format!("simplify({g})"),
                        };
                        kind = match what.as_str() {
                            "series" => Kind::Series {
                                var: var.clone(),
                                original: latex.into(),
                            },
                            "laplace" | "ilaplace" => Kind::Laplace {
                                inverse: what == "ilaplace",
                                var: if what == "laplace" && used.iter().any(|n| n == "t") {
                                    "t".into()
                                } else {
                                    var.clone()
                                },
                                original: latex.into(),
                            },
                            "ztrans" | "iztrans" => Kind::ZTransform {
                                inverse: what == "iztrans",
                                var: if what == "ztrans" && used.iter().any(|n| n == "n") {
                                    "n".into()
                                } else if what == "iztrans" && used.iter().any(|n| n == "z") {
                                    "z".into()
                                } else {
                                    var.clone()
                                },
                                original: latex.into(),
                            },
                            "nicest" => Kind::Nicest {
                                var: (!used.is_empty()).then(|| var.clone()),
                                original: latex.into(),
                            },
                            "integrate" => Kind::Antiderivative {
                                var: var.clone(),
                                body: latex.into(),
                            },
                            "diff" => Kind::Derivative {
                                var: var.clone(),
                                question: format!(
                                    "\\frac{{d}}{{d{}}}\\left({latex}\\right)",
                                    name_latex(&var)
                                ),
                            },
                            _ => Kind::Rewrite {
                                var: (!used.is_empty()).then(|| var.clone()),
                                original: latex.into(),
                            },
                        };
                        question = match what.as_str() {
                            "integrate" => format!("\\int {latex}\\ d{}", name_latex(&var)),
                            "diff" => format!(
                                "\\frac{{d}}{{d{}}}\\left({latex}\\right)",
                                name_latex(&var)
                            ),
                            "laplace" => format!("\\mathcal{{L}}\\left\\{{{latex}\\right\\}}"),
                            "ilaplace" => {
                                format!("\\mathcal{{L}}^{{-1}}\\left\\{{{latex}\\right\\}}")
                            }
                            "ztrans" => format!("\\mathcal{{Z}}\\left\\{{{latex}\\right\\}}"),
                            "iztrans" => {
                                format!("\\mathcal{{Z}}^{{-1}}\\left\\{{{latex}\\right\\}}")
                            }
                            _ => latex.into(),
                        };
                        chosen = Some(what);
                        let vl = name_latex(&var);
                        if !used.is_empty() {
                            choices = vec![
                                choice("giac:simplify", "Simplify"),
                                choice("giac:factor", "Factor"),
                                choice("giac:expand", "Expand"),
                                choice("giac:partfrac", "Partial fractions"),
                                choice("giac:series", &format!("Series in ${vl}$")),
                                choice("giac:integrate", &format!("Integrate in ${vl}$")),
                                choice("giac:diff", &format!("Differentiate in ${vl}$")),
                            ];
                            // The transform from any variable but s (t when
                            // it's there), and back from s.
                            if used.iter().any(|n| n != "s") {
                                choices.push(choice("giac:laplace", "Laplace transform"));
                            }
                            if used.iter().any(|n| n == "s") {
                                choices.push(choice("giac:ilaplace", "Inverse Laplace transform"));
                            }
                            // Sequences in n, and back from z.
                            if used.iter().any(|n| n == "n" || n == "k") {
                                choices.push(choice("giac:ztrans", "Z-transform"));
                            }
                            if used.iter().any(|n| n == "z") {
                                choices.push(choice("giac:iztrans", "Inverse Z-transform"));
                            }
                        }
                    }
                }
            }
            Statement::Relation(Expr::Apply(..), Relation::Eq, _) => {
                return Err(
                    "That line defines a function; Solve works on the lines that use it".into(),
                );
            }
            Statement::Relation(a, Relation::Eq, b) => {
                let both = Expr::Sub(Box::new(a.clone()), Box::new(b.clone()));
                used = free_names(&both);
                let mut has_prime = None;
                both.visit_names(&mut |n, _| {
                    if n.ends_with('\'') {
                        has_prime = Some(n.trim_end_matches('\'').to_owned());
                    }
                });
                let mut w = Writer {
                    names: &mut names,
                    funcs: &funcs,
                    vars: &vars,
                };
                let (ga, gb) = (w.expr(&a)?, w.expr(&b)?);
                if let Some(dep) = has_prime {
                    // Giac reads ⌊x⌋ as a constant here and answers wrongly.
                    let mut steps_fn = false;
                    both.walk(&mut |e| {
                        if matches!(
                            e,
                            Expr::Call(
                                crate::builtins::Builtin::Floor | crate::builtins::Builtin::Ceil,
                                _
                            )
                        ) {
                            steps_fn = true;
                        }
                    });
                    if steps_fn {
                        return Err("Solve can't solve a differential equation with ⌊x⌋ or ⌈x⌉ in it exactly yet; the graph still draws it numerically".into());
                    }
                    let others: Vec<String> = used.iter().filter(|n| **n != dep).cloned().collect();
                    let var = main_var(&others);
                    let (gv, gd) = (w.names.var(&var), w.names.var(&dep));
                    command = format!("desolve({ga}={gb},{gv},{gd})");
                    kind = Kind::Ode {
                        dep,
                        var,
                        sides: (ga.clone(), gb.clone()),
                        dep_giac: gd,
                    };
                    chosen = Some("desolve".into());
                } else {
                    let var = main_var(&used);
                    let gv = w.names.var(&var);
                    command = format!("solve({ga}={gb},{gv})");
                    kind = Kind::Solve {
                        var: var.clone(),
                        lhs: latex_of(&ga, w.names)?,
                        rhs: latex_of(&gb, w.names)?,
                    };
                    chosen = Some("solve".into());
                    choices = vec![choice(
                        "giac:solve",
                        &format!("Solve for ${}$", name_latex(&var)),
                    )];
                    if others
                        .iter()
                        .any(|o| crate::parse(o).is_ok_and(|s| extra::is_equation_row(&s, &vars)))
                    {
                        choices.push(choice("giac:system", "Solve with the other equations"));
                    }
                }
            }
            _ => return Err("Giac solves equations with =".into()),
        }
    }

    let mut setup = setup_lines(&defs, &used, &mut names, &funcs, &vars);
    setup.extend(extra::assumptions(&conditions, &mut names, &funcs, &vars)?);

    Ok(Plan {
        setup,
        command,
        op: format!("giac:{}", chosen.unwrap_or_default()),
        choices,
        names,
        kind,
        question,
        others: others.to_vec(),
        assumed: (!conditions.is_empty())
            .then(|| {
                latex
                    .rfind("\\left\\{")
                    .map(|at| restriction_text(&latex[at..]))
            })
            .flatten(),
    })
}

/// `\left\{x>0\right\}` as `x>0`.
pub(super) fn restriction_text(r: &str) -> String {
    r.trim()
        .trim_start_matches("\\left\\{")
        .trim_end_matches("\\right\\}")
        .to_owned()
}

/// The lines Giac runs before the problem: the angle mode, then the
/// definitions the problem reads, in the order they were written.
pub(super) fn setup_lines(
    defs: &[Statement],
    used: &[String],
    names: &mut Names,
    funcs: &HashSet<String>,
    vars: &HashSet<String>,
) -> Vec<String> {
    let mut setup = vec![
        "restart".to_owned(),
        format!("angle_radian:={}", if degrees() { 0 } else { 1 }),
    ];
    // In degrees, every solution of a trig equation (360n + 30, ...), as
    // the radian solver gives them with k.
    if degrees() {
        setup.push("all_trig_solutions:=1".to_owned());
    }
    for d in defs {
        let mut w = Writer {
            names: &mut *names,
            funcs,
            vars,
        };
        match d {
            Statement::Relation(Expr::Var(n), Relation::Eq, rhs)
                if !matches!(n.as_str(), "x" | "y" | "pi" | "e") && used.iter().any(|u| u == n) =>
            {
                if let Ok(r) = w.expr(rhs) {
                    let n = w.names.var(n);
                    setup.push(format!("{n}:={r}"));
                }
            }
            Statement::Relation(Expr::Apply(f, params), Relation::Eq, body) => {
                let params: Option<Vec<String>> = params
                    .iter()
                    .map(|p| match p {
                        Expr::Var(v) => Some(w.names.var(v)),
                        _ => None,
                    })
                    .collect();
                if let (Some(params), Ok(body)) = (params, w.expr(body)) {
                    let f = w.names.var(f);
                    setup.push(format!("{f}({}):={body}", params.join(",")));
                }
            }
            _ => {}
        }
    }

    setup
}

pub(super) fn name_latex(name: &str) -> String {
    crate::format::name_latex(name)
}
