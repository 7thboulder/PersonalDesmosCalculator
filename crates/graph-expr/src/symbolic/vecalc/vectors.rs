//! Rows whose answer is a vector.

use super::*;

// ---- Vector results ---------------------------------------------------------

pub(super) fn vector_ops(
    source: &str,
    expr: &Expr,
    c: Vec<Sym>,
    vars: &[String],
    form: Form,
    op: Option<&str>,
    ctx: &mut Ctx,
) -> Report {
    let field = c.iter().any(|s| vars.iter().any(|v| s.has(v)));
    let mut choices = vec![choice("vcalc", "Work it out")];
    if field {
        choices.push(choice("div", "Divergence $\\nabla\\cdot F$"));
        choices.push(choice("curl", "Curl $\\nabla\\times F$"));
        choices.push(choice("jacobian", "Jacobian matrix"));
        choices.push(choice("potential", "Is it conservative? (potential)"));
        choices.push(choice("laplacian", "Laplacian of each component"));
    } else {
        choices.push(choice("norm", "Length $\\left|v\\right|$"));
        choices.push(choice("unit", "Unit vector"));
        if c.len() == 2 {
            choices.push(choice("polar", "Polar coordinates"));
        } else {
            choices.push(choice("cylindrical", "Cylindrical coordinates"));
            choices.push(choice("spherical", "Spherical coordinates"));
        }
    }
    if let Expr::Apply(o, args) = expr {
        if (o == DOT || o == CROSS) && args.len() == 2 {
            choices.insert(1, choice("angle", "Angle between the vectors"));
        }
    }
    let op = op
        .filter(|o| choices.iter().any(|c| c.op == *o))
        .unwrap_or("vcalc");
    let mut st = Steps::new();
    let done = match op {
        "div" => {
            field_steps("div", &c, vars, &mut st);
            let d = tidy_sym(&divergence(&pad_to(&c, vars.len()), vars));
            Ok((format!("\\nabla\\cdot F={}", latex(&d)), Some(latex(&d))))
        }
        "curl" => {
            field_steps("curl", &c, vars, &mut st);
            let k = tidy_all(&curl(&pad_to(&c, vars.len()), vars));
            if k.len() == 1 {
                Ok((
                    format!("\\nabla\\times F={}", latex(&k[0])),
                    Some(latex(&k[0])),
                ))
            } else {
                Ok((
                    format!("\\nabla\\times F={}", vec_latex(&k, form)),
                    Some(vec_row(&k)),
                ))
            }
        }
        "jacobian" => {
            let f = pad_to(&c, vars.len());
            let rows: Vec<Vec<Sym>> = f
                .iter()
                .map(|c| {
                    vars.iter()
                        .map(|v| tidy_sym(&diff::derivative(c, v)))
                        .collect()
                })
                .collect();
            st.push(
                format!(
                    "Each row holds one component's partial derivatives in ${}$",
                    names_text(vars)
                ),
                format!("J={}", matrix_latex(&rows)),
            );
            match (rows.len() == vars.len()).then(|| det(&rows)).flatten() {
                Some(d) => {
                    let d = tidy_sym(&d);
                    st.push("Its determinant", format!("\\det J={}", latex(&d)));
                    Ok((
                        format!("J={},\\ \\det J={}", matrix_latex(&rows), latex(&d)),
                        None,
                    ))
                }
                None => Ok((format!("J={}", matrix_latex(&rows)), None)),
            }
        }
        "potential" => potential_op(&c, vars, &mut st).map(|(r, a)| (r, Some(a))),
        "laplacian" => {
            let l: Vec<Sym> = c.iter().map(|f| tidy_sym(&laplacian(f, vars))).collect();
            st.push(
                "Take the Laplacian of each component",
                format!("\\nabla^{{2}}F={}", vec_latex(&l, form)),
            );
            Ok((
                format!("\\nabla^{{2}}F={}", vec_latex(&l, form)),
                Some(vec_row(&l)),
            ))
        }
        "norm" => {
            let sq = tidy_sym(&dot(&c, &c));
            st.push(
                "The length is the square root of the sum of the squares",
                format!("\\left|v\\right|=\\sqrt{{{}}}", latex(&sq)),
            );
            let l = tidy_sym(&sqrt(sq));
            Ok((
                format!("\\left|v\\right|={}", scalar_shown(&l)),
                Some(latex(&l)),
            ))
        }
        "unit" => {
            let l = tidy_sym(&norm(&c));
            if l.is_zero() {
                return report(
                    Err("The zero vector has no direction".into()),
                    op,
                    choices,
                    st,
                );
            }
            st.push(
                "Divide by the length",
                format!("\\left|v\\right|={}", latex(&l)),
            );
            let u = tidy_all(&scale(&div(n(1), l), &c));
            Ok((
                format!("\\hat{{v}}={}", vec_shown(&u, form)),
                Some(vec_row(&u)),
            ))
        }
        "angle" => angle_op(expr, ctx, &mut st),
        "polar" | "cylindrical" | "spherical" => coords_op(&c, op, &mut st),
        _ => vcalc(source, expr, &c, form, &mut st, ctx),
    };
    report(done, op, choices, st)
}

