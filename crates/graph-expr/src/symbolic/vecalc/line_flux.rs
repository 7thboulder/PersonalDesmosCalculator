//! Line and flux integrals.

use super::*;

// ---- Line and flux integrals ----------------------------------------------------

/// A curve or surface from another row: its components and parameters
/// with their ranges.
pub(super) struct Param {
    comps: Vec<Sym>,
    ranges: Vec<(String, Sym, Sym)>,
}

pub(super) fn param_row(
    name_: &str,
    others: &[String],
    defs: &Defs,
    count: usize,
) -> Option<Param> {
    for row in others {
        let (body, restrictions) = split_restrictions(&prepare(row));
        let Ok(Statement::Relation(Expr::Apply(f, params), Relation::Eq, value)) = vparse(&body)
        else {
            continue;
        };
        if f != name_ && f.trim_end_matches(VEC) != name_ {
            continue;
        }
        let params: Option<Vec<String>> = params
            .iter()
            .map(|p| match p {
                Expr::Var(v) => Some(v.clone()),
                _ => None,
            })
            .collect();
        let params = params?;
        if params.len() != count {
            continue;
        }
        let mut ctx = Ctx::new(others, defs);
        let comps = ctx.vector(&value).ok()?;
        let mut ranges = Vec::new();
        for p in &params {
            let found = restrictions
                .iter()
                .filter_map(|r| range_of(r, defs))
                .find(|(v, _, _)| v == p);
            let (a, b) = match found {
                Some((_, a, b)) => (a, b),
                None if count == 1 => (n(0), mul2(n(2), pi())),
                None => (n(0), n(1)),
            };
            ranges.push((p.clone(), a, b));
        }
        return Some(Param { comps, ranges });
    }
    None
}

/// The integral sign, its subscript and the rest: `\oint_{C}` …
pub(super) fn integral_head(source: &str) -> Option<(usize, String, String)> {
    let s = source.trim();
    let (count, rest) = if let Some(r) = s.strip_prefix("\\oiint") {
        (2, r)
    } else if let Some(r) = s.strip_prefix("\\iint") {
        (2, r)
    } else if let Some(r) = s.strip_prefix("\\oint") {
        (1, r)
    } else {
        let r = s.strip_prefix("\\int")?;
        (1, r)
    };
    let rest = rest.trim_start().strip_prefix('_')?;
    let (sub_text, rest) = group(rest)?;
    // An empty upper bound MathQuill leaves: ^{ }.
    let rest = rest.trim_start();
    let rest = match rest.strip_prefix('^') {
        Some(r) => {
            let (upper, r) = group(r)?;
            if !upper.trim().is_empty() {
                return None;
            }
            r
        }
        None => rest,
    };
    let sub_text = sub_text
        .trim()
        .trim_start_matches("\\vec")
        .trim()
        .to_owned();
    let sub_text = sub_text.trim_matches(|c| c == '{' || c == '}').to_owned();
    if sub_text.is_empty() || !sub_text.chars().all(|c| c.is_alphabetic()) {
        return None;
    }
    Some((count, sub_text, rest.trim().to_owned()))
}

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
        None
    } else {
        let c = s.chars().next()?;
        Some((c.to_string(), &s[c.len_utf8()..]))
    }
}

