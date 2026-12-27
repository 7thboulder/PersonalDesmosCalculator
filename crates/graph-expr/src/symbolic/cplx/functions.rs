//! Functions of z: residues, Laurent expansions and Cauchy–Riemann.

use super::*;

// ---- Functions of z ------------------------------------------------------------

pub(super) fn function_ops(
    e: &Expr,
    v: &str,
    source: &str,
    defs: &Defs,
    op: Option<&str>,
) -> Option<Report> {
    let x = name(v);
    let parts_only = takes_parts(source);
    let body = if parts_only {
        None
    } else {
        to_sym(e, defs).ok()
    };
    let singular = body.as_ref().map(|b| singular_points(b, v));
    let mut ops = Vec::new();
    let mut points: Vec<Sym> = Vec::new();
    if let Some(Ok(sing)) = &singular {
        points = match sing {
            Singular::Points(p) => p.clone(),
            Singular::Infinite(g) => enumerate(g, 7.0),
        };
        if !points.is_empty() {
            ops.push(choice("residues", "Residues"));
        }
        for (k, p) in points.iter().enumerate().take(6) {
            ops.push(choice(
                &format!("laurent:{k}"),
                &format!("Laurent series at ${x}={}$", latex(p)),
            ));
        }
        if points.is_empty() {
            ops.push(choice("laurent:0", &format!("Taylor series at ${x}=0$")));
        }
    }
    if !parts_only {
        // Roots first when there's nothing singular to look at.
        let at = if points.is_empty() { 0 } else { ops.len() };
        ops.insert(at, choice("croots", "Roots in ℂ"));
    }
    ops.push(choice("cr", "Cauchy–Riemann"));
    let default = ops[0].op.clone();
    let chosen = match op {
        None => default,
        Some(o) if ops.iter().any(|c| c.op == o) => o.to_owned(),
        // Simplify, differentiate and the rest are Solve's usual work.
        Some(_) => return None,
    };
    // The usual choices after these, without real roots.
    if let Ok(form) = crate::symbolic::read(source, defs) {
        for c in crate::symbolic::choices(&form) {
            if !c.op.starts_with("roots") && !ops.iter().any(|o| o.op == c.op) {
                ops.push(c);
            }
        }
    }
    let mut st = Steps::new();
    let done = match chosen.as_str() {
        "cr" => cauchy_riemann(e, v, defs, &mut st),
        "croots" => {
            let f = body.clone()?;
            st.push(
                format!("Find where it is zero, with ${x}$ complex"),
                format!("{}=0", latex(&f)),
            );
            solve_for(&f, v, &mut st).and_then(|r| finish_roots(&f, v, r, &mut st))
        }
        "residues" => {
            let f = body.clone()?;
            residues(&f, v, singular?.ok()?, &mut st)
        }
        o => {
            let f = body.clone()?;
            let k: usize = o.strip_prefix("laurent:")?.parse().ok()?;
            let a = points.get(k).cloned().unwrap_or(n(0));
            laurent_op(&f, v, &a, &points, &mut st)
        }
    };
    Some(report(done, &chosen, ops, st))
}

/// Res_{z=a} f(z), typed.
pub(super) fn residue_row(rest: &str, defs: &Defs, st: &mut Steps) -> Done {
    let (sub_text, body) = group(rest).ok_or("Put the point under Res, like Res_{z=i}")?;
    let (v, a) = sub_text
        .split_once('=')
        .ok_or("Put the point under Res, like Res_{z=i}")?;
    let v = v.trim().trim_start_matches('\\').to_owned();
    let a = match crate::parse(a.trim()) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs)?,
        _ => return Err("Solve can't read the point under Res".into()),
    };
    let f = match crate::parse(body.trim()) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs)?,
        _ => return Err("Solve can't read the function after Res".into()),
    };
    let alone = matches!(singular_points(&f, &v), Ok(Singular::Points(ref p)) if p.len() <= 1);
    let r = residue_at(&f, &v, &nice(&a), alone, st)?;
    Ok((
        match number_parts(&r) {
            Some((p, q)) => show_number(&p, &q),
            None => latex(&r),
        },
        None,
    ))
}