pub(super) fn vcalc(
    source: &str,
    expr: &Expr,
    c: &[Sym],
    form: Form,
    st: &mut Steps,
    ctx: &mut Ctx,
) -> Done {
    st.push("Start with", source.to_owned());
    explain(expr, st, ctx, form);
    let c = tidy_all(c);
    Ok((vec_shown(&c, form), Some(vec_row(&c))))
}

/// A line of working for the top operation: the formula it uses.
pub(super) fn explain(expr: &Expr, st: &mut Steps, ctx: &mut Ctx, form: Form) {
    if let Expr::Call(Builtin::Abs, args) = expr {
        if let Some(Ok(v)) = args.first().map(|a| ctx.vector(a)) {
            let v = tidy_all(&v);
            st.push(
                "The length is the square root of the sum of the squares",
                format!(
                    "\\sqrt{{{}}}",
                    v.iter()
                        .map(|c| format!("{}^{{2}}", paren(c)))
                        .collect::<Vec<_>>()
                        .join("+")
                ),
            );
        }
        return;
    }
    // ∇f: a point of partial derivatives.
    let comps: Vec<&Expr> = match expr {
        Expr::Point(a, b) => vec![a.as_ref(), b.as_ref()],
        Expr::Point3(a, b, c) => vec![a.as_ref(), b.as_ref(), c.as_ref()],
        _ => Vec::new(),
    };
    let parts: Option<Vec<(&String, &Expr)>> = (!comps.is_empty())
        .then(|| {
            comps
                .iter()
                .map(|e| match e {
                    Expr::Derivative(v, body) => Some((v, body.as_ref())),
                    _ => None,
                })
                .collect()
        })
        .flatten();
    if let Some(parts) = parts {
        if let Ok(V::S(f)) = ctx.ev(parts[0].1) {
            st.push(
                "The gradient holds the partial derivative in each letter",
                format!("f={}", latex(&f)),
            );
            for (v, _) in &parts {
                let mut inner = Steps::new();
                let d = diff::derivative_steps(&f, v, &mut inner);
                st.push(
                    format!("Partial derivative in ${}$", name(v)),
                    format!(
                        "\\frac{{\\partial f}}{{\\partial {}}}={}",
                        name(v),
                        latex(&tidy_sym(&d))
                    ),
                );
            }
        }
        return;
    }
    let Expr::Apply(op, args) = expr else {
        return;
    };
    if (op == "div" || op == "curl") && args.len() == 1 {
        if let Ok((f, vars)) = ctx.field(&args[0]) {
            field_steps(op, &f, &vars, st);
        }
        return;
    }
    if op == LAPLACIAN && args.len() == 1 {
        if let Ok(V::S(f)) = ctx.ev(&args[0]) {
            let vars = ctx.vars_of(&args[0], std::slice::from_ref(&f));
            st.push(
                "The Laplacian adds the second partial derivatives",
                vars.iter()
                    .map(|v| tidy_sym(&diff::derivative(&diff::derivative(&f, v), v)))
                    .map(|d| paren(&d))
                    .collect::<Vec<_>>()
                    .join("+"),
            );
        }
        return;
    }
    let two = |ctx: &mut Ctx| -> Option<(Vec<Sym>, Vec<Sym>)> {
        let a = ctx.vector(args.first()?).ok()?;
        let b = ctx.vector(args.get(1)?).ok()?;
        Some((tidy_all(&a), tidy_all(&b)))
    };
    if op == CROSS {
        if let Some((a, b)) = two(ctx) {
            let (a, b) = (pad(&a), pad(&b));
            let m = |x: &Sym, y: &Sym| format!("{}\\cdot {}", paren(x), paren(y));
            st.push(
                "The cross product: each component is a 2×2 determinant of the other two",
                format!(
                    "\\left({}-{},\\ {}-{},\\ {}-{}\\right)",
                    m(&a[1], &b[2]),
                    m(&a[2], &b[1]),
                    m(&a[2], &b[0]),
                    m(&a[0], &b[2]),
                    m(&a[0], &b[1]),
                    m(&a[1], &b[0])
                ),
            );
        }
    } else if op == DOT {
        if let Some((a, b)) = two(ctx) {
            let len = a.len().max(b.len());
            let (a, b) = (pad_to(&a, len), pad_to(&b, len));
            st.push(
                "The dot product multiplies matching components and adds",
                a.iter()
                    .zip(&b)
                    .map(|(x, y)| format!("{}\\cdot {}", paren(x), paren(y)))
                    .collect::<Vec<_>>()
                    .join("+"),
            );
        }
    } else if op == "proj" {
        if let Some((a, b)) = two(ctx) {
            let ab = tidy_sym(&dot(&a, &b));
            let bb = tidy_sym(&dot(&b, &b));
            st.push(
                "Project with (a·b / b·b) b",
                format!(
                    "\\operatorname{{proj}}_{{b}}a=\\frac{{{}}}{{{}}}{}",
                    latex(&ab),
                    latex(&bb),
                    vec_latex(&b, form)
                ),
            );
        }
    } else if op == "comp" {
        if let Some((a, b)) = two(ctx) {
            let ab = tidy_sym(&dot(&a, &b));
            let bl = tidy_sym(&norm(&b));
            st.push(
                "The scalar component is a·b / |b|",
                format!(
                    "\\operatorname{{comp}}_{{b}}a=\\frac{{{}}}{{{}}}",
                    latex(&ab),
                    latex(&bl)
                ),
            );
        }
    }
}

