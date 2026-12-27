//! Turns parsed rows into symbolic expressions, expanding the functions
//! other rows define.

use std::collections::HashMap;

use super::sym::*;
use crate::ast::{Expr, Relation, Repeat, Statement};
use crate::builtins::Builtin;

/// Functions defined in other rows, as `f(x) = x^2` defines `f`.
#[derive(Default)]
pub struct Defs {
    funcs: HashMap<String, (Vec<String>, Expr)>,
    /// Names other rows set, as `K = 3` does, so K(2) stays a product.
    vars: Vec<String>,
    /// What each of those rows sets it to.
    values: HashMap<String, Expr>,
}

impl Defs {
    /// Whether a row defines `name` as a function.
    pub fn has_function(&self, name: &str) -> bool {
        self.funcs.contains_key(name)
    }

    pub fn from_rows(rows: &[String]) -> Defs {
        let mut defs = Defs::default();
        let mut values = Vec::new();
        for latex in rows {
            if let Ok(Statement::Relation(Expr::Var(name), Relation::Eq, value)) =
                crate::parse(latex)
            {
                defs.vars.push(name.clone());
                defs.values.insert(name.clone(), value.clone());
                values.push((name, value));
                continue;
            }
            if let Ok(Statement::Relation(Expr::Apply(name, params), Relation::Eq, body)) =
                crate::parse(latex)
            {
                let names: Option<Vec<String>> = params
                    .iter()
                    .map(|p| match p {
                        Expr::Var(v) => Some(v.clone()),
                        _ => None,
                    })
                    .collect();
                if let Some(names) = names {
                    defs.funcs.insert(name, (names, body));
                }
            }
        }
        // `H_n = …` also says what H_{2n-1} is.
        let indexed = crate::subscripts::functions(values.iter().map(|(n, v)| (n.as_str(), v)));
        for (name, (param, body)) in indexed {
            defs.funcs.entry(name).or_insert((vec![param], body));
        }
        for latex in rows {
            defs.unroll(latex);
        }
        defs
    }

    /// A family of functions defined by a recurrence, as in
    /// `P_{n+1}(x) = 2xP_n(x) - P_{n-1}(x)` with `P_0(x) = 1` and
    /// `P_1(x) = x` on other rows: each `P_k` worked out in turn, multiplied
    /// out, as a function of its own (up to `P_40`).
    fn unroll(&mut self, latex: &str) {
        let flat: String = latex
            .replace("\\left", "")
            .replace("\\right", "")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let Some((lhs, rhs)) = flat.split_once('=') else {
            return;
        };
        // L_{m+k}(v) or L_m(v) on the left.
        let Some((letter, sub, v)) = family_call(lhs).filter(|(_, _, v)| v.len() == 1) else {
            return;
        };
        if lhs.len() != family_call_len(lhs) {
            return;
        }
        let (m, shift) = match sub.split_once('+') {
            Some((m, k)) => match k.parse::<i128>() {
                Ok(k) => (m.to_owned(), k),
                Err(_) => return,
            },
            None => (sub.clone(), 0),
        };
        if m.len() != 1 || !m.chars().all(|c| c.is_ascii_lowercase()) || m == v {
            return;
        }
        let key = |k: i128| format!("{letter}_{k}");
        let Some(first) = (0..10).find(|&k| self.funcs.contains_key(&key(k))) else {
            return;
        };
        let mut known: HashMap<i128, Sym> = HashMap::new();
        let mut last = first - 1;
        for k in first..first + 10 {
            let Some((params, body)) = self.funcs.get(&key(k)).cloned() else {
                break;
            };
            if params.len() != 1 {
                return;
            }
            let Ok(b) = to_sym(&body, self) else { return };
            known.insert(k, b.subs_var(&params[0], &var(&v)));
            last = k;
        }
        if known.is_empty() {
            return;
        }
        for target in last + 1..=40 {
            let index = target - shift;
            // Each L_{…}(v) on the right, with its index worked out.
            let mut out = String::new();
            let mut rest = rhs;
            while let Some(at) = rest.find(&format!("{letter}_")) {
                let Some((_, s2, w)) = family_call(&rest[at..]) else {
                    return;
                };
                if w != v || (at > 0 && rest.as_bytes()[at - 1] == b'\\') {
                    return;
                }
                let used = family_call_len(&rest[at..]);
                let Some(k) = index_value(&s2, &m, index) else {
                    return;
                };
                let Some(body) = known.get(&k) else {
                    return;
                };
                out.push_str(&rest[..at]);
                out.push_str(&format!("\\left({}\\right)", super::latex::latex(body)));
                rest = &rest[at + used..];
            }
            out.push_str(rest);
            let Ok(Statement::Expr(e)) = crate::parse(&out) else {
                return;
            };
            let Ok(body) = to_sym(&e, self) else { return };
            let body = expand(&body.subs_var(&m, &n(index)));
            let text = super::latex::latex(&body);
            if text.len() > 20_000 {
                return;
            }
            let Ok(Statement::Expr(e)) = crate::parse(&text) else {
                return;
            };
            self.funcs.insert(key(target), (vec![v.clone()], e));
            known.insert(target, body);
        }
    }

    pub fn function(&self, name: &str) -> Option<&(Vec<String>, Expr)> {
        self.funcs.get(name)
    }

    /// The number another row sets `name` to, as C = √(1 − 1/e) does.
    pub(crate) fn constant_value(&self, name: &str) -> Option<Sym> {
        let e = self.values.get(name)?;
        let v = to_sym(e, self).ok()?;
        v.names().is_empty().then_some(v)
    }

    pub(crate) fn is_var(&self, name: &str) -> bool {
        self.vars.iter().any(|v| v == name)
    }
}

/// Γ(x), ψ(x), ζ(s), B(a,b), W(x), K(k), E(k) and J_n(x) are special
/// functions written with letters, as the calculator reads them, unless
/// another row sets that letter.
fn letter_call(name: &str, args: &[Sym], defs: &Defs) -> Option<Result<Sym, String>> {
    if defs.is_var(name) {
        return None;
    }
    if let Some(b) = crate::builtins::from_letter(name, args.len()) {
        return Some(call(b, args.to_vec()));
    }
    // J_{n+1}(x): the order is an expression, the first argument.
    if let Some(letter) = name.strip_suffix('_') {
        let b = crate::builtins::bessel(letter).filter(|_| args.len() == 2)?;
        return Some(call(b, args.to_vec()));
    }
    let (letter, sub) = name.split_once('_')?;
    if defs.is_var(letter) || args.len() != 1 {
        return None;
    }
    let b = crate::builtins::bessel(letter)?;
    let order = match sub.parse::<f64>() {
        Ok(v) => num_f64(v),
        Err(_) => var(sub),
    };
    Some(call(b, vec![order, args[0].clone()]))
}

const UNSUPPORTED: &str =
    "Solve works on single expressions and equations, not on lists, points or piecewise definitions";

