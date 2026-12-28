//! Marking the parts of a problem that aren't one number: expressions
//! (compared at sample points, so any equal form counts), equations
//! (compared as the same equations, however rearranged or scaled), and
//! lines of working, each checked against what the part comes to.

use super::{agrees, answer_side, mark, Equations, Expr, Part, PartKind, Rng};
use crate::{analyze, RowInput, Value};

/// What marking one part says.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mark {
    pub right: bool,
    /// The typed answer's value, for a number.
    pub value: Option<f64>,
    /// Why it couldn't be marked.
    pub problem: Option<String>,
    /// More about a wrong answer: where it differs.
    pub note: Option<String>,
}

/// What checking one line of working says: right, wrong, or nothing to
/// compare (None), with why.
#[derive(Clone, Debug, PartialEq)]
pub struct StepMark {
    pub ok: Option<bool>,
    pub note: String,
}

/// Marks the typed answers (one per box) for a part.
pub fn mark_part(part: &Part, given: &[String]) -> Mark {
    let given: Vec<String> = given.iter().map(|g| braced_subscripts(g)).collect();
    let given = &given[..];
    match &part.kind {
        PartKind::Number(want) => {
            let m = mark(given.first().map(String::as_str).unwrap_or(""), *want);
            Mark {
                right: m.right,
                value: m.value,
                problem: m.problem,
                note: None,
            }
        }
        PartKind::Function(e) => mark_function(e, given.first().map(String::as_str).unwrap_or("")),
        PartKind::Equations(eq) => mark_equations(eq, given),
    }
}

// ---- Evaluating ---------------------------------------------------------------

fn rows_of(rows: &[String]) -> Vec<RowInput> {
    rows.iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.clone(),
            ..Default::default()
        })
        .collect()
}

/// The value of each row (None where it has none).
fn values(rows: &[String]) -> Vec<Result<f64, String>> {
    analyze(&rows_of(rows))
        .into_iter()
        .map(|r| match r.value {
            Some(Value::Number(v)) => Ok(v),
            Some(Value::Complex(re, im)) if im.abs() < 1e-9 * (1.0 + re.abs()) => Ok(re),
            _ => Err(r.error.unwrap_or_else(|| "it has no value".into())),
        })
        .collect()
}