/// The working for ∇·F or ∇×F: the formula, then each partial derivative.
pub(super) fn field_steps(op: &str, f: &[Sym], vars: &[String], st: &mut Steps) {
    let f = pad_to(f, vars.len());
    let d = |c: &Sym, v: &str| tidy_sym(&diff::derivative(c, v));
    if op == "div" {
        st.push(
            "The divergence adds the partial derivative of each component in its own letter",
            format!(
                "\\nabla\\cdot F={}",
                f.iter()
                    .zip(vars)
                    .map(|(c, v)| format!(
                        "\\frac{{\\partial}}{{\\partial {}}}\\left[{}\\right]",
                        name(v),
                        latex(c)
                    ))
                    .collect::<Vec<_>>()
                    .join("+")
            ),
        );
        st.push(
            "Differentiate each component",
            f.iter()
                .zip(vars)
                .map(|(c, v)| paren(&d(c, v)))
                .collect::<Vec<_>>()
                .join("+"),
        );
        return;
    }
    if vars.len() == 2 {
        st.push(
            "In the plane the curl is the one number Q_x − P_y",
            format!(
                "{}-{}",
                paren(&d(&f[1], &vars[0])),
                paren(&d(&f[0], &vars[1]))
            ),
        );
        return;
    }
    let (x, y, z) = (&vars[0], &vars[1], &vars[2]);
    st.push(
        "The curl is the determinant with î, ĵ, k̂ on top, the partial derivatives in the middle and F below",
        format!(
            "\\nabla\\times F=\\left(R_{{{y}}}-Q_{{{z}}},P_{{{z}}}-R_{{{x}}},Q_{{{x}}}-P_{{{y}}}\\right)",
            x = name(x),
            y = name(y),
            z = name(z)
        ),
    );
    st.push(
        "Take the partial derivatives",
        format!(
            "\\left({}-{},{}-{},{}-{}\\right)",
            paren(&d(&f[2], y)),
            paren(&d(&f[1], z)),
            paren(&d(&f[0], z)),
            paren(&d(&f[2], x)),
            paren(&d(&f[1], x)),
            paren(&d(&f[0], y))
        ),
    );
}

