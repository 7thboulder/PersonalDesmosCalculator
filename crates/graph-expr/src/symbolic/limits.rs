//! Limits with working: substitution, factoring and cancelling,
//! L'Hôpital's rule, and dividing by the highest power at infinity. Each
//! answer is checked against the engine's numeric limit before it is
//! shown; anything this can't do goes to Giac.

use super::convert::{to_sym, Defs};
use super::diff::derivative;
use super::latex::{latex, name};
use super::sym::*;
use super::{cancel, nice, poly, Steps};
use crate::ast::{Expr, Statement};

/// Where the variable goes.
#[derive(Clone)]
enum Point {
    At(Sym),
    /// +∞ (1) or -∞ (-1).
    Infinity(i8),
}

/// The pieces of `\lim_{x\to a^{+}} body`: variable, point, side, body.
pub(crate) fn split(latex: &str) -> Option<(String, String, i8, String)> {
    crate::cas::split_limit(latex)
}

/// How sure an answer is: a value, ±∞, or none.
#[derive(Clone, Debug, PartialEq)]
enum Answer {
    Value(Sym),
    Infinite(i8),
}

fn answer_latex(a: &Answer) -> String {
    match a {
        Answer::Value(s) => latex(s),
        Answer::Infinite(1) => "\\infty".into(),
        Answer::Infinite(_) => "-\\infty".into(),
    }
}

/// The limit with working, or Err when this can't do it (and Giac should).
pub fn solve(
    source: &str,
    others: &[String],
    defs: &Defs,
    st: &mut Steps,
) -> Result<String, String> {
    let (v_latex, point_latex, side, body_latex) =
        split(source).ok_or("This isn't a limit Solve can read")?;
    let v = match crate::parse(&v_latex) {
        Ok(Statement::Expr(Expr::Var(v))) => v,
        _ => return Err("A limit needs a variable".into()),
    };
    let body = match crate::parse(&body_latex)? {
        Statement::Expr(e) => to_sym(&e, defs)?,
        _ => return Err("Take the limit of an expression".into()),
    };
    let point = match super::convert::infinity(&match crate::parse(&point_latex)? {
        Statement::Expr(e) => e,
        _ => return Err("A limit needs a point".into()),
    }) {
        Some(inf) => Point::Infinity(if inf > 0.0 { 1 } else { -1 }),
        None => match crate::parse(&point_latex)? {
            Statement::Expr(e) => {
                let p = to_sym(&e, defs)?;
                if !p.is_constant() {
                    return Err("The point must be a number".into());
                }
                Point::At(p)
            }
            _ => return Err("A limit needs a point".into()),
        },
    };
    let mark = st.mark();
    let found = match &point {
        Point::At(a) => at_point(&body, &v, a, side, st),
        Point::Infinity(s) => at_infinity(&body, &v, *s, st).or_else(|| {
            // arctan, erf and ln terms whose values far out are known.
            let value = erf_terms_at_infinity(&body, &v, *s)?;
            let mut known = Vec::new();
            let mut seen = |f: Func| {
                let mut found = false;
                super::trigint::walk(&body, &mut |t| {
                    found |= matches!(t, Sym::Fn(g, _) if *g == f)
                });
                found
            };
            let to = if *s > 0 { "" } else { "-" };
            if seen(Func::Atan) {
                known.push(format!("$\\arctan$ of a multiple of ${}$ tends to ${to}\\frac{{\\pi}}{{2}}$ (or the other sign for a negative multiple)", name(&v)));
            }
            if seen(Func::Erf) || seen(Func::Erfc) {
                known.push("$\\operatorname{erf}$ tends to $\\pm 1$".to_string());
            }
            if seen(Func::Ln) {
                known.push(format!("any power of ${}$ grows faster than any power of $\\ln {}$", name(&v), name(&v)));
            }
            st.push(
                format!("As ${}\\to {to}\\infty$: {}", name(&v), known.join("; ")),
                format!(
                    "\\lim_{{{}\\to {to}\\infty}}\\left({}\\right)={}",
                    name(&v),
                    latex(&body),
                    latex(&value)
                ),
            );
            Some(Answer::Value(value))
        }),
    };
    let Some(answer) = found else {
        st.undo(mark);
        return Err("Solve can't take this limit with steps".into());
    };
    // The engine's own numeric limit must agree.
    if !agrees(source, &answer, others) {
        st.undo(mark);
        return Err("Solve's working didn't match the numeric limit".into());
    }
    let shown = answer_latex(&answer);
    st.push("So", format!("{source}={shown}"));
    st.push("Checked numerically against the limit itself", "");
    Ok(shown)
}

