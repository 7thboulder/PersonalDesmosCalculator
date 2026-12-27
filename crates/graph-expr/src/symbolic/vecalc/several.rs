//! Scalar functions of several letters.

use super::*;

// ---- Scalar functions of several letters ------------------------------------

pub(super) fn scalar_ops(
    source: &str,
    f: Sym,
    vars: &[String],
    op: Option<&str>,
    others: &[String],
    defs: &Defs,
) -> Report {
    let mut choices = vec![choice("vcalc", "Work it out")];
    choices.extend(scalar_choices(vars));
    let op = op.unwrap_or("vcalc");
    let mut st = Steps::new();
    let done = match op {
        "laplacian" => {
            let parts: Vec<Sym> = vars
                .iter()
                .map(|v| tidy_sym(&diff::derivative(&diff::derivative(&f, v), v)))
                .collect();
            st.push(
                "The Laplacian adds the second partial derivatives",
                format!(
                    "\\nabla^{{2}}f={}",
                    vars.iter()
                        .map(|v| format!("f_{{{0}{0}}}", name(v)))
                        .collect::<Vec<_>>()
                        .join("+")
                ),
            );
            st.push(
                "Differentiate twice in each letter",
                format!(
                    "\\nabla^{{2}}f={}",
                    parts.iter().map(latex).collect::<Vec<_>>().join("+")
                ),
            );
            let l = tidy_sym(&add(parts));
            Ok((format!("\\nabla^{{2}}f={}", latex(&l)), Some(latex(&l))))
        }
        "hessian" => {
            let h = hessian(&f, vars);
            st.push(
                "Each entry is a second partial derivative, f in row letter then column letter",
                format!("H={}", matrix_latex(&h)),
            );
            let d = det(&h).map(|d| tidy_sym(&d));
            match d {
                Some(d) => {
                    st.push("Its determinant", format!("\\det H={}", latex(&d)));
                    Ok((
                        format!("H={},\\ \\det H={}", matrix_latex(&h), latex(&d)),
                        None,
                    ))
                }
                None => Ok((format!("H={}", matrix_latex(&h)), None)),
            }
        }
        "critical" => critical(&f, vars, &mut st),
        "lagrange" => {
            // A constraint on another row: g(x, y) = c.
            let constraint = others.iter().find_map(|o| {
                let (body, _) = split_restrictions(o);
                match crate::parse(&body).ok()? {
                    Statement::Relation(l, Relation::Eq, r) => {
                        let g = sub(to_sym(&l, defs).ok()?, to_sym(&r, defs).ok()?);
                        g.names()
                            .iter()
                            .all(|n| vars.contains(n) || is_constant_name(n))
                            .then_some(g)
                    }
                    _ => None,
                }
            });
            match constraint {
                Some(g) => lagrange_solve(&f, &g, vars, &mut st),
                None => Err("Lagrange multipliers need a constraint: type it as f, g = c, like xy, x^2+y^2=1".into()),
            }
        }
        _ => {
            st.push("Start with", source.to_owned());
            let s = tidy_sym(&f);
            Ok((scalar_shown(&s), Some(latex(&s))))
        }
    };
    report(done, op, choices, st)
}

pub(super) fn hessian(f: &Sym, vars: &[String]) -> Vec<Vec<Sym>> {
    vars.iter()
        .map(|a| {
            let fa = diff::derivative(f, a);
            vars.iter()
                .map(|b| tidy_sym(&diff::derivative(&fa, b)))
                .collect()
        })
        .collect()
}

