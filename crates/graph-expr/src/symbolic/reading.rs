//! Reading a row into the form Solve works on, and the choices it offers.

use super::*;

/// What a row is, for deciding what Solve can do with it.
pub(super) enum Form {
    /// A bare expression, or the right side of `a = ...`.
    Expr(Sym),
    /// `f(x) = ...` or `y = ...`: an expression in `var` that can have roots.
    Function { body: Sym, var: String },
    /// An equation or inequality to solve.
    Relation(Sym, Relation, Sym),
    /// `d/dx ...` as the whole row: `vars` in the order they are applied,
    /// so ∂²/∂x∂y gives y then x.
    Derivative { vars: Vec<String>, body: Sym },
    /// `f'(a)` or `f^{(n)}(a)` with a number `a`: differentiate `body` in
    /// `var` `order` times, then put in `at`.
    DerivativeAt {
        fname: String,
        var: String,
        order: usize,
        body: Sym,
        at: Sym,
    },
    /// `∇f`: the partial derivatives of `body` in each of `vars`.
    Gradient { vars: Vec<String>, body: Sym },
    /// A differential equation `eq` = 0 in y(x).
    Ode { order: usize, eq: Sym },
    /// A system x' = f, y' = g in t.
    System { f: Sym, g: Sym },
    /// An integral as the whole row; no bounds means indefinite.
    Integral {
        var: String,
        body: Sym,
        bounds: Option<(Bound, Bound)>,
    },
}

#[derive(Clone)]
pub(super) enum Bound {
    At(Sym),
    Infinite(f64),
}

/// Reads `\int x^2 dx`, which the graphing parser (like Desmos) rejects
/// for having no bounds.
pub(super) fn indefinite(latex: &str, defs: &Defs) -> Option<Result<Form, String>> {
    let t = latex.trim();
    let mut rest = t.strip_prefix("\\int")?;
    // Typing int in the editor gives empty bounds: \int_{ }^{ }x dx.
    let compact: String = rest.chars().filter(|c| *c != ' ').collect();
    if compact.starts_with("_{}^{}") {
        let after_sub = &rest[rest.find('}')? + 1..];
        rest = &after_sub[after_sub.find('}')? + 1..];
    } else if rest.trim_start().starts_with('_') {
        return None;
    }
    let parsed = crate::parse(&format!("\\int_{{0}}^{{1}}{rest}")).ok()?;
    let Statement::Expr(Expr::Integral(v, _, _, body)) = parsed else {
        return None;
    };
    Some(to_sym(&body, defs).map(|body| Form::Integral {
        var: v,
        body,
        bounds: None,
    }))
}