pub(super) fn paren(s: &Sym) -> String {
    if matches!(s, Sym::Add(_)) || s.is_negative() {
        format!("\\left({}\\right)", latex(s))
    } else {
        latex(s)
    }
}

pub(super) fn angle_op(expr: &Expr, ctx: &mut Ctx, st: &mut Steps) -> Done {
    let Expr::Apply(_, args) = expr else {
        return Err("Type two vectors with · between them".into());
    };
    let a = tidy_all(&ctx.vector(&args[0])?);
    let b = tidy_all(&ctx.vector(&args[1])?);
    let ab = tidy_sym(&dot(&a, &b));
    let la = tidy_sym(&norm(&a));
    let lb = tidy_sym(&norm(&b));
    if la.is_zero() || lb.is_zero() {
        return Err("The zero vector makes no angle".into());
    }
    st.push(
        "The angle comes from a·b = |a||b|cos θ",
        format!(
            "\\cos\\theta=\\frac{{{}}}{{{}\\cdot {}}}",
            latex(&ab),
            paren(&la),
            paren(&lb)
        ),
    );
    let cos = tidy_sym(&div(ab, mul2(la, lb)));
    let theta = tidy_sym(&func(Func::Acos, cos.clone()));
    let deg = theta.value().to_degrees();
    Ok((
        format!(
            "\\theta={}\\approx {}^{{\\circ}}",
            crate::symbolic::with_approx(&theta),
            (deg * 100.0).round() / 100.0
        ),
        Some(latex(&theta)),
    ))
}

pub(super) fn atan2_exact(x: &Sym, y: &Sym) -> Sym {
    let t = y.value().atan2(x.value());
    for d in [1, 2, 3, 4, 6, 12] {
        let k = t / std::f64::consts::PI * d as f64;
        if (k - k.round()).abs() < 1e-9 {
            return mul2(frac(k.round() as i128, d), pi());
        }
    }
    if x.value() > 0.0 {
        tidy_sym(&func(Func::Atan, div(y.clone(), x.clone())))
    } else {
        num_f64(t)
    }
}