fn agrees(source: &str, answer: &Answer, others: &[String]) -> bool {
    let mut rows: Vec<crate::RowInput> = others
        .iter()
        .enumerate()
        .map(|(i, l)| crate::RowInput {
            id: i as u64 + 1,
            latex: l.clone(),
            ..Default::default()
        })
        .collect();
    rows.push(crate::RowInput {
        id: 0,
        latex: source.to_owned(),
        ..Default::default()
    });
    let out = std::panic::catch_unwind(|| crate::analyze(&rows)).unwrap_or_default();
    let Some(crate::Value::Number(n)) = out.last().and_then(|r| r.value.clone()) else {
        return false;
    };
    match answer {
        Answer::Value(s) => {
            let want = s.value();
            want.is_finite() && (n - want).abs() <= 1e-6 * (1.0 + want.abs())
        }
        Answer::Infinite(sign) => n.is_infinite() && (n > 0.0) == (*sign > 0),
    }
}

/// The value of `s` at x = a, when it is a finite number.
fn value_at(s: &Sym, v: &str, a: &Sym) -> Option<Sym> {
    let t = nice(&s.subs_var(v, a));
    let x = t.value();
    x.is_finite().then_some(t)
}

/// The two-sided limit of `body` at x = a as a finite value, with working;
/// None when the working here can't reach it.
/// The limit of `body` as `v` goes to ±∞ (by `sign`), when the working
/// finds a finite one; letters other than `v` stay letters.
pub(crate) fn limit_at_infinity(body: &Sym, v: &str, sign: i8, st: &mut Steps) -> Option<Sym> {
    let mark = st.mark();
    match at_infinity(body, v, sign, st) {
        Some(Answer::Value(s)) => Some(s),
        _ => {
            st.undo(mark);
            None
        }
    }
}

pub(crate) fn finite_limit(body: &Sym, v: &str, a: &Sym, st: &mut Steps) -> Option<Sym> {
    let mark = st.mark();
    match at_point(body, v, a, 0, st) {
        Some(Answer::Value(s)) => Some(s),
        _ => {
            st.undo(mark);
            None
        }
    }
}

