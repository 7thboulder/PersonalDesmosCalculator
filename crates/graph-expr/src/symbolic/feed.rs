//! Differential equations on one row used by another: y(2), y'(2) or
//! lim y(x) on a second row mean the solution through the first row's
//! starting point. This covers what `solution_definition` can't do on its
//! own: equations written in other letters (x'' = −9x in t, or
//! 2f'(x) + f(x) = x²), a general solution from Giac whose constants still
//! have to be fitted to the starting point, and equations with no exact
//! solution, whose values come from integrating them numerically.

use super::latex::latex;
use super::ode::{self, Conditions, Sol};
use super::sym::*;
use super::{identify, nice, read, recognize, with_approx, Form, Initial, Step, Steps};
use crate::ast::{Expr, Statement};
use convert::Defs;

use super::convert;

/// The unknown of a differential equation written in a letter other than
/// y, and the variable it depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Letters {
    /// The unknown as typed: `x`, `f`, `s`, …
    pub unknown: String,
    /// The variable: `t`, `x`, …
    pub var: String,
    /// Written as calls, f'(x) and f(x), rather than bare letters.
    pub calls: bool,
}

/// Single Latin letters that can be an unknown function.
fn plain_letter(n: &str) -> bool {
    n.len() == 1 && n.chars().all(|c| c.is_ascii_alphabetic()) && n != "e" && n != "i"
}

/// For a differential equation in an unknown other than y, as x'' = −9x
/// (x of t) or 2f'(x) + f(x) = x² with f defined nowhere else, the
/// unknown and its variable. None for ordinary y-and-x equations and for
/// anything that isn't a differential equation.
pub fn letters_of(latex: &str, others: &[String]) -> Option<Letters> {
    let statement = crate::parse(latex).ok()?;
    let Statement::Relation(l, crate::ast::Relation::Eq, r) = &statement else {
        return None;
    };
    let mut primed: Vec<String> = Vec::new();
    let mut calls: Vec<(String, Vec<Expr>)> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for side in [l, r] {
        side.walk(&mut |e| match e {
            Expr::Prime(f, _, args) => calls.push((f.clone(), args.clone())),
            Expr::Apply(f, args) => calls.push((f.clone(), args.clone())),
            _ => {}
        });
        side.visit_names(&mut |n, applied| {
            if !applied {
                if let Some(base) = n.strip_suffix('\'') {
                    primed.push(base.trim_end_matches('\'').to_owned());
                }
                names.push(n.to_owned());
            }
        });
    }
    // f'(x) with f defined nowhere: f is the unknown, in x.
    let defs = Defs::from_rows(others);
    let mut prime_calls = calls.iter().filter(|(f, args)| {
        plain_letter(f)
            && f != "y"
            && defs.function(f).is_none()
            && args.len() == 1
            && matches!(&args[0], Expr::Var(v) if plain_letter(v))
    });
    let has_prime_call = {
        let mut found = None;
        for side in [l, r] {
            side.walk(&mut |e| {
                if let Expr::Prime(f, _, args) = e {
                    if found.is_none() && plain_letter(f) && f != "y" && args.len() == 1 {
                        if let Expr::Var(v) = &args[0] {
                            found = Some((f.clone(), v.clone()));
                        }
                    }
                }
            });
        }
        found
    };
    if let Some((f, v)) = has_prime_call {
        if defs.function(&f).is_none()
            && prime_calls.all(|(g, args)| g != &f || matches!(&args[0], Expr::Var(w) if *w == v))
            && !names.iter().any(|n| n == "y" || n.starts_with("y'"))
        {
            return Some(Letters {
                unknown: f,
                var: v,
                calls: true,
            });
        }
        return None;
    }
    // x'' = −9x: a primed letter other than y, with no y anywhere (x' and
    // y' together are a system).
    primed.sort();
    primed.dedup();
    let [p] = primed.as_slice() else {
        return None;
    };
    let uses = |v: &str| names.iter().any(|n| n == v);
    // y' = 0.2e^{−0.2t} − 0.05y: no x anywhere, so t is the variable (t
    // must not be read as a constant), unless a row gives t a value.
    if p == "y" {
        let set = |v: &str| defs.is_var(v);
        return (uses("t") && !uses("x") && !set("t")).then(|| Letters {
            unknown: "y".into(),
            var: "t".into(),
            calls: false,
        });
    }
    if !plain_letter(p) || names.iter().any(|n| n == "y" || n.starts_with("y'")) {
        return None;
    }
    // (t')² = 2x⁹t' − x⁴: t is the unknown, so x is the variable.
    let var = if p == "t" {
        "x"
    } else if uses("t") || p == "x" || !uses("x") {
        "t"
    } else {
        "x"
    };
    Some(Letters {
        unknown: p.clone(),
        var: var.to_owned(),
        calls: false,
    })
}

