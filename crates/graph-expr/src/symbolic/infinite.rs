//! Infinite sums and products, worked out numerically with a check that
//! they converge, and reported as diverging when they don't. Giac is asked
//! for an exact form afterwards (see `cas`), and the two must agree.

use super::Steps;
use crate::ast::{Expr, Repeat, Statement};
use crate::series::Outcome;

/// A sum or product with an infinite bound: whether it is a product, and
/// its variable.
pub struct Series {
    pub product: bool,
    pub var: String,
}

/// The sum or product `source` is, when a bound is infinite.
pub fn read(source: &str) -> Option<Series> {
    let Ok(Statement::Expr(Expr::Repeat(kind, var, lo, hi, _))) = crate::parse(source) else {
        return None;
    };
    let inf = |e: &Expr| super::convert::infinity(e).is_some();
    (inf(&lo) || inf(&hi)).then(|| Series {
        product: kind == Repeat::Product,
        var,
    })
}

/// How many digits `error` leaves trustworthy in `value`, as LaTeX.
pub fn shown(value: f64, error: f64) -> String {
    crate::format::value_latex(crate::series::rounded(value, error))
}

/// What the series does, in words, for a step: None when it converges.
pub fn divergence(o: &Outcome, product: bool, var: &str) -> Option<(String, String)> {
    let v = super::latex::name(var);
    let (what, terms, unit) = if product {
        ("product", "factors", "1")
    } else {
        ("sum", "terms", "0")
    };
    Some(match o {
        Outcome::Converges { .. } => return None,
        Outcome::Infinite(s) => {
            let inf = if *s > 0 { "\\infty" } else { "-\\infty" };
            (
                format!(
                    "The partial {what}s grow without bound as ${v}$ increases, so the {what} diverges to ${inf}$"
                ),
                format!("\\text{{diverges to }}{inf}"),
            )
        }
        Outcome::TermsDontVanish => (
            format!(
                "The {terms} don't approach {unit} as ${v}\\to\\infty$, so the partial {what}s never settle: the {what} diverges"
            ),
            "\\text{diverges}".into(),
        ),
        Outcome::Undefined => (
            format!("One of the {terms} is undefined, so the {what} is too"),
            "\\text{undefined}".into(),
        ),
        Outcome::Unsure => (
            format!(
                "After a million {terms} the partial {what}s are still moving, too slowly to tell whether the {what} converges"
            ),
            String::new(),
        ),
    })
}