fn args(vals: &[f64]) -> String {
    vals.iter()
        .map(|v| format!("{v}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// `expr` (in `vars`) and the right expression, at each sample.
fn sampled(e: &Expr, typed: &str) -> Result<Vec<(f64, f64)>, String> {
    let params = e.vars.join(",");
    let mut rows = vec![
        format!("P_{{ans}}\\left({params}\\right)={typed}"),
        format!("P_{{key}}\\left({params}\\right)={}", e.latex),
    ];
    for s in &e.samples {
        rows.push(format!("P_{{ans}}\\left({}\\right)", args(s)));
        rows.push(format!("P_{{key}}\\left({}\\right)", args(s)));
    }
    let vals = values(&rows);
    if let Err(why) = &vals[0] {
        if why != "it has no value" {
            return Err(why.clone());
        }
    }
    let mut out = Vec::new();
    for i in 0..e.samples.len() {
        let got = vals[2 + 2 * i].clone();
        let want = vals[3 + 2 * i]
            .clone()
            .map_err(|w| format!("the answer itself can't be evaluated ({w})"))?;
        match got {
            Ok(v) => out.push((v, want)),
            Err(why) => return Err(why),
        }
    }
    Ok(out)
}

/// Whether sampled values agree, and if not, the first sample that doesn't.
fn compare(e: &Expr, pairs: &[(f64, f64)]) -> Result<(), usize> {
    let scale = pairs
        .iter()
        .map(|p| p.1.abs())
        .fold(0.0, f64::max)
        .max(1e-3);
    let tol = e.tol.max(1e-7) * scale + 1e-9;
    let shift = if e.plus_c && !pairs.is_empty() {
        pairs[0].0 - pairs[0].1
    } else {
        0.0
    };
    for (i, (got, want)) in pairs.iter().enumerate() {
        if !got.is_finite() || (got - shift - want).abs() > tol {
            return Err(i);
        }
    }
    Ok(())
}

fn at(e: &Expr, i: usize) -> String {
    e.vars
        .iter()
        .zip(&e.samples[i])
        .map(|(v, x)| format!("${}={}$", v, round(*x)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn round(v: f64) -> String {
    let r = (v * 1e4).round() / 1e4;
    if r == 0.0 {
        "0".into()
    } else {
        format!("{r}")
    }
}

fn vars_text(vars: &[String]) -> String {
    match vars.len() {
        1 => format!("${}$", vars[0]),
        _ => {
            let (last, rest) = vars.split_last().unwrap();
            format!(
                "{} and ${last}$",
                rest.iter()
                    .map(|v| format!("${v}$"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }
}

fn mark_function(e: &Expr, given: &str) -> Mark {
    let typed = answer_side(given).trim();
    if typed.is_empty() {
        return Mark {
            problem: Some("Type an answer first.".into()),
            ..Mark::default()
        };
    }
    match sampled(e, typed) {
        Err(why) => Mark {
            problem: Some(format!(
                "That can't be worked out as an expression in {}: {why}",
                vars_text(&e.vars)
            )),
            ..Mark::default()
        },
        Ok(pairs) => match compare(e, &pairs) {
            Ok(()) => Mark {
                right: true,
                ..Mark::default()
            },
            Err(i) => Mark {
                right: false,
                note: Some(format!(
                    "At {} yours is {}{}.",
                    at(e, i),
                    round(pairs[i].0),
                    if e.plus_c {
                        ", which doesn't differ from the answer by a constant".to_string()
                    } else {
                        format!(" but it should be {}", round(pairs[i].1))
                    }
                )),
                ..Mark::default()
            },
        },
    }
}

// ---- Equations ----------------------------------------------------------------

/// A derivative of an unknown: which unknown, and the variables it is
/// differentiated by, sorted (empty for the unknown itself).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    unknown: usize,
    by: Vec<usize>,
}

/// Reads typed equations: each unknown and derivative becomes a plain
/// variable, so the engine can evaluate the equation at any state.
struct Reader<'a> {
    eq: &'a Equations,
    /// Unknowns, longest first, with their index.
    names: Vec<(usize, &'a str)>,
    slots: Vec<Slot>,
}

impl<'a> Reader<'a> {
    fn new(eq: &'a Equations) -> Reader<'a> {
        let mut names: Vec<(usize, &str)> = eq
            .unknowns
            .iter()
            .enumerate()
            .map(|(i, n)| (i, n.as_str()))
            .collect();
        names.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
        Reader {
            eq,
            names,
            slots: Vec::new(),
        }
    }

    fn slot(&mut self, unknown: usize, mut by: Vec<usize>) -> String {
        by.sort();
        let s = Slot { unknown, by };
        let i = match self.slots.iter().position(|x| *x == s) {
            Some(i) => i,
            None => {
                self.slots.push(s);
                self.slots.len() - 1
            }
        };
        format!("\\left(Z_{{s{i}}}\\right)")
    }

    fn var_slot(i: usize) -> String {
        format!("\\left(Z_{{v{i}}}\\right)")
    }

    fn var_index(&self, s: &str) -> Option<usize> {
        self.eq.vars.iter().position(|v| v == s)
    }

    /// The time-like variable primes differentiate by: t when there is
    /// one, else the only variable.
    fn prime_var(&self) -> usize {
        self.var_index("t").unwrap_or(0)
    }

    /// `(lhs)-(rhs)` with the unknowns read.
    fn residual(&mut self, latex: &str) -> Result<String, String> {
        let latex = latex.trim();
        let parts = split_top(latex, '=');
        let (l, r) = match parts.len() {
            1 => (parts[0], "0"),
            2 => (parts[0], parts[1]),
            _ => return Err("Write one equation per box, with one = sign.".into()),
        };
        if l.trim().is_empty() || r.trim().is_empty() {
            return Err("One side of the equation is empty.".into());
        }
        Ok(format!(
            "\\left({}\\right)-\\left({}\\right)",
            self.read(l)?,
            self.read(r)?
        ))
    }

    fn read(&mut self, s: &str) -> Result<String, String> {
        let b = s.as_bytes();
        let mut out = String::new();
        let mut i = 0;
        while i < b.len() {
            let rest = &s[i..];
            // A derivative as a fraction: dx/dt, ∂²u/∂x², or d/dt before it.
            if rest.starts_with("\\frac") {
                if let Some((text, used)) = self.fraction(rest)? {
                    out.push_str(&text);
                    i += used;
                    continue;
                }
            }
            if rest.starts_with("\\dot{") || rest.starts_with("\\ddot{") {
                let order = if rest.starts_with("\\ddot") { 2 } else { 1 };
                let open = rest.find('{').unwrap();
                if let Some((inner, used)) = group(&rest[open..]) {
                    if let Some(u) = self.unknown_named(inner.trim()) {
                        let by = vec![self.prime_var(); order];
                        out.push_str(&self.slot(u, by));
                        i += open + used;
                        i += self.skip_call(&s[i..]);
                        continue;
                    }
                }
            }
            if rest.starts_with("\\nabla^{2}")
                || rest.starts_with("\\nabla^2")
                || rest.starts_with("\\Delta ")
            {
                let n = if rest.starts_with("\\nabla^{2}") {
                    10
                } else if rest.starts_with("\\Delta ") {
                    7
                } else {
                    8
                };
                let after = &s[i + n..];
                let skip = after.len() - after.trim_start().len();
                if let Some((u, used)) = self.unknown_at(&after[skip..]) {
                    let space: Vec<usize> = (0..self.eq.vars.len())
                        .filter(|&v| self.eq.vars[v] != "t")
                        .collect();
                    let terms: Vec<String> =
                        space.iter().map(|&v| self.slot(u, vec![v, v])).collect();
                    out.push_str(&format!("\\left({}\\right)", terms.join("+")));
                    i += n + skip + used;
                    i += self.skip_call(&s[i..]);
                    continue;
                }
            }
            if let Some((u, used)) = self.unknown_at(rest) {
                i += used;
                // Primes.
                let mut primes = 0;
                while i < b.len() && b[i] == b'\'' {
                    primes += 1;
                    i += 1;
                }
                let mut by = vec![self.prime_var(); primes];
                // Subscripts naming variables: u_{xx}.
                if primes == 0 && i < b.len() && b[i] == b'_' {
                    let sub = &s[i + 1..];
                    let (inner, used) = if sub.starts_with('{') {
                        match group(sub) {
                            Some(g) => g,
                            None => ("", 0),
                        }
                    } else {
                        (
                            &sub[..sub.chars().next().map_or(0, char::len_utf8)],
                            sub.chars().next().map_or(0, char::len_utf8),
                        )
                    };
                    let letters: Vec<Option<usize>> = inner
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .map(|c| self.var_index(&c.to_string()))
                        .collect();
                    if !letters.is_empty() && letters.iter().all(Option::is_some) {
                        by = letters.into_iter().flatten().collect();
                        i += 1 + used;
                    }
                }
                i += self.skip_call(&s[i..]);
                out.push_str(&self.slot(u, by));
                continue;
            }
            if rest.starts_with("\\operatorname{")
                || rest.starts_with("\\mathrm{")
                || rest.starts_with("\\text{")
            {
                let open = rest.find('{').unwrap();
                let used = group(&rest[open..]).map_or(rest.len() - open, |g| g.1);
                out.push_str(&rest[..open + used]);
                i += open + used;
                continue;
            }
            if b[i] == b'\\' {
                // A command, whole: \sin, \left, \cdot; or \, \{ and so on.
                let name_len = rest[1..]
                    .bytes()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .count();
                let len = if name_len == 0 {
                    2.min(rest.len())
                } else {
                    1 + name_len
                };
                let cmd = &rest[..len];
                if let Some(v) = self.var_index(cmd) {
                    out.push_str(&Self::var_slot(v));
                } else {
                    out.push_str(cmd);
                }
                i += len;
                continue;
            }
            let c = rest.chars().next().unwrap();
            if c.is_ascii_alphabetic() {
                if let Some(v) = self.var_index(&c.to_string()) {
                    out.push_str(&Self::var_slot(v));
                    i += 1;
                    continue;
                }
            }
            out.push(c);
            i += c.len_utf8();
        }
        Ok(out)
    }

    /// The unknown named exactly `s`.
    fn unknown_named(&self, s: &str) -> Option<usize> {
        self.names.iter().find(|(_, n)| *n == s).map(|(i, _)| *i)
    }

    /// The unknown at the start of `s`, and its length.
    fn unknown_at(&self, s: &str) -> Option<(usize, usize)> {
        for (i, n) in &self.names {
            if let Some(after) = s.strip_prefix(n) {
                // A command name must end there: \theta, not \thetaa.
                if n.starts_with('\\') && after.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    continue;
                }
                return Some((*i, n.len()));
            }
        }
        None
    }

    /// The length of a following `(t)` or `(x,t)` naming the variables.
    fn skip_call(&self, s: &str) -> usize {
        let (open, close) = if s.starts_with("\\left(") {
            ("\\left(", "\\right)")
        } else if s.starts_with('(') {
            ("(", ")")
        } else {
            return 0;
        };
        let Some(end) = s.find(close) else {
            return 0;
        };
        let inner: String = s[open.len()..end]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let all_vars = inner.split(',').all(|p| self.var_index(p).is_some());
        if all_vars && !inner.is_empty() {
            end + close.len()
        } else {
            0
        }
    }

    /// A derivative written as a fraction, with how much of `s` it took.
    fn fraction(&mut self, s: &str) -> Result<Option<(String, usize)>, String> {
        let body = &s[5..];
        let Some((num, n1)) = group(body) else {
            return Ok(None);
        };
        let Some((den, n2)) = group(&body[n1..]) else {
            return Ok(None);
        };
        let num = num.trim();
        let d = if num.starts_with("\\partial") {
            "\\partial"
        } else if num.starts_with('d') {
            "d"
        } else {
            return Ok(None);
        };
        let mut rest = num[d.len()..].trim_start();
        // The order on top: d^{2}, \partial^2.
        if let Some(r) = rest.strip_prefix('^') {
            let (_, used) = power(r);
            rest = r[used..].trim_start();
        }
        // The variables underneath: dt^{2}, \partial x\partial y.
        let mut by = Vec::new();
        let mut den = den.trim();
        while !den.is_empty() {
            let Some(r) = den.strip_prefix(d) else {
                return Ok(None);
            };
            let r = r.trim_start();
            let (var, used) = if r.starts_with('\\') {
                let n = r[1..]
                    .bytes()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .count();
                (&r[..1 + n], 1 + n)
            } else {
                match r.chars().next() {
                    Some(c) => (&r[..c.len_utf8()], c.len_utf8()),
                    None => return Ok(None),
                }
            };
            let Some(v) = self.var_index(var) else {
                return Ok(None);
            };
            let mut r = r[used..].trim_start();
            let mut times = 1;
            if let Some(p) = r.strip_prefix('^') {
                let (k, used) = power(p);
                times = k;
                r = p[used..].trim_start();
            }
            for _ in 0..times {
                by.push(v);
            }
            den = r;
        }
        if by.is_empty() {
            return Ok(None);
        }
        let used = 5 + n1 + n2;
        if rest.is_empty() {
            // d/dt with the unknown after it.
            let after = &s[used..];
            let skip = after.len() - after.trim_start().len();
            let after = &after[skip..];
            let (inner, extra) = if after.starts_with("\\left(") {
                match after.find("\\right)") {
                    Some(e) => (&after[6..e], e + 7),
                    None => return Ok(None),
                }
            } else {
                (after, 0)
            };
            let Some((u, n)) = self.unknown_at(inner.trim_start()) else {
                return Ok(None);
            };
            if extra > 0 {
                return Ok(Some((self.slot(u, by), used + skip + extra)));
            }
            let mut total = used + skip + n;
            total += self.skip_call(&s[total..]);
            return Ok(Some((self.slot(u, by), total)));
        }
        let Some((u, n)) = self.unknown_at(rest) else {
            return Ok(None);
        };
        let tail = rest[n..].trim();
        if !tail.is_empty() && self.skip_call(tail) != tail.len() {
            return Ok(None);
        }
        Ok(Some((self.slot(u, by), used)))
    }
}

/// The text inside a `{…}` group at the start of `s`, and the group's
/// length with its braces.
fn group(s: &str) -> Option<(&str, usize)> {
    if !s.starts_with('{') {
        return None;
    }
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[1..i], i + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// A power after `^`: `{2}` or `2`, as a whole number, and its length.
fn power(s: &str) -> (usize, usize) {
    if let Some((inner, used)) = group(s) {
        (inner.trim().parse().unwrap_or(1), used)
    } else {
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        (s[..n].parse().unwrap_or(1), n)
    }
}

/// `s` split at `sep` outside brackets.
pub(crate) fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if s[i..].starts_with("\\left") {
            depth += 1;
            i += 5;
            continue;
        }
        if s[i..].starts_with("\\right") {
            depth -= 1;
            i += 6;
            continue;
        }
        match c {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth -= 1,
            _ if c == sep as u8 && depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// The typed and right equations, read, ready to evaluate at any state.
struct System {
    consts: Vec<String>,
    mine: Vec<String>,
    key: Vec<String>,
    vars: usize,
    slots: Vec<Slot>,
    range: (f64, f64),
}

impl System {
    fn new(eq: &Equations, typed: &[String]) -> Result<System, String> {
        let mut reader = Reader::new(eq);
        let mut mine = Vec::new();
        for (i, t) in typed.iter().enumerate() {
            mine.push(reader.residual(t).map_err(|e| {
                if typed.len() == 1 {
                    e
                } else {
                    format!("Equation {}: {e}", i + 1)
                }
            })?);
        }
        let mut key = Vec::new();
        for t in &eq.eqs {
            key.push(reader.residual(t)?);
        }
        Ok(System {
            consts: eq
                .consts
                .iter()
                .map(|(name, v)| format!("{name}={v}"))
                .collect(),
            mine,
            key,
            vars: eq.vars.len(),
            slots: reader.slots,
            range: eq.range,
        })
    }

    /// Both sets of residuals at a state.
    fn at(&self, vars: &[f64], slots: &[f64]) -> Result<(Vec<f64>, Vec<f64>), String> {
        let mut rows = self.consts.clone();
        for (v, x) in vars.iter().enumerate() {
            rows.push(format!("Z_{{v{v}}}={x}"));
        }
        for (s, x) in slots.iter().enumerate() {
            rows.push(format!("Z_{{s{s}}}={x}"));
        }
        let base = rows.len();
        rows.extend(self.mine.iter().cloned());
        rows.extend(self.key.iter().cloned());
        let vals = values(&rows);
        let mut a = Vec::new();
        for (i, v) in vals[base..base + self.mine.len()].iter().enumerate() {
            match v {
                Ok(x) if x.is_finite() => a.push(*x),
                Ok(_) => return Err(format!("Equation {} can't be worked out here.", i + 1)),
                Err(e) => {
                    return Err(if self.mine.len() == 1 {
                        format!("It can't be read: {e}.")
                    } else {
                        format!("Equation {} can't be read: {e}.", i + 1)
                    })
                }
            }
        }
        let mut b = Vec::new();
        for v in &vals[base + self.mine.len()..] {
            match v {
                Ok(x) => b.push(*x),
                Err(e) => return Err(format!("the right equations can't be read ({e})")),
            }
        }
        Ok((a, b))
    }

    /// The highest derivative of each unknown in the right equations: what
    /// they are solved for (in time, when there is time).
    fn tops(&self, eq: &Equations) -> Option<Vec<usize>> {
        let time = eq.vars.iter().position(|v| v == "t").unwrap_or(0);
        let mut tops = Vec::new();
        for u in 0..eq.unknowns.len() {
            let best = self
                .slots
                .iter()
                .enumerate()
                .filter(|(_, s)| s.unknown == u && self.in_key(s))
                .max_by_key(|(_, s)| (s.by.iter().filter(|&&v| v == time).count(), s.by.len()))
                .map(|(i, _)| i);
            if let Some(b) = best {
                if !self.slots[b].by.is_empty() {
                    tops.push(b);
                }
            }
        }
        (tops.len() == self.key.len()).then_some(tops)
    }

    fn in_key(&self, s: &Slot) -> bool {
        let i = self.slots.iter().position(|x| x == s).unwrap();
        let name = format!("Z_{{s{i}}}");
        self.key.iter().any(|k| k.contains(&name))
    }
}

/// A state where the right equations hold: the other values at random,
/// the highest derivatives solved for by Newton's method.
fn on_solution(
    sys: &System,
    tops: &[usize],
    rng: &mut Rng,
) -> Result<Option<(Vec<f64>, Vec<f64>)>, String> {
    let vars: Vec<f64> = (0..sys.vars).map(|_| rng.real(0.15, 1.85)).collect();
    let mut slots: Vec<f64> = (0..sys.slots.len())
        .map(|_| rng.real(sys.range.0, sys.range.1))
        .collect();
    for &t in tops {
        slots[t] = 0.0;
    }
    let n = tops.len();
    for _ in 0..8 {
        let (_, r) = sys.at(&vars, &slots)?;
        let size = r.iter().map(|x| x.abs()).fold(0.0, f64::max);
        if size < 1e-12 {
            return Ok(Some((vars, slots)));
        }
        let mut jac = vec![vec![0.0; n + 1]; n];
        for (j, &t) in tops.iter().enumerate() {
            let h = 1e-5 * (1.0 + slots[t].abs());
            let mut s2 = slots.clone();
            s2[t] += h;
            let (_, r2) = sys.at(&vars, &s2)?;
            for i in 0..n {
                jac[i][j] = (r2[i] - r[i]) / h;
            }
        }
        for i in 0..n {
            jac[i][n] = -r[i];
        }
        let Some(step) = solve(jac) else {
            return Ok(None);
        };
        for (j, &t) in tops.iter().enumerate() {
            slots[t] += step[j];
        }
    }
    let (_, r) = sys.at(&vars, &slots)?;
    Ok((r.iter().all(|x| x.abs() < 1e-8)).then_some((vars, slots)))
}

/// How well typed equations agree with the right ones.
enum Agree {
    Right,
    /// These equations (counting from 1) don't hold where the right ones do.
    Wrong(Vec<usize>),
    /// Each holds, but together they don't fix the highest derivatives.
    Weak,
}

fn agree(eq: &Equations, typed: &[String]) -> Result<Agree, String> {
    let sys = System::new(eq, typed)?;
    let mut rng = Rng::new(0xC0FFEE);
    let Some(tops) = sys.tops(eq) else {
        return agree_by_fit(&sys, &mut rng);
    };
    let n = tops.len();
    let mut wrong = vec![false; sys.mine.len()];
    let mut weak = false;
    let mut good = 0;
    for _ in 0..40 {
        if good >= 6 {
            break;
        }
        let Some((vars, slots)) = on_solution(&sys, &tops, &mut rng)? else {
            continue;
        };
        good += 1;
        let (mine, _) = sys.at(&vars, &slots)?;
        // How big each typed residual gets when the state moves off the
        // solution, to judge what counts as zero.
        let mut jac = vec![vec![0.0; n]; sys.mine.len()];
        let mut size = vec![0.0f64; sys.mine.len()];
        for (j, &t) in tops.iter().enumerate() {
            let mut s2 = slots.clone();
            s2[t] += 1e-3;
            let (m2, _) = sys.at(&vars, &s2)?;
            for i in 0..sys.mine.len() {
                jac[i][j] = (m2[i] - mine[i]) / 1e-3;
                size[i] = size[i].max(jac[i][j].abs());
            }
        }
        for i in 0..sys.mine.len() {
            if mine[i].abs() > 1e-6 * size[i].max(1e-9) + 1e-10 || size[i] < 1e-9 {
                wrong[i] = true;
            }
        }
        if sys.mine.len() == n && !wrong.iter().any(|w| *w) {
            let norms: f64 = jac
                .iter()
                .map(|r| r.iter().map(|x| x * x).sum::<f64>().sqrt())
                .product();
            if det(jac).abs() < 1e-6 * norms {
                weak = true;
            }
        }
    }
    if good == 0 {
        return agree_by_fit(&sys, &mut rng);
    }
    let bad: Vec<usize> = wrong
        .iter()
        .enumerate()
        .filter(|(_, w)| **w)
        .map(|(i, _)| i + 1)
        .collect();
    Ok(if !bad.is_empty() {
        Agree::Wrong(bad)
    } else if weak {
        Agree::Weak
    } else {
        Agree::Right
    })
}

/// For equations not solved for derivatives (algebraic ones): each typed
/// equation must be a fixed mix of the right ones.
fn agree_by_fit(sys: &System, rng: &mut Rng) -> Result<Agree, String> {
    let count = 3 * sys.key.len().max(sys.mine.len()) + 4;
    let mut keys = Vec::new();
    let mut mine = Vec::new();
    for _ in 0..count {
        let vars: Vec<f64> = (0..sys.vars).map(|_| rng.real(0.15, 1.85)).collect();
        let slots: Vec<f64> = (0..sys.slots.len())
            .map(|_| rng.real(sys.range.0, sys.range.1))
            .collect();
        let (a, b) = sys.at(&vars, &slots)?;
        mine.push(a);
        keys.push(b);
    }
    let mut a = Vec::new();
    let mut bad = Vec::new();
    for i in 0..sys.mine.len() {
        let ys: Vec<f64> = mine.iter().map(|m| m[i]).collect();
        let (c, worst) = fit(&keys, &ys);
        if worst > 1e-6 || c.iter().all(|x| x.abs() < 1e-9) {
            bad.push(i + 1);
        }
        a.push(c);
    }
    if !bad.is_empty() {
        return Ok(Agree::Wrong(bad));
    }
    if a.len() == sys.key.len() {
        let norms: f64 = a
            .iter()
            .map(|r| r.iter().map(|x| x * x).sum::<f64>().sqrt())
            .product();
        if det(a).abs() < 1e-6 * norms {
            return Ok(Agree::Weak);
        }
    }
    Ok(Agree::Right)
}

/// Least squares: the coefficients c with `y ≈ Σ c_j x_j` over the
/// samples, and the largest misfit relative to the size of `y`.
fn fit(xs: &[Vec<f64>], ys: &[f64]) -> (Vec<f64>, f64) {
    let n = xs.first().map_or(0, Vec::len);
    let mut m = vec![vec![0.0; n + 1]; n];
    for (x, y) in xs.iter().zip(ys) {
        for i in 0..n {
            for j in 0..n {
                m[i][j] += x[i] * x[j];
            }
            m[i][n] += x[i] * y;
        }
    }
    let c = solve(m).unwrap_or_else(|| vec![0.0; n]);
    let scale = ys.iter().map(|y| y.abs()).fold(0.0, f64::max);
    let worst = xs
        .iter()
        .zip(ys)
        .map(|(x, y)| (y - x.iter().zip(&c).map(|(a, b)| a * b).sum::<f64>()).abs())
        .fold(0.0, f64::max);
    (c, worst / scale.max(1e-12))
}

/// Gaussian elimination with partial pivoting on an augmented matrix.
fn solve(mut m: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = m.len();
    for col in 0..n {
        let p = (col..n).max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))?;
        if m[p][col].abs() < 1e-300 {
            return None;
        }
        m.swap(col, p);
        for r in 0..n {
            if r != col {
                let f = m[r][col] / m[col][col];
                for c in col..=n {
                    m[r][c] -= f * m[col][c];
                }
            }
        }
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}

fn det(mut a: Vec<Vec<f64>>) -> f64 {
    let n = a.len();
    let mut d = 1.0;
    for col in 0..n {
        let Some(p) = (col..n).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs())) else {
            return 0.0;
        };
        if a[p][col] == 0.0 {
            return 0.0;
        }
        if p != col {
            a.swap(col, p);
            d = -d;
        }
        d *= a[col][col];
        for r in col + 1..n {
            let f = a[r][col] / a[col][col];
            for c in col..n {
                a[r][c] -= f * a[col][c];
            }
        }
    }
    d
}

fn mark_equations(eq: &Equations, given: &[String]) -> Mark {
    let mut typed: Vec<String> = given
        .iter()
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
        .collect();
    // Several equations in one box, between commas.
    if typed.len() == 1 && eq.eqs.len() > 1 {
        let parts: Vec<String> = split_top(&typed[0], ',')
            .into_iter()
            .map(|p| p.trim().trim_end_matches("\\ ").trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        typed = parts;
    }
    if typed.is_empty() {
        return Mark {
            problem: Some("Type the equation first.".into()),
            ..Mark::default()
        };
    }
    if typed.len() != eq.eqs.len() {
        return Mark {
            problem: Some(format!(
                "This needs {} equation{}; you have {}.",
                eq.eqs.len(),
                if eq.eqs.len() == 1 { "" } else { "s" },
                typed.len()
            )),
            ..Mark::default()
        };
    }
    let n = eq.eqs.len();
    match agree(eq, &typed) {
        Err(e) => Mark {
            problem: Some(format!(
                "{e} Write the unknowns as {} and their derivatives (with ′, subscripts or as fractions).",
                unknowns_text(eq)
            )),
            ..Mark::default()
        },
        Ok(Agree::Right) => Mark {
            right: true,
            ..Mark::default()
        },
        Ok(Agree::Wrong(bad)) => Mark {
            note: Some(if n == 1 {
                "That isn't the right equation: it doesn't hold where the right one does.".into()
            } else {
                format!(
                    "Equation{} {} {} hold for this system.",
                    if bad.len() == 1 { "" } else { "s" },
                    bad.iter()
                        .map(|w| w.to_string())
                        .collect::<Vec<_>>()
                        .join(" and "),
                    if bad.len() == 1 { "doesn't" } else { "don't" }
                )
            }),
            ..Mark::default()
        },
        Ok(Agree::Weak) => Mark {
            note: Some("Each equation holds, but together they say less than the system: one follows from the others.".into()),
            ..Mark::default()
        },
    }
}

fn unknowns_text(eq: &Equations) -> String {
    let list: Vec<String> = eq
        .unknowns
        .iter()
        .map(|u| format!("${}({})$", u, eq.vars.join(",")))
        .collect();
    list.join(", ")
}

// ---- Working ------------------------------------------------------------------

/// Checks lines of working for a part, each on its own: every side of a
/// line that can be worked out must come to what the part does.
/// `x_1` as `x_{1}`: the answer boxes leave out the braces of one-character
/// subscripts, and the reader names unknowns with them.
fn braced_subscripts(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '_' {
            if let Some(&n) = chars.peek() {
                if n.is_ascii_alphanumeric() {
                    chars.next();
                    out.push('{');
                    out.push(n);
                    out.push('}');
                }
            }
        }
    }
    out
}

pub fn check_steps(part: &Part, lines: &[String]) -> Vec<StepMark> {
    let lines: Vec<String> = lines.iter().map(|l| braced_subscripts(l)).collect();
    let lines = &lines[..];
    // A line that starts with = carries on from the one before it.
    let mut before: Option<String> = None;
    lines
        .iter()
        .map(|l| {
            let l = l.trim();
            let joined;
            let l = match (&before, l.starts_with('=')) {
                (Some(b), true) => {
                    joined = format!("{b}{l}");
                    joined.as_str()
                }
                _ => l,
            };
            if !l.is_empty() {
                before = split_top(l, '=')
                    .into_iter()
                    .map(str::trim)
                    .rfind(|s| !s.is_empty())
                    .map(str::to_owned);
            }
            if l.is_empty() {
                return StepMark {
                    ok: None,
                    note: String::new(),
                };
            }
            match &part.kind {
                PartKind::Equations(eq) => step_equation(eq, l),
                PartKind::Number(want) => step_sides(l, Some(*want), part.working.as_ref()),
                PartKind::Function(e) => {
                    step_sides(l, None, Some(part.working.as_ref().unwrap_or(e)))
                }
            }
        })
        .collect()
}

fn step_equation(eq: &Equations, line: &str) -> StepMark {
    match agree(eq, &[line.to_string()]) {
        Ok(Agree::Right) | Ok(Agree::Weak) => StepMark {
            ok: Some(true),
            note: "Holds for this system.".into(),
        },
        Ok(Agree::Wrong(_)) => StepMark {
            ok: Some(false),
            note: "This equation doesn't hold for the system.".into(),
        },
        Err(_) => StepMark {
            ok: None,
            note: "Can't read this line as an equation in the unknowns.".into(),
        },
    }
}

fn step_sides(line: &str, want: Option<f64>, f: Option<&Expr>) -> StepMark {
    let sides: Vec<&str> = split_top(line, '=')
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut checked = 0;
    // Number sides must agree with each other; a lone number that isn't
    // the answer may be a step on the way.
    let mut numbers: Vec<(&str, f64)> = Vec::new();
    for side in &sides {
        // A number?
        if want.is_some() {
            if let Ok(v) = values(&[side.to_string()]).remove(0) {
                if v.is_finite() {
                    checked += 1;
                    if let Some(&(first, u)) = numbers.first() {
                        if !agrees(v, u) {
                            return StepMark {
                                ok: Some(false),
                                note: format!("The sides differ: ${first}$ comes to {} but ${side}$ comes to {}.", round(u), round(v)),
                            };
                        }
                    }
                    numbers.push((side, v));
                    continue;
                }
            }
        }
        // An expression in the variables?
        if let Some(e) = f {
            if let Ok(pairs) = sampled(e, side) {
                checked += 1;
                if let Err(i) = compare(e, &pairs) {
                    return StepMark {
                        ok: Some(false),
                        note: format!(
                            "At {} ${side}$ is {}, but it should be {}.",
                            at(e, i),
                            round(pairs[i].0),
                            round(pairs[i].1)
                        ),
                    };
                }
            }
        }
    }
    if let (Some(want), Some(&(_, v))) = (want, numbers.first()) {
        if !agrees(v, want) {
            return if numbers.len() > 1 {
                StepMark {
                    ok: Some(true),
                    note: format!(
                        "Right: both sides come to {}. That isn't the answer yet.",
                        round(v)
                    ),
                }
            } else {
                StepMark {
                    ok: None,
                    note: format!(
                        "This comes to {}, which isn't the answer; fine if it's a step on the way.",
                        round(v)
                    ),
                }
            };
        }
    }
    if checked == 0 {
        StepMark {
            ok: None,
            note: "Nothing on this line can be worked out to compare.".into(),
        }
    } else {
        StepMark {
            ok: Some(true),
            note: "Still right.".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring() -> Equations {
        Equations {
            eqs: vec!["2x''+0.5x'+8x=3\\cos\\left(2t\\right)".into()],
            unknowns: vec!["x".into()],
            vars: vec!["t".into()],
            consts: vec![("m".into(), 2.0), ("k".into(), 8.0)],
            range: (-1.5, 1.5),
        }
    }

    fn eqs(e: &Equations, typed: &[&str]) -> Mark {
        mark_equations(e, &typed.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn same_equation_rearranged_or_scaled() {
        let e = spring();
        for ok in [
            "2x''+0.5x'+8x=3\\cos\\left(2t\\right)",
            "x''=\\frac{3\\cos\\left(2t\\right)-0.5x'-8x}{2}",
            "mx''\\left(t\\right)=-kx\\left(t\\right)-0.5x'\\left(t\\right)+3\\cos\\left(2t\\right)",
            "2\\frac{d^{2}x}{dt^{2}}+0.5\\frac{dx}{dt}+8x-3\\cos\\left(2t\\right)=0",
            "4\\ddot{x}+\\dot{x}+16x=6\\cos\\left(2t\\right)",
        ] {
            let m = eqs(&e, &[ok]);
            assert!(m.right, "{ok}: {m:?}");
        }
        for bad in [
            "2x''+0.5x'-8x=3\\cos\\left(2t\\right)",
            "2x''+8x=3\\cos\\left(2t\\right)",
            "2x''+0.5x'+8x=3\\sin\\left(2t\\right)",
        ] {
            let m = eqs(&e, &[bad]);
            assert!(!m.right && m.problem.is_none(), "{bad}: {m:?}");
        }
    }

    #[test]
    fn systems_in_any_mix() {
        let e = Equations {
            eqs: vec![
                "x_{1}''=-2x_{1}+x_{2}".into(),
                "x_{2}''=x_{1}-2x_{2}".into(),
            ],
            unknowns: vec!["x_{1}".into(), "x_{2}".into()],
            vars: vec!["t".into()],
            consts: vec![],
            range: (-1.5, 1.5),
        };
        assert!(eqs(&e, &["x_{2}''=x_{1}-2x_{2}", "x_{1}''+2x_{1}-x_{2}=0"]).right);
        // Sum and difference of the two are the same system.
        assert!(
            eqs(
                &e,
                &[
                    "x_{1}''+x_{2}''=-x_{1}-x_{2}",
                    "x_{1}''-x_{2}''=-3x_{1}+3x_{2}"
                ]
            )
            .right
        );
        // One in a single box, between commas.
        assert!(eqs(&e, &["x_{1}''=-2x_{1}+x_{2},x_{2}''=x_{1}-2x_{2}"]).right);
        let twice = eqs(&e, &["x_{1}''=-2x_{1}+x_{2}", "2x_{1}''=-4x_{1}+2x_{2}"]);
        // Solved for the second derivatives another way round.
        assert!(
            eqs(
                &e,
                &["x_{1}''=-2x_{1}+x_{2}", "x_{2}''=x_{1}''+3x_{1}-3x_{2}"]
            )
            .right
        );
        assert!(!twice.right, "{twice:?}");
        assert!(eqs(&e, &["x_{1}''=-2x_{1}+x_{2}"]).problem.is_some());
    }

    #[test]
    fn nonlinear_systems_solved_any_way() {
        // Double pendulum (equal masses and lengths, g/L = 5): Lagrange's
        // form against the same solved another way.
        let e = Equations {
            eqs: vec![
                "2\\theta_{1}''+\\theta_{2}''\\cos\\left(\\theta_{1}-\\theta_{2}\\right)+\\theta_{2}'^{2}\\sin\\left(\\theta_{1}-\\theta_{2}\\right)+10\\sin\\left(\\theta_{1}\\right)=0".into(),
                "\\theta_{2}''+\\theta_{1}''\\cos\\left(\\theta_{1}-\\theta_{2}\\right)-\\theta_{1}'^{2}\\sin\\left(\\theta_{1}-\\theta_{2}\\right)+5\\sin\\left(\\theta_{2}\\right)=0".into(),
            ],
            unknowns: vec!["\\theta_{1}".into(), "\\theta_{2}".into()],
            vars: vec!["t".into()],
            consts: vec![],
            range: (-1.5, 1.5),
        };
        let first = e.eqs[0].clone();
        let second = e.eqs[1].clone();
        assert!(eqs(&e, &[&second, &first]).right);
        // The first minus cos(θ1−θ2) times the second: θ2'' drops out.
        let combo = format!(
            "{}-\\cos\\left(\\theta_{{1}}-\\theta_{{2}}\\right)\\left({}\\right)=0",
            first.trim_end_matches("=0"),
            second.trim_end_matches("=0")
        );
        let m = eqs(&e, &[&combo, &second]);
        assert!(m.right, "{m:?}");
        assert!(
            !eqs(
                &e,
                &[&first, "\\theta_{2}''+5\\sin\\left(\\theta_{2}\\right)=0"]
            )
            .right
        );
    }

    #[test]
    fn greek_unknowns_and_pdes() {
        let e = Equations {
            eqs: vec!["\\theta''=-\\frac{g}{L}\\sin\\left(\\theta\\right)".into()],
            unknowns: vec!["\\theta".into()],
            vars: vec!["t".into()],
            consts: vec![("g".into(), 9.8), ("L".into(), 2.0)],
            range: (-1.5, 1.5),
        };
        assert!(eqs(&e, &["L\\theta''+g\\sin\\theta=0"]).right);
        assert!(!eqs(&e, &["\\theta''+4.9\\theta=0"]).right);
        let heat = Equations {
            eqs: vec!["u_{t}=3u_{xx}".into()],
            unknowns: vec!["u".into()],
            vars: vec!["x".into(), "t".into()],
            consts: vec![],
            range: (-1.5, 1.5),
        };
        for ok in [
            "\\frac{\\partial u}{\\partial t}=3\\frac{\\partial^{2}u}{\\partial x^{2}}",
            "u_t\\left(x,t\\right)-3u_{xx}\\left(x,t\\right)=0",
        ] {
            assert!(eqs(&heat, &[ok]).right, "{ok}");
        }
        assert!(!eqs(&heat, &["u_{t}=3u_{x}"]).right);
        let plane = Equations {
            eqs: vec!["u_{tt}=4\\left(u_{xx}+u_{yy}\\right)".into()],
            unknowns: vec!["u".into()],
            vars: vec!["x".into(), "y".into(), "t".into()],
            consts: vec![],
            range: (-1.5, 1.5),
        };
        assert!(eqs(&plane, &["u_{tt}=4\\nabla^{2}u"]).right);
        assert!(!eqs(&plane, &["u_{tt}=4u_{xx}"]).right);
    }

    fn expr(latex: &str, plus_c: bool) -> Expr {
        Expr {
            vars: vec!["x".into(), "t".into()],
            latex: latex.into(),
            samples: vec![vec![0.3, 0.1], vec![0.7, 0.5], vec![1.2, 0.9]],
            plus_c,
            tol: 1e-6,
        }
    }

    #[test]
    fn expressions_by_their_values() {
        let e = expr("e^{-t}\\sin\\left(\\pi x\\right)", false);
        assert!(mark_function(&e, "\\frac{\\sin\\left(\\pi x\\right)}{e^{t}}").right);
        assert!(mark_function(&e, "u\\left(x,t\\right)=e^{-t}\\sin\\left(\\pi x\\right)").right);
        let wrong = mark_function(&e, "e^{-2t}\\sin\\left(\\pi x\\right)");
        assert!(!wrong.right && wrong.note.is_some());
        assert!(mark_function(&e, "C+x").problem.is_some());
        let c = expr("x^{2}t", true);
        assert!(mark_function(&c, "x^{2}t+5").right);
    }

    #[test]
    fn subscripts_without_braces() {
        let eq = Equations {
            eqs: vec![
                "2x_{1}''=-4x_{1}+2x_{2}".into(),
                "2x_{2}''=2x_{1}-4x_{2}".into(),
            ],
            unknowns: vec!["x_{1}".into(), "x_{2}".into()],
            vars: vec!["t".into()],
            consts: vec![],
            range: (-1.5, 1.5),
        };
        let p = Part {
            label: String::new(),
            ask: String::new(),
            prefix: String::new(),
            answer: String::new(),
            kind: PartKind::Equations(eq),
            working: None,
        };
        let m = mark_part(&p, &["x_1''=-2x_1+x_2".into(), "x_2''=x_1-2x_2".into()]);
        assert!(m.right, "{m:?}");
        assert_eq!(
            braced_subscripts("u_t=u_{xx}+\\int_0^1"),
            "u_{t}=u_{xx}+\\int_{0}^1"
        );
    }

    #[test]
    fn working_line_by_line() {
        let p = Part {
            label: String::new(),
            ask: String::new(),
            prefix: String::new(),
            answer: "\\frac{1}{3}".into(),
            kind: PartKind::Number(1.0 / 3.0),
            working: None,
        };
        let marks = check_steps(
            &p,
            &[
                "\\int_{0}^{1}x^{2}dx".into(),
                "=\\frac{1}{3}-0".into(),
                "=\\frac{1}{2}".into(),
                "\\left[\\frac{x^3}{3}\\right]".into(),
            ],
        );
        assert_eq!(marks[0].ok, Some(true));
        assert_eq!(marks[1].ok, Some(true));
        assert_eq!(marks[2].ok, Some(false));
    }
}