fn at_point(body: &Sym, v: &str, a: &Sym, side: i8, st: &mut Steps) -> Option<Answer> {
    if let Some(found) = by_parts(body, v, a, side, st) {
        return Some(found);
    }
    let x = name(v);
    let mut f = body.clone();
    for round in 0..5 {
        // Each round of L'Hôpital can double the size of the top and the
        // bottom; past the time budget, stop rather than run for minutes.
        if super::out_of_time() {
            return None;
        }
        // Continuous here: put the point in.
        let (top, bottom) = num_den(&f);
        if let Some(val) = value_at(&f, v, a) {
            let fine = [-1e-7, 1e-7].iter().all(|h| {
                (f.at(v, a.value() + h) - val.value()).abs() < 1e-4 * (1.0 + val.value().abs())
            });
            if fine {
                st.push(
                    if round == 0 {
                        format!(
                            "The function is continuous at ${x}={}$, so put the point in",
                            latex(a)
                        )
                    } else {
                        format!("Now put ${x}={}$ in", latex(a))
                    },
                    latex(&val),
                );
                return Some(Answer::Value(val));
            }
        }
        let tv = nice(&top.subs_var(v, a)).value();
        let bv = nice(&bottom.subs_var(v, a)).value();
        if bv == 0.0 && tv.is_finite() && tv != 0.0 {
            // c/0: the sides head off to ±∞.
            let near = |h: f64| f.at(v, a.value() + h);
            let (l, r) = (near(-1e-9), near(1e-9));
            let sign = |y: f64| if y > 0.0 { 1 } else { -1 };
            let one = match side {
                1 => Some(sign(r)),
                -1 => Some(sign(l)),
                _ => (sign(l) == sign(r)).then(|| sign(r)),
            };
            st.push(
                format!(
                    "Putting ${x}={}$ in gives ${}$ over $0$, so the function grows without bound",
                    latex(a),
                    crate::format::value_latex(tv)
                ),
                "",
            );
            return match one {
                Some(s) => {
                    st.push(
                        if s > 0 {
                            "It is positive on that side"
                        } else {
                            "It is negative on that side"
                        },
                        "",
                    );
                    Some(Answer::Infinite(s))
                }
                None => None,
            };
        }
        if !(tv == 0.0 && bv == 0.0) {
            return None;
        }
        // 0/0: cancel a common factor if there is one, else L'Hôpital.
        if let Some((c, g)) = cancel(&f, v) {
            st.push(
                format!(
                    "Putting ${x}={}$ in gives $\\frac{{0}}{{0}}$. Factor and cancel ${}$, which is zero there",
                    latex(a),
                    latex(&g)
                ),
                format!("{}={}", latex(&f), latex(&c)),
            );
            f = c;
            continue;
        }
        if let Some(found) = repeated_lhopital(&top, &bottom, v, a, st) {
            return Some(Answer::Value(found));
        }
        let (dt, db) = (nice(&derivative(&top, v)), nice(&derivative(&bottom, v)));
        st.push(
            format!(
                "Putting ${x}={}$ in gives $\\frac{{0}}{{0}}$, so use L'Hôpital's rule: differentiate the top and the bottom",
                latex(a)
            ),
            format!(
                "\\lim \\frac{{{}}}{{{}}}=\\lim \\frac{{{}}}{{{}}}",
                latex(&top),
                latex(&bottom),
                latex(&dt),
                latex(&db)
            ),
        );
        f = div(dt, db);
    }
    None
}

