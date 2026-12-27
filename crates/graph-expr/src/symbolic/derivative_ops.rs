//! Derivatives, partial derivatives, gradients and differentials.

use super::*;

/// Differentiates `s` in each of `vars` in turn. With other variables
/// about, these are partial derivatives: each of the others is held
/// constant, and the working is written with ∂.
pub(super) fn derivative_op(s: &Sym, vars: &[String], st: &mut Steps) -> Done {
    let s = &simplify_first(s, "function", st);
    let d = partial_derivative(s, vars, st)?;
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    Ok((latex(&d), Some(latex(&d))))
}

/// `f^{(k)}(a)`: the k-th derivative as a function first, then its value at
/// a. Many derivatives (past what writing each one out allows) go through
/// a pattern for the n-th derivative instead.
pub(super) fn derivative_at(
    f: &str,
    body: &Sym,
    v: &str,
    k: usize,
    at: &Sym,
    st: &mut Steps,
) -> Done {
    let fl = name(f);
    let x = name(v);
    let marks = |k: usize| match k {
        1..=3 => "'".repeat(k),
        _ => format!("^{{\\left({k}\\right)}}"),
    };
    let fk = format!("{fl}{}", marks(k));
    st.push(
        format!(
            "Differentiate ${fl}$ first, then put in ${x}={}$",
            latex(at)
        ),
        format!("{fl}\\left({x}\\right)={}", latex(body)),
    );
    let body = &simplify_first(body, "function", st);
    let d = if k <= NTH_WRITE_OUT {
        partial_derivative(body, &vec![v.to_owned(); k], st)?
    } else {
        nth::nth_derivative(body, v, k, st)
            .ok_or("Solve can only take this many derivatives of sines, cosines, exponentials and polynomials")?
    };
    st.push(
        format!("So ${fk}\\left({x}\\right)$ is"),
        format!("{fk}\\left({x}\\right)={}", latex(&d)),
    );
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    let raw = d.subs_var(v, at);
    // The simplified derivative can be 0/0 at the point (a factor that
    // cancels in f itself): its value there is the limit as x → a.
    let (_, bottom) = num_den(&d);
    let gap = at.is_constant() && nice(&bottom.subs_var(v, at)).value() == 0.0;
    let value = match gap.then(|| {
        st.push(
            format!(
                "Putting ${x}={}$ in gives $\\frac{{0}}{{0}}$, so the value there is the limit as ${x}\\to {}$ (the derivative is continuous there)",
                latex(at),
                latex(at)
            ),
            "",
        );
        limits::finite_limit(&d, v, at, st).or_else(|| {
            let l = convert::recognized_limit(&d, v, at.value())?;
            st.push(
                format!(
                    "Solve's limit rules don't reach this one; the limit matches ${}$ numerically (recognized from the number, not derived)",
                    latex(&l)
                ),
                "",
            );
            Some(l)
        })
    }) {
        Some(Some(l)) => l,
        Some(None) => {
            return Err(
                "Putting the point into the derivative gives 0/0, and Solve couldn't take the limit there with steps"
                    .into(),
            )
        }
        None => {
            let value = nice(&raw);
            st.push(
                format!("Put in ${x}={}$", latex(at)),
                format!("{fk}\\left({}\\right)={}", latex(at), latex(&raw)),
            );
            if value != raw {
                st.push("Simplify", format!("={}", latex(&value)));
            }
            value
        }
    };
    let value = tidy::final_form(&value, st);
    if out_of_time() {
        return Err("This took too long, so Solve stopped".into());
    }
    match derivative_check(body, v, k, at, &value) {
        Some(true) => st.push("Checked numerically", ""),
        // Never show an exact answer the numbers reject.
        Some(false) => {
            return Err("Solve's working didn't match the numeric value of the derivative".into())
        }
        None => {}
    }
    Ok((with_approx(&value), Some(latex(&value))))
}

/// Compares a k-th derivative's value with a central difference of the
/// function, for k up to 5. None when it can't be checked.
pub(super) fn derivative_check(
    body: &Sym,
    v: &str,
    k: usize,
    at: &Sym,
    value: &Sym,
) -> Option<bool> {
    if k > 5 || !at.is_constant() || !value.is_constant() {
        return None;
    }
    let a = at.value();
    let want = value.value();
    let h = 10f64.powf(-16.0 / (k as f64 + 2.0)) * a.abs().max(1.0);
    let mut total = 0.0;
    let mut binom = 1.0;
    for j in 0..=k {
        let x = a + (k as f64 / 2.0 - j as f64) * h;
        let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
        total += sign * binom * body.at(v, x);
        binom = binom * (k - j) as f64 / (j + 1) as f64;
    }
    let got = total / h.powi(k as i32);
    if !got.is_finite() || !want.is_finite() {
        return None;
    }
    let tol = if k <= 2 { 1e-4 } else { 1e-2 };
    Some((got - want).abs() <= tol * want.abs().max(1.0))
}