/// Whether an integral's bound means it has none.
pub fn is_indefinite(e: &Expr) -> bool {
    matches!(e, Expr::Var(v) if v == crate::ast::INDEFINITE)
}

pub fn no_antiderivative(body: &Sym, v: &str) -> String {
    if super::trigint::non_elementary(body, v) {
        "This has no antiderivative made of elementary functions; give the integral bounds to work it out numerically".into()
    } else {
        "Couldn't find an antiderivative for this; give the integral bounds to work it out numerically".into()
    }
}

/// What `∂f/∂x` differentiates: `f` alone means f at its own variables
/// when a row defines f as a function. A letter nothing defines (as `u`
/// in `∂u/∂t = ∂²u/∂x²`) makes a partial differential equation.
pub fn bare_function(body: &Expr, defs: &Defs) -> Result<Expr, String> {
    let Expr::Var(name) = body else {
        return Ok(body.clone());
    };
    if let Some((params, _)) = defs.function(name) {
        return Ok(Expr::Apply(
            name.clone(),
            params.iter().map(|p| Expr::Var(p.clone())).collect(),
        ));
    }
    let independent = matches!(
        name.as_str(),
        "x" | "y" | "z" | "t" | "r" | "theta" | "s" | "n"
    );
    if !independent && !defs.is_var(name) {
        return Err(format!(
            "{name} isn't defined: define it, as in {name}(x,y) = …, to take its partial derivatives. An equation in an unknown {name} of two variables and its partial derivatives is a partial differential equation, which Solve solves when its derivatives are in at least two variables"
        ));
    }
    Ok(body.clone())
}

/// Whether an expression is ∞ or -∞, for integral bounds.
pub fn infinity(e: &Expr) -> Option<f64> {
    match e {
        Expr::Var(v) if v == "infty" => Some(f64::INFINITY),
        Expr::Neg(inner) => infinity(inner).map(|v| -v),
        _ => None,
    }
}

