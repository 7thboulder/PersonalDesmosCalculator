//! Inverse functions: a row f(x) = g^{-1}(x) (or f(g(t)) = t) makes f the
//! inverse of g, never x/g. Its values and derivatives at a come from the
//! point t₀ where g(t₀) = a: f(a) = t₀, f′(a) = 1/g′(t₀),
//! f″(a) = −g″(t₀)/g′(t₀)³, f‴(a) = (3g″² − g′g‴)/g′⁵ at t₀.
//! g can be a function defined on another row, or known only through rows
//! of its values such as g(3) = 2 and g′(3) = 4.

use super::convert::{to_sym, Defs};
use super::latex::{latex, name};
use super::solve::{self, Outcome};
use super::sym::*;
use super::{choice, nice, partial_derivative, tidy, with_approx, Report, Steps};
use crate::ast::{Expr, Relation, Statement};

/// The LaTeX with `\left(`/`\right)` as plain brackets and no spaces.
fn plain(latex: &str) -> String {
    latex
        .replace("\\left(", "(")
        .replace("\\right)", ")")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn one_letter(s: &str) -> bool {
    s.chars().count() == 1 && s.chars().all(|c| c.is_ascii_alphabetic())
}

/// `f(x)=g^{-1}(x)` or `f(g(t))=t`: (f, g).
fn inverse_row(row: &str) -> Option<(String, String)> {
    let p = plain(row);
    let (left, right) = p.split_once('=')?;
    // f(x) = g^{-1}(x)
    if let Some((f, x)) = left.strip_suffix(')').and_then(|l| l.split_once('(')) {
        if one_letter(f) && one_letter(x) {
            if let Some(g) = right
                .strip_suffix(&format!("^{{-1}}({x})"))
                .or_else(|| right.strip_suffix(&format!("^{{-1}}{x}")))
            {
                if one_letter(g) && g != f {
                    return Some((f.to_owned(), g.to_owned()));
                }
            }
        }
    }
    // f(g(t)) = t
    let (f, inner) = left.strip_suffix(')')?.split_once('(')?;
    let (g, t) = inner.strip_suffix(')')?.split_once('(')?;
    (one_letter(f) && one_letter(g) && one_letter(t) && right == t && f != g)
        .then(|| (f.to_owned(), g.to_owned()))
}

/// A row of a value of g or one of its derivatives at a number:
/// `g(3) = 2` gives (0, 3, 2), `g'(3) = 4` gives (1, 3, 4).
fn value_row(row: &str, g: &str, defs: &Defs) -> Option<(u32, Sym, Sym)> {
    let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(row) else {
        return None;
    };
    let (k, arg) = match &l {
        Expr::Apply(f, args) if f == g && args.len() == 1 => (0, &args[0]),
        Expr::Prime(f, k, args) if f == g && args.len() == 1 => (*k, &args[0]),
        // g(3) with g unknown can be read as a product g·3.
        Expr::Mul(a, b) if matches!(&**a, Expr::Var(v) if v == g) => (0, &**b),
        _ => return None,
    };
    let at = to_sym(arg, defs).ok()?;
    let value = to_sym(&r, defs).ok()?;
    (at.is_constant() && value.is_constant()).then_some((k, at, value))
}

/// What the row asks for: f^{(k)}(a) of the inverse function f.
fn request(source: &str, f: &str, defs: &Defs) -> Option<(u32, Sym)> {
    let Ok(Statement::Expr(e)) = crate::parse(source) else {
        return None;
    };
    let (k, arg) = match &e {
        Expr::Apply(h, args) if h == f && args.len() == 1 => (0, &args[0]),
        Expr::Prime(h, k, args) if h == f && args.len() == 1 => (*k, &args[0]),
        Expr::Mul(a, b) if matches!(&**a, Expr::Var(v) if v == f) => (0, &**b),
        _ => return None,
    };
    let at = to_sym(arg, defs).ok()?;
    at.is_constant().then_some((k, at))
}

pub(crate) fn run(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let (f, g) = others.iter().find_map(|o| inverse_row(o))?;
    let (k, a) = request(source, &f, defs)?;
    let mut st = Steps::new();
    let done = work(&f, &g, k, &a, others, defs, &mut st);
    let mut report = Report {
        op: "calc".into(),
        choices: vec![choice("calc", "Use the inverse function")],
        steps: st.list,
        ..Default::default()
    };
    match done {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = Some(answer);
        }
        Err(e) => report.error = Some(e),
    }
    Some(report)
}

