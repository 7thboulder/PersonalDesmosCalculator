//! Linear systems typed as rows, and rows of constants.

use super::*;

/// A whole or fractional number, exactly.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Frac(i128, i128);

impl Frac {
    pub(super) fn new(n: i128, d: i128) -> Option<Frac> {
        if d == 0 {
            return None;
        }
        fn gcd(a: i128, b: i128) -> i128 {
            if b == 0 {
                a.abs()
            } else {
                gcd(b, a % b)
            }
        }
        let g = gcd(n, d).max(1);
        let s = if d < 0 { -1 } else { 1 };
        Some(Frac(s * n / g, s * d / g))
    }
    pub(super) fn add(self, o: Frac) -> Option<Frac> {
        Frac::new(
            self.0
                .checked_mul(o.1)?
                .checked_add(o.0.checked_mul(self.1)?)?,
            self.1.checked_mul(o.1)?,
        )
    }
    pub(super) fn mul(self, o: Frac) -> Option<Frac> {
        Frac::new(self.0.checked_mul(o.0)?, self.1.checked_mul(o.1)?)
    }
    pub(super) fn is_zero(self) -> bool {
        self.0 == 0
    }
    /// `-3`, `\frac{3}{2}`, `-\frac{3}{2}`.
    pub(super) fn parse(t: &str) -> Option<Frac> {
        let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        let (sign, t) = match t.strip_prefix('-') {
            Some(r) => (-1, r.to_owned()),
            None => (1, t),
        };
        if let Ok(v) = t.parse::<i128>() {
            return Frac::new(sign * v, 1);
        }
        let inner = t.strip_prefix("\\frac{")?.strip_suffix('}')?;
        let (a, b) = inner.split_once("}{")?;
        Frac::new(sign * a.parse::<i128>().ok()?, b.parse::<i128>().ok()?)
    }
    pub(super) fn latex(self) -> String {
        if self.1 == 1 {
            format!("{}", self.0)
        } else if self.0 < 0 {
            format!("-\\frac{{{}}}{{{}}}", -self.0, self.1)
        } else {
            format!("\\frac{{{}}}{{{}}}", self.0, self.1)
        }
    }
}

/// `latex` with each letter `from` that stands alone (not part of a
/// command such as \left) replaced by `to`; `U\left(t\right)` counts as `U`.
pub(super) fn put_letter(latex: &str, from: char, to: &str) -> String {
    let call = format!("{from}\\left(t\\right)");
    let latex = latex.replace(&call, &from.to_string());
    let call = format!("{from}(t)");
    let latex = latex.replace(&call, &from.to_string());
    let mut out = String::new();
    let mut in_command = false;
    let mut after_sub = false;
    for c in latex.chars() {
        if c == '\\' {
            in_command = true;
            out.push(c);
            continue;
        }
        if in_command && c.is_ascii_alphabetic() {
            out.push(c);
            continue;
        }
        in_command = false;
        if c == from && !after_sub {
            out.push_str(to);
        } else {
            out.push(c);
        }
        after_sub = c == '_';
    }
    out
}

