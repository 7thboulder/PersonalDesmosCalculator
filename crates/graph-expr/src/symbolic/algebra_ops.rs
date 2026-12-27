//! Expanding, factoring and cancelling.

use super::*;

/// The form an operation asks for, which [`polish`] must not undo:
/// Factor keeps a product, Expand and Partial fractions keep a sum.
pub(super) fn requested_shape(op: &str) -> Option<tidy::Shape> {
    match op.strip_prefix("giac:").unwrap_or(op) {
        "factor" => Some(tidy::Shape::Product),
        "expand" | "partfrac" => Some(tidy::Shape::Sum),
        _ => None,
    }
}

/// One answer `x = root` in its simplest form, each rule a step.
pub(super) fn simplest_root(root: &Sym, xs: &str, st: &mut Steps) -> Sym {
    if matches!(root, Sym::Real(_)) {
        return root.clone();
    }
    let mut quiet = Steps::new();
    let out = tidy::final_form(root, &mut quiet);
    let steps = quiet.into_steps();
    for (i, step) in steps.iter().enumerate() {
        let note = if i == 0 {
            format!(
                "Simplify ${xs}={}$: {}",
                latex(root),
                lower_first(&step.note)
            )
        } else {
            step.note.clone()
        };
        st.push(note, format!("{xs}={}", step.latex));
    }
    out
}

pub(super) fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Cancels a polynomial factor shared by the top and bottom.
pub(super) fn cancel(s: &Sym, v: &str) -> Option<(Sym, Sym)> {
    let (top, bottom) = num_den(s);
    if !bottom.has(v) {
        return None;
    }
    let pt = poly::rational(&poly::coeffs(&top, v)?)?;
    let pb = poly::rational(&poly::coeffs(&bottom, v)?)?;
    let g = poly::gcd_poly(&pt, &pb)?;
    if poly::deg(&g) == 0 {
        return None;
    }
    let (qt, _) = poly::divmod(&pt, &g)?;
    let (qb, _) = poly::divmod(&pb, &g)?;
    let gs = poly::factor(&g)
        .map(|f| f.to_sym(v))
        .unwrap_or_else(|| poly::build(&poly::to_sym(&g), v));
    let out = div(
        poly::build(&poly::to_sym(&qt), v),
        poly::build(&poly::to_sym(&qb), v),
    );
    Some((out, gs))
}

pub(super) fn expand_op(s: &Sym, st: &mut Steps) -> Done {
    st.push("Start with", latex(s));
    let x = expand(s);
    st.push(
        "Multiply out every bracket and collect like terms",
        latex(&x),
    );
    Ok((latex(&x), Some(latex(&x))))
}

pub(super) fn factor_op(s: &Sym, v: &str, st: &mut Steps) -> Done {
    st.push("Start with", latex(s));
    let x = var(v);
    if let Some(p) = poly::coeffs(s, v).and_then(|c| poly::rational(&c)) {
        if poly::deg(&p) == 0 {
            return Err("A number has no factors to take out".into());
        }
        let expanded = poly::build(&poly::to_sym(&p), v);
        if expanded != *s {
            st.push("Multiply out first", latex(&expanded));
        }
        let f = poly::factor(&p).ok_or("This is too big to factor")?;
        if f.unit != Q::ONE {
            let inside: Vec<Sym> = poly::to_sym(&p)
                .into_iter()
                .map(|c| div(c, Sym::Num(f.unit)))
                .collect();
            st.push(
                format!("Take out ${}$", latex(&Sym::Num(f.unit))),
                format!(
                    "{}\\left({}\\right)",
                    latex(&Sym::Num(f.unit)),
                    latex(&poly::build(&inside, v))
                ),
            );
        }
        let mut linear: Vec<&(Vec<i128>, u32)> =
            f.factors.iter().filter(|(g, _)| g.len() == 2).collect();
        linear.sort_by(|a, b| {
            let root = |g: &Vec<i128>| -g[0] as f64 / g[1] as f64;
            (root(&a.0) != 0.0)
                .cmp(&(root(&b.0) != 0.0))
                .then(root(&a.0).total_cmp(&root(&b.0)))
        });
        for (g, m) in linear {
            {
                let root = frac(-g[0], g[1]);
                let factor = poly::build(&[n(g[0]), n(g[1])], v);
                let times = if *m > 1 {
                    format!(" (it divides {m} times)")
                } else {
                    String::new()
                };
                if root.is_zero() {
                    st.push(
                        format!("Every term has ${}$, so take it out{times}", name(v)),
                        "",
                    );
                } else {
                    st.push(
                        format!(
                            "${}={}$ makes it zero, so ${}$ is a factor{times}",
                            name(v),
                            latex(&root),
                            latex(&factor)
                        ),
                        "",
                    );
                }
            }
        }
        let out = f.to_sym(v);
        if f.factors.len() == 1 && f.factors[0].1 == 1 && f.unit == Q::ONE {
            st.push(
                "This doesn't factor any further over the rational numbers",
                latex(&out),
            );
        } else {
            let leftover = f.factors.iter().any(|(g, _)| g.len() > 2);
            st.push(
                if leftover {
                    "Put the factors together (what is left has no rational roots)"
                } else {
                    "Put the factors together"
                },
                latex(&out),
            );
        }
        let _ = x;
        return Ok((latex(&out), Some(latex(&out))));
    }
    let c = solve::common_factor(&expand(s));
    if c != expand(s) {
        st.push("Take out the common factor", latex(&c));
        return Ok((latex(&c), Some(latex(&c))));
    }
    Err("Solve can't find anything to factor out".into())
}