fn primes(k: u32) -> String {
    "'".repeat(k as usize)
}

fn work(
    f: &str,
    g: &str,
    k: u32,
    a: &Sym,
    others: &[String],
    defs: &Defs,
    st: &mut Steps,
) -> Result<(String, String), String> {
    if k > 3 {
        return Err(
            "Solve works out values and up to three derivatives of an inverse function".into(),
        );
    }
    let (fl, gl) = (name(f), name(g));
    let al = latex(a);
    st.push(
        format!("${fl}$ is the inverse of ${gl}$: ${fl}\\left({al}\\right)$ is the $t$ with ${gl}\\left(t\\right)={al}$"),
        format!("{gl}\\left(t\\right)={al}"),
    );
    // g's derivatives at t₀, from its definition or from rows of values.
    let (t0, derivs): (Sym, Vec<Sym>) = match defs.function(g) {
        Some((params, body)) if params.len() == 1 => {
            let v = params[0].clone();
            let body = to_sym(body, defs)?;
            let gx = body.clone();
            st.push(
                format!("Solve ${gl}\\left({}\\right)={al}$", name(&v)),
                format!("{}={al}", latex(&gx)),
            );
            let roots = match solve::solve(gx.clone(), a.clone(), &v, st, 0) {
                Outcome::Roots(r) => r,
                _ => return Err(format!("Solve couldn't solve ${gl}(t)={al}$")),
            };
            let real: Vec<Sym> = roots
                .into_iter()
                .filter(|r| !r.has("i") && r.value().is_finite())
                .collect();
            let t0 = match real.as_slice() {
                [one] => one.clone(),
                [] => return Err(format!("${gl}$ never equals ${al}$, so ${fl}\\left({al}\\right)$ isn't defined")),
                _ => {
                    return Err(format!(
                        "${gl}$ equals ${al}$ at more than one point, so it has no single inverse there; restrict ${gl}$ to one of them"
                    ))
                }
            };
            st.push(
                format!("So ${fl}\\left({al}\\right)={}$", latex(&t0)),
                format!("t_{{0}}={}", latex(&t0)),
            );
            let mut derivs = Vec::new();
            let mut cur = gx;
            for j in 1..=k {
                st.push(format!("Differentiate ${gl}$ (derivative {j})"), "");
                cur = partial_derivative(&cur, std::slice::from_ref(&v), st)?;
                cur = nice(&expand(&cur));
                let at = nice(&cur.subs_var(&v, &t0));
                st.push(
                    format!("At ${}={}$", name(&v), latex(&t0)),
                    format!(
                        "{gl}{}\\left({}\\right)={}",
                        primes(j),
                        latex(&t0),
                        latex(&at)
                    ),
                );
                derivs.push(at);
            }
            (t0, derivs)
        }
        Some(_) => return Err(format!("${gl}$ needs to be a function of one letter")),
        None if relation_row(g, others).is_some() => {
            let (row, v) = relation_row(g, others).unwrap_or_default();
            implicit_point(g, &row, &v, k, a, defs, st)?
        }
        None => {
            let values: Vec<(u32, Sym, Sym)> = others
                .iter()
                .filter_map(|o| value_row(o, g, defs))
                .collect();
            let t0 = values
                .iter()
                .find(|(j, _, v)| *j == 0 && nice(&sub(v.clone(), a.clone())).is_zero())
                .map(|(_, t, _)| t.clone())
                .ok_or_else(|| {
                    format!(
                        "Solve needs ${gl}$ defined on a row, or a row like ${gl}\\left(t\\right)={al}$ saying where it reaches ${al}$"
                    )
                })?;
            st.push(
                format!("The row ${gl}\\left({}\\right)={al}$ says so", latex(&t0)),
                format!("{fl}\\left({al}\\right)={}", latex(&t0)),
            );
            let mut derivs = Vec::new();
            for j in 1..=k {
                let d = values
                    .iter()
                    .find(|(i, t, _)| *i == j && nice(&sub(t.clone(), t0.clone())).is_zero())
                    .map(|(_, _, v)| v.clone())
                    .ok_or_else(|| {
                        format!(
                            "This needs ${gl}{}\\left({}\\right)$: add a row giving it",
                            primes(j),
                            latex(&t0)
                        )
                    })?;
                derivs.push(d);
            }
            (t0, derivs)
        }
    };
    let lhs = format!("{fl}{}\\left({al}\\right)", primes(k));
    let value = match k {
        0 => t0.clone(),
        1 => {
            st.push(
                format!("Differentiate ${gl}\\left({fl}\\left(x\\right)\\right)=x$: ${gl}'\\left({fl}\\left(x\\right)\\right){fl}'\\left(x\\right)=1$, so ${fl}'\\left({al}\\right)=\\frac{{1}}{{{gl}'\\left(t_{{0}}\\right)}}$"),
                format!("{lhs}=\\frac{{1}}{{{}}}", latex(&derivs[0])),
            );
            div(n(1), derivs[0].clone())
        }
        2 => {
            st.push(
                format!("Differentiate again: ${fl}''=-\\frac{{{gl}''}}{{\\left({gl}'\\right)^{{3}}}}$ at $t_{{0}}$"),
                format!(
                    "{lhs}=-\\frac{{{}}}{{\\left({}\\right)^{{3}}}}",
                    latex(&derivs[1]),
                    latex(&derivs[0])
                ),
            );
            neg(div(derivs[1].clone(), powi(derivs[0].clone(), 3)))
        }
        _ => {
            st.push(
                format!("Differentiate twice more: ${fl}'''=\\frac{{3\\left({gl}''\\right)^{{2}}-{gl}'{gl}'''}}{{\\left({gl}'\\right)^{{5}}}}$ at $t_{{0}}$"),
                "",
            );
            let (d1, d2, d3) = (derivs[0].clone(), derivs[1].clone(), derivs[2].clone());
            div(
                sub(mul2(n(3), powi(d2, 2)), mul2(d1.clone(), d3)),
                powi(d1, 5),
            )
        }
    };
    let value = nice(&expand(&value));
    if !value.value().is_finite() {
        return Err(format!(
            "${gl}'$ is zero there, so ${fl}$ has no derivative at ${al}$"
        ));
    }
    st.push("So", format!("{lhs}={}", latex(&value)));
    let value = tidy::final_form(&value, st);
    // Check against the inverse found numerically, when g is a formula.
    if let Some((params, body)) = defs.function(g) {
        if let (Some(v), Ok(gx)) = (params.first(), to_sym(body, defs)) {
            if let Some(ok) = check(&gx, v, a.value(), t0.value(), k, value.value()) {
                if !ok {
                    return Err(
                        "Solve's working for the inverse function didn't check out numerically"
                            .into(),
                    );
                }
                st.push("Checked numerically", "");
            }
        }
    }
    Ok((with_approx(&value), latex(&value)))
}