pub(super) fn read(latex: &str, defs: &Defs) -> Result<Form, String> {
    if let Some(form) = indefinite(latex, defs) {
        return form;
    }
    let statement = crate::parse(latex)?;
    if let Some(order) = crate::analyze::ode_order(&statement) {
        let Statement::Relation(l, Relation::Eq, r) = &statement else {
            return Err("Write a differential equation with =, like y' = x - y".into());
        };
        let is_system = |e: &Expr| matches!(e, Expr::Point(a, b) if matches!((&**a, &**b), (Expr::Var(p), Expr::Var(q)) if p == "x'" && q == "y'"));
        if is_system(l) || is_system(r) {
            let Expr::Point(f, g) = (if is_system(l) { r } else { l }) else {
                return Err("A system needs a point of slopes, like (y, -x)".into());
            };
            return Ok(Form::System {
                f: to_sym(f, defs)?,
                g: to_sym(g, defs)?,
            });
        }
        return Ok(Form::Ode {
            order,
            eq: sub(to_sym(l, defs)?, to_sym(r, defs)?),
        });
    }
    Ok(match statement {
        Statement::Expr(Expr::Derivative(v, body)) => {
            // d/dx d/dx f counts as a second derivative, and ∂/∂x ∂/∂y f
            // as a mixed one.
            let mut vars = vec![v];
            let mut body = *body;
            while let Expr::Derivative(w, inner) = &body {
                vars.push(w.clone());
                body = (**inner).clone();
            }
            vars.reverse();
            Form::Derivative {
                vars,
                body: to_sym(&convert::bare_function(&body, defs)?, defs)?,
            }
        }
        Statement::Expr(ref e @ (Expr::Point(..) | Expr::Point3(..))) => {
            // ∇f, as the parser writes it: one partial derivative of the same
            // body in each slot.
            let slots: Vec<&Expr> = match e {
                Expr::Point(a, b) => vec![&**a, &**b],
                Expr::Point3(a, b, c) => vec![&**a, &**b, &**c],
                _ => unreachable!(),
            };
            let mut vars = Vec::new();
            let mut body = None;
            for slot in slots {
                match slot {
                    Expr::Derivative(v, b) if body.is_none_or(|f| f == &**b) => {
                        vars.push(v.clone());
                        body = Some(&**b);
                    }
                    _ => {
                        return Err(
                            "Solve works on single expressions and equations, not on lists, points or piecewise definitions"
                                .into(),
                        )
                    }
                }
            }
            Form::Gradient {
                vars,
                body: to_sym(body.unwrap(), defs)?,
            }
        }
        Statement::Expr(Expr::Prime(f, k, args)) => {
            let (params, body) = defs
                .function(&f)
                .ok_or_else(|| format!("{f} isn't defined as a function"))?;
            if params.len() != 1 || args.len() != 1 {
                return Err("Primes work on functions of one variable".into());
            }
            let p = params[0].clone();
            let mut body = to_sym(body, defs)?;
            let mut arg = to_sym(&args[0], defs)?;
            // f'(1/C) with C = … on another row: C is that number, in f
            // too, so f is differentiated in its own variable.
            let set: Vec<(String, Sym)> = arg
                .names()
                .into_iter()
                .filter_map(|nm| defs.constant_value(&nm).map(|v| (nm, v)))
                .collect();
            if !set.is_empty() && set.len() == arg.names().len() {
                for (nm, v) in &set {
                    convert::note(
                        format!("Put in ${}$ from its row", name(nm)),
                        format!("{}={}", name(nm), latex::latex(v)),
                    );
                    arg = nice(&arg.subs_var(nm, v));
                    body = body.subs_var(nm, v);
                }
            }
            // f'(2): differentiate f first, then put in the number (putting
            // it in first would differentiate a constant).
            if arg.names().is_empty() {
                return Ok(Form::DerivativeAt {
                    fname: f,
                    var: p,
                    order: k as usize,
                    body,
                    at: arg,
                });
            }
            let body = if arg == var(&p) {
                body
            } else {
                body.subs_var(&p, &arg)
            };
            let v = arg.names().first().cloned().unwrap_or(p);
            Form::Derivative {
                vars: vec![v; k as usize],
                body,
            }
        }
        Statement::Expr(Expr::Integral(v, lo, _, body)) if convert::is_indefinite(&lo) => {
            Form::Integral {
                body: to_sym(&body, defs)?,
                var: v,
                bounds: None,
            }
        }
        // ½∫…: the constant goes inside, where Solve takes it out again.
        Statement::Expr(Expr::Mul(c, i))
            if matches!(&*i, Expr::Integral(_, lo, _, _) if !convert::is_indefinite(lo))
                && to_sym(&c, defs).is_ok_and(|k| k.is_constant()) =>
        {
            let Expr::Integral(v, lo, hi, body) = *i else {
                unreachable!()
            };
            let k = to_sym(&c, defs)?;
            let bound = |e: &Expr| -> Result<Bound, String> {
                Ok(match infinity(e) {
                    Some(inf) => Bound::Infinite(inf),
                    None => Bound::At(to_sym(e, defs)?),
                })
            };
            Form::Integral {
                bounds: Some((bound(&lo)?, bound(&hi)?)),
                body: mul2(k, to_sym(&body, defs)?),
                var: v,
            }
        }
        Statement::Expr(Expr::Integral(v, lo, hi, body)) => {
            let bound = |e: &Expr| -> Result<Bound, String> {
                Ok(match infinity(e) {
                    Some(inf) => Bound::Infinite(inf),
                    None => Bound::At(to_sym(e, defs)?),
                })
            };
            Form::Integral {
                bounds: Some((bound(&lo)?, bound(&hi)?)),
                body: to_sym(&body, defs)?,
                var: v,
            }
        }
        Statement::Expr(e) => Form::Expr(to_sym(&e, defs)?),
        // f(x) = ... defines f, unless another row already does.
        Statement::Relation(Expr::Apply(f, params), Relation::Eq, body)
            if params.len() == 1
                && matches!(&params[0], Expr::Var(_))
                && defs.function(&f).is_none() =>
        {
            let Expr::Var(p) = &params[0] else {
                unreachable!()
            };
            Form::Function {
                body: to_sym(&body, defs)?,
                var: p.clone(),
            }
        }
        Statement::Relation(Expr::Var(y), Relation::Eq, body)
            if (y == "y" && !body.mentions("y")) || (y == "r" && !body.mentions("r")) =>
        {
            let body = to_sym(&body, defs)?;
            let v =
                main_var(&body)
                    .unwrap_or_else(|| if y == "y" { "x".into() } else { "theta".into() });
            if body.is_constant() {
                Form::Expr(body)
            } else {
                Form::Function { body, var: v }
            }
        }
        Statement::Relation(Expr::Var(a), Relation::Eq, body)
            if !body.mentions(&a) && !matches!(a.as_str(), "x" | "y" | "z") =>
        {
            // a = 3 or a = 2b + 1: a definition, so simplify the right side.
            Form::Expr(to_sym(&body, defs)?)
        }
        Statement::Relation(l, rel, r) => Form::Relation(to_sym(&l, defs)?, rel, to_sym(&r, defs)?),
        Statement::Chain(_) => {
            return Err(
                "Solve can't do chained inequalities yet; solve each side on its own".into(),
            )
        }
        Statement::Regression(..) => {
            return Err("Regressions are fitted as you type; Solve has nothing to add".into())
        }
    })
}