fn at_infinity(body: &Sym, v: &str, sign: i8, st: &mut Steps) -> Option<Answer> {
    let x = name(v);
    // A sum of xᵏeᵃˣ terms: each with eᵃˣ shrinking (a < 0 going to +∞)
    // goes to 0 whatever power of x it has, since eᵃˣ shrinks faster.
    let spread = expand(body);
    let terms = spread.terms();
    // (One term alone, as x/eˣ, goes by L'Hôpital's rule below.)
    if terms.len() > 1 && terms.iter().any(|t| t.has(v)) {
        let shapes: Option<Vec<_>> = terms
            .iter()
            .map(|t| super::ode::uc_shape(t, v).filter(|(_, _, b)| b.is_zero()))
            .collect();
        if let Some(shapes) = shapes {
            let shrinking = |a: &Sym| a.is_constant() && a.value() * f64::from(sign) < 0.0;
            if shapes
                .iter()
                .all(|(m, a, _)| shrinking(a) || (*m == 0 && a.is_zero()))
            {
                let rest: Vec<Sym> = terms.iter().filter(|t| !t.has(v)).cloned().collect();
                st.push(
                    format!("Multiply out: every term with ${x}$ in it is a power of ${x}$ times an exponential that shrinks as ${x}\to {}$, and exponentials shrink faster than any power grows, so those terms go to $0$", if sign > 0 { "\\infty" } else { "-\\infty" }),
                    latex(&spread),
                );
                return Some(Answer::Value(nice(&add(rest))));
            }
        }
    }
    let (top, bottom) = num_den(body);
    let far = sign as f64 * 1e8;
    // A rational function: compare the highest powers.
    if let (Some(pt), Some(pb)) = (poly::coeffs(&top, v), poly::coeffs(&bottom, v)) {
        let (m, n) = (pt.len() - 1, pb.len() - 1);
        let (lt, lb) = (pt[m].clone(), pb[n].clone());
        if !lt.is_constant() || !lb.is_constant() {
            return None;
        }
        let power = pow(var(v), Sym::Num(super::sym::Q::new(n as i128, 1)?));
        let lead = nice(&div(lt.clone(), lb.clone()));
        if n > 0 {
            st.push(
                format!(
                    "Divide the top and the bottom by ${}$, the highest power on the bottom",
                    latex(&power)
                ),
                "",
            );
        }
        if m < n {
            st.push(
                format!("Every term on top then has ${x}$ in the bottom, so the top goes to $0$ while the bottom goes to ${}$", latex(&lb)),
                "",
            );
            return Some(Answer::Value(n_zero()));
        }
        if m == n {
            st.push(
                "Only the highest powers' coefficients are left",
                format!(
                    "\\frac{{{}}}{{{}}}={}",
                    latex(&mul2(
                        lt.clone(),
                        pow(var(v), Sym::Num(super::sym::Q::new(m as i128, 1)?))
                    )),
                    latex(&mul2(lb.clone(), power.clone())),
                    latex(&lead)
                ),
            );
            return Some(Answer::Value(lead));
        }
        // m > n: grows without bound, with the sign of lead·sign^(m-n).
        let s = lead.value().signum() * if (m - n) % 2 == 1 { sign as f64 } else { 1.0 };
        st.push(
            "The top has the higher power, so it grows without bound",
            "",
        );
        return Some(Answer::Infinite(if s > 0.0 { 1 } else { -1 }));
    }
    // ∞/∞ beyond polynomials: L'Hôpital, a few times.
    let mut f = body.clone();
    for _ in 0..4 {
        let (t, b) = num_den(&f);
        let bv = b.at(v, far);
        // ln x grows without bound too, only slowly: still growing
        // further out.
        let grows = |g: &Sym, at: f64| {
            let (g1, g2, g3) = (g.at(v, at / 1e4), g.at(v, at), g.at(v, at * 1e4));
            g2.abs() > 1e6
                || (g1.is_finite()
                    && g3.is_finite()
                    && g2.abs() > g1.abs() + 1.0
                    && g3.abs() > g2.abs() + 1.0)
        };
        let settled = {
            let (g1, g2) = (t.at(v, far), t.at(v, far * 1e2));
            g1.is_finite() && (g2 - g1).abs() < 1e-3 * (1.0 + g1.abs())
        };
        if b.has(v) && t.has(v) && settled && bv.abs() > 1e6 {
            st.push(
                "The top settles on a fixed value while the bottom grows without bound",
                "",
            );
            return Some(Answer::Value(n_zero()));
        }
        if b.has(v) && grows(&t, far) && grows(&b, far) {
            let (dt, db) = (nice(&derivative(&t, v)), nice(&derivative(&b, v)));
            st.push(
                "Both the top and the bottom grow without bound ($\\frac{\\infty}{\\infty}$), so use L'Hôpital's rule",
                format!(
                    "\\lim \\frac{{{}}}{{{}}}=\\lim \\frac{{{}}}{{{}}}",
                    latex(&t),
                    latex(&b),
                    latex(&dt),
                    latex(&db)
                ),
            );
            f = div(dt, db);
            continue;
        }
        // A constant over something growing goes to 0.
        if !t.has(v) && bv.abs() > 1e6 {
            st.push(
                "The bottom grows without bound while the top stays fixed",
                "",
            );
            return Some(Answer::Value(n_zero()));
        }
        return None;
    }
    None
}

fn n_zero() -> Sym {
    n(0)
}

/// What an antiderivative does at one end of an improper integral.
pub(crate) enum End {
    /// An exact value, from the working.
    Exact(Sym),
    /// Only a numeric value.
    Number(f64),
    /// ±∞.
    Infinite(i8),
    /// No limit at all: it keeps oscillating.
    None,
}