/// f^{(k)}(a) for f = g⁻¹ by Newton's method near t₀ and finite differences.
fn check(g: &Sym, v: &str, a: f64, t0: f64, k: u32, value: f64) -> Option<bool> {
    let inv = |y: f64| -> f64 {
        let mut t = t0;
        for _ in 0..60 {
            let h = 1e-7 * (1.0 + t.abs());
            let d = (g.at(v, t + h) - g.at(v, t - h)) / (2.0 * h);
            let step = (g.at(v, t) - y) / d;
            t -= step;
            if step.abs() < 1e-15 * (1.0 + t.abs()) {
                break;
            }
        }
        t
    };
    let h = 1e-3 * (1.0 + a.abs());
    let num = match k {
        0 => inv(a),
        1 => (inv(a + h) - inv(a - h)) / (2.0 * h),
        2 => (inv(a + h) - 2.0 * inv(a) + inv(a - h)) / (h * h),
        _ => {
            (inv(a + 2.0 * h) - 2.0 * inv(a + h) + 2.0 * inv(a - h) - inv(a - 2.0 * h))
                / (2.0 * h * h * h)
        }
    };
    if !num.is_finite() {
        return None;
    }
    Some((num - value).abs() <= 1e-3 * (1.0 + value.abs()))
}

/// A row relating g(x) and x, as 18g(x)³ + 2g(x) = x³ + 6x, that isn't a
/// definition of g: (row, x).
fn relation_row(g: &str, others: &[String]) -> Option<(String, String)> {
    others.iter().find_map(|o| {
        let p = plain(o);
        let (left, _) = p.split_once('=')?;
        let at = p.find(&format!("{g}("))?;
        // g( must start a name, not end one (as in arg( ).
        if p[..at].ends_with(|c: char| c.is_ascii_alphabetic() || c == '\\') {
            return None;
        }
        let v = p[at + g.len() + 1..].split(')').next()?;
        if !one_letter(v) || v == g {
            return None;
        }
        let call = format!("{g}({v})");
        // g(x) = … alone on the left is a definition.
        if left == call || inverse_row(o).is_some() {
            return None;
        }
        // Every g in the row is g(x).
        let bare = p.replace(&call, "");
        if bare.contains(g) {
            return None;
        }
        Some((o.clone(), v.to_owned()))
    })
}