/// Points where ∇f = 0, each classified by the second derivative test.
pub(super) fn critical(f: &Sym, vars: &[String], st: &mut Steps) -> Done {
    if let [v] = vars {
        return crate::symbolic::extrema::extrema(
            f,
            v,
            "f",
            crate::symbolic::extrema::Want::Both,
            st,
        );
    }
    let grad: Vec<Sym> = vars
        .iter()
        .map(|v| tidy_sym(&diff::derivative(f, v)))
        .collect();
    st.push(
        "Critical points are where every partial derivative is zero",
        grad.iter()
            .map(|g| format!("{}=0", latex(g)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let points = roots_of(&grad, vars, &[]);
    if points.is_empty() {
        return Ok(("\\text{no critical points found}".into(), None));
    }
    let h = hessian(f, vars);
    st.push("The Hessian matrix", format!("H={}", matrix_latex(&h)));
    let mut lines = Vec::new();
    for p in &points {
        let at = |s: &Sym| -> Sym {
            let mut s = s.clone();
            for (v, x) in vars.iter().zip(p) {
                s = s.subs_var(v, x);
            }
            tidy_sym(&s)
        };
        let hp: Vec<Vec<Sym>> = h.iter().map(|r| r.iter().map(at).collect()).collect();
        let kind = classify(&hp);
        let fp = at(f);
        let shown = vec_latex(p, Form::Paren);
        st.push(
            format!("At ${shown}$ the Hessian is ${}$", matrix_latex(&hp)),
            format!("\\text{{{kind}}},\\ f={}", latex(&fp)),
        );
        lines.push(format!("{shown}\\ \\text{{{kind}}}"));
    }
    Ok((lines.join(",\\ "), None))
}

/// The second derivative test from the Hessian at a point.
pub(super) fn classify(h: &[Vec<Sym>]) -> &'static str {
    let v = |s: &Sym| s.value();
    let d1 = v(&h[0][0]);
    let d2 = det(&h[..2].iter().map(|r| r[..2].to_vec()).collect::<Vec<_>>())
        .map(|d| d.value())
        .unwrap_or(f64::NAN);
    if h.len() == 2 {
        return if d2 > 1e-12 && d1 > 0.0 {
            "local minimum"
        } else if d2 > 1e-12 && d1 < 0.0 {
            "local maximum"
        } else if d2 < -1e-12 {
            "saddle point"
        } else {
            "test fails"
        };
    }
    let d3 = det(h).map(|d| d.value()).unwrap_or(f64::NAN);
    if d1 > 0.0 && d2 > 1e-12 && d3 > 1e-12 {
        "local minimum"
    } else if d1 < 0.0 && d2 > 1e-12 && d3 < -1e-12 {
        "local maximum"
    } else if d3.abs() > 1e-12 {
        "saddle point"
    } else {
        "test fails"
    }
}

/// Exact-looking roots of a system: Newton's method from a grid of starts,
/// each answer made exact where it can be, and kept only if it checks.
pub(in crate::symbolic) fn roots_of(
    eqs: &[Sym],
    vars: &[String],
    extra: &[String],
) -> Vec<Vec<Sym>> {
    let all: Vec<String> = vars.iter().chain(extra).cloned().collect();
    let k = all.len();
    let jac: Vec<Vec<Sym>> = eqs
        .iter()
        .map(|e| all.iter().map(|v| diff::derivative(e, v)).collect())
        .collect();
    let eval = |s: &Sym, x: &[f64]| s.eval(&|n| all.iter().position(|v| v == n).map(|i| x[i]));
    let mut found: Vec<Vec<f64>> = Vec::new();
    let seeds = [-2.3, -1.1, -0.4, 0.3, 0.9, 1.7, 2.9];
    let mut starts: Vec<Vec<f64>> = vec![vec![]];
    for _ in 0..k {
        starts = starts
            .into_iter()
            .flat_map(|s| {
                seeds.iter().map(move |&v| {
                    let mut s = s.clone();
                    s.push(v);
                    s
                })
            })
            .collect();
    }
    let starts: Vec<Vec<f64>> = starts.into_iter().take(3000).collect();
    for mut x in starts {
        let mut ok = false;
        for _ in 0..60 {
            let fx: Vec<f64> = eqs.iter().map(|e| eval(e, &x)).collect();
            if fx.iter().any(|v| !v.is_finite()) {
                break;
            }
            if fx.iter().all(|v| v.abs() < 1e-12) {
                ok = true;
                break;
            }
            let j: Vec<Vec<f64>> = jac
                .iter()
                .map(|r| r.iter().map(|s| eval(s, &x)).collect())
                .collect();
            let Some(step) = solve_linear(j, fx) else {
                break;
            };
            for (xi, si) in x.iter_mut().zip(step) {
                *xi -= si;
            }
        }
        if !ok {
            let fx: Vec<f64> = eqs.iter().map(|e| eval(e, &x)).collect();
            ok = fx.iter().all(|v| v.abs() < 1e-9);
        }
        if ok
            && !found
                .iter()
                .any(|p| p.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-6))
        {
            found.push(x);
        }
        if found.len() > 12 {
            break;
        }
    }
    found.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    found
        .into_iter()
        .map(|p| p.iter().take(vars.len()).map(|&v| exact(v)).collect())
        .collect()
}

/// A number as an exact value when one is close enough.
pub(in crate::symbolic) fn exact(v: f64) -> Sym {
    if v.abs() < 1e-10 {
        return n(0);
    }
    if let Some(q) = Q::from_f64(v) {
        if (q.to_f64() - v).abs() < 1e-9 && q.d <= 1000 {
            return Sym::Num(q);
        }
    }
    match identify(v) {
        Some(s) if (s.value() - v).abs() < 1e-9 => s,
        _ => num_f64(v),
    }
}

pub(super) fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let k = b.len();
    for c in 0..k {
        let p = (c..k).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in 0..k {
            if r != c {
                let m = a[r][c] / a[c][c];
                for j in c..k {
                    a[r][j] -= m * a[c][j];
                }
                b[r] -= m * b[c];
            }
        }
    }
    Some((0..k).map(|i| b[i] / a[i][i]).collect())
}