/// The integrand before `\cdot d\vec r` (or `d\vec S`, `\hat{n}\,dS`, `ds`).
pub(super) fn split_differential(body: &str) -> Option<(String, Kind)> {
    let b = body.replace("\\,", " ").replace("\\ ", " ");
    let flat: String = b.split_whitespace().collect::<Vec<_>>().join(" ");
    let ends: [(&str, Kind); 16] = [
        // Typed dvecr, the arrow lands on the d.
        ("\\cdot \\vec{d}r", Kind::Work),
        ("\\cdot \\vec{d}S", Kind::Flux),
        ("\\cdot d\\vec{r}", Kind::Work),
        ("\\cdot d\\vec r", Kind::Work),
        ("\\cdot dr", Kind::Work),
        ("\\cdot d\\vec{s}", Kind::Work),
        ("\\cdot d\\vec{S}", Kind::Flux),
        ("\\cdot d\\vec S", Kind::Flux),
        ("\\cdot dS", Kind::Flux),
        ("\\cdot \\hat{n} dS", Kind::Flux),
        ("\\cdot\\hat{n} dS", Kind::Flux),
        ("\\cdot \\hat{n}dS", Kind::Flux),
        ("\\cdot\\hat{n}dS", Kind::Flux),
        ("\\cdot d\\vec{A}", Kind::Flux),
        ("dS", Kind::ScalarSurface),
        ("ds", Kind::Arc),
    ];
    for (end, kind) in ends {
        let compact = flat.replace(' ', "");
        let end_c = end.replace(' ', "");
        if let Some(f) = compact.strip_suffix(&end_c) {
            return Some((f.to_owned(), kind));
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Work,
    Flux,
    Arc,
    ScalarSurface,
}

pub(super) fn integrals(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let (count, curve_name, body) = integral_head(source)?;
    let (integrand, kind) = split_differential(&body)?;
    let curve_kinds = matches!(kind, Kind::Work | Kind::Arc);
    if curve_kinds != (count == 1) {
        return None;
    }
    let mut st = Steps::new();
    let param = param_row(&curve_name, others, defs, count).or_else(|| {
        // ∮ F·dr with r(t) on another row.
        if count == 1 {
            param_row("r", others, defs, 1)
        } else {
            None
        }
    });
    let op = match kind {
        Kind::Work | Kind::Arc => "lineint",
        _ => "flux",
    };
    let label = match kind {
        Kind::Work => "Work out the line integral",
        Kind::Arc => "Line integral in arc length",
        Kind::Flux => "Work out the flux",
        Kind::ScalarSurface => "Surface integral",
    };
    let choices = vec![choice(op, label)];
    let Some(param) = param else {
        let what = if count == 1 {
            format!("{curve_name}(t)=\\left(\\cos t,\\sin t\\right)\\left\\{{0\\le t\\le 2\\pi\\right\\}}")
        } else {
            format!("{curve_name}(u,v)=\\left(u,v,1-u-v\\right)\\left\\{{0\\le u\\le 1\\right\\}}\\left\\{{0\\le v\\le 1\\right\\}}")
        };
        return Some(report(
            Err(format!("Define {curve_name} on another row, like ${what}$")),
            op,
            choices,
            st,
        ));
    };
    let mut ctx = Ctx::new(others, defs);
    let e = match vparse(&integrand) {
        Ok(Statement::Expr(e)) => e,
        Ok(_) => return None,
        Err(err) => return Some(report(Err(err), op, choices, st)),
    };
    let done = match kind {
        Kind::Work => {
            let (f, vars) = match ctx.field(&e) {
                Ok(fv) => fv,
                Err(err) => return Some(report(Err(err), op, choices, st)),
            };
            line_integral(&f, &vars, &param, &mut st)
        }
        Kind::Arc => match ctx.scalar(&e) {
            Ok(f) => arc_integral(&f, &param, &mut st),
            Err(err) => Err(err),
        },
        Kind::Flux => {
            let (f, vars) = match ctx.field(&e) {
                Ok(fv) => fv,
                Err(err) => return Some(report(Err(err), op, choices, st)),
            };
            flux(&f, &vars, &param, &mut st)
        }
        Kind::ScalarSurface => match ctx.scalar(&e) {
            Ok(f) => surface_integral(&f, &param, &mut st),
            Err(err) => Err(err),
        },
    };
    Some(report(done, op, choices, st))
}

/// F with the curve or surface put in for x, y and z.
pub(super) fn on(f: &[Sym], vars: &[String], at: &[Sym]) -> Vec<Sym> {
    let at = pad_to(at, vars.len());
    f.iter()
        .map(|c| crate::symbolic::convert::substitute(c, vars, &at[..vars.len()]))
        .collect()
}

pub(super) fn on_scalar(f: &Sym, at: &[Sym]) -> Sym {
    let vars: Vec<String> = ["x", "y", "z"].iter().map(|s| s.to_string()).collect();
    let at = pad_to(at, 3);
    crate::symbolic::convert::substitute(f, &vars, &at)
}

/// ∫_a^b g dv: exactly when an antiderivative is found and checks, else a
/// number (made exact where a simple value matches).
pub(super) fn definite(g: &Sym, v: &str, a: &Sym, b: &Sym) -> (Sym, bool) {
    let g = tidy_sym(g);
    if g.is_zero() {
        return (n(0), true);
    }
    if let Some(big) = integrate::antiderivative(&g, v, &mut Steps::quiet()) {
        let value = tidy_sym(&sub(big.subs_var(v, b), big.subs_var(v, a)));
        if value.is_constant() {
            let numeric = crate::symbolic::settled_integral(&g, v, a.value(), b.value());
            if (value.value() - numeric).abs() <= 1e-7 * numeric.abs().max(1.0) {
                return (value, true);
            }
        } else {
            return (value, true);
        }
    }
    if !g.names().iter().all(|n| n == v || is_constant_name(n)) {
        return (n(0), false);
    }
    let numeric = crate::symbolic::settled_integral(&g, v, a.value(), b.value());
    (exact(numeric), true)
}

/// ∫∫ g over the parameter box: inner variable first; numeric if the
/// inner integral can't be done exactly.
pub(super) fn double(g: &Sym, ranges: &[(String, Sym, Sym)], st: &mut Steps) -> Sym {
    let (u, a, b) = &ranges[0];
    let (v, c, d) = &ranges[1];
    let (inner, ok) = definite(g, u, a, b);
    if ok && inner.names().iter().all(|n| n == v || is_constant_name(n)) {
        st.push(
            format!(
                "Integrate in ${}$ from ${}$ to ${}$",
                name(u),
                latex(a),
                latex(b)
            ),
            latex(&inner),
        );
        let (outer, ok2) = definite(&inner, v, c, d);
        if ok2 {
            st.push(
                format!(
                    "Then in ${}$ from ${}$ to ${}$",
                    name(v),
                    latex(c),
                    latex(d)
                ),
                latex(&outer),
            );
            return outer;
        }
    }
    let value = simpson2(g, ranges);
    st.push(
        "Work the double integral out numerically",
        format!("\\approx {}", value),
    );
    exact(value)
}

pub(super) fn simpson2(g: &Sym, ranges: &[(String, Sym, Sym)]) -> f64 {
    let (u, a, b) = (&ranges[0].0, ranges[0].1.value(), ranges[0].2.value());
    let (v, c, d) = (&ranges[1].0, ranges[1].1.value(), ranges[1].2.value());
    let k = 200;
    let w = |i: usize| -> f64 {
        if i == 0 || i == k {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        }
    };
    let (hu, hv) = ((b - a) / k as f64, (d - c) / k as f64);
    let mut total = 0.0;
    for i in 0..=k {
        for j in 0..=k {
            let (x, y) = (a + hu * i as f64, c + hv * j as f64);
            let val = g.eval(&|n| {
                if n == u {
                    Some(x)
                } else if n == v {
                    Some(y)
                } else {
                    None
                }
            });
            if val.is_finite() {
                total += w(i) * w(j) * val;
            }
        }
    }
    total * hu * hv / 9.0
}

pub(super) fn result_text(s: &Sym) -> String {
    scalar_shown(s)
}

pub(super) fn line_integral(f: &[Sym], vars: &[String], c: &Param, st: &mut Steps) -> Done {
    let (t, a, b) = &c.ranges[0];
    let r = pad_to(&c.comps, vars.len());
    st.push(
        format!(
            "Parametrize the curve for ${}$ from ${}$ to ${}$",
            name(t),
            latex(a),
            latex(b)
        ),
        format!(
            "\\vec{{r}}\\left({}\\right)={}",
            name(t),
            vec_latex(&r, Form::Paren)
        ),
    );
    let dr: Vec<Sym> = r
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, t)))
        .collect();
    st.push(
        "Differentiate it",
        format!(
            "\\vec{{r}}'\\left({}\\right)={}",
            name(t),
            vec_latex(&dr, Form::Paren)
        ),
    );
    let fr = tidy_all(&on(f, vars, &r));
    st.push(
        "Put the curve into F",
        format!("F\\left(\\vec{{r}}\\right)={}", vec_latex(&fr, Form::Paren)),
    );
    let g = tidy_sym(&dot(&fr, &dr));
    st.push(
        "Dot them",
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}",
            latex(a),
            latex(b),
            paren(&g),
            name(t)
        ),
    );
    let (value, ok) = definite(&g, t, a, b);
    if !ok {
        return Err("Solve couldn't work this integral out".into());
    }
    st.push("Integrate", latex(&value));
    // Second method.
    let mut second = Steps::new();
    if let Some(other) = line_by_theorem(f, vars, c, &mut second) {
        if tidy::same(&other, &value) {
            let mut list = second.into_steps();
            for s in list.drain(..) {
                st.push(s.note, s.latex);
            }
        }
    }
    Ok((result_text(&value), Some(latex(&value))))
}