pub(super) fn coords_op(c: &[Sym], op: &str, st: &mut Steps) -> Done {
    let (x, y) = (c[0].clone(), c[1].clone());
    let r = tidy_sym(&sqrt(add2(powi(x.clone(), 2), powi(y.clone(), 2))));
    let theta = atan2_exact(&x, &y);
    st.push(
        if c.len() == 2 {
            "The distance from the origin and the angle from the positive x-axis"
        } else {
            "The distance from the z-axis and the angle around it"
        },
        format!(
            "r=\\sqrt{{x^{{2}}+y^{{2}}}}={},\\ \\theta={}",
            latex(&r),
            latex(&theta)
        ),
    );
    match op {
        "polar" => Ok((
            format!(
                "\\left(r,\\theta\\right)=\\left({},{}\\right)",
                latex(&r),
                latex(&theta)
            ),
            None,
        )),
        "cylindrical" => Ok((
            format!(
                "\\left(r,\\theta,z\\right)=\\left({},{},{}\\right)",
                latex(&r),
                latex(&theta),
                latex(&c[2])
            ),
            None,
        )),
        _ => {
            let z = c[2].clone();
            let rho = tidy_sym(&sqrt(add2(powi(r.clone(), 2), powi(z.clone(), 2))));
            if rho.is_zero() {
                return Ok((
                    "\\left(\\rho,\\phi,\\theta\\right)=\\left(0,0,0\\right)".into(),
                    None,
                ));
            }
            let phi = atan2_exact(&z, &r);
            st.push(
                "The distance from the origin and the angle down from the z-axis",
                format!(
                    "\\rho=\\sqrt{{x^{{2}}+y^{{2}}+z^{{2}}}}={},\\ \\phi=\\arccos\\frac{{z}}{{\\rho}}={}",
                    latex(&rho),
                    latex(&phi)
                ),
            );
            Ok((
                format!(
                    "\\left(\\rho,\\phi,\\theta\\right)=\\left({},{},{}\\right)",
                    latex(&rho),
                    latex(&phi),
                    latex(&theta)
                ),
                None,
            ))
        }
    }
}

/// φ with ∇φ = F, found one letter at a time, or why there is none.
pub(super) fn potential(c: &[Sym], vars: &[String], st: &mut Steps) -> Result<Option<Sym>, String> {
    let f = pad_to(c, vars.len());
    let k = curl(&f, vars);
    if !k.iter().all(|s| tidy::same(&tidy_sym(s), &n(0))) {
        return Ok(None);
    }
    let mut phi = n(0);
    for (i, v) in vars.iter().enumerate() {
        // What is still missing in this letter's component.
        let rest = tidy_sym(&sub(f[i].clone(), diff::derivative(&phi, v)));
        if rest.is_zero() {
            continue;
        }
        if vars[..i].iter().any(|u| rest.has(u)) {
            return Err("Solve couldn't integrate this field back to a potential".into());
        }
        let g = integrate::antiderivative(&rest, v, &mut Steps::quiet())
            .ok_or("Solve couldn't integrate this field back to a potential")?;
        st.push(
            format!("Integrate in ${}$ what is still missing", name(v)),
            format!(
                "\\int {}\\ d{}={}",
                paren(&rest),
                name(v),
                latex(&tidy_sym(&g))
            ),
        );
        phi = add2(phi, g);
    }
    let phi = tidy_sym(&phi);
    // Never give a potential whose gradient isn't F.
    for (i, v) in vars.iter().enumerate() {
        if !tidy::same(&diff::derivative(&phi, v), &f[i]) {
            return Err("Solve couldn't integrate this field back to a potential".into());
        }
    }
    Ok(Some(phi))
}

pub(super) fn potential_op(
    c: &[Sym],
    vars: &[String],
    st: &mut Steps,
) -> Result<(String, String), String> {
    let f = pad_to(c, vars.len());
    let k = tidy_all(&curl(&f, vars));
    st.push(
        "A field is conservative when its curl is zero (on a simply connected region)",
        if k.len() == 1 {
            format!("Q_{{x}}-P_{{y}}={}", latex(&k[0]))
        } else {
            format!("\\nabla\\times F={}", vec_latex(&k, Form::Paren))
        },
    );
    match potential(c, vars, st)? {
        None => Ok((
            "\\text{not conservative:}\\ \\nabla\\times F\\ne 0".into(),
            "0".into(),
        )),
        Some(phi) => {
            st.push(
                "Check: the gradient of φ is F",
                "\\nabla\\phi=F".to_string(),
            );
            Ok((
                format!(
                    "\\text{{conservative,}}\\ \\phi\\left({}\\right)={}+C",
                    names_text(vars),
                    latex(&phi)
                ),
                latex(&phi),
            ))
        }
    }
}