pub(super) fn residues(f: &Sym, v: &str, sing: Singular, st: &mut Steps) -> Done {
    let x = name(v);
    let (points, infinite) = match sing {
        Singular::Points(p) => (p, None),
        Singular::Infinite(g) => (enumerate(&g, 7.0), Some(g)),
    };
    st.push(
        format!(
            "Find the singular points: where ${}$ is undefined",
            latex(f)
        ),
        match &infinite {
            Some(g) => format!(
                "{x}={},\\ k\\in\\mathbb{{Z}}",
                g.iter().map(latex).collect::<Vec<_>>().join(",\\ ")
            ),
            None => points
                .iter()
                .map(|p| format!("{x}={}", latex(p)))
                .collect::<Vec<_>>()
                .join(",\\quad "),
        },
    );
    if points.is_empty() {
        return Ok((
            "\\text{no singular points, so no residues}".to_string(),
            None,
        ));
    }
    let alone = points.len() == 1 && infinite.is_none();
    let mut shown = Vec::new();
    for p in points.iter().take(8) {
        let r = residue_at(f, v, p, alone, st)?;
        shown.push(format!(
            "\\operatorname{{Res}}_{{{x}={}}}={}",
            latex(p),
            match number_parts(&r) {
                Some((a, b)) => show_number(&a, &b),
                None => latex(&r),
            }
        ));
    }
    let mut result = shown.join(",\\quad ");
    if infinite.is_some() {
        result.push_str("\\quad\\text{(the singular points nearest }0\\text{)}");
    }
    Ok((result, None))
}

pub(super) fn laurent_op(f: &Sym, v: &str, a: &Sym, points: &[Sym], st: &mut Steps) -> Done {
    let x = name(v);
    let at = latex(a);
    let alone = points.len() <= 1;
    let l = laurent(f, v, a, 3, alone)
        .ok_or_else(|| format!("Solve can't expand this about ${x}={at}$"))?;
    if a.is_zero() {
        st.push(
            format!("Expand each part in powers of ${x}$, using the series of $e^{{u}}$, $\\sin u$, $\\cos u$, $\\ln(1+u)$ and $\\frac{{1}}{{1-u}}$"),
            String::new(),
        );
    } else {
        st.push(
            format!(
                "Put ${x}={at}+t$ and expand each part in powers of $t={}$",
                latex(&nice(&sub(var(v), a.clone())))
            ),
            String::new(),
        );
    }
    let regular = !points.iter().any(|p| tidy_same(p, a));
    let mut series = laurent_latex(&l, v, a);
    // A polynomial's series ends.
    if poly::coeffs(f, v).is_some() {
        series = series.trim_end_matches("+\\cdots").to_owned();
    }
    // Where the series holds: out to the nearest other singular point.
    let others: Vec<f64> = points
        .iter()
        .filter(|p| !tidy_same(p, a))
        .map(|p| value_of(&sub(p.clone(), a.clone())).abs())
        .collect();
    let gap = latex(&nice(&sub(var(v), a.clone())));
    let region = match others
        .iter()
        .cloned()
        .fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.min(d))))
    {
        Some(r) => {
            let exact = points
                .iter()
                .filter(|p| !tidy_same(p, a))
                .map(|p| modulus_of(&sub(p.clone(), a.clone())))
                .find(|m| (m.value() - r).abs() < 1e-9)
                .map(|m| latex(&m))
                .unwrap_or_else(|| crate::format::value_latex(r));
            if regular {
                format!("\\left|{gap}\\right|<{exact}")
            } else {
                format!("0<\\left|{gap}\\right|<{exact}")
            }
        }
        None if regular => "\\text{every }".to_owned() + &x,
        None => format!("0<\\left|{gap}\\right|"),
    };
    let kind = match (l.essential, l.lowest) {
        (true, _) => "an essential singularity (infinitely many negative powers)".to_owned(),
        (false, Some(lo)) if lo >= 0 => {
            if points.iter().any(|p| tidy_same(p, a)) {
                "a removable singularity (no negative powers)".to_owned()
            } else {
                "a regular point: this is the Taylor series".to_owned()
            }
        }
        (false, Some(-1)) => "a simple pole".to_owned(),
        (false, Some(lo)) => format!("a pole of order {}", -lo),
        _ => String::new(),
    };
    st.push(
        format!("Valid for ${region}$; ${x}={at}$ is {kind}"),
        format!("f({x})={series}"),
    );
    let res = match number_parts(&l.residue) {
        Some((p, q)) => rect(&p, &q),
        None => nice(&l.residue),
    };
    st.push(
        format!("The residue is the coefficient of $\\frac{{1}}{{{gap}}}$"),
        format!("\\operatorname{{Res}}_{{{x}={at}}}={}", latex(&res)),
    );
    Ok((
        format!("f({x})={series}\\quad\\left({region}\\right)"),
        None,
    ))
}

pub(super) fn modulus_of(s: &Sym) -> Sym {
    match number_parts(s) {
        Some((a, b)) => modulus(&a, &b),
        None => nice(&func(Func::Abs, s.clone())),
    }
}