/// Derivatives up to this many are written out one at a time.
pub(crate) const NTH_WRITE_OUT: usize = 12;

pub(super) fn partial_derivative(s: &Sym, vars: &[String], st: &mut Steps) -> Result<Sym, String> {
    // ζ, Ai and Bi have no derivative among the functions Solve knows.
    let mut stuck = None;
    trigint::walk(s, &mut |t| {
        if let Sym::Fn(f @ (Func::ZetaPrime | Func::AiryAi | Func::AiryBi), a) = t {
            if vars.iter().any(|v| a.has(v)) {
                stuck = Some(*f);
            }
        }
    });
    if let Some(f) = stuck {
        return Err(format!(
            "Solve can't differentiate ${}$ exactly yet",
            latex::func_name(f)
        ));
    }
    let mut others: Vec<String> = s.names();
    others.retain(|n| !vars.contains(n));
    let mut distinct: Vec<&String> = Vec::new();
    for v in vars {
        if !distinct.contains(&v) {
            distinct.push(v);
        }
    }
    let partial = !others.is_empty() || distinct.len() > 1;
    let mut cur = s.clone();
    let times = vars.len();
    for (k, v) in vars.iter().enumerate() {
        let start = st.mark();
        if partial {
            let mut held: Vec<String> = ordered_names(s);
            held.retain(|n| n != v);
            if held.is_empty() {
                st.push(format!("Differentiate in ${}$", name(v)), "");
            } else {
                let held: Vec<String> = held.iter().map(|n| format!("${}$", name(n))).collect();
                st.push(
                    format!(
                        "Partial derivative in ${}$: hold {} constant",
                        name(v),
                        held.join(" and ")
                    ),
                    "",
                );
            }
        }
        if times > 1 {
            st.push(format!("Derivative number {}", k + 1), diff::dd(&cur, v));
        }
        let d = diff::derivative_steps(&cur, v, st);
        let shown = nice(&d);
        let together = format!("{}={}", diff::dd(&cur, v), latex(&d));
        if st.list.last().map(|s| &s.latex) != Some(&together) {
            st.push("Put it together", together);
        }
        if shown != d {
            st.push("Simplify", latex(&shown));
        }
        if partial {
            for step in &mut st.list[start..] {
                step.latex = to_partial(&step.latex);
            }
        }
        cur = shown;
    }
    if out_of_time() {
        return Err("This took too long, so Solve stopped".into());
    }
    Ok(cur)
}

/// The variables `s` reads, x, y and z first.
pub(super) fn ordered_names(s: &Sym) -> Vec<String> {
    let mut names = s.names();
    names.sort_by_key(|n| match n.as_str() {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => 3,
    });
    names
}

/// `\frac{d}{dx}` written as `\frac{\partial}{\partial x}`.
pub(super) fn to_partial(latex: &str) -> String {
    latex.replace("\\frac{d}{d", "\\frac{\\partial}{\\partial ")
}

/// ∇f: each partial derivative, then the vector of them.
pub(super) fn gradient_op(s: &Sym, vars: &[String], st: &mut Steps) -> Done {
    if vars.len() < 2 {
        return Err("The gradient needs a function of two or three variables".into());
    }
    let mut parts = Vec::new();
    for v in vars {
        parts.push(partial_derivative(s, std::slice::from_ref(v), st)?);
    }
    let shown: Vec<String> = parts.iter().map(latex).collect();
    let names: Vec<String> = vars
        .iter()
        .map(|v| format!("\\frac{{\\partial f}}{{\\partial {}}}", name(v)))
        .collect();
    let vector = format!("\\left({}\\right)", shown.join(","));
    st.push(
        "The gradient is the vector of the partial derivatives",
        format!("\\nabla f=\\left({}\\right)={vector}", names.join(",")),
    );
    Ok((vector.clone(), Some(vector)))
}

/// df = f_x dx + f_y dy + …: how much f changes for small changes in each
/// variable.
pub(super) fn differential_op(s: &Sym, vars: &[String], st: &mut Steps) -> Done {
    if vars.is_empty() {
        return Err("A differential needs a variable".into());
    }
    let mut terms = Vec::new();
    for v in vars {
        let d = partial_derivative(s, std::slice::from_ref(v), st)?;
        if d.is_zero() {
            continue;
        }
        let dv = format!("d{}", name(v));
        terms.push(if matches!(d, Sym::Add(_)) {
            format!("\\left({}\\right){dv}", latex(&d))
        } else if d == n(1) {
            dv
        } else if d == n(-1) {
            format!("-{dv}")
        } else {
            format!("{}\\ {dv}", latex(&d))
        });
    }
    let sum = if terms.is_empty() {
        "0".to_owned()
    } else {
        terms.join("+").replace("+-", "-")
    };
    st.push(
        "The total differential adds each partial derivative times a small change in its variable",
        format!("df={sum}"),
    );
    let result = format!("df={sum}");
    Ok((result.clone(), Some(sum)))
}