pub(super) fn closed(c: &Param) -> bool {
    let (t, a, b) = &c.ranges[0];
    c.comps
        .iter()
        .all(|x| (x.at(t, a.value()) - x.at(t, b.value())).abs() < 1e-9)
}

/// The fundamental theorem for a conservative field, or else Green's or
/// Stokes' theorem over the surface swept from the curve's centre.
pub(super) fn line_by_theorem(
    f: &[Sym],
    vars: &[String],
    c: &Param,
    st: &mut Steps,
) -> Option<Sym> {
    let (t, a, b) = &c.ranges[0];
    let r = pad_to(&c.comps, vars.len());
    if let Ok(Some(phi)) = potential(f, vars, &mut Steps::quiet()) {
        st.push(
            "Second method: F is conservative, so the fundamental theorem of line integrals applies",
            format!(
                "\\phi={},\\ \\int_{{C}}F\\cdot d\\vec{{r}}=\\phi\\left(\\vec{{r}}\\left({}\\right)\\right)-\\phi\\left(\\vec{{r}}\\left({}\\right)\\right)",
                latex(&phi),
                latex(b),
                latex(a)
            ),
        );
        let at = |p: &Sym| -> Sym {
            let point: Vec<Sym> = r.iter().map(|x| tidy_sym(&x.subs_var(t, p))).collect();
            crate::symbolic::convert::substitute(&phi, vars, &point)
        };
        let value = tidy_sym(&sub(at(b), at(a)));
        if closed(c) {
            st.push(
                "The curve is closed, so it ends where it starts",
                "0".to_owned(),
            );
        } else {
            st.push("Put in the ends", latex(&value));
        }
        return Some(value);
    }
    if !closed(c) {
        return None;
    }
    // The centre of the curve, from samples.
    let k = 64;
    let centre: Vec<Sym> = r
        .iter()
        .map(|x| {
            let mean = (0..k)
                .map(|i| x.at(t, a.value() + (b.value() - a.value()) * i as f64 / k as f64))
                .sum::<f64>()
                / k as f64;
            exact(mean)
        })
        .collect();
    let s = "s".to_string();
    let surface: Vec<Sym> = pad(&r)
        .iter()
        .zip(pad(&centre))
        .map(|(x, c0)| tidy_sym(&add2(c0.clone(), mul2(var(&s), sub(x.clone(), c0)))))
        .collect();
    let (f3, vars3) = if vars.len() == 2 {
        (
            pad(f),
            vec![vars[0].clone(), vars[1].clone(), "z".to_string()],
        )
    } else {
        (f.to_vec(), vars.to_vec())
    };
    let k3 = curl(&f3, &vars3);
    let su: Vec<Sym> = surface.iter().map(|x| diff::derivative(x, &s)).collect();
    let sv: Vec<Sym> = surface.iter().map(|x| diff::derivative(x, t)).collect();
    let normal = tidy_all(&cross(&su, &sv));
    let integrand = tidy_sym(&dot(&on(&k3, &vars3, &surface), &normal));
    let theorem = if vars.len() == 2 {
        "Green's"
    } else {
        "Stokes'"
    };
    st.push(
        format!("Second method: {theorem} theorem turns it into the curl over the region inside"),
        if vars.len() == 2 {
            format!(
                "\\iint_{{D}}\\left({}\\right)dA",
                latex(&tidy_sym(&curl(f, vars)[0]))
            )
        } else {
            format!(
                "\\iint_{{S}}\\left(\\nabla\\times F\\right)\\cdot d\\vec{{S}},\\ \\nabla\\times F={}",
                vec_latex(&tidy_all(&k3), Form::Paren)
            )
        },
    );
    st.push(
        format!(
            "Sweep the region from ${}$ out to the curve, s from 0 to 1",
            vec_latex(&centre, Form::Paren)
        ),
        format!("\\iint {}\\ ds\\ d{}", paren(&integrand), name(t)),
    );
    let ranges = vec![(s, n(0), n(1)), (t.clone(), a.clone(), b.clone())];
    let value = double(&integrand, &ranges, st);
    Some(value)
}