thread_local! {
    /// While reading one unit piece of a step-function integral: ⌊v⌋ is
    /// the letter k and ⌈v⌉ is k + 1.
    static PIECE: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// Working done while reading a row (such as summing a series inside
    /// an integral), for Solve to show before its own steps.
    static NOTES: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Takes the working noted while reading rows since the last call.
pub fn take_notes() -> Vec<(String, String)> {
    NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

/// (Re z, Im z) with every variable taken as real, written as a step when
/// `z` has i in it.
fn split_complex(z: &Sym) -> Result<(Sym, Sym), String> {
    let (re, im) = super::complex::parts(z)
        .ok_or("Solve can only split this into real and imaginary parts for sums, products, powers and e^, sin, cos, sinh, cosh of them")?;
    let (re, im) = (super::nice(&re), super::nice(&im));
    if z.has("i") {
        note(
            "Split into real and imaginary parts, with the variables real: multiply out, use $e^{a+bi}=e^{a}(\\cos b+i\\sin b)$ and multiply by the conjugate to clear $i$ from the bottom".into(),
            format!(
                "\\operatorname{{Re}}={},\\quad \\operatorname{{Im}}={}",
                super::latex::latex(&re),
                super::latex::latex(&im)
            ),
        );
    } else if !z.is_constant() {
        note(
            "Solve takes every letter as real, so the imaginary part is 0".into(),
            format!(
                "\\operatorname{{Im}}\\left({}\\right)=0",
                super::latex::latex(z)
            ),
        );
    }
    Ok((re, im))
}

/// arg z for a number z = a + bi: the angle from the positive real axis,
/// in (−π, π].
fn argument(z: &Sym, re: Sym, im: Sym) -> Result<Sym, String> {
    if !re.is_constant() || !im.is_constant() {
        return Err("Solve can find arg only of a number, since the quadrant depends on the signs of the parts".into());
    }
    let (a, b) = (re.value(), im.value());
    if a == 0.0 && b == 0.0 {
        return Err("arg 0 is undefined".into());
    }
    let base = func(Func::Atan, div(im.clone(), re.clone()));
    let (out, why) = if a.abs() < 1e-300 {
        let half = mul2(pi(), frac(if b > 0.0 { 1 } else { -1 }, 2));
        (
            half,
            "It is on the imaginary axis, so $\\arg z=\\pm\\frac{\\pi}{2}$",
        )
    } else if a > 0.0 {
        (
            base,
            "The real part is positive, so $\\arg(a+bi)=\\arctan\\frac{b}{a}$",
        )
    } else if b >= 0.0 {
        (add2(base, pi()), "The real part is negative and the imaginary part is not, so $\\arg(a+bi)=\\arctan\\frac{b}{a}+\\pi$")
    } else {
        (
            sub(base, pi()),
            "Both parts are negative, so $\\arg(a+bi)=\\arctan\\frac{b}{a}-\\pi$",
        )
    };
    let out = super::nice(&out);
    note(
        why.into(),
        format!(
            "\\arg\\left({}\\right)={}",
            super::latex::latex(z),
            super::latex::latex(&out)
        ),
    );
    Ok(out)
}

pub(crate) fn note(text: String, latex: String) {
    NOTES.with(|n| {
        let mut n = n.borrow_mut();
        if !n.iter().any(|(t, l)| *t == text && *l == latex) {
            n.push((text, latex));
        }
    });
}

/// Σ_{v=lo}^{∞} of a sum of geometric terms (each a constant times r^v,
/// with r free to depend on other variables): each is its first term over
/// 1 − r, for |r| < 1.
fn geometric_series(v: &str, lo: &Sym, body: &Sym) -> Result<Sym, String> {
    let fail =
        || "Solve can only sum geometric series out to ∞ inside another expression".to_owned();
    let lo_q = lo.as_q().filter(|q| q.is_int()).ok_or_else(fail)?;
    let mut parts = Vec::new();
    let mut working = Vec::new();
    for t in expand(body).terms() {
        if !t.has(v) {
            return Err("This sum never settles: a term doesn't shrink".into());
        }
        let next = t.subs_var(v, &add2(var(v), n(1)));
        let r = super::nice(&div(next, t.clone()));
        if r.has(v) {
            return Err(fail());
        }
        let first = t.subs_var(v, &n(lo_q.n));
        let total = div(first.clone(), sub(n(1), r.clone()));
        working.push(format!(
            "\\sum_{{{}={}}}^{{\\infty}}{}=\\frac{{{}}}{{1-{}}}",
            super::latex::name(v),
            lo_q.n,
            super::latex::latex(&t),
            super::latex::latex(&first),
            super::diff::paren(&r)
        ));
        parts.push(total);
    }
    let total = add(parts);
    note(
        "Each term is geometric in the index: the sum is the first term over one minus the ratio (where the ratio is below 1 in size)".into(),
        working.join(",\\quad "),
    );
    Ok(total)
}

/// Σ_{v=a}^{b} of `body` in closed form when it has too many terms to
/// write out: a polynomial in the index (power sums) or a sum of geometric
/// terms. Products of a geometric factor become a power of it.
pub(crate) fn long_sum(kind: Repeat, v: &str, a: i128, b: i128, body: &Sym) -> Option<Sym> {
    let count = b - a + 1;
    let k = super::latex::name(v);
    if kind == Repeat::Product {
        // ∏ c·rᵛ: cⁿ·r^{Σv}.
        let next = body.subs_var(v, &add2(var(v), n(1)));
        let r = super::nice(&div(next, body.clone()));
        if r.has(v) {
            return None;
        }
        let first = body.subs_var(v, &n(a));
        let total = mul2(
            pow(first.clone(), n(count)),
            pow(r.clone(), n(count * (count - 1) / 2)),
        );
        note(
            "Each factor is the one before times the same ratio, so the product is the first factor to the number of factors, times the ratio to 0 + 1 + … + (n − 1)".into(),
            format!(
                "\\prod_{{{k}={a}}}^{{{b}}}{}=\\left({}\\right)^{{{count}}}\\left({}\\right)^{{{}}}",
                super::latex::latex(body),
                super::latex::latex(&first),
                super::latex::latex(&r),
                count * (count - 1) / 2
            ),
        );
        return Some(super::nice(&total));
    }
    let j = "\u{2}j";
    let shifted = body.subs_var(v, &add2(var(j), n(a - 1)));
    if let Some(total) = super::nfold::power_sum(&shifted, j, &n(count)) {
        note(
            "A polynomial in the index: add it term by term with the power-sum formulas Σk = N(N+1)/2, Σk² = N(N+1)(2N+1)/6, Σk³ = (N(N+1)/2)²".into(),
            format!(
                "\\sum_{{{k}={a}}}^{{{b}}}{}={}",
                super::diff::paren(body),
                super::latex::latex(&total)
            ),
        );
        return Some(total);
    }
    // Geometric terms, each c·rᵛ with r free of the index.
    let mut parts = Vec::new();
    let mut working = Vec::new();
    for t in expand(body).terms() {
        if !t.has(v) {
            parts.push(mul2(n(count), t.clone()));
            continue;
        }
        let next = t.subs_var(v, &add2(var(v), n(1)));
        let r = super::nice(&div(next, t.clone()));
        if r.has(v) || r.is_int(1) {
            return None;
        }
        let first = t.subs_var(v, &n(a));
        let total = div(
            mul2(first.clone(), sub(pow(r.clone(), n(count)), n(1))),
            sub(r.clone(), n(1)),
        );
        working.push(format!(
            "\\sum_{{{k}={a}}}^{{{b}}}{}=\\frac{{{}\\left(\\left({}\\right)^{{{count}}}-1\\right)}}{{{}-1}}",
            super::latex::latex(&t),
            super::latex::latex(&first),
            super::latex::latex(&r),
            super::latex::latex(&r)
        ));
        parts.push(total);
    }
    if working.is_empty() {
        return None;
    }
    note(
        "Each term is geometric in the index: a finite geometric sum is the first term times (ratioⁿ − 1)/(ratio − 1)".into(),
        working.join(",\\quad "),
    );
    Some(add(parts))
}

/// ∫ₐᴷ g(x, ⌊x⌋, ⌈x⌉) dx from a whole number a to a whole number K (a
/// letter or a number): Σₙ₌ₐᴷ⁻¹ of the integral over one unit piece, added
/// with the power-sum formulas, the pieces where the general formula fails
/// worked out on their own.
fn step_integral(
    v: &str,
    lo: &Expr,
    hi: &Expr,
    body: &Expr,
    defs: &Defs,
    depth: usize,
) -> Option<Result<Sym, String>> {
    let mut steps = false;
    let mut other = false;
    body.walk(&mut |t| {
        if let Expr::Call(Builtin::Floor | Builtin::Ceil, args) = t {
            match args.as_slice() {
                [Expr::Var(w)] if w == v => steps = true,
                _ => other = true,
            }
        }
    });
    if !steps || other {
        return None;
    }
    let a = convert(lo, defs, depth)
        .ok()?
        .as_q()
        .filter(|q| q.is_int())?
        .n;
    let big_k = convert(hi, defs, depth).ok()?;
    // The sum of whole pieces needs a whole-number top: a whole number, or
    // a letter used for whole numbers (n, k, m, …), not x.
    let whole = match (&big_k, big_k.as_q()) {
        (_, Some(q)) => q.is_int(),
        (Sym::Var(nm), None) => ["n", "k", "m", "j", "N", "K", "M"].contains(&nm.as_str()),
        _ => false,
    };
    if !whole {
        return None;
    }
    let k = "\u{3}n";
    PIECE.with(|p| *p.borrow_mut() = Some((v.to_owned(), k.to_owned())));
    let g = convert(body, defs, depth);
    PIECE.with(|p| *p.borrow_mut() = None);
    let g = g.ok()?;
    let big_g = super::integrate::antiderivative(&g, v, &mut super::Steps::quiet())?;
    let kv = var(k);
    let piece = |j: &Sym| {
        let gj = big_g.subs_var(k, j);
        sub(gj.subs_var(v, &add2(j.clone(), n(1))), gj.subs_var(v, j))
    };
    let h = super::nice(&expand(&piece(&kv)));
    // The pieces near the start can differ from the general formula (k
    // cancelled at k = 0); far out it must hold.
    let mut fix = Vec::new();
    for j in a..a + 12 {
        let general = h.subs_var(k, &n(j)).value();
        let gj = big_g.subs_var(k, &n(j));
        let actual = gj.at(v, (j + 1) as f64) - gj.at(v, j as f64);
        if !actual.is_finite() {
            let zero = super::nice(&expand(&g.subs_var(k, &n(j))));
            if !zero.is_zero() {
                return None;
            }
            fix.push((j, n(0)));
        } else if (actual - general).abs() > 1e-9 * (1.0 + actual.abs()) {
            fix.push((j, super::nice(&piece(&n(j)))));
        }
    }
    for j in [a + 40, a + 97] {
        let gj = big_g.subs_var(k, &n(j));
        let actual = gj.at(v, (j + 1) as f64) - gj.at(v, j as f64);
        let general = h.subs_var(k, &n(j)).value();
        let close = (actual - general).abs() <= 1e-9 * (1.0 + actual.abs());
        if !close {
            return None;
        }
    }
    let j = "\u{2}j";
    let shifted = h.subs_var(k, &add2(var(j), n(a - 1)));
    let count = super::nice(&sub(big_k.clone(), n(a)));
    let mut total = super::nfold::power_sum(&shifted, j, &count)?;
    for (j, value) in &fix {
        total = add2(total, sub(value.clone(), h.subs_var(k, &n(*j))));
    }
    let total = super::nice(&expand(&total));
    let x = super::latex::name(v);
    let taken = big_k.names();
    let kk = ["k", "n", "j", "m", "i"]
        .into_iter()
        .find(|c| *c != v && !taken.iter().any(|t| t == c))?;
    let shown_h = super::latex::latex(&h.subs_var(k, &var(kk)));
    let shown_g = super::latex::latex(&g.subs_var(k, &var(kk)));
    let mut working = format!(
        "\\int_{{{a}}}^{{{}}}\\ldots\\ d{x}=\\sum_{{{kk}={a}}}^{{{}-1}}\\int_{{{kk}}}^{{{kk}+1}}{shown_g}\\ d{x},\\quad \\int_{{{kk}}}^{{{kk}+1}}{shown_g}\\ d{x}={shown_h}",
        super::latex::latex(&big_k),
        super::latex::latex(&big_k),
    );
    for (j, value) in &fix {
        working.push_str(&format!(
            ",\\quad {kk}={j}:\\ {}",
            super::latex::latex(value)
        ));
    }
    working.push_str(&format!(
        "\\quad\\Rightarrow\\quad {}",
        super::latex::latex(&total)
    ));
    note(
        format!(
            "Between whole numbers $\\lfloor {x}\\rfloor$ and $\\lceil {x}\\rceil$ are constant, so the integral is a sum of unit pieces; the pieces follow one formula (except {}), added with the power-sum formulas{}",
            if fix.is_empty() {
                "none".to_owned()
            } else {
                fix.iter()
                    .map(|(j, _)| format!("${kk}={j}$, worked out on its own"))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            if big_k.is_constant() {
                String::new()
            } else {
                format!(
                    " (for whole numbers ${}$ past the first pieces)",
                    super::latex::latex(&big_k)
                )
            }
        ),
        working,
    );
    Some(Ok(total))
}

pub fn to_sym(e: &Expr, defs: &Defs) -> Result<Sym, String> {
    convert(e, defs, 0)
}

fn convert(e: &Expr, defs: &Defs, depth: usize) -> Result<Sym, String> {
    // `x(12-2x)^2` with x not a function is x·(12-2x)^2.
    if let Some(m) = e.product_power(&|n| {
        defs.function(n).is_some() || (!defs.is_var(n) && crate::builtins::letter_function(n))
    }) {
        return convert(&m, defs, depth);
    }
    if depth > 40 {
        return Err("Functions here call each other too deeply".into());
    }
    let c = |x: &Expr| convert(x, defs, depth);
    Ok(match e {
        Expr::Num(v) => num_f64(*v),
        Expr::Var(v) if v == "infty" => return Err("Solve can't use ∞ here".into()),
        // δ_{mn}: the Kronecker delta.
        Expr::Var(v)
            if !defs.is_var(v)
                && !defs.is_var("delta")
                && crate::analyze::kronecker_parts(v).is_some() =>
        {
            let (m, k) = crate::analyze::kronecker_parts(v).unwrap();
            call(Builtin::Kronecker, vec![c(&m)?, c(&k)?])?
        }
        // H_5 with only H_n = … written is H at 5.
        Expr::Var(v) if !defs.is_var(v) => {
            match crate::subscripts::as_call(v, &|n| defs.funcs.contains_key(n)) {
                Some(call) => convert(&call, defs, depth)?,
                None => var(v),
            }
        }
        Expr::Var(v) => var(v),
        Expr::Neg(a) => neg(c(a)?),
        Expr::Add(a, b) => add2(c(a)?, c(b)?),
        Expr::Sub(a, b) => sub(c(a)?, c(b)?),
        Expr::Mul(a, b) => mul2(c(a)?, c(b)?),
        Expr::Div(a, b) => div(c(a)?, c(b)?),
        Expr::Pow(a, b) => pow(c(a)?, c(b)?),
        Expr::Call(Builtin::Abs, args)
            if args.len() == 1 && c(&args[0]).is_ok_and(|z| z.has("i")) =>
        {
            let z = c(&args[0])?;
            let (re, im) = split_complex(&z)?;
            let out = super::nice(&sqrt(add2(powi(re.clone(), 2), powi(im.clone(), 2))));
            note(
                "The modulus is the distance from 0: $|a+bi|=\\sqrt{a^2+b^2}$".into(),
                format!(
                    "\\left|{}\\right|=\\sqrt{{\\left({}\\right)^2+\\left({}\\right)^2}}={}",
                    super::latex::latex(&z),
                    super::latex::latex(&re),
                    super::latex::latex(&im),
                    super::latex::latex(&out)
                ),
            );
            out
        }
        Expr::Call(f @ (Builtin::Floor | Builtin::Ceil), args)
            if args.len() == 1
                && PIECE.with(|p| {
                    p.borrow()
                        .as_ref()
                        .is_some_and(|(v, _)| matches!(&args[0], Expr::Var(w) if w == v))
                }) =>
        {
            let k = PIECE
                .with(|p| p.borrow().as_ref().map(|(_, k)| k.clone()))
                .unwrap();
            if *f == Builtin::Floor {
                var(&k)
            } else {
                add2(var(&k), n(1))
            }
        }
        Expr::Call(f, args) => {
            let args: Vec<Sym> = args.iter().map(c).collect::<Result<_, _>>()?;
            call(*f, args)?
        }
        Expr::Shape(
            which @ (crate::ast::ShapeFn::Real
            | crate::ast::ShapeFn::Imag
            | crate::ast::ShapeFn::Conj
            | crate::ast::ShapeFn::Arg),
            args,
        ) if args.len() == 1 => {
            use crate::ast::ShapeFn;
            let z = c(&args[0])?;
            let (re, im) = split_complex(&z)?;
            match which {
                ShapeFn::Real => re,
                ShapeFn::Imag => im,
                ShapeFn::Conj => {
                    let out = super::nice(&sub(re, mul2(var("i"), im)));
                    if z.has("i") {
                        note(
                            "Change the sign of the imaginary part: $\\overline{a+bi}=a-bi$".into(),
                            format!(
                                "\\overline{{{}}}={}",
                                super::latex::latex(&z),
                                super::latex::latex(&out)
                            ),
                        );
                    }
                    out
                }
                _ => argument(&z, re, im)?,
            }
        }
        Expr::Apply(name, all) if name == crate::parser::PARTIAL_AT && !all.is_empty() => {
            // The partial derivatives first, in F's own variables, then the point.
            let mut vars = Vec::new();
            let mut inner = &all[0];
            while let Expr::Derivative(v, b) = inner {
                vars.push(v.clone());
                inner = b;
            }
            let Expr::Var(f) = inner else {
                return Err(
                    "Solve can only take partial derivatives of a defined function at a point"
                        .into(),
                );
            };
            let Some((params, body)) = defs.function(f) else {
                return Err(format!("{f} isn't defined as a function"));
            };
            let point = &all[1..];
            if params.len() != point.len() {
                return Err(format!("{f} takes {} arguments", params.len()));
            }
            let mut s = convert(body, defs, depth + 1)?;
            for v in vars.iter().rev() {
                // x, y, z name F's first, second and third variables when F
                // uses other letters.
                let p = if params.contains(v) {
                    v.clone()
                } else {
                    match ["x", "y", "z"].iter().position(|w| w == v) {
                        Some(k) if k < params.len() => params[k].clone(),
                        _ => v.clone(),
                    }
                };
                s = super::diff::derivative(&s, &p);
            }
            let at: Vec<Sym> = point.iter().map(c).collect::<Result<_, _>>()?;
            substitute(&s, params, &at)
        }
        Expr::Apply(name, args) => {
            let args: Vec<Sym> = args.iter().map(c).collect::<Result<_, _>>()?;
            match defs.function(name) {
                Some((params, body)) => {
                    if params.len() != args.len() {
                        return Err(format!("{name} takes {} arguments", params.len()));
                    }
                    // A piecewise function at numbers: the piece whose
                    // condition holds there.
                    if let Expr::Piecewise(branches, otherwise) = body {
                        if args.iter().all(|a| a.is_constant()) {
                            let at =
                                |e: &Expr| -> Result<f64, String> {
                                    Ok(substitute(&convert(e, defs, depth + 1)?, params, &args)
                                        .value())
                                };
                            for (cond, value) in branches {
                                let mut holds = true;
                                for (k, rel) in cond.relations.iter().enumerate() {
                                    let (l, r) =
                                        (at(&cond.operands[k])?, at(&cond.operands[k + 1])?);
                                    let tol = 1e-12 * (1.0 + l.abs() + r.abs());
                                    holds &= match rel {
                                        Relation::Eq => (l - r).abs() <= tol,
                                        Relation::Lt => l < r - tol,
                                        Relation::Gt => l > r + tol,
                                        Relation::Le => l <= r + tol,
                                        Relation::Ge => l >= r - tol,
                                    };
                                }
                                if holds {
                                    let v = convert(value, defs, depth + 1)?;
                                    let point: Vec<String> =
                                        args.iter().map(super::latex::latex).collect();
                                    note(
                                        format!(
                                            "At $({})$ the piece of ${}$ that holds is the one for which its condition is true",
                                            point.join(","),
                                            super::latex::name(name)
                                        ),
                                        format!(
                                            "{}={}",
                                            super::latex::name(name),
                                            super::latex::latex(&v)
                                        ),
                                    );
                                    return Ok(substitute(&v, params, &args));
                                }
                            }
                            return match otherwise {
                                Some(o) => {
                                    let v = convert(o, defs, depth + 1)?;
                                    Ok(substitute(&v, params, &args))
                                }
                                None => Err(format!("{name} is undefined there")),
                            };
                        }
                    }
                    let body = convert(body, defs, depth + 1)?;
                    substitute(&body, params, &args)
                }
                None => match letter_call(name, &args, defs) {
                    Some(special) => special?,
                    // u(t − c), the unit step, when nothing defines u.
                    None if name == "u" && args.len() == 1 && !defs.is_var("u") => {
                        func(Func::Heaviside, args.into_iter().next().unwrap())
                    }
                    // a(x+1) is a times x+1 when a is not a function.
                    None if name.ends_with('_') => return Err(crate::subscripts::undefined(name)),
                    None if args.len() == 1 => mul2(var(name), args.into_iter().next().unwrap()),
                    None => return Err(format!("{name} isn't defined as a function")),
                },
            }
        }
        Expr::Factorial(a) => {
            let v = c(a)?;
            match v.as_q() {
                Some(q) if q.is_int() && (0..=30).contains(&q.n) => {
                    n((1..=q.n).product::<i128>().max(1))
                }
                _ => return Err("Solve only takes factorials of whole numbers up to 30".into()),
            }
        }
        Expr::Derivative(v, body) => {
            let body = bare_function(body, defs)?;
            super::diff::derivative(&c(&body)?, v)
        }
        // δ'(x), and H'(x) = δ(x), when no row defines δ or H.
        Expr::Prime(name, k, args)
            if args.len() == 1
                && (name == "delta" || name == "H")
                && defs.function(name).is_none()
                && !defs.is_var(name) =>
        {
            let order = *k as usize - usize::from(name == "H");
            func(Func::Dirac(order.min(20) as u8), c(&args[0])?)
        }
        Expr::Prime(name, k, args) => {
            let Some((params, body)) = defs.function(name) else {
                return Err(format!("{name} isn't defined as a function"));
            };
            if params.len() != 1 || args.len() != 1 {
                return Err("Primes work on functions of one variable".into());
            }
            let mut body = convert(body, defs, depth + 1)?;
            if *k as usize > super::NTH_WRITE_OUT {
                body = super::nth::nth_derivative(
                    &body,
                    &params[0],
                    *k as usize,
                    &mut super::Steps::quiet(),
                )
                .ok_or("Solve can only take this many derivatives of sines, cosines, exponentials and polynomials")?;
            }
            for _ in 0..(*k).min(super::NTH_WRITE_OUT as u32 + 1) {
                if *k as usize > super::NTH_WRITE_OUT {
                    break;
                }
                body = super::diff::derivative(&body, &params[0]);
            }
            let at = c(&args[0])?;
            // 0/0 at the point (a factor that cancels in f itself): the
            // derivative's value there is its limit.
            let (_, bottom) = num_den(&body);
            if at.is_constant() && super::nice(&bottom.subs_var(&params[0], &at)).value() == 0.0 {
                return super::limits::finite_limit(
                    &body,
                    &params[0],
                    &at,
                    &mut super::Steps::quiet(),
                )
                .or_else(|| {
                    let exact = recognized_limit(&body, &params[0], at.value())?;
                    note(
                        format!(
                            "${}'$ is $\\frac{{0}}{{0}}$ at that point; its limit there matches ${}$ (recognized from the number, not derived)",
                            super::latex::name(name),
                            super::latex::latex(&exact)
                        ),
                        String::new(),
                    );
                    Some(exact)
                })
                .ok_or_else(|| {
                    format!("{name}' gives 0/0 at that point, and Solve couldn't take the limit there")
                });
            }
            substitute(&body, params, &[at])
        }
        Expr::Integral(v, lo, _, body) if is_indefinite(lo) => {
            let body = c(body)?;
            match super::integrate::antiderivative(&body, v, &mut super::Steps::quiet()) {
                Some(f) => super::nice(&f),
                None => return Err(no_antiderivative(&body, v)),
            }
        }
        Expr::Integral(v, lo, hi, body) => {
            if infinity(lo).is_some() || infinity(hi).is_some() {
                return Err("Solve can't use an integral to ∞ inside another expression".into());
            }
            if let Some(found) = step_integral(v, lo, hi, body, defs, depth) {
                return found;
            }
            let (lo, hi, body) = (c(lo)?, c(hi)?, c(body)?);
            let mut quiet = super::Steps::quiet();
            // Multiplied out first when that is what makes it integrable
            // (t cos t(sin t + t cos t) − … is t²).
            let found = super::integrate::antiderivative(&body, v, &mut quiet).or_else(|| {
                let spread = super::nice(&expand(&body));
                (spread != body)
                    .then(|| {
                        super::integrate::antiderivative(&spread, v, &mut super::Steps::quiet())
                    })
                    .flatten()
            });
            match found {
                Some(f) => sub(f.subs_var(v, &hi), f.subs_var(v, &lo)),
                None if lo.is_constant() && hi.is_constant() && body.names() == [v.clone()] => {
                    Sym::Real(crate::calculus::integrate(
                        &mut |t| body.at(v, t),
                        lo.value(),
                        hi.value(),
                    ))
                }
                None => return Err("This integral has no antiderivative Solve can find".into()),
            }
        }
        Expr::Repeat(Repeat::Sum, v, lo, hi, body) if infinity(hi) == Some(f64::INFINITY) => {
            geometric_series(v, &c(lo)?, &c(body)?)?
        }
        Expr::Repeat(kind, v, lo, hi, body) => {
            let (lo, hi) = (c(lo)?, c(hi)?);
            let (Some(a), Some(b)) = (lo.as_q(), hi.as_q()) else {
                // Σ_{k=a}^{n} of a polynomial in k (up to cubes), in closed
                // form: what an induction proof about the sum checks.
                let body = c(body)?;
                if let (Repeat::Sum, Some(a)) = (kind, lo.as_q().filter(|q| q.is_int())) {
                    let j = "\u{2}j";
                    let shifted = body.subs_var(v, &add2(var(j), n(a.n - 1)));
                    let count = add2(hi.clone(), n(1 - a.n));
                    if let Some(total) = super::nfold::power_sum(&shifted, j, &count) {
                        return Ok(total);
                    }
                }
                return Err("Solve needs whole-number bounds on a sum".into());
            };
            if !a.is_int() || !b.is_int() {
                return Err("Solve needs whole-number bounds on a sum".into());
            }
            if b.n - a.n > 500 {
                let body = c(body)?;
                return long_sum(*kind, v, a.n, b.n, &body)
                    .ok_or_else(|| "Solve only writes out sums of up to 500 terms; this one has no closed form it knows (a polynomial or geometric pattern in the index)".into());
            }
            let body = c(body)?;
            let items: Vec<Sym> = (a.n..=b.n).map(|k| body.subs_var(v, &n(k))).collect();
            let total = match kind {
                Repeat::Sum => add(items),
                Repeat::Product => mul(items),
            };
            // Exact numbers too big to add up (Σ (1/2)ᵏ to 100) would turn
            // into decimals: the closed form keeps them exact.
            let unwieldy = super::has_decimal(&total) || total.terms().len() > 12;
            if unwieldy && !super::has_decimal(&body) {
                if let Some(closed) = long_sum(*kind, v, a.n, b.n, &body) {
                    return Ok(closed);
                }
            }
            total
        }
        _ => return Err(UNSUPPORTED.into()),
    })
}

/// Puts arguments in for parameters all at once, so f(y, x) swaps them.
pub fn substitute(body: &Sym, params: &[String], args: &[Sym]) -> Sym {
    let temps: Vec<String> = (0..params.len()).map(|i| format!("\u{1}{i}")).collect();
    let mut out = body.clone();
    for (p, t) in params.iter().zip(&temps) {
        out = out.subs_var(p, &var(t));
    }
    for (t, a) in temps.iter().zip(args) {
        out = out.subs_var(t, a);
    }
    out
}

fn call(f: Builtin, mut args: Vec<Sym>) -> Result<Sym, String> {
    use Builtin as B;
    let one = |args: &mut Vec<Sym>| -> Result<Sym, String> {
        if args.len() == 1 {
            Ok(args.pop().unwrap())
        } else {
            Err(format!("{} takes one argument", f.name()))
        }
    };
    let unary = |g: Func, args: &mut Vec<Sym>| -> Result<Sym, String> { Ok(func(g, one(args)?)) };
    let recip = |g: Func, args: &mut Vec<Sym>| -> Result<Sym, String> {
        Ok(div(n(1), func(g, one(args)?)))
    };
    let of_recip = |g: Func, args: &mut Vec<Sym>| -> Result<Sym, String> {
        Ok(func(g, div(n(1), one(args)?)))
    };
    match f {
        B::Sin => unary(Func::Sin, &mut args),
        B::Cos => unary(Func::Cos, &mut args),
        B::Tan => unary(Func::Tan, &mut args),
        B::Csc => unary(Func::Csc, &mut args),
        B::Sec => unary(Func::Sec, &mut args),
        B::Cot => unary(Func::Cot, &mut args),
        B::Arcsin => unary(Func::Asin, &mut args),
        B::Arccos => unary(Func::Acos, &mut args),
        B::Arctan if args.len() == 1 => unary(Func::Atan, &mut args),
        B::Arccsc => of_recip(Func::Asin, &mut args),
        B::Arcsec => of_recip(Func::Acos, &mut args),
        B::Arccot => of_recip(Func::Atan, &mut args),
        B::Sinh => unary(Func::Sinh, &mut args),
        B::Cosh => unary(Func::Cosh, &mut args),
        B::Tanh => unary(Func::Tanh, &mut args),
        B::Csch => recip(Func::Sinh, &mut args),
        B::Sech => recip(Func::Cosh, &mut args),
        B::Coth => recip(Func::Tanh, &mut args),
        B::Arcsinh => unary(Func::Asinh, &mut args),
        B::Arccosh => unary(Func::Acosh, &mut args),
        B::Arctanh => unary(Func::Atanh, &mut args),
        B::Ln => unary(Func::Ln, &mut args),
        B::Log => unary(Func::Log, &mut args),
        B::LogBase if args.len() == 2 => {
            let x = args.pop().unwrap();
            let base = args.pop().unwrap();
            if base.is_int(10) {
                Ok(func(Func::Log, x))
            } else {
                Ok(div(func(Func::Ln, x), func(Func::Ln, base)))
            }
        }
        B::Exp => Ok(exp(one(&mut args)?)),
        B::Sqrt => Ok(sqrt(one(&mut args)?)),
        B::Root if args.len() == 2 => {
            let x = args.pop().unwrap();
            let k = args.pop().unwrap();
            Ok(pow(x, div(n(1), k)))
        }
        B::Abs => unary(Func::Abs, &mut args),
        B::Sign => unary(Func::Sign, &mut args),
        B::Gamma => unary(Func::Gamma, &mut args),
        B::Digamma => unary(Func::Digamma, &mut args),
        B::Zeta => unary(Func::Zeta, &mut args),
        B::Erf => unary(Func::Erf, &mut args),
        B::Erfc => unary(Func::Erfc, &mut args),
        B::Erfi => unary(Func::Erfi, &mut args),
        B::Si => unary(Func::Si, &mut args),
        B::Ci => unary(Func::Ci, &mut args),
        B::Ei => unary(Func::Ei, &mut args),
        B::Li => unary(Func::LogInt, &mut args),
        B::LambertW => unary(Func::LambertW, &mut args),
        B::EllipticK => unary(Func::EllipticK, &mut args),
        B::EllipticE => unary(Func::EllipticE, &mut args),
        B::AiryAi => unary(Func::AiryAi, &mut args),
        B::AiryBi => unary(Func::AiryBi, &mut args),
        // B(a, b) = Γ(a)Γ(b)/Γ(a + b).
        B::Beta if args.len() == 2 => {
            let b = args.pop().unwrap();
            let a = args.pop().unwrap();
            Ok(div(
                mul2(func(Func::Gamma, a.clone()), func(Func::Gamma, b.clone())),
                func(Func::Gamma, add2(a, b)),
            ))
        }
        B::Polylog
            if args.len() == 2
                && args[0]
                    .as_q()
                    .is_some_and(|q| q.is_int() && (-20..=20).contains(&q.n)) =>
        {
            let x = args.pop().unwrap();
            let s = args.pop().unwrap().as_q().unwrap().n as i8;
            Ok(func(Func::Polylog(s), x))
        }
        B::BesselJ | B::BesselY | B::BesselI | B::BesselK | B::StruveH | B::StruveL
            if args.len() == 2
                && args[0]
                    .as_q()
                    .is_some_and(|q| q.n.abs() < 1000 && q.d < 1000) =>
        {
            let x = args.pop().unwrap();
            let o = Order::of(args.pop().unwrap().as_q().unwrap()).unwrap();
            let kind = match f {
                B::BesselJ => BesselKind::J,
                B::BesselY => BesselKind::Y,
                B::BesselI => BesselKind::I,
                B::StruveH => BesselKind::StruveH,
                B::StruveL => BesselKind::StruveL,
                _ => BesselKind::K,
            };
            Ok(func(Func::Bessel(kind, o), x))
        }
        // F(φ, k), E(φ, k), sn(u, k), …: exact while k² is a fraction.
        B::EllipticF
        | B::EllipticEInc
        | B::EllipticPi
        | B::JacobiSn
        | B::JacobiCn
        | B::JacobiDn
            if args.len() == 2 && modulus_param(&args[1]).is_some() =>
        {
            let m = modulus_param(&args[1]).unwrap();
            let x = args.swap_remove(0);
            let f = match f {
                B::EllipticF => Func::EllipticF(m),
                B::EllipticEInc => Func::EllipticEInc(m),
                B::EllipticPi => Func::EllipticPi(m),
                B::JacobiSn => Func::Jacobi(JacobiKind::Sn, m),
                B::JacobiCn => Func::Jacobi(JacobiKind::Cn, m),
                _ => Func::Jacobi(JacobiKind::Dn, m),
            };
            Ok(func(f, x))
        }
        B::EllipticPiInc
            if args.len() == 3
                && modulus_param(&args[2]).is_some()
                && args[0].as_q().and_then(Order::of).is_some() =>
        {
            let m = modulus_param(&args[2]).unwrap();
            let nn = Order::of(args[0].as_q().unwrap()).unwrap();
            Ok(func(Func::EllipticPiInc(nn, m), args.swap_remove(1)))
        }
        B::Dirac if args.len() == 1 => unary(Func::Dirac(0), &mut args),
        B::Dirac
            if args.len() == 2
                && args[1]
                    .as_q()
                    .is_some_and(|q| q.is_int() && (0..=20).contains(&q.n)) =>
        {
            let k = args.pop().unwrap().as_q().unwrap().n as u8;
            Ok(func(Func::Dirac(k), args.pop().unwrap()))
        }
        B::Heaviside => unary(Func::Heaviside, &mut args),
        B::FresnelS => unary(Func::FresnelS, &mut args),
        B::FresnelC => unary(Func::FresnelC, &mut args),
        // sinc x = sin(x)/x.
        B::Sinc => {
            let x = one(&mut args)?;
            Ok(div(func(Func::Sin, x.clone()), x))
        }
        // rect x = H(x + ½) − H(x − ½), tri x = (1 − |x|) rect(x/2).
        B::Rect => {
            let x = one(&mut args)?;
            Ok(sub(
                func(Func::Heaviside, add2(x.clone(), frac(1, 2))),
                func(Func::Heaviside, sub(x, frac(1, 2))),
            ))
        }
        B::Tri => {
            let x = one(&mut args)?;
            Ok(mul2(
                sub(n(1), func(Func::Abs, x.clone())),
                sub(
                    func(Func::Heaviside, add2(x.clone(), n(1))),
                    func(Func::Heaviside, sub(x, n(1))),
                ),
            ))
        }
        B::Kronecker if args.len() == 2 => {
            let (a, b) = (args[0].clone(), args[1].clone());
            if a == b {
                return Ok(n(1));
            }
            match (a.as_q(), b.as_q()) {
                (Some(p), Some(q)) => Ok(n(i128::from(p == q))),
                _ => Err("Solve works out δ_{mn} only once m and n are numbers".into()),
            }
        }
        B::GammaUpper | B::GammaLower
            if args.len() == 2
                && args[0]
                    .as_q()
                    .is_some_and(|q| q.n.abs() < 1000 && q.d < 1000) =>
        {
            let x = args.pop().unwrap();
            let s = args.pop().unwrap().as_q().unwrap();
            Ok(incomplete_gamma(s, x, f == B::GammaUpper))
        }
        B::Legendre | B::ChebyshevT | B::ChebyshevU | B::Hermite | B::Laguerre
            if args.len() == 2 =>
        {
            let x = args.pop().unwrap();
            let degree = args
                .pop()
                .unwrap()
                .as_q()
                .filter(|q| q.is_int() && (0..=60).contains(&q.n))
                .ok_or_else(|| {
                    format!(
                        "Solve writes out {} only for a whole-number degree up to 60",
                        f.name()
                    )
                })?;
            Ok(orthogonal(f, degree.n as usize, &x))
        }
        other => {
            // Whole-number functions of numbers still work: gcd(12, 18).
            if args.iter().all(Sym::is_constant) {
                let values: Vec<f64> = args.iter().map(Sym::value).collect();
                let v = other.eval(&values);
                // Special functions' values are almost never fractions, so
                // K(0.5) shows as a decimal, not 421437588703149/2.5·10¹⁴.
                if v.is_finite() && is_special(other) && v.fract() != 0.0 {
                    return Ok(Sym::Real(v));
                }
                if v.is_finite() {
                    return Ok(num_f64(v));
                }
            }
            Err(format!("Solve can't do algebra with {} yet", other.name()))
        }
    }
}

/// Γ(s, x) or γ(s, x) with s a fraction: elementary for whole s > 0,
/// Γ(n, x) = (n−1)! e^{−x} Σ_{k<n} xᵏ/k!, and through erf at s = ½.
fn incomplete_gamma(s: Q, x: Sym, upper: bool) -> Sym {
    if s.is_int() && (1..=12).contains(&s.n) {
        let terms: Vec<Sym> = (0..s.n)
            .map(|k| {
                let fact: i128 = (1..=k).product::<i128>().max(1);
                div(powi(x.clone(), k), n(fact))
            })
            .collect();
        let fact: i128 = (1..s.n).product::<i128>().max(1);
        let tail = mul(vec![n(fact), exp(neg(x.clone())), add(terms)]);
        return if upper { tail } else { sub(n(fact), tail) };
    }
    if s == Q::new(1, 2).unwrap() {
        let f = if upper { Func::Erfc } else { Func::Erf };
        return mul2(sqrt(pi()), func(f, sqrt(x)));
    }
    func(Func::GammaInc(Order::of(s).unwrap(), upper), x)
}

/// The orthogonal polynomial `f` of degree `deg` in x, written out by its
/// three-term recurrence.
fn orthogonal(f: Builtin, deg: usize, x: &Sym) -> Sym {
    use Builtin as B;
    let x = x.clone();
    let p1 = match f {
        B::ChebyshevU | B::Hermite => mul2(n(2), x.clone()),
        B::Laguerre => sub(n(1), x.clone()),
        _ => x.clone(),
    };
    if deg == 0 {
        return n(1);
    }
    let (mut a, mut b) = (n(1), expand(&p1));
    for k in 1..deg {
        let k = k as i128;
        let next = match f {
            B::Legendre => div(
                sub(
                    mul(vec![n(2 * k + 1), x.clone(), b.clone()]),
                    mul2(n(k), a.clone()),
                ),
                n(k + 1),
            ),
            B::ChebyshevT | B::ChebyshevU => sub(mul(vec![n(2), x.clone(), b.clone()]), a.clone()),
            B::Hermite => sub(
                mul(vec![n(2), x.clone(), b.clone()]),
                mul2(n(2 * k), a.clone()),
            ),
            _ => div(
                sub(
                    mul2(sub(n(2 * k + 1), x.clone()), b.clone()),
                    mul2(n(k), a.clone()),
                ),
                n(k + 1),
            ),
        };
        (a, b) = (b, expand(&next));
    }
    b
}

/// m = k² for a modulus k whose square is a fraction, such as 1/√2.
fn modulus_param(k: &Sym) -> Option<Order> {
    if !k.is_constant() {
        return None;
    }
    let m = mul2(k.clone(), k.clone()).as_q()?;
    (m.n.abs() < 100_000 && m.d < 100_000)
        .then(|| Order::of(m))
        .flatten()
}

fn is_special(f: Builtin) -> bool {
    use Builtin as B;
    matches!(
        f,
        B::Gamma
            | B::Digamma
            | B::Beta
            | B::Erf
            | B::Erfc
            | B::Erfi
            | B::Zeta
            | B::BesselJ
            | B::BesselY
            | B::BesselI
            | B::BesselK
            | B::AiryAi
            | B::AiryBi
            | B::Si
            | B::Ci
            | B::Ei
            | B::Li
            | B::LambertW
            | B::Polylog
            | B::EllipticK
            | B::EllipticE
            | B::EllipticF
            | B::EllipticEInc
            | B::EllipticPi
            | B::EllipticPiInc
            | B::StruveH
            | B::StruveL
            | B::JacobiSn
            | B::JacobiCn
            | B::JacobiDn
            | B::FresnelS
            | B::FresnelC
            | B::GammaUpper
            | B::GammaLower
    )
}

/// `L_{sub}(v)` or `L_s(v)` at the start of flattened LaTeX: the letter,
/// the subscript and the argument.
fn family_call(t: &str) -> Option<(String, String, String)> {
    let mut chars = t.char_indices();
    let (_, letter) = chars.next()?;
    if !letter.is_ascii_alphabetic() || !t[1..].starts_with('_') {
        return None;
    }
    let after = &t[2..];
    let (sub, rest) = if let Some(inner) = after.strip_prefix('{') {
        let close = inner.find('}')?;
        (&inner[..close], &inner[close + 1..])
    } else {
        let c = after.chars().next()?;
        (&after[..c.len_utf8()], &after[c.len_utf8()..])
    };
    let inner = rest.strip_prefix('(')?;
    let close = inner.find(')')?;
    Some((
        letter.to_string(),
        sub.to_owned(),
        inner[..close].to_owned(),
    ))
}

fn family_call_len(t: &str) -> usize {
    let after = &t[2..];
    let sub_len = if let Some(inner) = after.strip_prefix('{') {
        inner.find('}').map_or(0, |c| c + 2)
    } else {
        after.chars().next().map_or(0, char::len_utf8)
    };
    let rest = &after[sub_len..];
    2 + sub_len + rest.find(')').map_or(0, |c| c + 1)
}

/// The subscript `m-1` (or `m`, `m+2`) with m set to `value`.
fn index_value(sub: &str, m: &str, value: i128) -> Option<i128> {
    if sub == m {
        return Some(value);
    }
    let rest = sub.strip_prefix(m)?;
    let (sign, k) = if let Some(k) = rest.strip_prefix('+') {
        (1, k)
    } else {
        (-1, rest.strip_prefix('-')?)
    };
    Some(value + sign * k.parse::<i128>().ok()?)
}

/// The value a function heads to at a removable 0/0 point a, from both
/// sides (symmetric averages, Richardson twice), when both sides settle on
/// the same number.
pub(crate) fn removable_value(f: &Sym, v: &str, a: f64) -> Option<f64> {
    let avg = |h: f64| (f.at(v, a + h) + f.at(v, a - h)) / 2.0;
    let h = 2e-2 * a.abs().max(1.0);
    let (s1, s2) = (f.at(v, a + h / 8.0), f.at(v, a - h / 8.0));
    // Both one-sided values must be heading to the same place.
    if !(s1.is_finite() && s2.is_finite()) || (s1 - s2).abs() > 0.2 * (1.0 + s1.abs()) {
        return None;
    }
    let r1 = |h: f64| (4.0 * avg(h / 2.0) - avg(h)) / 3.0;
    let r2 = |h: f64| (16.0 * r1(h / 2.0) - r1(h)) / 15.0;
    let (x, y) = (r2(h), r2(h / 2.0));
    (x.is_finite() && (x - y).abs() < 1e-9 * (1.0 + y.abs())).then_some(y)
}

/// An exact value for a removable 0/0 point, recognized from the number.
pub(crate) fn recognized_limit(f: &Sym, v: &str, a: f64) -> Option<Sym> {
    let x = removable_value(f, v, a)?;
    let exact = if (x - x.round()).abs() < 1e-8 {
        n(x.round() as i128)
    } else {
        super::identify(x)?
    };
    ((exact.value() - x).abs() < 1e-8 * (1.0 + x.abs())).then_some(exact)
}