/// The variable to work in: x if it is there, otherwise the first one.
pub(super) fn main_var(s: &Sym) -> Option<String> {
    let names = s.names();
    for preferred in ["x", "t", "theta", "y"] {
        if names.iter().any(|n| n == preferred) {
            return Some(preferred.into());
        }
    }
    names.into_iter().next()
}

pub(super) fn choice(op: &str, label: &str) -> Choice {
    Choice {
        op: op.into(),
        label: label.into(),
    }
}

pub(super) fn choices(form: &Form) -> Vec<Choice> {
    let mut out = Vec::new();
    let expr_ops = |s: &Sym, v: Option<&str>, out: &mut Vec<Choice>| {
        out.push(choice("simplify", "Simplify"));
        if let Some(v) = v {
            if expand(s) != *s {
                out.push(choice("expand", "Expand"));
            }
            out.push(choice("factor", "Factor"));
            let x = name(v);
            let x = x.trim_start_matches('\\').trim();
            let x = if x == "theta" { "θ" } else { x };
            let names = ordered_names(s);
            if names.len() > 1 {
                // Several variables: a partial derivative in each, the
                // gradient and the total differential.
                for w in &names {
                    let y = name(w);
                    let y = y.trim_start_matches('\\').trim();
                    let y = if y == "theta" { "θ" } else { y };
                    out.push(choice(&format!("diff:{w}"), &format!("∂/∂{y}")));
                }
                out.push(choice("grad", "Gradient ∇"));
                out.push(choice("differential", "Total differential"));
                out.extend(vecalc::scalar_choices(&names));
            } else {
                out.push(choice(&format!("diff:{v}"), &format!("d/d{x}")));
                if names.len() == 1 {
                    out.push(choice("critical", "Maximum and minimum"));
                    out.push(choice("analyze", "Curve analysis"));
                }
            }
            out.push(choice(&format!("int:{v}"), &format!("∫ d{x}")));
            if names.len() <= 3 {
                out.extend(fourier::choices(v));
            }
        }
    };
    match form {
        Form::Expr(s) => {
            let v = main_var(s);
            expr_ops(s, v.as_deref(), &mut out);
            if let Some(v) = v {
                out.insert(1, choice(&format!("roots:{v}"), "Roots"));
            }
        }
        Form::Function { body, var: v, .. } => {
            out.push(choice(&format!("roots:{v}"), "Roots"));
            expr_ops(body, Some(v), &mut out);
            // f(x) = ax² with a slider: still a curve in x.
            if !out.iter().any(|c| c.op == "analyze") {
                out.push(choice("analyze", "Curve analysis"));
            }
        }
        Form::Relation(l, _, r) => {
            let mut names = l.names();
            for n in r.names() {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            names.sort_by_key(|n| match n.as_str() {
                "x" => 0,
                "y" => 1,
                _ => 2,
            });
            let curve = names.iter().any(|v| v == "x") && names.iter().any(|v| v == "y");
            for v in names {
                out.push(choice(
                    &format!("solve:{v}"),
                    &format!("Solve for ${}$", name(&v)),
                ));
            }
            if curve {
                out.push(choice("analyze", "Curve analysis"));
            }
        }
        Form::Ode { .. } => {
            out.push(choice("ode", "Solve the equation"));
            out.push(choice("ode:general", "General solution"));
        }
        Form::System { .. } => {
            out.push(choice("ode", "Solve the system"));
            out.push(choice("ode:general", "General solution"));
        }
        Form::Derivative { .. } => out.push(choice("calc", "Differentiate")),
        Form::DerivativeAt { .. } => out.push(choice("calc", "Differentiate, then evaluate")),
        Form::Gradient { .. } => out.push(choice("calc", "Find the gradient")),
        Form::Integral { .. } => out.push(choice("calc", "Integrate")),
    }
    out
}