/// g known through a relation F(x, g(x)) = 0: t₀ with F(t₀, a) = 0 and
/// g′(t₀) = −F_x/F_w by implicit differentiation.
fn implicit_point(
    g: &str,
    row: &str,
    v: &str,
    k: u32,
    a: &Sym,
    defs: &Defs,
    st: &mut Steps,
) -> Result<(Sym, Vec<Sym>), String> {
    let gl = name(g);
    let al = latex(a);
    if k > 1 {
        return Err(format!(
            "Solve works out the inverse's value and first derivative when ${gl}$ is given by an equation"
        ));
    }
    let w = "w";
    let replaced = row
        .replace(&format!("{g}\\left({v}\\right)"), w)
        .replace(&format!("{g}({v})"), w);
    let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(&replaced) else {
        return Err(format!("Solve couldn't read the equation for ${gl}$"));
    };
    let f = nice(&expand(&sub(to_sym(&l, defs)?, to_sym(&r, defs)?)));
    let vl = name(v);
    st.push(
        format!("${gl}$ is given by the equation ${row}$; at ${gl}\\left(t\\right)={al}$ it says"),
        format!("{}=0", latex(&f.subs_var(w, a))),
    );
    let at_a = nice(&expand(&f.subs_var(w, a)));
    let roots = match solve::solve(at_a, n(0), v, st, 0) {
        Outcome::Roots(r) => r,
        _ => return Err(format!("Solve couldn't find where ${gl}$ equals ${al}$")),
    };
    let real: Vec<Sym> = roots
        .into_iter()
        .filter(|r| !r.has("i") && r.value().is_finite())
        .collect();
    let t0 = match real.as_slice() {
        [one] => one.clone(),
        [] => return Err(format!("${gl}$ never equals ${al}$")),
        _ => {
            return Err(format!(
                "${gl}$ equals ${al}$ at more than one point, so it has no single inverse there"
            ))
        }
    };
    st.push(
        format!("So ${gl}\\left({}\\right)={al}$", latex(&t0)),
        format!("t_{{0}}={}", latex(&t0)),
    );
    let mut derivs = Vec::new();
    if k == 1 {
        let fx = nice(&expand(&partial_derivative(&f, &[v.to_owned()], st)?));
        let fw = nice(&expand(&partial_derivative(&f, &[w.to_owned()], st)?));
        st.push(
            format!("Differentiate the equation implicitly in ${vl}$, with $w={gl}\\left({vl}\\right)$: ${gl}'={}$", "-\\frac{F_{x}}{F_{w}}"),
            format!("{gl}'=-\\frac{{{}}}{{{}}}", latex(&fx), latex(&fw)),
        );
        let at = |e: &Sym| nice(&e.subs_var(v, &t0).subs_var(w, a));
        let d = nice(&expand(&neg(div(at(&fx), at(&fw)))));
        if !d.value().is_finite() {
            return Err(format!("${gl}$ has no derivative at ${}$", latex(&t0)));
        }
        st.push(
            format!("At ${vl}={}$, ${gl}={al}$", latex(&t0)),
            format!("{gl}'\\left({}\\right)={}", latex(&t0), latex(&d)),
        );
        derivs.push(d);
    }
    Ok((t0, derivs))
}