pub(super) fn arc_integral(f: &Sym, c: &Param, st: &mut Steps) -> Done {
    let (t, a, b) = &c.ranges[0];
    let dr: Vec<Sym> = c
        .comps
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, t)))
        .collect();
    let speed = tidy_sym(&norm(&dr));
    st.push(
        "ds is the speed along the curve",
        format!("\\left|\\vec{{r}}'\\right|={}", latex(&speed)),
    );
    let g = tidy_sym(&mul2(on_scalar(f, &c.comps), speed));
    st.push(
        "Put the curve into f and multiply",
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}",
            latex(a),
            latex(b),
            paren(&g),
            name(t)
        ),
    );
    let (value, ok) = definite(&g, t, a, b);
    if !ok {
        return Err("Solve couldn't work this integral out".into());
    }
    Ok((result_text(&value), Some(latex(&value))))
}

pub(super) fn surface_parts(c: &Param, st: &mut Steps) -> Vec<Sym> {
    let (u, v) = (&c.ranges[0].0, &c.ranges[1].0);
    let s = pad(&c.comps);
    st.push(
        format!(
            "Parametrize the surface for ${}$ in $[{},{}]$ and ${}$ in $[{},{}]$",
            name(u),
            latex(&c.ranges[0].1),
            latex(&c.ranges[0].2),
            name(v),
            latex(&c.ranges[1].1),
            latex(&c.ranges[1].2)
        ),
        format!(
            "S\\left({},{}\\right)={}",
            name(u),
            name(v),
            vec_latex(&s, Form::Paren)
        ),
    );
    let su: Vec<Sym> = s
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, u)))
        .collect();
    let sv: Vec<Sym> = s
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, v)))
        .collect();
    let normal = tidy_all(&cross(&su, &sv));
    st.push(
        "Differentiate in each letter",
        format!(
            "S_{{{}}}={},\\ S_{{{}}}={}",
            name(u),
            vec_latex(&su, Form::Paren),
            name(v),
            vec_latex(&sv, Form::Paren)
        ),
    );
    st.push(
        format!("The normal is $S_{{{}}}\\times S_{{{}}}$", name(u), name(v)),
        format!(
            "S_{{{}}}\\times S_{{{}}}={}",
            name(u),
            name(v),
            vec_latex(&normal, Form::Paren)
        ),
    );
    normal
}

