//! Contour integrals.

use super::*;

// ---- Contour integrals ---------------------------------------------------------

/// A path z(t) for t from t0 to t1.
pub(super) struct Path {
    z: Sym,
    t0: Sym,
    t1: Sym,
    /// Centre and radius, for a circle.
    circle: Option<(Sym, Sym)>,
    shown: String,
}

pub(super) const TP: &str = "t";

/// `\int_{C}` with C a curve on another row.
pub(super) fn contour_named<'a>(source: &str, others: &'a [String]) -> Option<&'a String> {
    let rest = source.trim().strip_prefix("\\int_")?;
    let (sub, _) = group(rest)?;
    let name = sub.trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    others.iter().find(|o| curve_row(o, name).is_some())
}

/// The body of a `C(t) = …` row and its restriction, if `row` is one.
pub(super) fn curve_row<'a>(row: &'a str, name: &str) -> Option<(&'a str, Option<&'a str>)> {
    let t = row.trim();
    let rest = t
        .strip_prefix(&format!("{name}\\left(t\\right)="))
        .or_else(|| t.strip_prefix(&format!("{name}(t)=")))?;
    for (open, close) in [("\\left\\{", "\\right\\}"), ("\\{", "\\}")] {
        if let Some(body) = rest.strip_suffix(close) {
            if let Some(at) = body.rfind(open) {
                return Some((&body[..at], Some(&body[at + open.len()..])));
            }
        }
    }
    Some((rest, None))
}