/// Each letter in `latex` (outside command names and \text{…}) mapped by
/// `map`, in one pass so x → y and t → x don't run into each other.
pub(crate) fn map_letters(latex: &str, map: &dyn Fn(char) -> Option<String>) -> String {
    let chars: Vec<char> = latex.chars().collect();
    let mut out = String::with_capacity(latex.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            if i == start + 1 && i < chars.len() {
                i += 1;
            }
            let word: String = chars[start + 1..i].iter().collect();
            out.extend(&chars[start..i]);
            if matches!(word.as_str(), "text" | "operatorname" | "mathrm" | "textrm")
                && chars.get(i) == Some(&'{')
            {
                let mut depth = 0;
                while i < chars.len() {
                    out.push(chars[i]);
                    match chars[i] {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            continue;
        }
        match map(c) {
            Some(s) => out.push_str(&s),
            None => out.push(c),
        }
        i += 1;
    }
    out
}

/// Removes `(v)` or `\left(v\right)` straight after each f, f', f'', …,
/// leaving f, f', f''.
fn drop_own_argument(latex: &str, f: char, v: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = latex.chars().collect();
    let mut i = 0;
    let forms = [format!("\\left({v}\\right)"), format!("({v})")];
    while i < chars.len() {
        let c = chars[i];
        out.push(c);
        i += 1;
        let after_command = out.len() >= 2 && {
            // Inside a command name such as \frac, the f isn't a letter.
            let before: String = chars[..i - 1]
                .iter()
                .rev()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            let k = i - 1 - before.len();
            k > 0 && chars[k - 1] == '\\'
        };
        if c != f || after_command {
            continue;
        }
        while i < chars.len() && chars[i] == '\'' {
            out.push('\'');
            i += 1;
        }
        let rest: String = chars[i..].iter().collect();
        for form in &forms {
            if rest.starts_with(form.as_str()) {
                i += form.chars().count();
                break;
            }
        }
    }
    out
}

/// The equation rewritten in y and x, as Solve reads differential
/// equations.
pub fn standard_form(latex: &str, l: &Letters) -> String {
    let u = l.unknown.chars().next().unwrap_or('y');
    let v = l.var.chars().next().unwrap_or('x');
    let base = if l.calls {
        drop_own_argument(latex, u, &l.var)
    } else {
        latex.to_owned()
    };
    map_letters(&base, &|c| {
        if c == u {
            Some("y".into())
        } else if c == v && v != 'x' {
            Some("x".into())
        } else if c == 'y' {
            Some("Y".into())
        } else if c == 'x' && v != 'x' {
            // An x that isn't the variable keeps out of the way.
            Some("X".into())
        } else {
            None
        }
    })
}

/// Another row's uses of the unknown, f(2) or x'(π/12), written as y(2)
/// and y'(π/12).
pub fn calls_in_standard_form(latex: &str, l: &Letters) -> String {
    let u = l.unknown.as_str();
    let chars: Vec<char> = latex.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        if c.to_string() == u {
            let mut j = i + 1;
            while j < chars.len() && chars[j] == '\'' {
                j += 1;
            }
            let rest: String = chars[j..].iter().collect();
            if rest.starts_with('(') || rest.starts_with("\\left(") {
                out.push('y');
                out.extend(&chars[i + 1..j]);
                i = j;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Solve's working on the standard form, written back in the letters that
/// were typed.
pub fn back_to_typed(report: &mut super::Report, l: &Letters) {
    let u = l.unknown.clone();
    let v = l.var.clone();
    let shown_unknown = u.clone();
    let math = |s: &str| {
        map_letters(s, &|c| match c {
            'y' => Some(shown_unknown.clone()),
            'x' if v != "x" => Some(v.clone()),
            'Y' => Some("y".into()),
            'X' => Some("x".into()),
            _ => None,
        })
    };
    let note = |s: &str| {
        s.split('$')
            .enumerate()
            .map(|(i, part)| {
                if i % 2 == 1 {
                    math(part)
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("$")
    };
    for step in &mut report.steps {
        step.latex = math(&step.latex);
        step.note = note(&step.note);
    }
    if let Some(r) = &mut report.result {
        *r = math(r);
        if l.calls {
            let head = format!("{u}=");
            if let Some(rest) = r.strip_prefix(&head) {
                *r = format!("{u}\\left({v}\\right)={rest}");
            }
        }
    }
    if let Some(a) = &mut report.answer {
        *a = math(a);
        if l.calls {
            let head = format!("{u}=");
            if let Some(rest) = a.strip_prefix(&head) {
                *a = format!("{u}\\left({v}\\right)={rest}");
            }
        }
    }
    if let Some(e) = &mut report.error {
        *e = note(e);
    }
}

/// Whether `latex` is an ordinary differential equation in y and x.
pub fn is_ode(latex: &str) -> bool {
    crate::parse(latex)
        .ok()
        .and_then(|s| crate::analyze::ode_order(&s))
        .is_some()
}

/// Whether `latex` calls y, as y(2), y'(1) or y\left(x\right).
pub fn calls_unknown(latex: &str) -> bool {
    let compact: String = latex.chars().filter(|c| !c.is_whitespace()).collect();
    let mut rest = compact.as_str();
    while let Some(k) = rest.find('y') {
        let before = rest[..k].chars().last();
        let mut after = &rest[k + 1..];
        after = after.trim_start_matches('\'');
        if !before.is_some_and(|c| c.is_ascii_alphabetic() || c == '\\')
            && (after.starts_with('(') || after.starts_with("\\left("))
        {
            return true;
        }
        rest = &rest[k + 1..];
    }
    false
}

/// The differential equation on a row (in y and x), its order and the
/// starting values from the row's point and boxes.
fn equation_and_start(
    source: &str,
    others: &[String],
    initial: &Initial,
) -> Option<(Sym, usize, Option<Conditions>)> {
    let defs = Defs::from_rows(others);
    let Ok(Form::Ode { order, eq }) = read(source, &defs) else {
        return None;
    };
    let cond = super::conditions_of(initial, &defs, order);
    Some((eq, order, cond))
}

/// A general solution `y = …` with constants c₀, c₁, … (as Giac writes
/// them) fitted to the row's starting point, with the working. None when
/// there are no constants, no starting point, or they can't be found.
pub fn fit_constants(
    answer: &str,
    source: &str,
    others: &[String],
    initial: &Initial,
) -> Option<(String, Vec<Step>)> {
    super::with_budget(|| {
        let (eq, order, cond) = equation_and_start(source, others, initial)?;
        let cond = cond?;
        let body = answer.trim().strip_prefix("y=")?;
        let defs = Defs::from_rows(others);
        let Ok(Statement::Expr(e)) = crate::parse(body) else {
            return None;
        };
        let f = convert::to_sym(&e, &defs).ok()?;
        let mut consts: Vec<String> = f
            .names()
            .into_iter()
            .filter(|n| n.starts_with("c_") || n.starts_with("C_") || n == "C")
            .collect();
        consts.sort();
        if consts.is_empty() {
            return None;
        }
        let mut st = Steps::new();
        let sol = ode::apply_conditions(
            &Sol::Explicit(vec![f]),
            &consts,
            &cond,
            Some((&eq, order)),
            "y",
            "x",
            &mut st,
        )?;
        let sol = ode::simplest_sol(sol, &eq, "y", "x", order, &mut st);
        let Sol::Explicit(fs) = &sol else { return None };
        let g = fs.first()?;
        if !ode::verify_near(&eq, "y", "x", order, g, &cond.x0) {
            return None;
        }
        Some((format!("y={}", latex(g)), st.into_steps()))
    })
}

/// The highest derivative on its own, y⁽ⁿ⁾ = F(x, y, …, y⁽ⁿ⁻¹⁾), when the
/// equation is linear in it.
fn explicit_top(eq: &Sym, order: usize) -> Option<Sym> {
    let top = ode::dname("y", order);
    let a = super::diff::derivative(eq, &top);
    if a.has(&top) {
        return None;
    }
    let rest = eq.subs_var(&top, &n(0));
    Some(neg(div(rest, a)))
}

/// Integrates y⁽ⁿ⁾ = F from the starting point to `to` (classical
/// Runge–Kutta, halving the step until two runs agree), giving y, y', …
fn integrate_to(f: &Sym, order: usize, x0: f64, start: &[f64], to: f64) -> Option<Vec<f64>> {
    let names: Vec<String> = (0..order).map(|k| ode::dname("y", k)).collect();
    let rhs = |x: f64, s: &[f64]| -> Vec<f64> {
        let top = f.eval(&|nm: &str| {
            if nm == "x" {
                Some(x)
            } else {
                names.iter().position(|m| m == nm).map(|k| s[k])
            }
        });
        let mut d: Vec<f64> = s[1..].to_vec();
        d.push(top);
        d
    };
    let run = |steps: usize| -> Option<Vec<f64>> {
        let h = (to - x0) / steps as f64;
        let mut s = start.to_vec();
        let mut x = x0;
        for _ in 0..steps {
            let k1 = rhs(x, &s);
            let p = |k: &[f64], c: f64| {
                s.iter()
                    .zip(k)
                    .map(|(a, b)| a + c * h * b)
                    .collect::<Vec<_>>()
            };
            let k2 = rhs(x + h / 2.0, &p(&k1, 0.5));
            let k3 = rhs(x + h / 2.0, &p(&k2, 0.5));
            let k4 = rhs(x + h, &p(&k3, 1.0));
            for i in 0..s.len() {
                s[i] += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
            }
            x += h;
            if s.iter().any(|v| !v.is_finite()) {
                return None;
            }
        }
        Some(s)
    };
    if (to - x0).abs() < 1e-15 {
        return Some(start.to_vec());
    }
    let mut steps = 64;
    let mut last = run(steps)?;
    while steps < 1 << 17 {
        if super::out_of_time() {
            return None;
        }
        steps *= 2;
        let next = run(steps)?;
        let close = next
            .iter()
            .zip(&last)
            .all(|(a, b)| (a - b).abs() <= 1e-11 * a.abs().max(1.0));
        last = next;
        if close {
            return Some(last);
        }
    }
    None
}

/// The calls y(a), y'(a), … in another row, each worked out by integrating
/// the equation numerically from its starting point: the row with the
/// calls replaced by their values, and the working. An error when the row
/// calls the unknown but the values can't be found (never y·a).
/// The bool says whether every value was recognized as an exact number;
/// A row with its values put in, the steps, and whether every value is exact.
pub type Worked = (String, Vec<Step>, bool);

/// when not, the row's answer is only approximate.
pub fn numeric_calls(
    wanted: &str,
    source: &str,
    others: &[String],
    initial: &Initial,
) -> Option<Result<Worked, String>> {
    let statement = crate::parse(wanted).ok()?;
    let mut found: Vec<(usize, Expr)> = Vec::new();
    let collect = |e: &Expr, found: &mut Vec<(usize, Expr)>| {
        e.walk(&mut |e| match e {
            Expr::Apply(f, args) if f == "y" && args.len() == 1 => found.push((0, args[0].clone())),
            Expr::Prime(f, k, args) if f == "y" && args.len() == 1 => {
                found.push((*k as usize, args[0].clone()))
            }
            _ => {}
        })
    };
    match &statement {
        Statement::Expr(e) => collect(e, &mut found),
        Statement::Relation(a, _, b) => {
            collect(a, &mut found);
            collect(b, &mut found);
        }
        _ => return None,
    }
    if found.is_empty() {
        return None;
    }
    let no = |why: &str| Some(Err(why.to_owned()));
    let (eq, order, cond) = equation_and_start(source, others, initial)?;
    let Some(cond) = cond else {
        return no("The differential equation has no starting point, so its solution keeps an unknown constant and this value can't be pinned down: give its row a point, like (0, 1)");
    };
    let Some(f) = explicit_top(&eq, order) else {
        return no("Solve found no exact solution for the differential equation, and can't write its highest derivative on its own to work the values out numerically");
    };
    let defs = Defs::from_rows(others);
    let x0 = cond.x0.value();
    let start: Vec<f64> = cond.values.iter().take(order).map(Sym::value).collect();
    if !x0.is_finite() || start.len() < order || start.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut out = wanted.to_owned();
    let mut st = Steps::new();
    let mut all_exact = true;
    let result = super::with_budget(|| {
        for (k, at) in &found {
            let a = convert::to_sym(at, &defs).ok()?.value();
            if !a.is_finite() || *k > order {
                return None;
            }
            let s = integrate_to(&f, order, x0, &start, a)?;
            let v = if *k < order {
                s[*k]
            } else {
                f.eval(&|nm: &str| {
                    if nm == "x" {
                        Some(a)
                    } else {
                        (0..order).find(|j| ode::dname("y", *j) == nm).map(|j| s[j])
                    }
                })
            };
            if !v.is_finite() {
                return None;
            }
            let call = format!(
                "{}\\left({}\\right)",
                ode::dname("y", *k),
                latex(&convert::to_sym(at, &defs).ok()?)
            );
            let exact = recognize(v).or_else(|| identify(v));
            all_exact &= exact.is_some();
            let shown = match &exact {
                Some(e) => with_approx(e),
                None => format!("\\approx {}", crate::format::value_latex(v)),
            };
            st.push(
                format!(
                    "Solve can't solve the differential equation exactly, so integrate it numerically (Runge–Kutta, halving the step until the digits settle) from $x={}$ to $x={}$",
                    latex(&cond.x0),
                    latex(&convert::to_sym(at, &defs).ok()?)
                ),
                format!("{call}{}", if shown.starts_with("\\approx") { shown.clone() } else { format!("={shown}") }),
            );
            if let Some(e) = &exact {
                st.push(
                    format!(
                        "The value matches ${}$ to 10 significant figures (recognized from the number, not derived)",
                        latex(e)
                    ),
                    format!("{call}={}", latex(e)),
                );
            }
            // Put the value in the row, exact when it was recognized.
            let value = match &exact {
                Some(e) => format!("\\left({}\\right)", latex(e)),
                None => format!("\\left({}\\right)", crate::format::value_latex(v)),
            };
            out = replace_call(&out, *k, at, &value)?;
        }
        Some(())
    });
    match result {
        Some(()) => Some(Ok((out, st.into_steps(), all_exact))),
        None => no("Solve found no exact solution for the differential equation, and integrating it numerically from its starting point broke down (it may blow up or have a singular point on the way)"),
    }
}

/// An equation in x and y on another row, as y⁵ + y = x, read as y
/// defined implicitly: the calls y(a), y'(a), y''(a) in `wanted` are
/// worked out by implicit differentiation, with the working.
pub fn implicit_calls(
    wanted: &str,
    relation: &str,
    others: &[String],
) -> Option<Result<(String, Vec<Step>), String>> {
    let Ok(Statement::Relation(l, crate::ast::Relation::Eq, r)) = crate::parse(relation) else {
        return None;
    };
    if is_ode(relation) {
        return None;
    }
    let defs = Defs::from_rows(others);
    let f = sub(
        convert::to_sym(&l, &defs).ok()?,
        convert::to_sym(&r, &defs).ok()?,
    );
    let names = f.names();
    if !names.iter().any(|n| n == "x") || !names.iter().any(|n| n == "y") {
        return None;
    }
    if names
        .iter()
        .any(|n| !matches!(n.as_str(), "x" | "y") && !is_constant_name(n))
    {
        return None;
    }
    let statement = crate::parse(wanted).ok()?;
    let mut found: Vec<(usize, Expr)> = Vec::new();
    let mut collect = |e: &Expr| {
        e.walk(&mut |e| match e {
            Expr::Apply(g, args) if g == "y" && args.len() == 1 => found.push((0, args[0].clone())),
            Expr::Prime(g, k, args) if g == "y" && args.len() == 1 => {
                found.push((*k as usize, args[0].clone()))
            }
            _ => {}
        })
    };
    match &statement {
        Statement::Expr(e) => collect(e),
        Statement::Relation(a, _, b) => {
            collect(a);
            collect(b);
        }
        _ => return None,
    }
    if found.is_empty() {
        return None;
    }
    let top = found.iter().map(|(k, _)| *k).max().unwrap_or(0);
    if top > 3 {
        return Some(Err(
            "Solve differentiates implicitly up to the third derivative".into(),
        ));
    }
    let result = super::with_budget(|| -> Result<(String, Vec<Step>), String> {
        let mut st = Steps::new();
        let fx = nice(&super::diff::derivative(&f, "x"));
        let fy = nice(&super::diff::derivative(&f, "y"));
        // y' as a function of x and y, then each higher derivative by the
        // chain rule: d/dx g(x, y) = gₓ + g_y·y'.
        let mut ds: Vec<Sym> = vec![var("y")];
        if top >= 1 {
            st.push(
                format!(
                    "Differentiate both sides of ${}$ in $x$, treating $y$ as a function of $x$ (chain rule on each $y$)",
                    relation
                ),
                format!("{}+\\left({}\\right)y'=0", latex(&fx), latex(&fy)),
            );
            let d1 = super::tidy::final_form(
                &nice(&neg(div(fx.clone(), fy.clone()))),
                &mut Steps::quiet(),
            );
            st.push("Solve for $y'$", format!("y'={}", latex(&d1)));
            ds.push(d1);
        }
        for k in 2..=top {
            let prev = ds[k - 1].clone();
            let gx = super::diff::derivative(&prev, "x");
            let gy = super::diff::derivative(&prev, "y");
            let next = nice(&add2(gx, mul2(gy, ds[1].clone())));
            let next = super::tidy::final_form(&next, &mut Steps::quiet());
            st.push(
                format!(
                    "Differentiate $y{}$ again in $x$ (chain rule: $\\frac{{d}}{{dx}}g(x,y)=g_x+g_y\\,y'$), then put in $y'$",
                    "'".repeat(k - 1)
                ),
                format!("y{}={}", "'".repeat(k), latex(&next)),
            );
            ds.push(next);
        }
        let mut out = wanted.to_owned();
        let mut points: Vec<(Sym, Sym)> = Vec::new();
        for (k, at) in &found {
            let a = convert::to_sym(at, &defs).map_err(|e| e.to_string())?;
            if !a.is_constant() {
                return Err("Solve works out implicit derivatives at a number, like y''(2)".into());
            }
            let y0 = match points.iter().find(|(p, _)| *p == a) {
                Some((_, y0)) => y0.clone(),
                None => {
                    let at_a = nice(&f.subs_var("x", &a));
                    st.push(
                        format!("At $x={}$, find $y$ from the equation", latex(&a)),
                        format!("{}=0", latex(&at_a)),
                    );
                    let roots = match super::solve::solve(
                        at_a.clone(),
                        n(0),
                        "y",
                        &mut Steps::quiet(),
                        0,
                    ) {
                        super::solve::Outcome::Roots(rs) => rs,
                        _ => Vec::new(),
                    };
                    // A numeric root that is really a simple number.
                    let roots: Vec<Sym> = roots
                        .into_iter()
                        .filter(|r| !r.has("k") && !r.has("n") && !r.has("i"))
                        .map(|r| match (&r, recognize(r.value())) {
                            (Sym::Real(_), Some(e)) if nice(&at_a.subs_var("y", &e)).is_zero() => e,
                            _ => r,
                        })
                        .collect();
                    let [y0] = roots.as_slice() else {
                        return Err(if roots.is_empty() {
                            format!("Solve couldn't find $y$ at $x={}$", latex(&a))
                        } else {
                            format!(
                                "$y$ has more than one value at $x={}$ ({}), so $y({})$ isn't one number",
                                latex(&a),
                                roots.iter().map(|r| format!("$y={}$", latex(r))).collect::<Vec<_>>().join(", "),
                                latex(&a)
                            )
                        });
                    };
                    st.push("So", format!("y={}", latex(y0)));
                    points.push((a.clone(), y0.clone()));
                    y0.clone()
                }
            };
            // y⁽ᵏ⁾ at the point, using the lower derivatives' values.
            let mut env: Vec<(String, Sym)> =
                vec![("x".into(), a.clone()), ("y".into(), y0.clone())];
            let mut value = y0.clone();
            for (j, d) in ds.iter().enumerate().take(*k + 1).skip(1) {
                let mut v = d.clone();
                for (nm, val) in &env {
                    v = v.subs_var(nm, val);
                }
                value = super::tidy::final_form(&nice(&v), &mut Steps::quiet());
                env.push((ode::dname("y", j), value.clone()));
            }
            if *k > 0 {
                st.push(
                    format!("Put in $x={}$, $y={}$", latex(&a), latex(&y0)),
                    format!(
                        "{}\\left({}\\right)={}",
                        ode::dname("y", *k),
                        latex(&a),
                        latex(&value)
                    ),
                );
            }
            if !value.value().is_finite() {
                return Err(format!("$y{}$ is undefined at that point", "'".repeat(*k)));
            }
            out = replace_call(&out, *k, at, &format!("\\left({}\\right)", latex(&value)))
                .ok_or_else(|| "Solve couldn't put the values back into the row".to_owned())?;
        }
        Ok((out, st.into_steps()))
    });
    Some(result)
}

/// `latex` with the call y⁽ᵏ⁾(at) replaced by `value`.
fn replace_call(latex: &str, k: usize, at: &Expr, value: &str) -> Option<String> {
    // Find each y, y', … followed by a bracket, and compare its argument.
    let head = ode::dname("y", k);
    let chars: Vec<char> = latex.chars().collect();
    let mut i = 0;
    let mut out = String::new();
    let mut done = false;
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        let prev_letter = i > 0 && (chars[i - 1].is_ascii_alphabetic() || chars[i - 1] == '\\');
        if !done && !prev_letter && rest.starts_with(&head) && !rest[head.len()..].starts_with('\'')
        {
            let after = &rest[head.len()..];
            let (open, close) = if after.starts_with("\\left(") {
                ("\\left(", "\\right)")
            } else if after.starts_with('(') {
                ("(", ")")
            } else {
                ("", "")
            };
            if !open.is_empty() {
                // The matching close bracket.
                let inner_start = head.len() + open.len();
                let mut depth = 0usize;
                let mut j = inner_start;
                let bytes = rest.as_bytes();
                let mut end = None;
                while j < rest.len() {
                    let r = &rest[j..];
                    if r.starts_with("\\left(") || r.starts_with('(') && open == "(" {
                        depth += 1;
                    } else if r.starts_with(close) {
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                        depth -= 1;
                    }
                    j += if bytes[j] == b'\\' {
                        1
                    } else {
                        r.chars().next().map_or(1, char::len_utf8)
                    };
                }
                if let Some(end) = end {
                    let inner = &rest[inner_start..end];
                    let same = match crate::parse(inner) {
                        Ok(Statement::Expr(e)) => e == *at,
                        _ => false,
                    };
                    if same {
                        out.push_str(value);
                        let skip = rest[..end + close.len()].chars().count();
                        i += skip;
                        done = true;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    done.then_some(out)
}

/// `Σ_{n=K}^{∞} y^{(n)} = g`: the operator D^K/(1 − D) applied to y, so
/// multiplying through by 1 − D leaves D^K y = g − g′, an ordinary
/// differential equation. The new row and its working; an error when
/// y^{(n)} has a letter for n anywhere else (it is never a power).
pub fn operator_series(
    source: &str,
    others: &[String],
) -> Option<Result<(String, Vec<Step>), String>> {
    let compact: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    let compact = compact.replace("\\left(", "(").replace("\\right)", ")");
    // y^{(n)} with a letter n.
    let find_nth = |s: &str| -> Option<(usize, usize, char)> {
        let k = s.find("y^{(")?;
        let rest = &s[k + 4..];
        let mut it = rest.chars();
        let c = it.next()?;
        (c.is_ascii_alphabetic() && rest[1..].starts_with(")}")).then_some((k, k + 4 + 3, c))
    };
    let (start, end, letter) = find_nth(&compact)?;
    let prefix = &compact[..start];
    // The sum in front: \sum_{n=K}^{\infty}
    let head = format!("\\sum_{{{letter}=");
    let Some(sum_at) = prefix.rfind(&head) else {
        return Some(Err(format!(
            "y^{{({letter})}} is the {letter}-th derivative of y; Solve can only use it inside a sum over {letter} out to ∞"
        )));
    };
    let after_head = &prefix[sum_at + head.len()..];
    let (k_text, tail) = after_head.split_once('}')?;
    let Ok(k) = k_text.parse::<usize>() else {
        return Some(Err("The sum must start at a whole number".into()));
    };
    if !(tail == "^{\\infty}" || tail == "^\\infty") || k > 3 {
        return Some(Err(format!(
            "Solve can only use y^{{({letter})}} in a sum from a whole number up to 3 out to ∞"
        )));
    }
    let sum_text = &compact[sum_at..end];
    let mut depth = 0i32;
    let eq = compact.char_indices().find(|&(_, c)| {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            _ => {}
        }
        c == '=' && depth == 0
    })?;
    let (lhs, rhs) = (&compact[..eq.0], &compact[eq.0 + 1..]);
    let other = if lhs == sum_text {
        rhs
    } else if rhs == sum_text {
        lhs
    } else {
        return Some(Err(
            "Solve can only use a sum of derivatives when it is one whole side of the equation"
                .into(),
        ));
    };
    let defs = Defs::from_rows(others);
    let g = match crate::parse(other) {
        Ok(Statement::Expr(e)) => match convert::to_sym(&e, &defs) {
            Ok(g) => nice(&g),
            Err(e) => return Some(Err(e)),
        },
        _ => return Some(Err("The other side must be an expression in x".into())),
    };
    let dg = nice(&super::diff::derivative(&g, "x"));
    let right = nice(&sub(g.clone(), dg.clone()));
    let left = format!("y{}", "'".repeat(k));
    let left = if k == 0 { "y".to_owned() } else { left };
    let row = format!("{left}={}", latex(&right));
    let x = letter;
    let steps = vec![
        Step {
            note: format!(
                "Write $D$ for $\\frac{{d}}{{dx}}$: the sum is $\\sum_{{{x}={k}}}^{{\\infty}}D^{{{x}}}y=\\frac{{D^{{{k}}}}}{{1-D}}y$ (a geometric series in $D$)"
            ),
            latex: format!("\\frac{{D^{{{k}}}}}{{1-D}}y={}", latex(&g)),
        },
        Step {
            note: "Apply $1-D$ to both sides: $(1-D)g=g-g'$".into(),
            latex: format!(
                "D^{{{k}}}y={}-\\left({}\\right)",
                latex(&g),
                latex(&dg)
            ),
        },
        Step {
            note: "So the equation is an ordinary differential equation".into(),
            latex: row.clone(),
        },
    ];
    Some(Ok((row, steps)))
}

/// One condition typed as a row: `y(0)=1`, `y'(\pi)=2` or `3=y(1)` for
/// the unknown `u` (as typed): which derivative, at which x, and the
/// value, as LaTeX. None unless the point and the value are numbers or
/// letters standing for numbers (L, a), not the variable `v` or `u`.
fn condition_of(
    piece: &str,
    u: &str,
    v: &str,
    others: &[String],
) -> Option<(usize, String, String)> {
    let (l, r) = piece.split_once('=')?;
    if r.contains('=') {
        return None;
    }
    let one_side = |side: &str, value: &str| -> Option<(usize, String, String)> {
        let order = match crate::parse(side).ok()? {
            Statement::Expr(Expr::Apply(f, args)) if f == u && args.len() == 1 => 0,
            Statement::Expr(Expr::Prime(f, k, args)) if f == u && args.len() == 1 => k as usize,
            _ => return None,
        };
        // The argument, as typed between the outer brackets.
        let s = side.trim();
        let (open, close) = if s.ends_with("\\right)") {
            (
                s.find("\\left(")? + "\\left(".len(),
                s.len() - "\\right)".len(),
            )
        } else {
            (s.find('(')? + 1, s.len() - 1)
        };
        let at = s.get(open..close)?.trim().to_owned();
        let number = |t: &str| {
            if t.is_empty() {
                return false;
            }
            if super::super::cas::number_of_public(t, others).is_some_and(f64::is_finite) {
                return true;
            }
            let Ok(Statement::Expr(e)) = crate::parse(t) else {
                return false;
            };
            let mut ok = true;
            e.visit_names(&mut |n, applied| {
                let n = n.trim_end_matches('\'');
                if applied || n == u || n == v || ["x", "y", "t"].contains(&n) {
                    ok = false;
                }
            });
            ok
        };
        (number(&at) && number(value)).then(|| (order, at, value.trim().to_owned()))
    };
    one_side(l, r).or_else(|| one_side(r, l))
}

/// Initial or boundary conditions for the differential equation in the
/// unknown `u` typed on rows of their own, as a document has them:
/// `y(0)=1` and `y'(0)=2` (or `y(0)=1, y'(0)=2` on one row). Gives the
/// conditions and the rows they came from; values of y, y', … at one point
/// become that starting point, as a row's point and boxes would be.
pub fn conditions_in_rows(u: &str, v: &str, others: &[String]) -> Option<(Initial, Vec<String>)> {
    let mut found: Vec<(usize, String, String)> = Vec::new();
    let mut rows = Vec::new();
    for row in others {
        let pieces = super::split_top(row);
        let conds: Option<Vec<_>> = pieces
            .iter()
            .map(|p| condition_of(p, u, v, others))
            .collect();
        if let Some(mut conds) = conds {
            rows.push(row.clone());
            found.append(&mut conds);
        }
    }
    if found.is_empty() {
        return None;
    }
    // The same condition typed twice counts once.
    let mut seen: Vec<(usize, String, String)> = Vec::new();
    for c in found {
        if !seen.iter().any(|s| s.0 == c.0 && s.1 == c.1) {
            seen.push(c);
        }
    }
    let mut found = seen;
    found.sort_by_key(|c| c.0);
    let x0 = found[0].1.clone();
    let one_point = found.iter().enumerate().all(|(k, c)| c.0 == k && c.1 == x0);
    // Values of y first, so a single constant is fixed by one. Solve
    // fits only the constants these fix; a starting point is also given
    // for working out values numerically.
    let initial = Initial {
        seeds: one_point.then(|| format!("\\left({x0},{}\\right)", found[0].2)),
        derivs: if one_point {
            found[1..].iter().map(|c| c.2.clone()).collect()
        } else {
            Vec::new()
        },
        at: found,
        ..Default::default()
    };
    Some((initial, rows))
}

/// Conditions on rows of their own for the differential equation `latex`
/// (in whatever letters it is typed), as `conditions_in_rows` finds them.
pub fn conditions_for(latex: &str, others: &[String]) -> Option<(Initial, Vec<String>)> {
    // f(π) = 0 isn't a definition of f with π as its variable.
    let definitions: Vec<String> = others
        .iter()
        .filter(|o| {
            let lhs = o.split('=').next().unwrap_or("");
            !matches!(
                crate::parse(lhs),
                Ok(Statement::Expr(Expr::Apply(_, args) | Expr::Prime(_, _, args)))
                    if args.len() == 1 && !matches!(&args[0], Expr::Var(v) if v == "x" || v == "t")
            )
        })
        .cloned()
        .collect();
    let letters = letters_of(latex, &definitions);
    if letters.is_none() && !is_ode(latex) {
        return None;
    }
    let (unknown, var) = match letters {
        Some(l) => (l.unknown, l.var),
        None => crate::parser::greek_unknown_of(latex)
            .unwrap_or_else(|| ("y".to_owned(), "x".to_owned())),
    };
    conditions_in_rows(&unknown, &var, others)
}

/// `M dx + N dy = 0` (terms ending in dx or dy on either side, in any
/// order) as `\frac{dy}{dx} = -\frac{M}{N}`, which the rest of Solve reads
/// as a differential equation. None when the row isn't of that form.
pub fn differential_form(latex: &str) -> Option<String> {
    let (left, right) = split_eq(latex)?;
    let mut m: Vec<String> = Vec::new();
    let mut nn: Vec<String> = Vec::new();
    for (side, flip) in [(left, false), (right, true)] {
        for (sign, term) in top_terms(side) {
            let t = trim_spacing(&term);
            if t.is_empty() || t == "0" {
                continue;
            }
            let negative = sign ^ flip;
            let (coef, which) = match t.strip_suffix("dx") {
                Some(c) => (c, &mut m),
                None => (t.strip_suffix("dy")?, &mut nn),
            };
            let c = trim_spacing(coef);
            let c = if c.is_empty() { "1" } else { c };
            // Square brackets group here; the engine would read them as a list.
            let c = c
                .replace("\\left[", "\\left(")
                .replace("\\right]", "\\right)")
                .replace('[', "(")
                .replace(']', ")");
            let c = format!("\\left({c}\\right)");
            which.push(if negative {
                format!("-{c}")
            } else {
                format!("+{c}")
            });
        }
    }
    if m.is_empty() || nn.is_empty() {
        return None;
    }
    let join = |v: &[String]| {
        let s = v.concat();
        s.strip_prefix('+').map(str::to_owned).unwrap_or(s)
    };
    Some(format!(
        "\\frac{{dy}}{{dx}}=-\\frac{{{}}}{{{}}}",
        join(&m),
        join(&nn)
    ))
}

/// `s` without spaces, `\ `, `\,` or `\cdot` at its ends.
fn trim_spacing(s: &str) -> &str {
    let mut t = s.trim();
    loop {
        let before = t;
        for mark in ["\\ ", "\\,", "\\cdot", "\\;"] {
            t = t.strip_suffix(mark).unwrap_or(t).trim();
        }
        t = t.trim_end_matches('\\').trim();
        if t == before {
            return t;
        }
    }
}

/// The two sides of the one `=` outside every bracket.
fn split_eq(latex: &str) -> Option<(&str, &str)> {
    let k = super::top_level_eq(latex)?;
    Some((&latex[..k], &latex[k + 1..]))
}

/// The terms of a sum outside every bracket, each with whether a minus
/// sign comes before it.
fn top_terms(s: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut negative = false;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let rest: String = chars[i..].iter().take(7).collect();
        if rest.starts_with("\\left") {
            depth += 1;
        } else if rest.starts_with("\\right") {
            depth -= 1;
        }
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            '+' | '-' if depth == 0 => {
                if !cur.trim().is_empty() {
                    out.push((negative, std::mem::take(&mut cur)));
                } else {
                    cur.clear();
                }
                negative = c == '-';
                i += 1;
                continue;
            }
            _ => {}
        }
        cur.push(c);
        i += 1;
    }
    if !cur.trim().is_empty() {
        out.push((negative, cur));
    }
    out
}

/// `\lim_{x\to a^{+}} y(x) = b` as the condition on a first-order
/// differential equation: its general solution y = G(x, C), with C chosen
/// so that G tends to b at a. The solution as a row `y(x) = …`, the steps,
/// and the condition row it used.
pub fn limit_condition(ode: &str, others: &[String]) -> Option<(String, Vec<super::Step>, String)> {
    if !is_ode(ode) {
        return None;
    }
    let (row, a, side, b) = others.iter().find_map(|o| {
        let (a, side, b) = read_limit_row(o)?;
        Some((o.clone(), a, side, b))
    })?;
    let rest: Vec<String> = others.iter().filter(|o| **o != row).cloned().collect();
    let general = super::run(ode, &rest, Some("ode:general"));
    if general.error.is_some() {
        return None;
    }
    // y² = B is shown as its two branches in the result.
    let answer = match general.answer.clone()? {
        a if a.starts_with("y=") => a,
        a => general
            .result
            .clone()
            .filter(|r| r.starts_with("y="))
            .unwrap_or(a),
    };
    let defs = Defs::from_rows(&rest);
    // Each branch y = G(x, C) of the general solution.
    let branches: Vec<Sym> = answer
        .split("\\quad\\text{or}\\quad")
        .filter_map(|part| {
            let body = part.trim().strip_prefix("y=")?;
            match crate::parse(body).ok()? {
                Statement::Expr(e) => super::convert::to_sym(&e, &defs).ok(),
                _ => None,
            }
        })
        .collect();
    let shown = |s: &Sym| super::latex::latex(s);
    let side_text = match side {
        Some(true) => "^{+}",
        Some(false) => "^{-}",
        None => "",
    };
    let point_text = match &a {
        Ok(a) => format!("{}{side_text}", shown(a)),
        Err(1) => "\\infty".to_owned(),
        Err(_) => "-\\infty".to_owned(),
    };
    // Whether y = f really tends to b there.
    let tends = |f: &Sym| -> bool {
        let probes: Vec<f64> = match &a {
            Ok(a) => {
                let h = if side == Some(false) { -1.0 } else { 1.0 };
                vec![a.value() + h * 1e-6, a.value() + h * 1e-8]
            }
            Err(sign) => vec![f64::from(*sign) * 30.0, f64::from(*sign) * 60.0],
        };
        probes.iter().all(|&p| {
            let got = f.at("x", p);
            got.is_finite() && (got - b.value()).abs() < 1e-3 * (1.0 + b.value().abs())
        })
    };
    for g in &branches {
        let Some(c) = ["C", "C_{1}", "c_{1}", "c_{0}"]
            .into_iter()
            .find(|c| g.has(c))
        else {
            continue;
        };
        let c = c.to_owned();
        let mut st = super::Steps::new();
        st.list.extend(general.steps.clone());
        // The limit with C kept as a letter, then solved for C.
        let mut quiet = super::Steps::quiet();
        let lim = match &a {
            Ok(a) => super::limits::finite_limit(g, "x", a, &mut quiet),
            Err(sign) => super::limits::limit_at_infinity(g, "x", *sign, &mut quiet),
        };
        // At ±∞, terms e^{u} with u → −∞ there (and 1/xᵏ) go to 0.
        let lim = lim.or_else(|| {
            let Err(sign) = &a else { return None };
            let sign = *sign;
            let gone = super::tidy::map(g, &|t| match t {
                Sym::Pow(base, u) if **base == var("e") => {
                    let c = super::poly::coeffs(u, "x")?;
                    let lead = c.last()?;
                    (c.len() >= 2 && lead.is_constant() && {
                        let deg = (c.len() - 1) as i32;
                        let dir = if deg % 2 == 0 { 1.0 } else { f64::from(sign) };
                        lead.value() * dir < 0.0
                    })
                    .then(|| n(0))
                }
                Sym::Pow(base, k) if **base == var("x") && k.is_constant() && k.value() < 0.0 => {
                    Some(n(0))
                }
                _ => None,
            });
            let l = nice(&gone);
            (!l.has("x") && l != nice(g)).then_some(l)
        });
        let found = lim.filter(|l| l.has(&c)).and_then(|l| {
            let roots = super::ode::all_roots(super::solve::solve(
                l.clone(),
                b.clone(),
                &c,
                &mut super::Steps::quiet(),
                0,
            ));
            roots
                .into_iter()
                .find(|cv| tends(&super::nice(&g.subs_var(&c, cv))))
                .map(|cv| (l, cv))
        });
        // Else the limit is l0 + (l1 − l0)C at a finite point.
        let found = found.or_else(|| {
            let Ok(a) = &a else { return None };
            let at = |cv: i128| -> Option<Sym> {
                let gc = super::nice(&g.subs_var(&c, &n(cv)));
                super::limits::finite_limit(&gc, "x", a, &mut super::Steps::quiet())
            };
            let (l0, l1) = (at(0)?, at(1)?);
            let slope = super::nice(&sub(l1, l0.clone()));
            if slope.is_zero() {
                return None;
            }
            let cv = super::nice(&div(sub(b.clone(), l0.clone()), slope.clone()));
            let l = super::nice(&add2(l0, mul2(slope, var(&c))));
            Some((l, cv))
        });
        let Some((l, cv)) = found else { continue };
        let fitted = super::nice(&g.subs_var(&c, &cv));
        if !tends(&fitted) {
            continue;
        }
        if branches.len() > 1 {
            st.push(
                "Only this branch can tend to the given value",
                format!("y={}", shown(g)),
            );
        }
        st.push(
            format!(
                "Use the condition: as $x\\to {point_text}$, $y$ tends to ${}$",
                shown(&b)
            ),
            format!(
                "\\lim_{{x\\to {point_text}}}\\left({}\\right)={}={}",
                shown(g),
                shown(&l),
                shown(&b)
            ),
        );
        st.push(
            format!("Take the limit and solve for ${}$", super::latex::name(&c)),
            format!("{}={}", super::latex::name(&c), shown(&cv)),
        );
        st.push("So the solution is", format!("y={}", shown(&fitted)));
        return Some((
            format!("y\\left(x\\right)={}", shown(&fitted)),
            st.list,
            row,
        ));
    }
    None
}

/// `\lim_{x\to a^{±}} y(x) = b` (or `\lim … y = b`): a, the side (true for
/// from above), and b.
fn read_limit_row(latex: &str) -> Option<(Result<Sym, i8>, Option<bool>, Sym)> {
    let s: String = latex.chars().filter(|c| !c.is_whitespace()).collect();
    let rest = s.strip_prefix("\\lim_{x\\to")?;
    let end = {
        let mut depth = 0;
        let mut found = None;
        for (i, c) in rest.char_indices() {
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    found = Some(i);
                    break;
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        found?
    };
    let mut point = &rest[..end];
    let mut side = None;
    for (mark, above) in [("^{+}", true), ("^{-}", false), ("^+", true), ("^-", false)] {
        if let Some(p) = point.strip_suffix(mark) {
            point = p;
            side = Some(above);
            break;
        }
    }
    let after = &rest[end + 1..];
    let value = ["y\\left(x\\right)=", "y(x)=", "y="]
        .iter()
        .find_map(|p| after.strip_prefix(p))?;
    let defs = Defs::default();
    let read = |t: &str| -> Option<Sym> {
        match crate::parse(t).ok()? {
            Statement::Expr(e) => super::convert::to_sym(&e, &defs).ok(),
            _ => None,
        }
    };
    let b = read(value)?;
    if !b.is_constant() {
        return None;
    }
    match point {
        "\\infty" | "+\\infty" | "\\infty^{+}" => return Some((Err(1), None, b)),
        "-\\infty" => return Some((Err(-1), None, b)),
        _ => {}
    }
    let a = read(point)?;
    (a.is_constant() && a.value().is_finite()).then_some((Ok(a), side, b))
}

/// The calls `f(…)` in `latex`: (start, end, argument) for each.
fn calls_of(latex: &str, f: char) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let b = latex.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        let standalone = c == f
            && (i == 0 || {
                // Not part of a command name or a longer word.
                let before = &latex[..i];
                let run = before.trim_end_matches(|ch: char| ch.is_ascii_alphabetic());
                !run.ends_with('\\') && !before.ends_with(|ch: char| ch.is_ascii_alphabetic())
            });
        if standalone {
            let rest = &latex[i + 1..];
            let (open, close) = if rest.starts_with("\\left(") {
                ("\\left(", "\\right)")
            } else if rest.starts_with('(') {
                ("(", ")")
            } else {
                i += 1;
                continue;
            };
            let body_start = i + 1 + open.len();
            // Find the matching close.
            let mut depth = 0i32;
            let mut j = body_start;
            let mut end = None;
            while j < latex.len() {
                let s = &latex[j..];
                if s.starts_with(open) {
                    depth += 1;
                    j += open.len();
                } else if s.starts_with(close) {
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                    depth -= 1;
                    j += close.len();
                } else {
                    j += s.chars().next().map_or(1, char::len_utf8);
                }
            }
            let Some(e) = end else { break };
            out.push((i, e + close.len(), latex[body_start..e].to_owned()));
            i = e + close.len();
            continue;
        }
        i += latex[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// A row relating two unknown functions, as 2f(x) = 2g(x) + 1, where g is
/// the unknown of a differential equation on another row: f is written in
/// terms of g everywhere (f(a) = g(a) + ½), so conditions on f become
/// conditions on g. The rewritten row and other rows, and the step.
pub fn relate_functions(source: &str, others: &[String]) -> Option<(String, Vec<String>, Step)> {
    for (k, rel) in others.iter().enumerate() {
        let Some((l, r)) = split_eq(rel) else {
            continue;
        };
        if rel.contains('\'') {
            continue;
        }
        let letters: Vec<char> = ('a'..='z')
            .filter(|c| !calls_of(rel, *c).is_empty())
            .collect();
        let [f1, f2] = letters.as_slice() else {
            continue;
        };
        // The one with a derivative row is g (the unknown); the other is f.
        let primed = |c: char| {
            others
                .iter()
                .any(|o| o.contains(&format!("{c}'")) || o.contains(&format!("{c}^{{\\prime")))
        };
        let (f, g) = match (primed(*f1), primed(*f2)) {
            (false, true) => (*f1, *f2),
            (true, false) => (*f2, *f1),
            _ => continue,
        };
        // Both called at the same plain letter.
        let fc = calls_of(rel, f);
        let gc = calls_of(rel, g);
        let arg = fc.first()?.2.trim().to_owned();
        if arg.chars().count() != 1 || fc.iter().chain(&gc).any(|(_, _, a)| a.trim() != arg) {
            continue;
        }
        // Solve the relation for f(x), with f(x), g(x) as letters.
        let (fx, gx) = ("\\Upsilon", "\\Xi");
        let swap = |s: &str| -> String {
            let mut s = s.to_owned();
            for (c, with) in [(f, fx), (g, gx)] {
                let calls = calls_of(&s, c);
                for (a, b, _) in calls.into_iter().rev() {
                    s.replace_range(a..b, &format!("{with} "));
                }
            }
            s
        };
        let defs = Defs::from_rows(&[]);
        let read = |s: &str| -> Option<Sym> {
            let Ok(Statement::Expr(e)) = crate::parse(s) else {
                return None;
            };
            convert::to_sym(&e, &defs).ok()
        };
        let (ls, rs) = (read(&swap(l))?, read(&swap(r))?);
        let fname = ls
            .names()
            .into_iter()
            .chain(rs.names())
            .find(|n| n.contains("psilon"))?;
        let gname = ls
            .names()
            .into_iter()
            .chain(rs.names())
            .find(|n| n.contains("Xi"))?;
        let super::solve::Outcome::Roots(roots) =
            super::solve::solve(ls, rs, &fname, &mut Steps::quiet(), 0)
        else {
            continue;
        };
        let [expr] = roots.as_slice() else { continue };
        if expr.has(&fname) || !expr.has(&gname) {
            continue;
        }
        let expr_latex = latex(expr);
        let in_terms = |a: &str| -> String {
            format!(
                "\\left({}\\right)",
                expr_latex.replace(&latex(&var(&gname)), &format!("{g}\\left({a}\\right)"))
            )
        };
        let rewrite = |s: &str| -> String {
            let mut s = s.to_owned();
            for (a, b, inner) in calls_of(&s, f).into_iter().rev() {
                s.replace_range(a..b, &in_terms(&inner));
            }
            s
        };
        // A condition f(a) = b becomes g(a) = …, solved for g(a).
        let as_condition = |s: &str| -> String {
            let new = rewrite(s);
            if new == s {
                return new;
            }
            let calls = calls_of(&new, g);
            let Some((_, _, a)) = calls.first() else {
                return new;
            };
            if calls.iter().any(|(_, _, b)| b != a) || calls_of(s, f).len() != 1 {
                return new;
            }
            let Some((l2, r2)) = split_eq(&new) else {
                return new;
            };
            let swapped = |t: &str| {
                let mut t = t.to_owned();
                for (x0, x1, _) in calls_of(&t, g).into_iter().rev() {
                    t.replace_range(x0..x1, &format!("{gx} "));
                }
                t
            };
            let (Some(lv), Some(rv)) = (read(&swapped(l2)), read(&swapped(r2))) else {
                return new;
            };
            match super::solve::solve(lv, rv, &gname, &mut Steps::quiet(), 0) {
                super::solve::Outcome::Roots(v) if v.len() == 1 && v[0].is_constant() => {
                    format!("{g}\\left({a}\\right)={}", latex(&nice(&v[0])))
                }
                _ => new,
            }
        };
        let mut rest: Vec<String> = Vec::new();
        for (j, o) in others.iter().enumerate() {
            if j != k {
                rest.push(as_condition(o));
            }
        }
        let new_source = rewrite(source);
        let step = Step {
            note: format!(
                "Solve the row ${rel}$ for ${f}\\left({arg}\\right)$ and use it wherever ${f}$ appears, so everything is about ${g}$"
            ),
            latex: {
                let t = in_terms(&arg);
                let t = t.strip_prefix("\\left(").unwrap_or(&t);
                let t = t.strip_suffix("\\right)").unwrap_or(t);
                format!("{f}\\left({arg}\\right)={t}")
            },
        };
        return Some((new_source, rest, step));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_other_letters() {
        let l = letters_of("x''=-9x", &[]).unwrap();
        assert_eq!(
            (l.unknown.as_str(), l.var.as_str(), l.calls),
            ("x", "t", false)
        );
        assert_eq!(standard_form("x''=-9x", &l), "y''=-9y");
        let l = letters_of("2f'(x)+f(x)=x^{2}", &[]).unwrap();
        assert_eq!(
            (l.unknown.as_str(), l.var.as_str(), l.calls),
            ("f", "x", true)
        );
        assert_eq!(standard_form("2f'(x)+f(x)=x^{2}", &l), "2y'+y=x^{2}");
        assert_eq!(calls_in_standard_form("f(5)+f'(1)", &l), "y(5)+y'(1)");
        assert!(letters_of("y''=-y", &[]).is_none());
        assert!(letters_of("x'=-y+\\cos(t)", &[]).is_none());
    }

    #[test]
    fn replaces_calls() {
        let at = match crate::parse("\\frac{\\pi}{12}").unwrap() {
            Statement::Expr(e) => e,
            _ => unreachable!(),
        };
        assert_eq!(
            replace_call("2y\\left(\\frac{\\pi}{12}\\right)+1", 0, &at, "(3)").unwrap(),
            "2(3)+1"
        );
    }
}

/// What `unnest` puts before a row it turned into an implicit relation
/// y = c y d for the function named after it (then `\u{1}` and the row).
pub const IMPLICIT: &str = "\u{2}implicit:";

/// A nest that repeats forever, as `\sin(\sin(\sin(...)))`,
/// `x^{x^{x^{...}}}` or `\sqrt{a+\sqrt{a+...}}`: the text before it, the
/// piece c and its closing d (the nest N is c N d), and the text after.
fn find_nest(latex: &str) -> Option<(String, String, String, String)> {
    let dots = ["\\ldots", "\\cdots", "\\dots", "..."]
        .iter()
        .find_map(|d| latex.find(d).map(|i| (i, d.len())))?;
    let (at, len) = dots;
    let before = &latex[..at];
    let after = &latex[at + len..];
    let balanced = |s: &str| {
        let mut depth = 0i32;
        for ch in s.chars() {
            match ch {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => {
                    depth -= 1;
                    if depth < 0 {
                        return false;
                    }
                }
                _ => {}
            }
        }
        depth == 0
    };
    let opens = |s: &str| {
        let o = s.matches(['{', '(', '[']).count();
        let c = s.matches(['}', ')', ']']).count();
        o > c
    };
    let mut found: Vec<(String, String, String, String)> = Vec::new();
    for p in 1..=before.len() / 2 {
        // The last j characters are the start of one more piece, cut off
        // by the dots (\sqrt{a+\sqrt{a+\sqrt{...}}}).
        for j in 0..p {
            let cut = before.len() - j;
            if cut < p || !before.is_char_boundary(cut) || !before.is_char_boundary(cut - p) {
                continue;
            }
            let c = &before[cut - p..cut];
            if !opens(c) || !c.starts_with(&before[cut..]) {
                continue;
            }
            let mut k = 0;
            let mut rest = &before[..cut];
            while let Some(r) = rest.strip_suffix(c) {
                k += 1;
                rest = r;
            }
            if k < 2 {
                continue;
            }
            let m = k + usize::from(j > 0);
            for q in 1..=after.len() / m {
                if !after.is_char_boundary(q) {
                    continue;
                }
                let d = &after[..q];
                if !after.starts_with(&d.repeat(m)) || !balanced(&format!("{c}{d}")) {
                    continue;
                }
                found.push((
                    rest.to_owned(),
                    c.to_owned(),
                    d.to_owned(),
                    after[q * m..].to_owned(),
                ));
                break;
            }
        }
        if found.len() > 4 {
            break;
        }
    }
    // A nest that is a whole side of an equation, if any reading has it.
    let whole = found
        .iter()
        .find(|(h, _, _, t)| t.trim().is_empty() && h.trim_end().ends_with('='))
        .cloned();
    whole.or_else(|| found.into_iter().next())
}

/// A row with a nest that repeats forever: when the nest is a whole side
/// of an equation A = N, it is A = c A d (N is its own inside); otherwise
/// N is the fixed point of w = c w d, solved and put in. The row and the
/// working, or None when the row has no such nest.
pub fn unnest(latex: &str, others: &[String]) -> Option<Result<(String, Vec<Step>), String>> {
    let (head, c, d, tail) = find_nest(latex)?;
    // f(x) = N with no way to write N out: y = c y d defines y = f(x)
    // implicitly (the caller renames f to y).
    let implicit = |why: String| -> Result<(String, Vec<Step>), String> {
        let lhs = head.trim_end().strip_suffix('=').map(str::trim);
        let def = lhs.and_then(|l| match crate::parse(&format!("{l}=0")) {
            Ok(Statement::Relation(Expr::Apply(f, args), _, _))
                if args.len() == 1 && matches!(args[0], Expr::Var(ref v) if v == "x") =>
            {
                Some(f)
            }
            _ => None,
        });
        match def {
            Some(f) if tail.trim().is_empty() && !latex.contains('y') => {
                let row = format!("y={c}y{d}");
                Ok((
                    format!("{IMPLICIT}{f}\u{1}{row}"),
                    vec![Step {
                        note: format!(
                            "${f}$ repeats itself forever, so its inside is ${f}$ again: with $y={f}(x)$"
                        ),
                        latex: row,
                    }],
                ))
            }
            _ => Err(why),
        }
    };
    let shown_nest = format!("{c}{c}{c}\\ldots{d}{d}{d}");
    // A = N: N is A.
    if tail.trim().is_empty() {
        if let Some(lhs) = head.trim_end().strip_suffix('=') {
            let lhs = lhs.trim();
            let is_definition = crate::parse(&format!("{lhs}=0"))
                .is_ok_and(|s| matches!(s, Statement::Relation(Expr::Apply(..), _, _)));
            if !lhs.is_empty() && !is_definition {
                let row = format!("{lhs}={c}\\left({lhs}\\right){d}");
                let step = Step {
                    note: "The right side repeats forever, so its inside is the right side again: put the left side in for it".into(),
                    latex: row.clone(),
                };
                return Some(Ok((row, vec![step])));
            }
        }
    }
    // The fixed point w = c w d.
    // Not z or w, which Solve may take as complex.
    let w = ["s", "q", "v", "u"]
        .into_iter()
        .find(|l| !latex.contains(l) && others.iter().all(|o| !o.contains(l)))?;
    let eq = format!("{w}={c}{w}{d}");
    let r = super::run(&eq, others, Some(&format!("solve:{w}")));
    let Some(result) = r.result.clone().filter(|_| r.error.is_none()) else {
        return Some(implicit(format!(
            "The nest repeats forever, so it is a solution of ${eq}$, but Solve couldn't solve that for ${w}$"
        )));
    };
    let roots: Vec<String> = result
        .split("\\quad\\text{or}\\quad")
        .filter_map(|p| {
            let p = p.trim();
            // s ≈ 0: the number after ≈ when there is no exact form.
            let v = match p.strip_prefix(&format!("{w}\\approx")) {
                Some(v) => v.trim(),
                None => {
                    let p = p.split("\\approx").next().unwrap_or(p).trim();
                    p.strip_prefix(&format!("{w}="))?.trim()
                }
            };
            if v.contains('i') && !v.contains("\\pi") && !v.contains("\\int") {
                return None;
            }
            (!v.is_empty() && !v.contains("\\text")).then(|| v.to_owned())
        })
        .collect();
    let defs = Defs::from_rows(others);
    let read = |t: &str| -> Option<Sym> {
        match crate::parse(t).ok()? {
            Statement::Expr(e) => convert::to_sym(&e, &defs).ok(),
            _ => None,
        }
    };
    // Where the nest settles: iterate w ↦ c w d at a sample point.
    let step = read(&format!("{c}{w}{d}"));
    let sample = |n: &str| match n {
        "x" | "t" | "y" => Some(0.7),
        _ => None,
    };
    let settles = step.as_ref().and_then(|g| {
        let mut v = 0.5;
        for _ in 0..2000 {
            let next = g.eval(&|n: &str| if n == w { Some(v) } else { sample(n) });
            if !next.is_finite() {
                return None;
            }
            v = next;
        }
        Some(v)
    });
    let pick = match (roots.len(), settles) {
        (0, _) => None,
        (1, _) => Some(roots[0].clone()),
        (_, Some(v)) => roots
            .iter()
            .filter_map(|r| Some((r, read(r)?.eval(&sample))))
            .filter(|(_, rv)| rv.is_finite())
            .min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()))
            .map(|(r, _)| r.clone()),
        _ => None,
    };
    let Some(root) = pick else {
        return Some(implicit(format!(
            "The nest repeats forever, so it is a solution of ${eq}$, but Solve couldn't tell which solution it settles on"
        )));
    };
    let mut steps = vec![Step {
        note: format!(
            "The nest ${shown_nest}$ repeats forever, so its inside is the nest again: call it ${w}$, then ${w}$ solves"
        ),
        latex: eq.clone(),
    }];
    steps.extend(r.steps.into_iter());
    if roots.len() > 1 {
        steps.push(Step {
            note: format!(
                "Repeating the nest from any start settles on this solution, so the nest is"
            ),
            latex: format!("{w}={root}"),
        });
    }
    let row = format!("{head}\\left({root}\\right){tail}");
    steps.push(Step {
        note: format!("Put ${w}$ in for the nest"),
        latex: row.clone(),
    });
    Some(Ok((row, steps)))
}

/// The `{…}` group (or single character) at the start of `s`, and the rest.
fn group(s: &str) -> Option<(&str, &str)> {
    if let Some(rest) = s.strip_prefix('{') {
        let mut depth = 1;
        for (i, ch) in rest.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((&rest[..i], &rest[i + 1..]));
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    let ch = s.chars().next()?;
    Some((&s[..ch.len_utf8()], &s[ch.len_utf8()..]))
}

/// An integro-differential equation, with a memory term
/// ∫ₐˣ c·e^{k(x−s)} y(s) ds on its row: calling that integral I, I′ = c·y + k·I,
/// so differentiating the row once and putting I back from the row itself
/// gives an ordinary equation one order higher. At x = a the integral is 0,
/// so the row itself gives the extra starting value. The new row, the extra
/// starting value as a row `y^{(n)}(a) = v` (when the other rows give the
/// lower ones there), and the working.
pub fn memory(
    source: &str,
    others: &[String],
) -> Option<Result<(String, Option<String>, Vec<Step>), String>> {
    let at = source.find("\\int_")?;
    let (lo, rest) = group(&source[at + 5..])?;
    let rest = rest.strip_prefix('^')?;
    let (hi, rest) = group(rest)?;
    if hi.trim() != "x" {
        return None;
    }
    let mut dummy = None;
    for l in ["s", "t", "u"] {
        if rest.contains(&format!("y\\left({l}\\right)")) {
            dummy = Some(l);
            break;
        }
    }
    let l = dummy?;
    let call = format!("y\\left({l}\\right)");
    let call_at = rest.find(&call)?;
    let after = &rest[call_at + call.len()..];
    let d_at = after.find(&format!("d{l}"))?;
    if after[..d_at].chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    let end =
        at + 5 + (source[at + 5..].len() - rest.len()) + call_at + call.len() + d_at + 1 + l.len();
    let mut kernel = rest[..call_at].trim().to_owned();
    for tail in ["\\cdot", "\\left(", "\\,", "\\ "] {
        if let Some(k) = kernel.strip_suffix(tail) {
            kernel = k.trim().to_owned();
        }
    }
    if kernel.is_empty() {
        kernel = "1".into();
    }
    let defs = Defs::from_rows(others);
    let parse_sym = |s: &str| -> Option<Sym> {
        match crate::parse(s).ok()? {
            Statement::Expr(e) => convert::to_sym(&e, &defs).ok(),
            _ => None,
        }
    };
    let k_sym = parse_sym(&kernel)?;
    let a = parse_sym(lo)?;
    if !a.is_constant() {
        return None;
    }
    // c·e^{k(x−s)}: its x-derivative is k times itself, its s-derivative −k.
    let dx = nice(&div(super::diff::derivative(&k_sym, "x"), k_sym.clone()));
    let ds = nice(&div(super::diff::derivative(&k_sym, l), k_sym.clone()));
    if dx.has("x") || dx.has(l) || !nice(&add2(dx.clone(), ds)).is_zero() {
        return None;
    }
    let rate = dx;
    let c = nice(&k_sym.subs_var(l, &var("x")));
    if c.has("x") {
        return None;
    }
    let mark = "Q";
    if source.contains(mark) {
        return None;
    }
    let swapped = format!("{}{mark}{}", &source[..at], &source[end..]);
    let Ok(Form::Ode { order, eq }) = read(&swapped, &defs) else {
        return None;
    };
    let coef = nice(&super::diff::derivative(&eq, mark));
    if coef.is_zero() || coef.has(mark) || (0..=order).any(|j| coef.has(&ode::dname("y", j))) {
        return None;
    }
    let rest_eq = nice(&eq.subs_var(mark, &n(0)));
    // d/dx of the row, y⁽ʲ⁾ → y⁽ʲ⁺¹⁾ and I′ = c·y + k·I, then I = −rest/coef.
    let mut total = super::diff::derivative(&eq, "x");
    for j in 0..=order {
        let y = ode::dname("y", j);
        total = add2(
            total,
            mul2(
                super::diff::derivative(&eq, &y),
                var(&ode::dname("y", j + 1)),
            ),
        );
    }
    let i_val = neg(div(rest_eq.clone(), coef.clone()));
    let i_prime = add2(mul2(c.clone(), var("y")), mul2(rate.clone(), i_val.clone()));
    total = add2(total, mul2(coef.clone(), i_prime));
    let new_eq = nice(&expand(&total.subs_var(mark, &i_val)));
    if !(0..=order + 1).any(|j| new_eq.has(&ode::dname("y", j)))
        || !new_eq.has(&ode::dname("y", order + 1))
    {
        return None;
    }
    let row = format!("{}=0", latex_of_ode(&new_eq));
    let integral = &source[at..end];
    let mut st = Steps::new();
    let shown = nice(&add2(
        mul2(c.clone(), var("y")),
        mul2(rate.clone(), var("I")),
    ));
    st.push(
        format!(
            "Call the integral $I={integral}$. Differentiating under the integral sign (Leibniz rule): the top bound gives the integrand at $s=x$, and the inside gives ${}$ times $I$",
            latex(&rate)
        ),
        format!("I'={}", latex(&shown)),
    );
    st.push(
        "The row gives $I$ in terms of $y$; differentiate the row and put $I$ and $I'$ in, which leaves an ordinary differential equation one order higher",
        row.clone(),
    );
    // y⁽ⁿ⁾(a) from the row at x = a, where I = 0.
    let mut known: Vec<Option<Sym>> = vec![None; order];
    for o in others {
        let Ok(Statement::Relation(lhs, crate::ast::Relation::Eq, rhs)) = crate::parse(o) else {
            continue;
        };
        let (k, arg) = match &lhs {
            Expr::Apply(f, args) if f == "y" && args.len() == 1 => (0usize, &args[0]),
            Expr::Prime(f, k, args) if f == "y" && args.len() == 1 => (*k as usize, &args[0]),
            _ => continue,
        };
        let (Ok(p), Ok(v)) = (convert::to_sym(arg, &defs), convert::to_sym(&rhs, &defs)) else {
            continue;
        };
        if k < order && nice(&sub(p, a.clone())).is_zero() && !v.has("x") {
            known[k] = Some(v);
        }
    }
    let extra = if known.iter().all(Option::is_some) {
        let mut at_a = rest_eq.subs_var("x", &a);
        for (k, v) in known.iter().enumerate() {
            at_a = at_a.subs_var(&ode::dname("y", k), v.as_ref().unwrap());
        }
        let top = ode::dname("y", order);
        let slope = nice(&super::diff::derivative(&at_a, &top));
        let value = nice(&neg(div(at_a.subs_var(&top, &n(0)), slope.clone())));
        if slope.is_zero() || value.has(&top) || !value.value().is_finite() {
            None
        } else {
            let value = super::tidy::final_form(&value, &mut Steps::quiet());
            let lhs = format!("y{}\\left({}\\right)", "'".repeat(order), latex(&a));
            st.push(
                format!("At ${}={}$ the integral is $0$, so the row itself gives the next starting value", "x", latex(&a)),
                format!("{lhs}={}", latex(&value)),
            );
            Some(format!("{lhs}={}", latex(&value)))
        }
    } else {
        None
    };
    Some(Ok((row, extra, st.into_steps())))
}

/// An equation in y, y′, y″, … as LaTeX the parser reads back as an ODE.
fn latex_of_ode(eq: &Sym) -> String {
    latex(eq)
}