/// Rows `A′ = …, B′ = …, C′ = …` (three or more, linear with constant
/// coefficients, each starting at t = 0) replaced by `A(t) = …` rows: every
/// part of x′ = Mx solves p(D)u = 0 for the characteristic polynomial p of
/// M, starting from u⁽ᵏ⁾(0) = (Mᵏx(0))ᵤ.
pub(super) fn linear_system_rows(
    rows: &Value,
    id: u64,
    degrees: bool,
) -> (Value, Vec<symbolic::Step>) {
    use graph_expr::ast::{Expr, Statement};
    let none = || (rows.clone(), Vec::new());
    let Some(all) = rows.as_array() else {
        return none();
    };
    struct Part {
        id: u64,
        name: char,
        rhs: String,
        start: Option<Frac>,
    }
    let mut parts: Vec<Part> = Vec::new();
    for r in all {
        let (Some(rid), Some(l)) = (r["id"].as_u64(), r["latex"].as_str()) else {
            continue;
        };
        let Some((lhs, rhs)) = l.split_once('=') else {
            continue;
        };
        let lhs = lhs.trim();
        let head = lhs
            .strip_suffix("\\left(t\\right)")
            .or_else(|| lhs.strip_suffix("(t)"))
            .unwrap_or(lhs);
        let Some(name) = head.strip_suffix('\'') else {
            continue;
        };
        let mut cs = name.chars();
        let (Some(c), None) = (cs.next(), cs.next()) else {
            continue;
        };
        if !c.is_ascii_alphabetic() || "xyte".contains(c) {
            continue;
        }
        let start = seeds_latex(&r["seeds"]).and_then(|seeds| {
            let Ok(Statement::Expr(Expr::Point(t0, _))) = graph_expr::parse(&seeds) else {
                return None;
            };
            if *t0 != Expr::Num(0.0) {
                return None;
            }
            let inner = seeds.trim();
            let inner = inner
                .strip_prefix("\\left(")
                .and_then(|s| s.strip_suffix("\\right)"))
                .or_else(|| inner.strip_prefix('(').and_then(|s| s.strip_suffix(')')))?;
            Frac::parse(inner.split_once(',')?.1)
        });
        parts.push(Part {
            id: rid,
            name: c,
            rhs: rhs.trim().to_owned(),
            start,
        });
    }
    // Starting values typed as rows of their own: A(0) = 1.
    let mut used_rows: Vec<u64> = Vec::new();
    for r in all {
        let (Some(rid), Some(l)) = (r["id"].as_u64(), r["latex"].as_str()) else {
            continue;
        };
        for p in parts.iter_mut() {
            for form in [
                format!("{}\\left(0\\right)=", p.name),
                format!("{}(0)=", p.name),
            ] {
                if let Some(v) = l.trim().strip_prefix(form.as_str()).and_then(Frac::parse) {
                    if p.start.is_none() && rid != id {
                        p.start = Some(v);
                        used_rows.push(rid);
                    }
                }
            }
        }
    }
    let n = parts.len();
    if !(3..=4).contains(&n)
        || parts.iter().any(|p| p.start.is_none() || p.id == id)
        || (1..n).any(|k| parts[..k].iter().any(|q| q.name == parts[k].name))
    {
        return none();
    }
    // M, one column at a time: put in 1 for one part and 0 for the rest.
    let value = |rhs: &str, at: &[Frac]| -> Option<Frac> {
        let mut text = rhs.to_owned();
        for (p, v) in parts.iter().zip(at) {
            text = put_letter(&text, p.name, &format!("\\left({}\\right)", v.latex()));
        }
        if text
            .chars()
            .any(|c| c.is_ascii_alphabetic() && !"leftrighfacdotsq".contains(c))
        {
            // Letters other than the parts (t, a parameter): not constant.
            let cleaned = text
                .replace("\\left", "")
                .replace("\\right", "")
                .replace("\\frac", "")
                .replace("\\cdot", "")
                .replace("\\sqrt", "");
            if cleaned.chars().any(|c| c.is_ascii_alphabetic()) {
                return None;
            }
        }
        let r = reply_core(
            &json!([{"id": 1u64, "latex": text}]),
            1,
            &text,
            None,
            degrees,
        );
        let got = r["result"].as_str().filter(|_| r["error"].is_null())?;
        let exact = got.split("\\approx").next().unwrap_or(got);
        Frac::parse(exact.rsplit('=').next().unwrap_or(exact))
    };
    let zero = Frac(0, 1);
    let one = Frac(1, 1);
    let mut m = vec![vec![zero; n]; n];
    for (i, p) in parts.iter().enumerate() {
        if value(&p.rhs, &vec![zero; n]) != Some(zero) {
            return none();
        }
        let mut sum = zero;
        for j in 0..n {
            let mut unit = vec![zero; n];
            unit[j] = one;
            let Some(v) = value(&p.rhs, &unit) else {
                return none();
            };
            m[i][j] = v;
            sum = sum.add(v).unwrap_or(zero);
        }
        // Linear: all ones gives the row sum.
        if value(&p.rhs, &vec![one; n]) != Some(sum) {
            return none();
        }
    }
    let matmul = |a: &Vec<Vec<Frac>>, b: &Vec<Vec<Frac>>| -> Option<Vec<Vec<Frac>>> {
        let mut c = vec![vec![zero; n]; n];
        for i in 0..n {
            for j in 0..n {
                let mut s = zero;
                for k in 0..n {
                    s = s.add(a[i][k].mul(b[k][j])?)?;
                }
                c[i][j] = s;
            }
        }
        Some(c)
    };
    // Faddeev–LeVerrier: λⁿ + c₁λⁿ⁻¹ + … + cₙ.
    let mut coeffs = vec![one];
    let mut mk = vec![vec![zero; n]; n];
    for k in 1..=n {
        let mut next = matmul(&m, &mk).unwrap_or_default();
        if next.is_empty() {
            return none();
        }
        let prev = coeffs[k - 1];
        for (i, row) in next.iter_mut().enumerate() {
            row[i] = row[i].add(prev).unwrap_or(zero);
        }
        let am = matmul(&m, &next).unwrap_or_default();
        if am.is_empty() {
            return none();
        }
        let mut tr = zero;
        for (i, row) in am.iter().enumerate() {
            tr = tr.add(row[i]).unwrap_or(zero);
        }
        let Some(c) = tr
            .mul(Frac(-1, k as i128))
            .and_then(|c| Frac::new(c.0, c.1))
        else {
            return none();
        };
        coeffs.push(c);
        mk = next;
    }
    // u⁽ᵏ⁾(0) = (Mᵏ x(0))ᵤ.
    let x0: Vec<Frac> = parts.iter().map(|p| p.start.unwrap_or(zero)).collect();
    let mut derivs = vec![x0.clone()];
    for k in 1..n {
        let prev = &derivs[k - 1];
        let mut v = vec![zero; n];
        for i in 0..n {
            for j in 0..n {
                v[i] = v[i]
                    .add(m[i][j].mul(prev[j]).unwrap_or(zero))
                    .unwrap_or(zero);
            }
        }
        derivs.push(v);
    }
    let term = |c: Frac, body: &str, first: bool| -> String {
        if c.is_zero() {
            return String::new();
        }
        let sign = if c.0 < 0 {
            "-"
        } else if first {
            ""
        } else {
            "+"
        };
        let abs = Frac(c.0.abs(), c.1);
        let k = if abs == one && !body.is_empty() {
            String::new()
        } else {
            abs.latex()
        };
        format!("{sign}{k}{body}")
    };
    let mut poly = String::new();
    let mut ode = String::new();
    for (k, c) in coeffs.iter().enumerate() {
        let power = n - k;
        let lam = match power {
            0 => String::new(),
            1 => "\\lambda".to_owned(),
            p => format!("\\lambda^{{{p}}}"),
        };
        poly.push_str(&term(*c, &lam, poly.is_empty()));
        let y = format!("y{}", "'".repeat(power));
        ode.push_str(&term(*c, &y, ode.is_empty()));
    }
    let names: Vec<String> = parts.iter().map(|p| p.name.to_string()).collect();
    let matrix_rows: Vec<String> = m
        .iter()
        .map(|r| r.iter().map(|v| v.latex()).collect::<Vec<_>>().join("&"))
        .collect();
    let mut steps = vec![
        symbolic::Step {
            note: format!(
                "These rows are a linear system $u'=Mu$ for $u=({})$ with constant coefficients",
                names.join(",")
            ),
            latex: format!(
                "M=\\begin{{bmatrix}}{}\\end{{bmatrix}}",
                matrix_rows.join("\\\\")
            ),
        },
        symbolic::Step {
            note: "Each part solves the ODE of the characteristic polynomial $\\det(\\lambda I-M)$ (Cayley–Hamilton: $p(M)=0$)".into(),
            latex: format!("{poly}=0\\quad\\Rightarrow\\quad {}=0", ode.replace('y', "u")),
        },
        symbolic::Step {
            note: "Its starting derivatives come from $u^{(k)}(0)=M^{k}u(0)$".into(),
            latex: (0..n)
                .map(|k| {
                    format!(
                        "u{}(0)=\\left({}\\right)",
                        "'".repeat(k),
                        derivs[k].iter().map(|v| v.latex()).collect::<Vec<_>>().join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join(",\\quad "),
        },
    ];
    let mut defs: Vec<(u64, String)> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let ds: Vec<String> = (1..n).map(|k| derivs[k][i].latex()).collect();
        let row = json!([{
            "id": 1u64,
            "latex": format!("{ode}=0"),
            "seeds": format!("\\left(0,{}\\right)", derivs[0][i].latex()),
            "derivs": ds,
        }]);
        let r = reply_core(&row, 1, &format!("{ode}=0"), None, degrees);
        let Some(got) = r["result"].as_str().filter(|_| r["error"].is_null()) else {
            return none();
        };
        let Some(body) = got.trim().strip_prefix("y=") else {
            return none();
        };
        if body.contains('C') {
            return none();
        }
        let body = put_letter(body, 'x', "t");
        steps.push(symbolic::Step {
            note: format!("Solve it with ${}(0)$ and its derivatives", p.name),
            latex: format!("{}(t)={body}", p.name),
        });
        defs.push((p.id, format!("{}\\left(t\\right)={body}", p.name)));
    }
    let out: Vec<Value> = all
        .iter()
        .filter(|r| !r["id"].as_u64().is_some_and(|i| used_rows.contains(&i)))
        .map(|r| {
            let rid = r["id"].as_u64();
            match defs.iter().find(|(i, _)| Some(*i) == rid) {
                Some((i, d)) => json!({"id": *i, "latex": d}),
                None => r.clone(),
            }
        })
        .collect();
    (Value::Array(out), steps)
}

/// The names a row reads.
pub(super) fn names_read(latex: &str) -> Vec<String> {
    use graph_expr::ast::Statement;
    let mut out: Vec<String> = Vec::new();
    let mut add = |n: &str, _: bool| {
        if !out.iter().any(|o| o == n) {
            out.push(n.to_owned());
        }
    };
    match graph_expr::parse(latex) {
        Ok(Statement::Expr(e)) => e.visit_names(&mut add),
        Ok(Statement::Relation(a, _, b)) => {
            a.visit_names(&mut add);
            b.visit_names(&mut add);
        }
        _ => {}
    }
    out
}

/// `rows` with each row `name = …` that row `id` reads (directly or
/// through other such rows) and whose right side is a constant worked out
/// from the other rows (not a plain number, which Solve already puts in)
/// replaced by `name = value`, and the steps that say so.
pub(super) fn constant_rows(
    rows: &Value,
    id: u64,
    latex: &str,
    degrees: bool,
) -> (Value, Vec<symbolic::Step>) {
    use graph_expr::ast::{Expr, Relation, Statement};
    let Some(all) = rows.as_array() else {
        return (rows.clone(), Vec::new());
    };
    // Each candidate: (row index, name, right side).
    let mut candidates: Vec<(usize, String, String)> = Vec::new();
    for (k, r) in all.iter().enumerate() {
        if r["id"].as_u64() == Some(id) || r["matrix"].is_array() {
            continue;
        }
        let Some(l) = r["latex"].as_str() else {
            continue;
        };
        let Ok(Statement::Relation(Expr::Var(name), Relation::Eq, value)) = graph_expr::parse(l)
        else {
            continue;
        };
        if value.as_literal().is_some()
            || matches!(name.as_str(), "x" | "y" | "z" | "t" | "e" | "pi" | "i")
            || l.contains('\'') && symbolic::feed::is_ode(l)
        {
            continue;
        }
        let Some((_, rhs)) = l.split_once('=') else {
            continue;
        };
        candidates.push((k, name, rhs.trim().to_owned()));
    }
    if candidates.is_empty() {
        return (rows.clone(), Vec::new());
    }
    // The names row `id` needs, following the chain through candidates.
    let mut wanted = names_read(latex);
    let mut grew = true;
    while grew {
        grew = false;
        for (_, name, rhs) in &candidates {
            if wanted.contains(name) {
                for n in names_read(rhs) {
                    if !wanted.contains(&n) {
                        wanted.push(n);
                        grew = true;
                    }
                }
            }
        }
    }
    candidates.retain(|(_, name, _)| wanted.contains(name));
    // A name defined on two rows is ambiguous: leave it to Solve.
    let names: Vec<&String> = candidates.iter().map(|(_, n, _)| n).collect();
    if names
        .iter()
        .enumerate()
        .any(|(i, n)| names[..i].contains(n))
    {
        return (rows.clone(), Vec::new());
    }
    let mut current = all.clone();
    let mut steps = Vec::new();
    let mut left = candidates;
    // Work out those that read no other unresolved candidate first.
    for _ in 0..8 {
        if left.is_empty() {
            break;
        }
        let pending: Vec<String> = left.iter().map(|(_, n, _)| n.clone()).collect();
        let (ready, wait): (Vec<_>, Vec<_>) = left.into_iter().partition(|(_, name, rhs)| {
            names_read(rhs)
                .iter()
                .all(|n| n == name || !pending.contains(n))
        });
        if ready.is_empty() {
            break;
        }
        left = wait;
        for (k, name, _) in ready {
            let own = current[k].clone();
            let Some(row_id) = own["id"].as_u64() else {
                continue;
            };
            let Some(l) = own["latex"].as_str().map(str::to_owned) else {
                continue;
            };
            // Its value from the rows other than the one being solved.
            let without: Vec<Value> = current
                .iter()
                .filter(|r| r["id"].as_u64() != Some(id))
                .cloned()
                .collect();
            let reply = reply_core(&Value::Array(without), row_id, &l, None, degrees);
            // The value after the last `=` of the result: `√2c/2 = 5√2/2`
            // once the constants it reads are put in.
            let Some(result) = reply["result"]
                .as_str()
                .or(reply["answer"].as_str())
                .filter(|_| reply["error"].is_null())
            else {
                continue;
            };
            let exact = result.split("\\approx").next().unwrap_or(result).trim();
            let answer = exact.rsplit('=').next().unwrap_or(exact).trim().to_owned();
            if answer.is_empty() || answer.contains("\\text") {
                continue;
            }
            // Only a constant: no letters left.
            let Ok(Statement::Expr(e)) = graph_expr::parse(&answer) else {
                continue;
            };
            if !names_read(&answer)
                .iter()
                .all(|n| matches!(n.as_str(), "e" | "pi" | "i"))
            {
                continue;
            }
            let _ = e;
            steps.push(symbolic::Step {
                note: format!("Work out ${}$ on its row first", l),
                latex: format!(
                    "{}={answer}",
                    l.split_once('=').map_or("", |(a, _)| a).trim()
                ),
            });
            let mut row = own.clone();
            row["latex"] = Value::String(format!(
                "{}={answer}",
                l.split_once('=').map_or("", |(a, _)| a).trim()
            ));
            current[k] = row;
            let _ = &name;
        }
    }
    (Value::Array(current), steps)
}