/// The limit of `f` as `v` goes to `at` (or to ±∞ by `sign` when `at` is
/// None) from `side`: exactly when the working finds it and the engine's
/// numeric limit agrees, else the engine's number.
pub(crate) fn end_value(f: &Sym, v: &str, at: Option<&Sym>, sign: i8, side: i8) -> End {
    if at.is_none() {
        if let Some(value) = erf_terms_at_infinity(f, v, sign) {
            return End::Exact(value);
        }
    }
    let point = match at {
        Some(a) => format!("{}^{{{}}}", latex(a), if side > 0 { "+" } else { "-" }),
        None if sign > 0 => "\\infty".into(),
        None => "-\\infty".into(),
    };
    let source = format!(
        "\\lim_{{{}\\to {point}}}\\left({}\\right)",
        name(v),
        latex(f)
    );
    let rows = [crate::RowInput {
        id: 0,
        latex: source,
        ..Default::default()
    }];
    // Si(u) → ±π/2 and Ci(u) → 0 as u → ±∞: known limits that numbers
    // reach too slowly to check.
    if at.is_none() {
        let mut used = false;
        let swapped = super::tidy::map(f, &|t| match t {
            Sym::Fn(g @ (Func::Si | Func::Ci), u) => {
                let c = poly::coeffs(u, v)?;
                if c.len() != 2 || !c[1].is_constant() || c[1].value() == 0.0 {
                    return None;
                }
                let dir = c[1].value().signum() * f64::from(sign);
                match g {
                    Func::Si => Some(mul2(n(if dir > 0.0 { 1 } else { -1 }), div(pi(), n(2)))),
                    _ if dir > 0.0 => Some(n(0)),
                    _ => None,
                }
            }
            _ => None,
        });
        if swapped != *f {
            used = true;
        }
        if used && !swapped.has(v) {
            let value = nice(&swapped);
            let far = f.eval(&|n: &str| (n == v).then_some(f64::from(sign) * 1e4));
            if !far.is_finite() || (far - value.value()).abs() < 1e-2 * (1.0 + value.value().abs())
            {
                return End::Exact(value);
            }
        }
    }
    let numeric = std::panic::catch_unwind(|| crate::analyze(&rows))
        .ok()
        .and_then(|out| match out.last().and_then(|r| r.value.clone()) {
            Some(crate::Value::Number(n)) => Some(n),
            _ => None,
        })
        .unwrap_or(f64::NAN);
    let mut quiet = Steps::quiet();
    let exact = match at {
        Some(a) => at_point(f, v, a, side, &mut quiet),
        None => at_infinity(f, v, sign, &mut quiet),
    };
    // The engine's own number can overflow (e⁴ˣ at a huge x gives ∞/∞);
    // then check the working's value against f at large x, closing in.
    let numeric = if numeric.is_nan() && at.is_none() {
        match &exact {
            Some(Answer::Value(s)) => {
                let target = s.value();
                let gaps: Vec<f64> = [10.0, 20.0, 40.0, 80.0]
                    .iter()
                    .map(|x| {
                        (f.eval(&|n: &str| (n == v).then_some(f64::from(sign) * x)) - target).abs()
                    })
                    .collect();
                let closing = gaps.windows(2).all(|w| w[1] <= w[0] + 1e-12);
                if gaps.iter().all(|g| g.is_finite())
                    && closing
                    && gaps[3] < 1e-6 * (1.0 + target.abs())
                {
                    target
                } else {
                    numeric
                }
            }
            // No working: settle it from f itself before ever saying it
            // has no limit.
            _ => {
                let at_x = |x: f64| f.eval(&|n: &str| (n == v).then_some(f64::from(sign) * x));
                let (a, b, c) = (at_x(100.0), at_x(200.0), at_x(400.0));
                let tol = 1e-9 * (1.0 + c.abs());
                if [a, b, c].iter().all(|t| t.is_finite())
                    && (c - b).abs() < tol
                    && (b - a).abs() < 1e3 * tol
                {
                    c
                } else {
                    numeric
                }
            }
        }
    } else {
        numeric
    };
    match exact {
        Some(Answer::Value(s))
            if numeric.is_finite()
                && (s.value() - numeric).abs() <= 1e-6 * (1.0 + numeric.abs()) =>
        {
            End::Exact(s)
        }
        Some(Answer::Infinite(s)) if numeric.is_infinite() && (numeric > 0.0) == (s > 0) => {
            End::Infinite(s)
        }
        _ if numeric.is_infinite() => End::Infinite(if numeric > 0.0 { 1 } else { -1 }),
        // A simple number within rounding, as √x gives 10⁻²⁰ for 0.
        _ if numeric.abs() < 1e-12 => End::Exact(n(0)),
        _ if numeric.is_finite() => match super::recognize(numeric) {
            Some(r) => End::Exact(r),
            None => End::Number(numeric),
        },
        _ => End::None,
    }
}