/// Solve's own answer: the numeric value with how it was found, or the
/// reason it diverges.
pub fn solve(
    source: &str,
    others: &[String],
    series: &Series,
    st: &mut Steps,
) -> Result<(String, Option<String>), String> {
    let what = if series.product { "product" } else { "sum" };
    if !series.product {
        if let Some(done) = telescoping_arctan(source, others, st) {
            return Ok(done);
        }
        if let Some(done) = alternating_reciprocal(source, others, st) {
            return Ok(done);
        }
    }
    let outcome = crate::series::outcome_of(source, others)
        .ok_or_else(|| format!("Solve can only work out an infinite {what} of real numbers"))?;
    if let Some((note, result)) = divergence(&outcome, series.product, &series.var) {
        if result.is_empty() {
            return Err(note);
        }
        st.push(format!("Checked numerically: {}", lower_first(&note)), "");
        return Ok((result, None));
    }
    let Outcome::Converges { value, error } = outcome else {
        unreachable!()
    };
    // A partial sum, to show how far the terms alone get.
    let upto = crate::cas::with_upper(source, 1000).filter(|q| !q.contains("\\infty"));
    if let Some(p) = upto
        .as_deref()
        .and_then(|q| crate::cas::number_of_public(q, others))
        .filter(|p| p.is_finite())
    {
        st.push(
            if series.product {
                "Multiply the first thousand factors".to_owned()
            } else {
                "Add up the first thousand terms".to_owned()
            },
            format!(
                "{}\\approx {}",
                upto.as_deref().unwrap_or_default(),
                crate::format::value_latex(p)
            ),
        );
    }
    let v = shown(value, error);
    st.push(
        format!(
            "Take up to a million terms numerically, and estimate the rest from how the partial {what}s settle: they converge"
        ),
        format!("{source}\\approx {v}"),
    );
    Ok((format!("\\approx {v}"), Some(v)))
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Σ_{n=m}^{∞} c·arctan(α / (1 + f(n) f(n+1))) with f(n) = αn + β: each
/// term is arctan f(n+1) − arctan f(n), so the sum telescopes to
/// c(±π/2 − arctan f(m)).
fn telescoping_arctan(
    source: &str,
    others: &[String],
    st: &mut Steps,
) -> Option<(String, Option<String>)> {
    use super::latex::{latex, name};
    use super::sym::*;
    let Ok(Statement::Expr(Expr::Repeat(Repeat::Sum, v, lo, hi, body))) = crate::parse(source)
    else {
        return None;
    };
    if super::convert::infinity(&hi)? <= 0.0 {
        return None;
    }
    let defs = super::convert::Defs::from_rows(others);
    let m = super::convert::to_sym(&lo, &defs)
        .ok()?
        .as_q()
        .filter(|q| q.is_int())?;
    let body = super::convert::to_sym(&body, &defs).ok()?;
    let (c, rest) = split_coef(&body);
    let Sym::Fn(Func::Atan, arg) = &rest else {
        return None;
    };
    // 1/A as a quadratic a n² + b n + k.
    let inv = super::nice(&div(n(1), (**arg).clone()));
    let p = super::poly::rational(&super::poly::coeffs(&inv, &v)?)?;
    if p.len() != 3 || p[2] == Q::ZERO {
        return None;
    }
    let (k, b, a) = (p[0], p[1], p[2]);
    // α n² + (α + 2β) n + (β² + αβ + 1)/α
    let alpha = a;
    let beta = b.sub(a)?.div(Q::int(2))?;
    let want = beta
        .mul(beta)?
        .add(alpha.mul(beta)?)?
        .add(Q::ONE)?
        .div(alpha)?;
    if want != k {
        return None;
    }
    let f = |t: Sym| add2(mul2(Sym::Num(alpha), t), Sym::Num(beta));
    let x = name(&v);
    let fx = f(var(&v));
    let fx1 = super::nice(&f(add2(var(&v), n(1))));
    st.push(
        format!(
            "Each term telescopes: $\\arctan p-\\arctan q=\\arctan\\frac{{p-q}}{{1+pq}}$, with $p={}$ and $q={}$",
            latex(&fx1),
            latex(&fx)
        ),
        format!(
            "\\arctan\\left({}\\right)=\\arctan\\left({}\\right)-\\arctan\\left({}\\right)",
            latex(arg),
            latex(&fx1),
            latex(&fx)
        ),
    );
    let first = super::nice(&f(Sym::Num(m)));
    let end = if alpha > Q::ZERO {
        div(pi(), n(2))
    } else {
        neg(div(pi(), n(2)))
    };
    st.push(
        format!(
            "So the partial sums are $\\arctan\\left({}\\right)-\\arctan\\left({}\\right)$ for the last term ${x}=N$; as $N\\to\\infty$ the first goes to ${}$",
            latex(&super::nice(&f(add2(var("N"), n(1))))),
            latex(&first),
            latex(&end)
        ),
        "",
    );
    let total = super::nice(&mul2(c, sub(end, func(Func::Atan, first))));
    let total = super::tidy::final_form(&total, st);
    let numeric = crate::series::outcome_of(source, others);
    if let Some(crate::series::Outcome::Converges { value, .. }) = numeric {
        if (value - total.value()).abs() > 1e-6 * (1.0 + value.abs()) {
            return None;
        }
        st.push("Checked numerically", "");
    }
    st.push("So", format!("{source}={}", latex(&total)));
    Some((super::with_approx(&total), Some(latex(&total))))
}

/// Σ_{n=m}^{∞} c(−1)ⁿ/(an + b): with n = m + j and β = (am + b)/a,
/// Σ_j (−1)^j/(j + β) = ∫₀¹ t^{β−1}/(1 + t) dt, and t = s^q (β = p/q)
/// makes that the integral of a rational function. Terms that only need
/// n to be a whole number first (sin(π/4 + nπ) = (−1)ⁿ sin(π/4)) are
/// simplified so.
fn alternating_reciprocal(
    source: &str,
    others: &[String],
    st: &mut Steps,
) -> Option<(String, Option<String>)> {
    use super::latex::{latex, name};
    use super::sym::*;
    let Ok(Statement::Expr(Expr::Repeat(Repeat::Sum, v, lo, hi, body))) = crate::parse(source)
    else {
        return None;
    };
    if super::convert::infinity(&hi)? <= 0.0 {
        return None;
    }
    let defs = super::convert::Defs::from_rows(others);
    let m = super::convert::to_sym(&lo, &defs)
        .ok()?
        .as_q()
        .filter(|q| q.is_int())?;
    let typed = super::nice(&super::convert::to_sym(&body, &defs).ok()?);
    let body = super::nice(&expand(&super::extrema::drop_turns(&typed, &v)));
    let sign = pow(n(-1), var(&v));
    let x = name(&v);
    // c (−1)^{n+s} / (an + b), in any order of factors.
    let factors = body.factors();
    let mut flip = false;
    let mut found = false;
    let mut rest = Vec::new();
    for f in factors {
        match &f {
            _ if f == sign => found = true,
            Sym::Pow(b, e) if **b == n(-1) => {
                let d = super::nice(&sub((**e).clone(), var(&v)));
                let s = d.as_q().filter(|q| q.is_int())?;
                found = true;
                flip ^= s.n.rem_euclid(2) == 1;
            }
            _ => rest.push(f),
        }
    }
    if !found {
        return None;
    }
    let rest = mul(rest);
    let inv = super::nice(&expand(&div(n(1), rest.clone())));
    let p = super::poly::rational(&super::poly::coeffs(&inv, &v)?)?;
    if p.len() != 2 || p[1] == Q::ZERO {
        return None;
    }
    // rest = 1/(p₁ n + p₀) = (1/p₁) · 1/(n + p₀/p₁).
    let (a, b) = (p[1], p[0]);
    let beta = Sym::Num(m).as_q()?.add(b.div(a)?)?;
    if beta <= Q::ZERO || beta.d > 12 {
        return None;
    }
    if typed != body {
        st.push(
            format!("${x}$ is a whole number, so the trig parts are $\\pm$ a fixed value"),
            format!("{}={}", latex(&typed), latex(&body)),
        );
    }
    let (bp, bq) = (beta.n, beta.d);
    // Σ_{j≥0} (−1)^j/(j + p/q) = q ∫₀¹ s^{p−1}/(1 + s^q) ds.
    let s_var = "s";
    let integrand = super::nice(&div(
        mul(vec![Sym::Num(Q::int(bq)), powi(var(s_var), bp - 1)]),
        add2(n(1), powi(var(s_var), bq)),
    ));
    let lead = {
        let first = if m.n.rem_euclid(2) == 1 { -1 } else { 1 };
        let sgn = if flip { -first } else { first };
        super::nice(&mul(vec![n(sgn), div(n(1), Sym::Num(a))]))
    };
    st.push(
        format!(
            "Write each $\\frac{{1}}{{j+\\beta}}=\\int_0^1 t^{{j+\\beta-1}}\\,dt$ with ${x}={}+j$ and $\\beta={}$, and add the geometric series $\\sum_j(-t)^j=\\frac{{1}}{{1+t}}$; then $t=s^{{{bq}}}$",
            latex(&Sym::Num(m)),
            latex(&Sym::Num(beta))
        ),
        format!(
            "{source}={}\\int_{{0}}^{{1}}{}\\,ds",
            latex(&lead),
            latex(&integrand)
        ),
    );
    let integral = format!("\\int_{{0}}^{{1}}{}ds", latex(&integrand));
    let r = super::run(&integral, &[], None);
    if r.error.is_some() {
        return None;
    }
    let value = match crate::parse(r.answer.as_deref()?) {
        Ok(Statement::Expr(e)) => super::convert::to_sym(&e, &defs).ok()?,
        _ => return None,
    };
    if value.as_q().is_none() && super::has_decimal(&value) {
        return None;
    }
    for step in r.steps {
        st.push(step.note, step.latex);
    }
    let total = super::nice(&mul2(lead, value));
    st.push("Put the factor in front back", latex(&total));
    let total = super::tidy::final_form(&total, st);
    if let Some(crate::series::Outcome::Converges { value, .. }) =
        crate::series::outcome_of(source, others)
    {
        if (value - total.value()).abs() > 1e-6 * (1.0 + value.abs()) {
            return None;
        }
        st.push("Checked numerically", "");
    }
    st.push("So", format!("{source}={}", latex(&total)));
    Some((super::with_approx(&total), Some(latex(&total))))
}