// ---- Cauchy–Riemann --------------------------------------------------------

pub(super) fn cauchy_riemann(e: &Expr, v: &str, defs: &Defs, st: &mut Steps) -> Done {
    let used = expr_names(e);
    let (xn, yn) = part_names(v, &used);
    let (un, wn) = if xn == "u" { ("P", "Q") } else { ("u", "v") };
    let (xs, ys, vs) = (name(&xn), name(&yn), name(v));
    crate::symbolic::convert::take_notes();
    let s = to_sym(&replace_var(e, v, &split_expr(&xn, &yn)), defs)?;
    crate::symbolic::convert::take_notes();
    let (u, w) =
        cparts(&s, false).ok_or("Solve can't split this function into real and imaginary parts")?;
    st.push(
        format!("Write ${vs}={xs}+i{ys}$ and split $f$ into ${un}+i{wn}$"),
        format!("{un}={},\\quad {wn}={}", latex(&u), latex(&w)),
    );
    let d = |s: &Sym, x: &str| nice(&crate::symbolic::diff::derivative(s, x));
    let (ux, uy, wx, wy) = (d(&u, &xn), d(&u, &yn), d(&w, &xn), d(&w, &yn));
    st.push(
        "The partial derivatives",
        format!(
            "{un}_{{{xs}}}={},\\ {un}_{{{ys}}}={},\\ {wn}_{{{xs}}}={},\\ {wn}_{{{ys}}}={}",
            latex(&ux),
            latex(&uy),
            latex(&wx),
            latex(&wy)
        ),
    );
    let e1 = nice(&sub(ux.clone(), wy.clone()));
    let e2 = nice(&add2(uy.clone(), wx.clone()));
    st.push(
        format!("The Cauchy–Riemann equations ${un}_{{{xs}}}={wn}_{{{ys}}}$ and ${un}_{{{ys}}}=-{wn}_{{{xs}}}$"),
        format!(
            "{}={},\\quad {}={}",
            latex(&ux),
            latex(&wy),
            latex(&uy),
            latex(&nice(&neg(wx.clone())))
        ),
    );
    if identically_zero(&e1, &xn, &yn) && identically_zero(&e2, &xn, &yn) {
        let fd = to_sym(e, defs)
            .ok()
            .map(|b| nice(&crate::symbolic::diff::derivative(&b, v)));
        let via_parts = rect(&ux, &wx);
        st.push(
            format!("They hold everywhere the partials are continuous, so $f$ is analytic there, with $f'={un}_{{{xs}}}+i{wn}_{{{xs}}}$"),
            format!("f'={}", latex(&via_parts)),
        );
        let result = match fd {
            Some(fd) if !takes_parts_sym(&fd) => format!(
                "\\text{{analytic: the Cauchy–Riemann equations hold, }}f'({vs})={}",
                latex(&fd)
            ),
            _ => format!(
                "\\text{{analytic: the Cauchy–Riemann equations hold, }}f'={}",
                latex(&via_parts)
            ),
        };
        return Ok((result, None));
    }
    let mut quiet = Steps::new();
    let solved = real_system(&e1, &e2, &xn, &yn, &mut quiet);
    for s in quiet.into_steps() {
        st.push(s.note, s.latex);
    }
    let result = match solved {
        Ok(System::Points(p)) if p.is_empty() => {
            "\\text{the equations never both hold: complex-differentiable nowhere, so analytic nowhere}".to_owned()
        }
        Ok(System::Points(p)) => {
            let pts: Vec<String> = p
                .iter()
                .map(|(a, b)| format!("{vs}={}", rect_latex(a, b)))
                .collect();
            format!(
                "\\text{{complex-differentiable only at }}{}\\text{{, so analytic nowhere (no open set)}}",
                pts.join(",\\ ")
            )
        }
        Ok(System::Curve(eq)) => format!(
            "\\text{{complex-differentiable only where }}{eq}\\text{{, so analytic nowhere (a curve holds no open set)}}"
        ),
        Ok(System::Every) => "\\text{analytic}".to_owned(),
        Err(_) => format!(
            "\\text{{complex-differentiable only where }}{}=0\\text{{ and }}{}=0",
            latex(&e1),
            latex(&e2)
        ),
    };
    Ok((result, None))
}

pub(super) fn takes_parts_sym(s: &Sym) -> bool {
    let mut found = false;
    walk(s, &mut |t| found |= matches!(t, Sym::Fn(Func::Abs, _)));
    found
}