/// As [`end_value`], with the working that reaches the answer written into
/// `st` when there is some (and it agrees with the answer).
pub(crate) fn worked_end(
    f: &Sym,
    v: &str,
    at: Option<&Sym>,
    sign: i8,
    side: i8,
    st: &mut Steps,
) -> End {
    let end = end_value(f, v, at, sign, side);
    if !st.on() || !matches!(end, End::Exact(_) | End::Infinite(_)) {
        return end;
    }
    let mark = st.mark();
    let got = match at {
        Some(a) => at_point(f, v, a, side, st),
        None => at_infinity(f, v, sign, st),
    };
    let same = match (&got, &end) {
        (Some(Answer::Value(s)), End::Exact(e)) => {
            (s.value() - e.value()).abs() <= 1e-9 * (1.0 + e.value().abs())
        }
        (Some(Answer::Infinite(a)), End::Infinite(b)) => a == b,
        _ => false,
    };
    if !same {
        st.undo(mark);
    }
    end
}

/// Limits the 0/0 working can't reach: a sum taken term by term, and
/// b^e with e in x as e^{lim e ln b}, where xᵖ lnᵏx → 0 as x → 0⁺.
fn by_parts(body: &Sym, v: &str, a: &Sym, side: i8, st: &mut Steps) -> Option<Answer> {
    // Only where putting the point in doesn't already work.
    let continuous = |t: &Sym| {
        value_at(t, v, a).is_some_and(|val| {
            [-1e-7, 1e-7].iter().all(|h| {
                (t.at(v, a.value() + h) - val.value()).abs() < 1e-4 * (1.0 + val.value().abs())
            })
        })
    };
    if continuous(body) {
        return None;
    }
    match body {
        Sym::Add(ts) if ts.iter().any(|t| !continuous(t)) => {
            let mark = st.mark();
            st.push("Take the limit term by term", "");
            let mut out = Vec::new();
            for t in ts {
                match at_point(t, v, a, side, st) {
                    Some(Answer::Value(s)) => out.push(s),
                    _ => {
                        st.undo(mark);
                        return None;
                    }
                }
            }
            let total = nice(&add(out));
            st.push("Add them", latex(&total));
            Some(Answer::Value(total))
        }
        Sym::Pow(b, e) if e.has(v) && b.has(v) => {
            let g = nice(&expand(&mul2((**e).clone(), func(Func::Ln, (**b).clone()))));
            let mark = st.mark();
            st.push(
                format!(
                    "Write ${}$ as $e^{{{}}}$ and take the limit of the power",
                    latex(body),
                    latex(&g)
                ),
                "",
            );
            match power_beats_log(&g, v, a, side, st).or_else(|| {
                match at_point(&g, v, a, side, st) {
                    Some(Answer::Value(s)) => Some(s),
                    _ => None,
                }
            }) {
                Some(l) => {
                    let r = nice(&exp(l));
                    st.push("So the limit is", latex(&r));
                    Some(Answer::Value(r))
                }
                None => {
                    st.undo(mark);
                    None
                }
            }
        }
        _ => None,
    }
}