/// A braced group or single character at the start: (inside, rest).
pub(super) fn group(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if let Some(body) = s.strip_prefix('{') {
        let mut depth = 1;
        for (i, ch) in body.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((body[..i].to_owned(), &body[i + 1..]));
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    let ch = s.chars().next()?;
    Some((ch.to_string(), &s[ch.len_utf8()..]))
}

/// `a\le t\le b`.
pub(super) fn t_range(text: &str, defs: &Defs) -> Option<(Sym, Sym)> {
    let t = text
        .replace("\\leq", "\\le")
        .replace("\\lt", "<")
        .replace('<', "\\le");
    let parts: Vec<&str> = t.split("\\le").collect();
    let [a, mid, b] = parts.as_slice() else {
        return None;
    };
    if mid.trim() != "t" {
        return None;
    }
    let read = |s: &str| match crate::parse(s.trim()) {
        Ok(Statement::Expr(e)) => to_sym(&e, defs).ok(),
        _ => None,
    };
    Some((read(a)?, read(b)?))
}

pub(super) fn contour(source: &str, others: &[String], defs: &Defs) -> (Done, Steps) {
    let mut st = Steps::new();
    let done = contour_inner(source, others, defs, &mut st);
    (done, st)
}

pub(super) fn contour_inner(source: &str, others: &[String], defs: &Defs, st: &mut Steps) -> Done {
    let t = source.trim();
    let (closed_sign, rest) = if let Some(r) = t.strip_prefix("\\oint") {
        (true, r)
    } else if let Some(r) = t.strip_prefix("\\int") {
        (false, r)
    } else {
        return Err("Write a contour integral as \\oint_{|z|=2} f(z)\\,dz".into());
    };
    let rest = rest
        .trim_start()
        .strip_prefix('_')
        .ok_or("Put the contour under the integral sign, like ∮ with |z|=2 below it")?;
    let (sub_text, mut rest) =
        group(rest).ok_or("The contour under the integral sign isn't finished")?;
    if let Some(r) = rest.trim_start().strip_prefix('^') {
        rest = group(r).ok_or("Unfinished limit")?.1;
    }
    // The body and its d-variable at the end.
    let body_text = rest.trim();
    let (body_text, v) =
        strip_differential(body_text).ok_or("End the integral with dz (or d and the variable)")?;
    let body = match crate::parse(&body_text) {
        Ok(Statement::Expr(e)) => e,
        Ok(_) => return Err("The integral's body should be an expression".into()),
        Err(e) => return Err(e),
    };
    let x = name(&v);
    let path = read_path(&sub_text, &v, others, defs)?;
    let parts_only = takes_parts(&body_text);
    let f = if parts_only {
        None
    } else {
        Some(to_sym(&body, defs)?)
    };
    let z0 = nice(&path.z.subs_var(TP, &path.t0));
    let z1 = nice(&path.z.subs_var(TP, &path.t1));
    let closed = path.circle.is_some() || tidy_same(&z0, &z1);
    if closed_sign && !closed {
        return Err("∮ needs a closed curve: this one doesn't end where it starts".into());
    }
    st.push(format!("The path: {}", path.shown), String::new());
    let numeric = numeric_contour(&body, &v, &path, defs);
    let exact = match (&f, closed) {
        (Some(f), true) => residue_theorem(f, &v, &path, st)?,
        (Some(f), false) => match endpoints(f, &v, &z0, &z1, st) {
            Some(s) => s,
            None => parametrized(&body, &v, &path, defs, st)?,
        },
        (None, _) => parametrized(&body, &v, &path, defs, st)?,
    };
    let (re, im) = number_parts(&exact).ok_or("Solve couldn't simplify the answer to a number")?;
    if let Some(num) = numeric {
        let c = C::new(re.value(), im.value());
        if c.finite() && num.sub(c).abs() > 1e-5 * (1.0 + c.abs()) {
            return Err(format!(
                "Solve's working gave ${}$ but adding up the integral numerically gives about ${}$, so it isn't shown",
                rect_latex(&re, &im),
                approx_latex(&Sym::Real(num.re), &Sym::Real(num.im)).unwrap_or_default()
            ));
        }
        st.push(
            "Checked numerically by adding up $f(z(t))\\,z'(t)$ along the path",
            String::new(),
        );
    }
    let _ = x;
    Ok((show_number(&re, &im), Some(rect_latex(&re, &im))))
}

pub(super) fn strip_differential(s: &str) -> Option<(String, String)> {
    let s = s.trim_end();
    for prefix in ["\\,d", "\\ d", "\\mathrm{d}", "\\operatorname{d}", "d"] {
        // A single letter or a Greek name after d.
        if let Some(at) = s.rfind(prefix) {
            let tail = s[at + prefix.len()..].trim();
            let letter = if tail.len() == 1 && tail.chars().all(|c| c.is_ascii_alphabetic()) {
                Some(tail.to_owned())
            } else if let Some(g) = tail.strip_prefix('\\') {
                g.chars()
                    .all(|c| c.is_ascii_alphabetic())
                    .then(|| g.to_owned())
            } else {
                None
            };
            if let Some(v) = letter {
                let body = s[..at].trim_end().trim_end_matches("\\cdot").trim_end();
                return Some((body.to_owned(), v));
            }
        }
    }
    None
}

pub(super) fn read_path(
    text: &str,
    v: &str,
    others: &[String],
    defs: &Defs,
) -> Result<Path, String> {
    let x = name(v);
    let t = text.trim();
    // A curve on another row.
    if !t.is_empty() && t.chars().all(|c| c.is_ascii_alphabetic()) && t != v {
        let (body, range) = others
            .iter()
            .find_map(|o| curve_row(o, t))
            .ok_or_else(|| format!("Define the path on another row, like ${t}(t)=2e^{{it}}$"))?;
        let z = match crate::parse(body) {
            Ok(Statement::Expr(e)) => to_sym(&e, defs)?,
            _ => return Err(format!("Solve can't read the path ${t}(t)$")),
        };
        let (t0, t1) = match range.and_then(|r| t_range(r, defs)) {
            Some(r) => r,
            None => (n(0), mul2(n(2), pi())),
        };
        let shown = format!(
            "${t}(t)={}$ for ${}\\le t\\le {}$",
            latex(&z),
            latex(&t0),
            latex(&t1)
        );
        return Ok(Path {
            z,
            t0,
            t1,
            circle: None,
            shown,
        });
    }
    // |z − a| = r.
    let stmt = crate::parse(t).map_err(|_| format!("Solve can't read the contour ${t}$"))?;
    let Statement::Relation(Expr::Call(Builtin::Abs, args), Relation::Eq, r) = stmt else {
        return Err(format!(
            "Write the contour as a circle like $|{x}-1|=2$ or name a curve defined on another row"
        ));
    };
    let inside = to_sym(&args[0], defs)?;
    let centre = nice(&sub(var(v), inside));
    if centre.has(v) {
        return Err("The circle should be |z − a| = r".into());
    }
    let radius = to_sym(&r, defs)?;
    if !radius.is_constant() || radius.value() <= 0.0 {
        return Err("The circle's radius must be a positive number".into());
    }
    let z = nice(&add2(
        centre.clone(),
        mul2(radius.clone(), exp(mul2(var("i"), var(TP)))),
    ));
    let shown = format!(
        "the circle $|{x}-{}|={}$ once anticlockwise: ${x}={}$, $0\\le t\\le 2\\pi$",
        wrap(&centre),
        latex(&radius),
        latex(&z)
    );
    let shown = shown.replace("-0|", "|");
    Ok(Path {
        z,
        t0: n(0),
        t1: mul2(n(2), pi()),
        circle: Some((centre, radius)),
        shown,
    })
}

/// ∮ f by residues: 2πi times the sum of the residues inside.
pub(super) fn residue_theorem(
    f: &Sym,
    v: &str,
    path: &Path,
    st: &mut Steps,
) -> Result<Sym, String> {
    let x = name(v);
    let sing = singular_points(f, v)?;
    let reach = 1.0 + path_reach(path);
    let (points, general) = match sing {
        Singular::Points(p) => (p, false),
        Singular::Infinite(g) => (enumerate(&g, reach), true),
    };
    let mut inside = Vec::new();
    for p in &points {
        let c = value_of(p);
        match winding(path, c) {
            None => {
                return Err(format!(
                    "The path passes through the singular point ${x}={}$, so the integral isn't defined",
                    latex(p)
                ))
            }
            Some(0) => {}
            Some(w) => inside.push((p.clone(), w)),
        }
    }
    let listed = |ps: &[Sym]| {
        ps.iter()
            .map(|p| format!("{x}={}", latex(p)))
            .collect::<Vec<_>>()
            .join(",\\ ")
    };
    st.push(
        if general {
            "Singular points (the ones near the path)"
        } else {
            "Singular points"
        },
        if points.is_empty() {
            "\\text{none}".into()
        } else {
            listed(&points)
        },
    );
    if inside.is_empty() {
        st.push(
            "None is inside the path, so by Cauchy's theorem the integral is $0$",
            "\\oint f\\,dz=0".to_owned(),
        );
        return Ok(n(0));
    }
    let ins: Vec<Sym> = inside.iter().map(|(p, _)| p.clone()).collect();
    st.push("Inside the path", listed(&ins));
    let alone = points.len() == 1 && !general;
    let mut total = Vec::new();
    for (p, w) in &inside {
        let r = residue_at(f, v, p, alone, st)?;
        total.push(mul2(n(*w as i128), r));
    }
    let sum = nice(&add(total));
    let (a, b) = number_parts(&sum).ok_or("Solve couldn't add up the residues")?;
    let sum = rect(&a, &b);
    let value = nice(&mul(vec![n(2), pi(), var("i"), sum.clone()]));
    let (p, q) = number_parts(&value).ok_or("Solve couldn't simplify the answer")?;
    let value = rect(&p, &q);
    st.push(
        "By the residue theorem, $\\oint f\\,dz=2\\pi i\\sum\\operatorname{Res}$ over the singular points inside",
        format!("2\\pi i\\left({}\\right)={}", latex(&sum), latex(&value)),
    );
    Ok(value)
}

pub(super) fn path_reach(path: &Path) -> f64 {
    let mut m: f64 = 0.0;
    let (t0, t1) = (path.t0.value(), path.t1.value());
    for k in 0..=200 {
        let t = t0 + (t1 - t0) * k as f64 / 200.0;
        let z = ceval(&path.z, &|nm| (nm == TP).then_some(C::real(t)));
        if z.finite() {
            m = m.max(z.abs());
        }
    }
    m
}

/// How many times the path winds round c, or None when it passes through.
pub(super) fn winding(path: &Path, c: C) -> Option<i64> {
    if let Some((centre, radius)) = &path.circle {
        let d = value_of(centre).sub(c).abs();
        let r = radius.value();
        if (d - r).abs() < 1e-9 * (1.0 + r) {
            return None;
        }
        return Some(if d < r { 1 } else { 0 });
    }
    let (t0, t1) = (path.t0.value(), path.t1.value());
    let steps = 4000;
    let mut total = 0.0;
    let mut prev: Option<f64> = None;
    for k in 0..=steps {
        let t = t0 + (t1 - t0) * k as f64 / steps as f64;
        let z = ceval(&path.z, &|nm| (nm == TP).then_some(C::real(t)));
        let d = z.sub(c);
        if d.abs() < 1e-7 {
            return None;
        }
        let a = d.arg();
        if let Some(p) = prev {
            let mut da = a - p;
            while da > std::f64::consts::PI {
                da -= 2.0 * std::f64::consts::PI;
            }
            while da < -std::f64::consts::PI {
                da += 2.0 * std::f64::consts::PI;
            }
            total += da;
        }
        prev = Some(a);
    }
    Some((total / (2.0 * std::f64::consts::PI)).round() as i64)
}

/// F(z₁) − F(z₀) when f has an antiderivative and no singular points.
pub(super) fn endpoints(f: &Sym, v: &str, z0: &Sym, z1: &Sym, st: &mut Steps) -> Option<Sym> {
    match singular_points(f, v) {
        Ok(Singular::Points(p)) if p.is_empty() => {}
        _ => return None,
    }
    let mut quiet = Steps::quiet();
    let big_f = crate::symbolic::integrate::antiderivative(f, v, &mut quiet)?;
    let x = name(v);
    let value = nice(&sub(big_f.subs_var(v, z1), big_f.subs_var(v, z0)));
    let (a, b) = number_parts(&value)?;
    st.push(
        format!("$f$ is analytic everywhere, so the integral only depends on the ends: $\\int_C f\\,d{x}=F(\\text{{end}})-F(\\text{{start}})$"),
        format!("F({x})={}", latex(&big_f)),
    );
    st.push(
        "Put in the ends",
        format!(
            "F\\left({}\\right)-F\\left({}\\right)={}",
            latex(z1),
            latex(z0),
            rect_latex(&a, &b)
        ),
    );
    Some(rect(&a, &b))
}

/// ∫ f(z(t)) z'(t) dt, real and imaginary parts integrated in t.
pub(super) fn parametrized(
    body: &Expr,
    v: &str,
    path: &Path,
    defs: &Defs,
    st: &mut Steps,
) -> Result<Sym, String> {
    let x = name(v);
    let used = expr_names(body);
    let (xn, yn) = part_names(v, &used);
    crate::symbolic::convert::take_notes();
    let split = to_sym(&replace_var(body, v, &split_expr(&xn, &yn)), defs)?;
    crate::symbolic::convert::take_notes();
    let (zr, zi) =
        cparts(&path.z, false).ok_or("Solve can't split the path into real and imaginary parts")?;
    let on_path = split.subs_var(&xn, &zr).subs_var(&yn, &zi);
    let dz = nice(&crate::symbolic::diff::derivative(&path.z, TP));
    let g = nice(&mul2(on_path, dz.clone()));
    let (gr, gi) =
        cparts(&g, false).ok_or("Solve can't split the integrand into real and imaginary parts")?;
    st.push(
        format!(
            "Put ${x}=z(t)$ and $d{x}=z'(t)\\,dt$ with $z'(t)={}$",
            latex(&dz)
        ),
        format!(
            "\\int_{{{}}}^{{{}}}\\left({}\\right)dt",
            latex(&path.t0),
            latex(&path.t1),
            rect_latex(&gr, &gi)
        ),
    );
    let mut quiet = Steps::quiet();
    let mut part = |p: &Sym| -> Option<Sym> {
        if p.is_zero() {
            return Some(n(0));
        }
        let big = crate::symbolic::integrate::antiderivative(p, TP, &mut quiet)?;
        Some(nice(&sub(
            big.subs_var(TP, &path.t1),
            big.subs_var(TP, &path.t0),
        )))
    };
    let (ar, ai) = match (part(&gr), part(&gi)) {
        (Some(a), Some(b)) => (a, b),
        _ => return Err("Solve couldn't integrate this along the path exactly".into()),
    };
    let value = rect(&ar, &ai);
    st.push(
        "Integrate the real and imaginary parts in $t$",
        format!("={}", latex(&value)),
    );
    Ok(value)
}

/// ∫ f(z(t)) z'(t) dt by Simpson's rule, as a check.
pub(super) fn numeric_contour(body: &Expr, v: &str, path: &Path, defs: &Defs) -> Option<C> {
    let used = expr_names(body);
    let (xn, yn) = part_names(v, &used);
    let split = to_sym(&replace_var(body, v, &split_expr(&xn, &yn)), defs).ok()?;
    crate::symbolic::convert::take_notes();
    let dz = crate::symbolic::diff::derivative(&path.z, TP);
    let (t0, t1) = (path.t0.value(), path.t1.value());
    let steps = 6000;
    let h = (t1 - t0) / steps as f64;
    let mut total = C::real(0.0);
    for k in 0..=steps {
        let t = t0 + h * k as f64;
        let env_t = |nm: &str| (nm == TP).then_some(C::real(t));
        let z = ceval(&path.z, &env_t);
        let d = ceval(&dz, &env_t);
        let fz = ceval(&split, &|nm| {
            if nm == xn {
                Some(C::real(z.re))
            } else if nm == yn {
                Some(C::real(z.im))
            } else {
                None
            }
        });
        let w = if k == 0 || k == steps {
            1.0
        } else if k % 2 == 1 {
            4.0
        } else {
            2.0
        };
        total = total.add(fz.mul(d).scale(w));
    }
    let out = total.scale(h / 3.0);
    out.finite().then_some(out)
}
