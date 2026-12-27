//! Lagrange multipliers and Jacobians of a change of coordinates.

use super::*;

// ---- Lagrange multipliers -----------------------------------------------------

/// `f, g = c` typed in one row.
pub(super) fn lagrange_parts(source: &str) -> Option<(String, String)> {
    let mut depth = 0i32;
    let bytes = source.as_bytes();
    let mut at = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'{' | b'[' => depth += 1,
            b')' | b'}' | b']' => depth -= 1,
            b',' if depth == 0 => {
                at = Some(i);
                break;
            }
            _ => {}
        }
    }
    let at = at?;
    let (f, g) = (&source[..at], source[at + 1..].trim_start_matches("\\ "));
    if f.contains('=') || !g.contains('=') || g.contains("\\in") {
        return None;
    }
    Some((f.trim().to_owned(), g.trim().to_owned()))
}

pub(super) fn lagrange(f: &str, g: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let Ok(Statement::Expr(fe)) = crate::parse(f) else {
        return None;
    };
    let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(g) else {
        return None;
    };
    let _ = others;
    let f = to_sym(&fe, defs).ok()?;
    let g = sub(to_sym(&l, defs).ok()?, to_sym(&r, defs).ok()?);
    let mut vars: Vec<String> = Vec::new();
    for n in f.names().into_iter().chain(g.names()) {
        if !is_constant_name(&n) && !vars.contains(&n) {
            vars.push(n);
        }
    }
    vars.sort_by_key(|v| match v.as_str() {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => 3,
    });
    if !(2..=3).contains(&vars.len()) {
        return None;
    }
    let mut st = Steps::new();
    let done = lagrange_solve(&f, &g, &vars, &mut st);
    Some(report(
        done,
        "lagrange",
        vec![choice("lagrange", "Lagrange multipliers")],
        st,
    ))
}

pub(super) fn lagrange_solve(f: &Sym, g: &Sym, vars: &[String], st: &mut Steps) -> Done {
    let lambda = "lambda".to_string();
    let grad = |s: &Sym| -> Vec<Sym> {
        vars.iter()
            .map(|v| tidy_sym(&diff::derivative(s, v)))
            .collect()
    };
    let (gf, gg) = (grad(f), grad(g));
    st.push(
        "At an extreme point on the constraint, ∇f is a multiple of ∇g",
        format!("\\nabla f=\\lambda\\nabla g,\\ {}=0", latex(&tidy_sym(g))),
    );
    let mut eqs: Vec<Sym> = gf
        .iter()
        .zip(&gg)
        .map(|(a, b)| sub(a.clone(), mul2(var(&lambda), b.clone())))
        .collect();
    for ((a, b), v) in gf.iter().zip(&gg).zip(vars) {
        st.push(
            format!("The ${}$ parts", name(v)),
            format!("{}={}", latex(a), latex(&mul2(var("lambda"), b.clone()))),
        );
    }
    eqs.push(g.clone());
    let points = roots_of(&eqs, vars, std::slice::from_ref(&lambda));
    if points.is_empty() {
        return Err("Solve found no points where ∇f = λ∇g on the constraint".into());
    }
    let mut values: Vec<(Vec<Sym>, Sym)> = Vec::new();
    for p in points {
        let mut v = f.clone();
        for (x, at) in vars.iter().zip(&p) {
            v = v.subs_var(x, at);
        }
        let v = tidy_sym(&v);
        let v = if v.is_constant() && v.as_q().is_none() {
            exact(v.value())
        } else {
            v
        };
        st.push(
            format!("At ${}$", vec_latex(&p, Form::Paren)),
            format!("f={}", crate::symbolic::with_approx(&v)),
        );
        values.push((p, v));
    }
    let max = values
        .iter()
        .map(|(_, v)| v.value())
        .fold(f64::NEG_INFINITY, f64::max);
    let min = values
        .iter()
        .map(|(_, v)| v.value())
        .fold(f64::INFINITY, f64::min);
    let at = |target: f64| -> String {
        values
            .iter()
            .filter(|(_, v)| (v.value() - target).abs() < 1e-9)
            .map(|(p, _)| vec_latex(p, Form::Paren))
            .collect::<Vec<_>>()
            .join(",")
    };
    let value_of = |target: f64| -> String {
        let s = &values
            .iter()
            .find(|(_, v)| (v.value() - target).abs() < 1e-9)
            .unwrap()
            .1;
        latex(s)
    };
    if (max - min).abs() < 1e-9 {
        return Ok((
            format!(
                "f={}\\ \\text{{at}}\\ {}\\text{{, the only value where}}\\ \\nabla f=\\lambda\\nabla g",
                value_of(max),
                at(max)
            ),
            None,
        ));
    }
    Ok((
        format!(
            "\\max f={}\\ \\text{{at}}\\ {},\\ \\min f={}\\ \\text{{at}}\\ {}",
            value_of(max),
            at(max),
            value_of(min),
            at(min)
        ),
        None,
    ))
}

