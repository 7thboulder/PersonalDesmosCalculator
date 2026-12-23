//! dy/dx and d²y/dx² of a curve given by rows x(t) = … and y(t) = …:
//! dy/dx = y′(t)/x′(t), and each further derivative is the t-derivative of
//! the last one divided by x′(t).

use super::convert::{to_sym, Defs};
use super::latex::{latex, name};
use super::sym::*;
use super::{choice, partial_derivative, tidy, with_approx, Report, Steps};

/// `\frac{d^{k}y}{dx^{k}}` (or `\frac{dy}{dx}`), with an optional
/// `|_{t=a}` after it: (k, y, x, the rest).
fn read_leibniz(source: &str) -> Option<(usize, String, String, String)> {
    let s: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    let rest = s.strip_prefix("\\frac{d")?;
    let (k, rest) = match rest.strip_prefix('^') {
        Some(r) => {
            let (num, r) = if let Some(r) = r.strip_prefix('{') {
                let end = r.find('}')?;
                (&r[..end], &r[end + 1..])
            } else {
                (&r[..1], &r[1..])
            };
            (num.parse::<usize>().ok()?, r)
        }
        None => (1, rest),
    };
    let end = closing(rest)?;
    let y = rest[..end].to_owned();
    let rest = rest[end + 1..].strip_prefix("{d")?;
    let end = closing(rest)?;
    let bottom = &rest[..end];
    let after = &rest[end + 1..];
    let x = match k {
        1 => bottom.to_owned(),
        _ => {
            let (x, power) = bottom.split_once('^')?;
            let power = power.trim_start_matches('{').trim_end_matches('}');
            if power.parse::<usize>().ok()? != k {
                return None;
            }
            x.to_owned()
        }
    };
    let letter = |v: &str| v.chars().count() == 1 && v.chars().all(|c| c.is_ascii_alphabetic());
    (letter(&y) && letter(&x) && y != x).then(|| (k, y, x, after.to_owned()))
}

/// The value of t after the derivative: `|_{t=a}` or `\right|_{t=a}`.
fn evaluation_point(rest: &str, t: &str) -> Option<Option<String>> {
    if rest.is_empty() {
        return Some(None);
    }
    let r = rest
        .strip_prefix("\\right|")
        .or_else(|| rest.strip_prefix('|'))?
        .strip_prefix("_{")?
        .strip_suffix('}')?;
    let (v, a) = r.split_once('=')?;
    (v == t).then(|| Some(a.to_owned()))
}

pub(crate) fn run(source: &str, defs: &Defs) -> Option<Report> {
    let (k, yn, xn, rest) = read_leibniz(source)?;
    let (xp, xb) = defs.function(&xn)?;
    let (yp, yb) = defs.function(&yn)?;
    let ([t], [t2]) = (xp.as_slice(), yp.as_slice()) else {
        return None;
    };
    if t != t2 || t == &xn {
        return None;
    }
    let at = evaluation_point(&rest, t)?;
    let (x, y) = (to_sym(xb, defs).ok()?, to_sym(yb, defs).ok()?);
    let mut st = Steps::new();
    let mut report = Report {
        op: "calc".into(),
        choices: vec![choice("calc", "Differentiate the curve")],
        ..Default::default()
    };
    let done = work(k, &x, &y, (&xn, &yn, t), at.as_deref(), defs, &mut st);
    report.steps = st.list;
    match done {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = Some(answer);
        }
        Err(e) => report.error = Some(e),
    }
    Some(report)
}

