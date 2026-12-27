//! Directional derivatives.

use super::*;

// ---- Directional derivatives --------------------------------------------------

/// `D_{\vec u} f` or `D_{u} f(1, 2)`: ∇f · û, at a point when one is given.
pub(super) fn directional(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let rest = source.trim().strip_prefix("D_")?;
    let (sub_text, body) = if let Some(r) = rest.strip_prefix('{') {
        let mut depth = 1;
        let mut end = None;
        for (i, ch) in r.char_indices() {
            match ch {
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
        (r[..end].to_owned(), r[end + 1..].to_owned())
    } else {
        let mut chars = rest.chars();
        let c = chars.next()?;
        (c.to_string(), chars.as_str().to_owned())
    };
    let mut ctx = Ctx::new(others, defs);
    let u = match vparse(&sub_text).ok()? {
        Statement::Expr(e) => ctx.vector(&e).ok()?,
        _ => return None,
    };
    let body_e = match vparse(body.trim()).ok()? {
        Statement::Expr(e) => e,
        _ => return None,
    };
    // f(1, 2): f at a point.
    let (f, point, vars) = match &body_e {
        Expr::Apply(name, args) if ctx.funcs.contains_key(name) => {
            let (params, fbody) = ctx.funcs[name].clone();
            let f = ctx.scalar(&fbody).ok()?;
            let at: Option<Vec<Sym>> = args.iter().map(|a| ctx.scalar(a).ok()).collect();
            let at = at?;
            let at = if at.iter().all(|s| s.is_constant()) {
                Some(at)
            } else {
                None
            };
            (f, at, params)
        }
        Expr::Var(name) if ctx.funcs.contains_key(name) => {
            let (params, fbody) = ctx.funcs[name].clone();
            (ctx.scalar(&fbody).ok()?, None, params)
        }
        e => {
            let f = ctx.scalar(e).ok()?;
            let vars = default_vars(std::slice::from_ref(&f));
            (f, None, vars)
        }
    };
    let mut st = Steps::new();
    let u = pad_to(&u, vars.len());
    let l = tidy_sym(&norm(&u));
    if l.is_zero() {
        return Some(report(
            Err("The direction can't be the zero vector".into()),
            "dirderiv",
            vec![],
            st,
        ));
    }
    let unit = tidy_all(&scale(&div(n(1), l.clone()), &u));
    st.push(
        "Make the direction a unit vector",
        format!("\\hat{{u}}={}", vec_latex(&unit, Form::Paren)),
    );
    let grad: Vec<Sym> = vars
        .iter()
        .map(|v| tidy_sym(&diff::derivative(&f, v)))
        .collect();
    st.push(
        "The gradient",
        format!("\\nabla f={}", vec_latex(&grad, Form::Paren)),
    );
    let mut d = dot(&grad, &unit);
    if let Some(p) = &point {
        for (v, x) in vars.iter().zip(p) {
            d = d.subs_var(v, x);
        }
        st.push(
            format!("At ${}$", vec_latex(p, Form::Paren)),
            format!(
                "\\nabla f={}",
                vec_latex(
                    &grad
                        .iter()
                        .map(|g| {
                            let mut g = g.clone();
                            for (v, x) in vars.iter().zip(p) {
                                g = g.subs_var(v, x);
                            }
                            tidy_sym(&g)
                        })
                        .collect::<Vec<_>>(),
                    Form::Paren
                )
            ),
        );
    }
    let d = tidy_sym(&d);
    st.push(
        "Dot the gradient with the unit direction",
        format!("D_{{u}}f={}", latex(&d)),
    );
    Some(report(
        Ok((format!("D_{{u}}f={}", scalar_shown(&d)), Some(latex(&d)))),
        "dirderiv",
        vec![choice("dirderiv", "Directional derivative")],
        st,
    ))
}