// ---- Jacobians of a change of coordinates -----------------------------------

/// `\frac{\partial(x,y)}{\partial(r,\theta)}`, with x and y from other rows
/// or the usual polar, cylindrical or spherical formulas.
pub(super) fn jacobian_fraction(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let s: String = source
        .replace("\\left", "")
        .replace("\\right", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let rest = s.strip_prefix("\\frac{\\partial(")?;
    let (top, rest) = rest.split_once(")}{\\partial(")?;
    let bottom = rest.strip_suffix(")}")?;
    let read = |list: &str| -> Option<Vec<String>> {
        list.split(',')
            .map(|p| match crate::parse(p).ok()? {
                Statement::Expr(Expr::Var(v)) => Some(v),
                _ => None,
            })
            .collect()
    };
    let (top, bottom) = (read(top)?, read(bottom)?);
    if top.len() != bottom.len() || !(2..=3).contains(&top.len()) {
        return None;
    }
    let mut st = Steps::new();
    let ctx = Ctx::new(others, defs);
    let standard = |v: &str| -> Option<Sym> {
        let b: Vec<&str> = bottom.iter().map(String::as_str).collect();
        let (r, t) = (var("r"), var("theta"));
        let cos = |a: Sym| func(Func::Cos, a);
        let sin = |a: Sym| func(Func::Sin, a);
        Some(match (b.as_slice(), v) {
            (["r", "theta"] | ["r", "theta", "z"], "x") => mul2(r, cos(t)),
            (["r", "theta"] | ["r", "theta", "z"], "y") => mul2(r, sin(t)),
            (["r", "theta", "z"], "z") => var("z"),
            (["rho", "phi", "theta"], "x") => mul(vec![var("rho"), sin(var("phi")), cos(t)]),
            (["rho", "phi", "theta"], "y") => mul(vec![var("rho"), sin(var("phi")), sin(t)]),
            (["rho", "phi", "theta"], "z") => mul2(var("rho"), cos(var("phi"))),
            _ => return None,
        })
    };
    let mut maps = Vec::new();
    for v in &top {
        let m = match ctx.values.get(v) {
            Some(e) => to_sym(e, defs).ok()?,
            None => standard(v)?,
        };
        maps.push(m);
    }
    st.push(
        "The change of coordinates",
        top.iter()
            .zip(&maps)
            .map(|(v, m)| format!("{}={}", name(v), latex(m)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let rows: Vec<Vec<Sym>> = maps
        .iter()
        .map(|m| {
            bottom
                .iter()
                .map(|b| tidy_sym(&diff::derivative(m, b)))
                .collect()
        })
        .collect();
    st.push(
        "Each row holds one new letter's partial derivatives",
        matrix_latex(&rows),
    );
    let d = tidy_sym(&det(&rows)?);
    let d = simplify_trig(&d);
    st.push("Take the determinant", latex(&d));
    Some(report(
        Ok((
            format!(
                "\\frac{{\\partial\\left({}\\right)}}{{\\partial\\left({}\\right)}}={}",
                names_text(&top),
                names_text(&bottom),
                latex(&d)
            ),
            Some(latex(&d)),
        )),
        "jacobian",
        vec![choice("jacobian", "Jacobian determinant")],
        st,
    ))
}

/// sin² + cos² = 1 where it makes the answer shorter.
pub(super) fn simplify_trig(s: &Sym) -> Sym {
    let mut best = s.clone();
    for a in ["theta", "phi"] {
        let c2 = powi(func(Func::Cos, var(a)), 2);
        let s2 = powi(func(Func::Sin, var(a)), 2);
        let swapped = tidy_sym(&replace_power(&best, &c2, &sub(n(1), s2.clone())));
        if latex(&swapped).len() < latex(&best).len() && tidy::same(&swapped, s) {
            best = swapped;
        }
        let swapped = tidy_sym(&replace_power(&best, &s2, &sub(n(1), c2)));
        if latex(&swapped).len() < latex(&best).len() && tidy::same(&swapped, s) {
            best = swapped;
        }
    }
    best
}