fn work(
    k: usize,
    x: &Sym,
    y: &Sym,
    (xn, yn, t): (&str, &str, &str),
    at: Option<&str>,
    defs: &Defs,
    st: &mut Steps,
) -> Result<(String, String), String> {
    let (xl, yl, tl) = (name(xn), name(yn), name(t));
    st.push(
        format!("The curve is given in terms of ${tl}$, so use the chain rule: $\\frac{{d{yl}}}{{d{xl}}}=\\frac{{d{yl}/d{tl}}}{{d{xl}/d{tl}}}$"),
        format!(
            "{xl}\\left({tl}\\right)={},\\ {yl}\\left({tl}\\right)={}",
            latex(x),
            latex(y)
        ),
    );
    let tv = [t.to_owned()];
    st.push(format!("Differentiate ${xl}$ in ${tl}$"), "");
    let dx = partial_derivative(x, &tv, st)?;
    let dx = tidy::final_form(&nice_sym(&dx), st);
    st.push(format!("Differentiate ${yl}$ in ${tl}$"), "");
    let dy = partial_derivative(y, &tv, st)?;
    let dy = tidy::final_form(&nice_sym(&dy), st);
    let mut cur = div(dy.clone(), dx.clone());
    st.push(
        format!(
            "Divide: $\\frac{{d{yl}}}{{d{xl}}}=\\frac{{{}}}{{{}}}$",
            latex(&dy),
            latex(&dx)
        ),
        format!("\\frac{{d{yl}}}{{d{xl}}}={}", latex(&cur)),
    );
    cur = tidy::final_form(&nice_sym(&cur), st);
    for order in 2..=k {
        let lhs_prev = if order == 2 {
            format!("\\frac{{d{yl}}}{{d{xl}}}")
        } else {
            format!(
                "\\frac{{d^{{{}}}{yl}}}{{d{xl}^{{{}}}}}",
                order - 1,
                order - 1
            )
        };
        let lhs = format!("\\frac{{d^{{{order}}}{yl}}}{{d{xl}^{{{order}}}}}");
        st.push(
            format!(
                "The next derivative is the ${tl}$-derivative of ${lhs_prev}$ divided by $\\frac{{d{xl}}}{{d{tl}}}$"
            ),
            format!(
                "{lhs}=\\frac{{\\frac{{d}}{{d{tl}}}\\left[{}\\right]}}{{{}}}",
                latex(&cur),
                latex(&dx)
            ),
        );
        let d = partial_derivative(&cur, &tv, st)?;
        let d = tidy::final_form(&nice_sym(&d), st);
        cur = div(d.clone(), dx.clone());
        st.push(
            "Divide",
            format!("{lhs}=\\frac{{{}}}{{{}}}", latex(&d), latex(&dx)),
        );
        cur = tidy::final_form(&nice_sym(&cur), st);
    }
    let lhs = if k == 1 {
        format!("\\frac{{d{yl}}}{{d{xl}}}")
    } else {
        format!("\\frac{{d^{{{k}}}{yl}}}{{d{xl}^{{{k}}}}}")
    };
    let check = |s: &Sym| -> bool {
        // The same as differentiating numerically along the curve.
        let h = 1e-4;
        for t0 in [0.31, 0.77, 1.13] {
            let want = numeric_derivative(x, y, t, k, t0, h);
            let got = s.at(t, t0);
            if want.is_finite() && got.is_finite() && (want - got).abs() > 1e-4 * (1.0 + got.abs())
            {
                return false;
            }
        }
        true
    };
    if !check(&cur) {
        return Err("Solve's working for this derivative didn't check out numerically".into());
    }
    let Some(a) = at else {
        return Ok((format!("{lhs}={}", latex(&cur)), latex(&cur)));
    };
    let a = crate::parse(a)
        .ok()
        .and_then(|s| match s {
            crate::ast::Statement::Expr(e) => to_sym(&e, defs).ok(),
            _ => None,
        })
        .ok_or("Solve couldn't read the value after |")?;
    let v = nice_sym(&cur.subs_var(t, &a));
    st.push(
        format!("Put in ${tl}={}$", latex(&a)),
        format!("{lhs}={}", latex(&v)),
    );
    let v = tidy::final_form(&v, st);
    Ok((with_approx(&v), latex(&v)))
}

fn nice_sym(s: &Sym) -> Sym {
    super::nice(&expand(s))
}

/// d^k y/dx^k at t0 by finite differences along the curve.
fn numeric_derivative(x: &Sym, y: &Sym, t: &str, k: usize, t0: f64, h: f64) -> f64 {
    // dy/dx as a function of t, then repeatedly d/dt(…)/x'(t).
    fn level(x: &Sym, y: &Sym, t: &str, k: usize, s: f64, h: f64) -> f64 {
        let xd = (x.at(t, s + h) - x.at(t, s - h)) / (2.0 * h);
        if k == 1 {
            let yd = (y.at(t, s + h) - y.at(t, s - h)) / (2.0 * h);
            return yd / xd;
        }
        let hh = h * 8.0;
        let up = level(x, y, t, k - 1, s + hh, h);
        let down = level(x, y, t, k - 1, s - hh, h);
        (up - down) / (2.0 * hh) / xd
    }
    level(x, y, t, k, t0, h)
}

/// Where the brace that closes an already opened one is in `s`.
fn closing(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}