pub(super) fn flux(f: &[Sym], vars: &[String], c: &Param, st: &mut Steps) -> Done {
    if c.ranges.len() != 2 {
        return Err("A surface needs two letters, like S(u,v)".into());
    }
    let f3 = pad(f);
    let vars3: Vec<String> = if vars.len() == 3 {
        vars.to_vec()
    } else {
        vec!["x".into(), "y".into(), "z".into()]
    };
    let s = pad(&c.comps);
    let normal = surface_parts(c, st);
    let fs = tidy_all(&on(&f3, &vars3, &s));
    st.push(
        "Put the surface into F",
        format!("F\\left(S\\right)={}", vec_latex(&fs, Form::Paren)),
    );
    let g = tidy_sym(&dot(&fs, &normal));
    st.push(
        "Dot with the normal",
        format!(
            "\\iint {}\\ d{}\\ d{}",
            paren(&g),
            name(&c.ranges[0].0),
            name(&c.ranges[1].0)
        ),
    );
    let value = double(&g, &c.ranges, st);
    // Second method: the divergence theorem for a closed surface.
    let mut second = Steps::new();
    if let Some(other) = flux_by_divergence(&f3, &vars3, c, &mut second) {
        if tidy::same(&other, &value) {
            for s in second.into_steps() {
                st.push(s.note, s.latex);
            }
        }
    }
    Ok((result_text(&value), Some(latex(&value))))
}