/// c·xᵖ·lnᵏx with p > 0 tends to 0 as x → 0⁺: a power of x beats any
/// power of its logarithm.
fn power_beats_log(g: &Sym, v: &str, a: &Sym, side: i8, st: &mut Steps) -> Option<Sym> {
    if !a.is_zero() || side < 0 {
        return None;
    }
    let mut p = 0.0;
    let mut logs = false;
    for f in g.factors() {
        match &f {
            _ if !f.has(v) => {}
            Sym::Var(w) if w == v => p += 1.0,
            Sym::Pow(b, e) if matches!(&**b, Sym::Var(w) if w == v) && e.is_constant() => {
                p += e.value()
            }
            Sym::Fn(Func::Ln, u) if matches!(&**u, Sym::Var(w) if w == v) => logs = true,
            Sym::Pow(b, e)
                if matches!(&**b, Sym::Fn(Func::Ln, u) if matches!(&**u, Sym::Var(w) if w == v))
                    && e.is_constant() =>
            {
                logs = true
            }
            _ => return None,
        }
    }
    if !(logs && p > 0.0) {
        return None;
    }
    st.push(
        format!(
            "As ${0}\\to 0^{{+}}$, ${1}\\to 0$: a positive power of ${0}$ shrinks faster than any power of $\\ln {0}$ grows",
            name(v),
            latex(g)
        ),
        "",
    );
    Some(n(0))
}

/// The terms c·vᵏ of a polynomial with any (whole, non-negative) powers,
/// however high: y²⁰²⁸ − y² is two terms.
fn sparse_terms(s: &Sym, v: &str) -> Option<Vec<(Sym, i128)>> {
    let mut out = Vec::new();
    for t in expand(s).terms() {
        let mut k = 0i128;
        let mut rest = Vec::new();
        for f in t.factors() {
            match &f {
                Sym::Var(name) if name == v => k += 1,
                Sym::Pow(b, e) if matches!(&**b, Sym::Var(name) if name == v) => {
                    let q = e.as_q()?;
                    if !q.is_int() || q.n < 0 || q.n > 1_000_000 {
                        return None;
                    }
                    k += q.n;
                }
                other if other.has(v) => return None,
                other => rest.push(other.clone()),
            }
        }
        out.push((mul(rest), k));
    }
    Some(out)
}

/// The j-th derivative of Σ c·vᵏ at v = a, exactly.
fn derivative_value(terms: &[(Sym, i128)], j: i128, a: &Sym) -> Sym {
    let mut parts = Vec::new();
    for (c, k) in terms {
        if *k < j {
            continue;
        }
        let mut falling = Sym::Num(Q::int(1));
        for i in 0..j {
            falling = mul2(falling, n(k - i));
        }
        parts.push(mul(vec![c.clone(), falling, pow(a.clone(), n(k - j))]));
    }
    nice(&add(parts))
}

/// 0/0 for polynomials of high degree (where factoring is too big): L'Hôpital
/// as many times as it takes, each derivative worked out at the point
/// straight from the powers.
fn repeated_lhopital(top: &Sym, bottom: &Sym, v: &str, a: &Sym, st: &mut Steps) -> Option<Sym> {
    let a = a.clone();
    a.as_q()?;
    let (pt, pb) = (sparse_terms(top, v)?, sparse_terms(bottom, v)?);
    let degree = |p: &[(Sym, i128)]| p.iter().map(|t| t.1).max().unwrap_or(0);
    if degree(&pt).max(degree(&pb)) <= 12 {
        return None;
    }
    for m in 1..=6i128 {
        let tm = derivative_value(&pt, m, &a);
        let bm = derivative_value(&pb, m, &a);
        if bm.is_zero() {
            if !tm.is_zero() {
                return None;
            }
            continue;
        }
        let x = name(v);
        let value = nice(&div(tm.clone(), bm.clone()));
        let times = match m {
            1 => "once".to_owned(),
            2 => "twice".to_owned(),
            m => format!("{m} times"),
        };
        st.push(
            format!(
                "Putting ${x}={}${}, so use L'Hôpital's rule {times}: differentiate the top and the bottom {times}, term by term with $\\frac{{d^{{m}}}}{{d{x}^{{m}}}}{x}^{{k}}=k(k-1)\\cdots(k-m+1){x}^{{k-m}}$, then put the point in",
                latex(&a),
                match m {
                    1 => " in gives $\\frac{0}{0}$".to_owned(),
                    2 => " in gives $\\frac{0}{0}$, and so do the first derivatives of the top and bottom".to_owned(),
                    m => format!(" in gives $\\frac{{0}}{{0}}$, and so do the first {} derivatives of the top and bottom", m - 1),
                }
            ),
            format!("\\frac{{{}}}{{{}}}={}", latex(&tm), latex(&bm), latex(&value)),
        );
        return Some(value);
    }
    None
}

/// At ±∞, a sum over one denominator holding erf(ax) (as the antiderivative
/// of x²e^{−x²} does): taken term by term, erf(ax) → ±1, and each other
/// term must die away (a power of x times e^{−x²}). The limit, or None.
fn erf_terms_at_infinity(f: &Sym, v: &str, sign: i8) -> Option<Sym> {
    let mut has_erf = false;
    let mut has_atan = false;
    let mut has_ln = false;
    super::trigint::walk(f, &mut |t| match t {
        Sym::Fn(Func::Ln, a) if **a == var(v) && sign > 0 => has_ln = true,
        Sym::Fn(Func::Erf | Func::Erfc, a) if a.has(v) => has_erf = true,
        Sym::Fn(Func::Atan, a) if a.has(v) => has_atan = true,
        _ => {}
    });
    if !has_erf && !has_atan && !has_ln {
        return None;
    }
    let log = var("\u{5}L");
    let (top, bottom) = num_den(f);
    let mut total = Vec::new();
    for t in expand(&top).terms() {
        let term = nice(&div(t, bottom.clone()));
        let swapped = super::tidy::map(&term, &|u| match u {
            Sym::Fn(g @ (Func::Erf | Func::Erfc | Func::Atan), a) => {
                let c = poly::coeffs(a, v)?;
                if c.len() != 2 || !c[1].is_constant() || c[1].value() == 0.0 {
                    return None;
                }
                let dir = c[1].value().signum() * f64::from(sign);
                Some(match (g, dir > 0.0) {
                    (Func::Atan, true) => div(var("pi"), n(2)),
                    (Func::Atan, false) => div(var("pi"), n(-2)),
                    (Func::Erf, true) => n(1),
                    (Func::Erf, false) => n(-1),
                    (_, true) => n(0),
                    (_, false) => n(2),
                })
            }
            _ => None,
        });
        let swapped = nice(&swapped);
        if swapped.has(v) {
            // A rational part: its limit is read off the top degrees
            // (powers of ln x count as constants: any power beats them).
            let marked = swapped.subs(&func(Func::Ln, var(v)), &log);
            let (p, q) = num_den(&marked);
            if let (Some(pc), Some(qc)) =
                (poly::coeffs(&expand(&p), v), poly::coeffs(&expand(&q), v))
            {
                if pc.iter().chain(qc.iter()).all(|c| !c.has(v)) && !qc.is_empty() {
                    if pc.len() < qc.len() {
                        continue;
                    }
                    if pc.len() == qc.len() && !marked.has("\u{5}L") {
                        total.push(div(pc[pc.len() - 1].clone(), qc[qc.len() - 1].clone()));
                        continue;
                    }
                    return None;
                }
            }
            // Otherwise it must die away: tiny and shrinking far out.
            let at = |x: f64| swapped.eval(&|nm: &str| (nm == v).then_some(f64::from(sign) * x));
            let (a, b) = (at(20.0), at(40.0));
            if !(a.is_finite() && b.is_finite() && b.abs() < 1e-30 && b.abs() <= a.abs()) {
                return None;
            }
        } else {
            total.push(swapped);
        }
    }
    let value = nice(&add(total));
    let far_at = if has_atan || has_ln { 1e7 } else { 6.0 };
    let far = f.eval(&|nm: &str| (nm == v).then_some(f64::from(sign) * far_at));
    let tol = if has_atan || has_ln { 1e-5 } else { 1e-6 };
    (far.is_finite() && (far - value.value()).abs() < tol * (1.0 + value.value().abs()))
        .then_some(value)
}