/// Whether the surface closes up: each edge of the parameter box is a
/// single point or lies on the opposite edge.
pub(super) fn closed_surface(c: &Param) -> bool {
    let (u, a, b) = (&c.ranges[0].0, c.ranges[0].1.value(), c.ranges[0].2.value());
    let (v, cc, d) = (&c.ranges[1].0, c.ranges[1].1.value(), c.ranges[1].2.value());
    let s = pad(&c.comps);
    let at = |x: f64, y: f64| -> Vec<f64> {
        s.iter()
            .map(|k| {
                k.eval(&|n| {
                    if n == u {
                        Some(x)
                    } else if n == v {
                        Some(y)
                    } else {
                        None
                    }
                })
            })
            .collect()
    };
    let close = |p: &[f64], q: &[f64]| p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-7);
    let samples = 9;
    let edge_ok = |fixed_u: bool, at_end: f64, other_end: f64| -> bool {
        let pts: Vec<Vec<f64>> = (0..=samples)
            .map(|i| {
                let w = i as f64 / samples as f64;
                if fixed_u {
                    at(at_end, cc + (d - cc) * w)
                } else {
                    at(a + (b - a) * w, at_end)
                }
            })
            .collect();
        let point = pts.iter().all(|p| close(p, &pts[0]));
        let matched = (0..=samples).all(|i| {
            let w = i as f64 / samples as f64;
            let q = if fixed_u {
                at(other_end, cc + (d - cc) * w)
            } else {
                at(a + (b - a) * w, other_end)
            };
            close(&pts[i], &q)
        });
        point || matched
    };
    edge_ok(true, a, b) && edge_ok(true, b, a) && edge_ok(false, cc, d) && edge_ok(false, d, cc)
}

pub(super) fn flux_by_divergence(
    f: &[Sym],
    vars: &[String],
    c: &Param,
    st: &mut Steps,
) -> Option<Sym> {
    if !closed_surface(c) {
        return None;
    }
    let s = pad(&c.comps);
    let (u, v) = (&c.ranges[0].0, &c.ranges[1].0);
    let (ua, ub, va, vb) = (
        c.ranges[0].1.value(),
        c.ranges[0].2.value(),
        c.ranges[1].1.value(),
        c.ranges[1].2.value(),
    );
    // The centre, from samples over the parameter box.
    let k = 24;
    let centre: Vec<Sym> = s
        .iter()
        .map(|x| {
            let mut total = 0.0;
            for i in 0..k {
                for j in 0..k {
                    let (p, q) = (
                        ua + (ub - ua) * (i as f64 + 0.5) / k as f64,
                        va + (vb - va) * (j as f64 + 0.5) / k as f64,
                    );
                    total += x.eval(&|n| {
                        if n == u {
                            Some(p)
                        } else if n == v {
                            Some(q)
                        } else {
                            None
                        }
                    });
                }
            }
            exact(total / (k * k) as f64)
        })
        .collect();
    let rho = "rho".to_string();
    let solid: Vec<Sym> = s
        .iter()
        .zip(&centre)
        .map(|(x, c0)| {
            tidy_sym(&add2(
                c0.clone(),
                mul2(var(&rho), sub(x.clone(), c0.clone())),
            ))
        })
        .collect();
    let d = tidy_sym(&divergence(f, vars));
    st.push(
        "Second method: the surface is closed, so the divergence theorem gives the integral of ∇·F over the solid inside",
        format!("\\iiint_{{V}}\\left({}\\right)dV", latex(&d)),
    );
    let jac = det(&[
        solid.iter().map(|x| diff::derivative(x, &rho)).collect(),
        solid.iter().map(|x| diff::derivative(x, u)).collect(),
        solid.iter().map(|x| diff::derivative(x, v)).collect(),
    ])?;
    let integrand = tidy_sym(&mul2(on_scalar(&d, &solid), jac));
    let (inner, ok) = definite(&integrand, &rho, &n(0), &n(1));
    if !ok {
        return None;
    }
    st.push(
        format!(
            "Sweep the solid from ${}$ out to the surface, ρ from 0 to 1, and integrate in ρ",
            vec_latex(&centre, Form::Paren)
        ),
        latex(&inner),
    );
    Some(double(&inner, &c.ranges, st))
}

pub(super) fn surface_integral(f: &Sym, c: &Param, st: &mut Steps) -> Done {
    if c.ranges.len() != 2 {
        return Err("A surface needs two letters, like S(u,v)".into());
    }
    let normal = surface_parts(c, st);
    let area = tidy_sym(&norm(&normal));
    st.push(
        "dS is the length of the normal",
        format!("\\left|S_{{u}}\\times S_{{v}}\\right|={}", latex(&area)),
    );
    let g = tidy_sym(&mul2(on_scalar(f, &pad(&c.comps)), area));
    let value = double(&g, &c.ranges, st);
    Ok((result_text(&value), Some(latex(&value))))
}
