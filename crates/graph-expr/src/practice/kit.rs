//! Small helpers the newer templates share: numbers written plainly,
//! expressions and equations to mark, and motion sampled by RK4.

use super::{Equations, Expr, Motion};

/// A decimal as typed: `2`, `0.5`, `-1.25` (no trailing zeros).
pub fn num(v: f64) -> String {
    if v == v.round() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// `+ 3` or `- 3` after something.
pub fn plus(v: f64) -> String {
    if v < 0.0 {
        format!("-{}", num(-v))
    } else {
        format!("+{}", num(v))
    }
}

/// `k·what`, written as a person would: `x`, `-x`, `3x`, `0.5x`.
pub fn times(k: f64, what: &str) -> String {
    if k == 1.0 {
        what.to_string()
    } else if k == -1.0 {
        format!("-{what}")
    } else {
        format!("{}{what}", num(k))
    }
}

/// `+ k·what` after something (nothing for 0).
pub fn plus_times(k: f64, what: &str) -> String {
    if k == 0.0 {
        String::new()
    } else if k < 0.0 {
        format!("-{}", times(-k, what))
    } else {
        format!("+{}", times(k, what))
    }
}

/// Rounded to 4 decimal places, as an answer shown in decimals.
pub fn dec(v: f64) -> String {
    let r = (v * 1e4).round() / 1e4;
    num(if r == 0.0 { 0.0 } else { r })
}

/// An expression to mark at sample points.
pub fn expr(vars: &[&str], latex: impl Into<String>, samples: &[&[f64]]) -> Expr {
    Expr {
        vars: vars.iter().map(|v| v.to_string()).collect(),
        latex: latex.into(),
        samples: samples.iter().map(|s| s.to_vec()).collect(),
        plus_c: false,
        tol: 1e-6,
    }
}

/// Sample times for a solution x(t).
pub const TS: [&[f64]; 5] = [&[0.3], &[0.75], &[1.3], &[2.1], &[3.4]];

/// Equations to mark, in unknown functions of `vars`.
pub fn eqs(eqs: &[String], unknowns: &[&str], vars: &[&str], consts: &[(&str, f64)]) -> Equations {
    Equations {
        eqs: eqs.to_vec(),
        unknowns: unknowns.iter().map(|u| u.to_string()).collect(),
        vars: vars.iter().map(|v| v.to_string()).collect(),
        consts: consts.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
        range: (-1.5, 1.5),
    }
}

/// Solves y' = f(t, y) from t0 to t1 by classic RK4 in `steps` steps,
/// keeping every state.
pub fn rk4(
    f: &dyn Fn(f64, &[f64]) -> Vec<f64>,
    y0: &[f64],
    t0: f64,
    t1: f64,
    steps: usize,
) -> (Vec<f64>, Vec<Vec<f64>>) {
    let h = (t1 - t0) / steps as f64;
    let mut ts = vec![t0];
    let mut ys = vec![y0.to_vec()];
    let mut y = y0.to_vec();
    let mut t = t0;
    let add = |a: &[f64], b: &[f64], k: f64| -> Vec<f64> {
        a.iter().zip(b).map(|(x, y)| x + k * y).collect()
    };
    for _ in 0..steps {
        let k1 = f(t, &y);
        let k2 = f(t + h / 2.0, &add(&y, &k1, h / 2.0));
        let k3 = f(t + h / 2.0, &add(&y, &k2, h / 2.0));
        let k4 = f(t + h, &add(&y, &k3, h));
        for i in 0..y.len() {
            y[i] += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
        t += h;
        ts.push(t);
        ys.push(y.clone());
    }
    (ts, ys)
}

/// The state at t1, by RK4 with many small steps.
pub fn rk4_at(f: &dyn Fn(f64, &[f64]) -> Vec<f64>, y0: &[f64], t0: f64, t1: f64) -> Vec<f64> {
    let steps = (((t1 - t0).abs() * 2000.0) as usize).max(2000);
    rk4(f, y0, t0, t1, steps).1.pop().unwrap()
}

/// Motion for the panel to play: about 400 frames of the components
/// `show` of the state, from 0 to `end`.
pub fn motion(
    picture: &'static str,
    params: Vec<f64>,
    names: &[&str],
    f: &dyn Fn(f64, &[f64]) -> Vec<f64>,
    y0: &[f64],
    end: f64,
    show: &[usize],
) -> Motion {
    let frames = 400;
    let sub = 10;
    let (ts, ys) = rk4(f, y0, 0.0, end, frames * sub);
    let keep = |i: &usize| i % sub == 0;
    Motion {
        picture,
        params,
        names: names.iter().map(|n| n.to_string()).collect(),
        t: ts
            .iter()
            .enumerate()
            .filter(|(i, _)| keep(i))
            .map(|(_, t)| round4(*t))
            .collect(),
        series: show
            .iter()
            .map(|&k| {
                ys.iter()
                    .enumerate()
                    .filter(|(i, _)| keep(i))
                    .map(|(_, y)| round4(y[k]))
                    .collect()
            })
            .collect(),
    }
}

/// Motion from a formula for each quantity instead of a solver.
pub fn motion_of(
    picture: &'static str,
    params: Vec<f64>,
    names: &[&str],
    f: &dyn Fn(f64) -> Vec<f64>,
    end: f64,
) -> Motion {
    let frames = 400;
    let t: Vec<f64> = (0..=frames)
        .map(|i| end * i as f64 / frames as f64)
        .collect();
    let rows: Vec<Vec<f64>> = t.iter().map(|&t| f(t)).collect();
    let n = rows.first().map_or(0, Vec::len);
    Motion {
        picture,
        params,
        names: names.iter().map(|n| n.to_string()).collect(),
        t: t.iter().map(|t| round4(*t)).collect(),
        series: (0..n)
            .map(|k| rows.iter().map(|r| round4(r[k])).collect())
            .collect(),
    }
}

fn round4(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

/// Shown LaTeX without the leftovers of filling in numbers: `\frac{A}{1}`
/// is `A`, a coefficient 1 before a letter or function goes (`1x''`,
/// `e^{-1t}`, `1\sin`), and `+-` is `-`. Values never change.
pub fn tidy(s: &str) -> String {
    let s = unwrap_whole(&minus_minus(&single_brackets(&over_one(&braces(
        &spacing(s),
    )))));
    let s = s.replace("+-", "-").replace("+\\left(-", "+\\left(-");
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'1' && lone_one(&s, i) {
            i += 1;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `-\frac{-a}{b}` is `\frac{a}{b}` when the top is a single term.
fn minus_minus(s: &str) -> String {
    const PAT: &str = "-\\frac{-";
    let mut s = s.to_string();
    let mut from = 0;
    while let Some(k) = s[from..].find(PAT) {
        let at = from + k;
        let top = at + PAT.len();
        // The rest of the numerator, up to its closing brace.
        let mut d = 0i32;
        let mut end = None;
        let mut single = true;
        for (j, c) in s[top..].char_indices() {
            match c {
                '{' => d += 1,
                '}' if d == 0 => {
                    end = Some(top + j);
                    break;
                }
                '}' => d -= 1,
                '+' | '-' if d == 0 => single = false,
                _ => {}
            }
        }
        match end {
            Some(_) if single => {
                // The inner minus goes; the outer one becomes a plus,
                // which is not needed at the start or after a sign.
                s.replace_range(top - 1..top, "");
                let lead = s[..at].trim_end();
                let plain = lead.is_empty()
                    || lead.ends_with(['+', '=', '(', '{', ',', '&'])
                    || lead.ends_with("\\left(");
                s.replace_range(at..at + 1, if plain { "" } else { "+" });
                from = at;
            }
            _ => from = top,
        }
    }
    s
}

/// MathQuill shows nothing at all for `\,` `\;` `\:` `\!`, so they go
/// (a `\\` row break is kept).
fn spacing(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(ch) = rest.chars().next() {
        if rest.starts_with("\\\\") {
            out.push_str("\\\\");
            rest = &rest[2..];
            continue;
        }
        if ch == '\\' && rest[1..].starts_with([',', ';', ':', '!']) {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            rest = &rest[2..];
            continue;
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// MathQuill only reads set braces as `\left\{` … `\right\}`.
fn braces(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut rest = s;
    while let Some(ch) = rest.chars().next() {
        if rest.starts_with("\\{") || rest.starts_with("\\}") {
            let cmd = if rest.starts_with("\\{") {
                "\\left"
            } else {
                "\\right"
            };
            if !out.ends_with(cmd) {
                out.push_str(cmd);
            }
            out.push_str(&rest[..2]);
            rest = &rest[2..];
            continue;
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// `\left(A\right)` as the whole of the text is just `A`.
fn unwrap_whole(s: &str) -> String {
    if s.starts_with("\\left(") && s.ends_with("\\right)") && closing(s, 0) == Some(s.len() - 7) {
        s[6..s.len() - 7].to_string()
    } else {
        s.to_string()
    }
}

/// Whether the `1` at `i` is a coefficient that can go.
fn lone_one(s: &str, i: usize) -> bool {
    let before = s[..i].trim_end();
    if let Some(&p) = before.as_bytes().last() {
        if p.is_ascii_digit() || matches!(p, b'.' | b'_' | b'^' | b')' | b'\'' | b'!' | b'|') {
            return false;
        }
        // A letter just before is a product (i1x), except for a command.
        if p.is_ascii_alphabetic() {
            let word: String = before
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect();
            let at = before.len() - word.len();
            let function = matches!(
                word.chars().rev().collect::<String>().as_str(),
                "sin" | "cos" | "tan" | "sinh" | "cosh" | "ln"
            );
            if at > 0 && before.as_bytes()[at - 1] == b'\\' && !function {
                return false;
            }
        }
    }
    let rest = &s[i + 1..];
    let Some(&n) = rest.as_bytes().first() else {
        return false;
    };
    if n.is_ascii_alphabetic() {
        // Not 1e-5 or the start of a word in text.
        let word: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        return word.len() <= 2
            && !(n == b'e'
                && rest
                    .as_bytes()
                    .get(1)
                    .is_some_and(|c| c.is_ascii_digit() || *c == b'-'));
    }
    if n == b'\\' {
        const OK: [&str; 20] = [
            "sum", "int", "sin", "cos", "tan", "sinh", "cosh", "tanh", "ln", "log", "sqrt", "pi",
            "theta", "omega", "alpha", "beta", "lambda", "phi", "frac", "left(",
        ];
        let word: String = rest[1..]
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        let word = if word == "left" && rest[1..].starts_with("left(") {
            "left(".to_string()
        } else {
            word
        };
        return OK.contains(&word.as_str());
    }
    false
}

/// `\left(\left(A\right)\right)` as `\left(A\right)`.
fn single_brackets(s: &str) -> String {
    const OPEN: &str = "\\left(\\left(";
    let mut s = s.to_string();
    let mut from = 0;
    while let Some(k) = s[from..].find(OPEN) {
        let at = from + k;
        let inner = at + 6;
        match closing(&s, inner) {
            Some(end)
                if s[end..].starts_with("\\right)\\right)") && closing(&s, at) == Some(end + 7) =>
            {
                s.replace_range(end..end + 7, "");
                s.replace_range(at..at + 6, "");
                from = at;
            }
            _ => from = at + 6,
        }
    }
    s
}

/// Where the `\right)` that closes the `\left(` at `at` starts.
fn closing(s: &str, at: usize) -> Option<usize> {
    let mut d = 0;
    let mut k = at;
    while k < s.len() {
        let r = &s[k..];
        if r.starts_with("\\left") {
            d += 1;
            k += 5;
        } else if r.starts_with("\\right") {
            d -= 1;
            if d == 0 {
                return Some(k);
            }
            k += 6;
        } else {
            k += r.chars().next().unwrap().len_utf8();
        }
    }
    None
}

/// `\frac{A}{1}` as `A`, bracketed when `A` is a sum.
fn over_one(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find("\\frac{") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 5..];
        let Some(top) = braced(after) else {
            out.push_str(&rest[at..]);
            return out;
        };
        let tail = &after[top.len() + 2..];
        if let Some(t) = tail.strip_prefix("{1}") {
            let inner = over_one(top);
            let sum = inner
                .char_indices()
                .skip(1)
                .any(|(k, c)| (c == '+' || c == '-') && depth(&inner[..k]) == 0);
            if sum {
                out.push_str(&format!("\\left({inner}\\right)"));
            } else {
                out.push_str(&inner);
            }
            rest = t;
        } else {
            out.push_str("\\frac");
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The inside of the `{…}` that `s` starts with.
fn braced(s: &str) -> Option<&str> {
    if !s.starts_with('{') {
        return None;
    }
    let mut d = 0;
    for (k, c) in s.char_indices() {
        match c {
            '{' => d += 1,
            '}' => {
                d -= 1;
                if d == 0 {
                    return Some(&s[1..k]);
                }
            }
            _ => {}
        }
    }
    None
}

fn depth(s: &str) -> i32 {
    let mut d = 0;
    let mut k = 0;
    while k < s.len() {
        let r = &s[k..];
        if r.starts_with('{') || r.starts_with("\\left") {
            d += 1;
        } else if r.starts_with('}') || r.starts_with("\\right") {
            d -= 1;
        }
        k += r.chars().next().unwrap().len_utf8();
    }
    d
}

/// [`tidy`] on the math between `$` signs of text.
pub fn tidy_text(s: &str) -> String {
    s.split('$')
        .enumerate()
        .map(|(k, part)| {
            if k % 2 == 1 {
                tidy(part)
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("$")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_plainly() {
        assert_eq!(num(2.0), "2");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(-1.25), "-1.25");
        assert_eq!(times(1.0, "x"), "x");
        assert_eq!(plus_times(-0.5, "x'"), "-0.5x'");
        assert_eq!(dec(2.718281828), "2.7183");
    }

    #[test]
    fn tidy_drops_leftover_ones() {
        assert_eq!(tidy("y'=-\\frac{-12}{12}"), "y'=\\frac{12}{12}");
        assert_eq!(
            tidy("\\mathcal{L}\\{y\\}=\\left\\{a\\right\\}"),
            "\\mathcal{L}\\left\\{y\\right\\}=\\left\\{a\\right\\}"
        );
        assert_eq!(tidy("-\\frac{-x+1}{2}"), "-\\frac{-x+1}{2}");
        assert_eq!(tidy("a+-\\frac{-3}{4}"), "a+\\frac{3}{4}");
        assert_eq!(
            tidy("\\left(1-\\cos\\left(2\\right)\\right)"),
            "1-\\cos\\left(2\\right)"
        );
        assert_eq!(
            tidy("\\left(x\\right)\\left(y\\right)"),
            "\\left(x\\right)\\left(y\\right)"
        );
        assert_eq!(tidy("1x''+1x'+1.25x=0"), "x''+x'+1.25x=0");
        assert_eq!(
            tidy("e^{-1t}\\sin\\left(1t\\right)"),
            "e^{-t}\\sin\\left(t\\right)"
        );
        assert_eq!(
            tidy("9.8\\left(t-\\frac{1-e^{-1t}}{1}\\right)"),
            "9.8\\left(t-\\left(1-e^{-t}\\right)\\right)"
        );
        assert_eq!(tidy("-\\frac{1}{1}e^{-0.5}"), "-e^{-0.5}");
        assert_eq!(
            tidy("x_{1}+10x+\\frac{1}{x}+2^{1}+0.1x+1\\cdot 5"),
            "x_{1}+10x+\\frac{1}{x}+2^{1}+0.1x+1\\cdot 5"
        );
        assert_eq!(tidy("3x^{2}y+-1ye^{-1xy}"), "3x^{2}y-ye^{-xy}");
        assert_eq!(tidy("\\cos(1x)=\\Re\\,e^{i1x}"), "\\cos(x)=\\Re e^{ix}");
        assert_eq!(tidy("1+1i"), "1+i");
        assert_eq!(
            tidy("\\sin\\left(\\left(x-2t\\right)\\right)"),
            "\\sin\\left(x-2t\\right)"
        );
        assert_eq!(
            tidy("x=\\left(\\left(a\\right)+\\left(b\\right)\\right)"),
            "x=\\left(\\left(a\\right)+\\left(b\\right)\\right)"
        );
        assert_eq!(subst("5e^{-0.5t}\\sin\\left(x\\right)+\\sin x+x^{2}-x", &[("t", "0.2"), ("x", "-1")]),
            "5e^{-0.5\\cdot 0.2}\\sin\\left(-1\\right)+\\sin \\left(-1\\right)+\\left(-1\\right)^{2}-\\left(-1\\right)");
        assert_eq!(
            subst("\\pi x+2y", &[("x", "\\frac{1}{2}"), ("y", "3")]),
            "\\pi \\cdot \\frac{1}{2}+2\\cdot 3"
        );
        assert_eq!(
            tidy_text("Factor out $x^{3}$ and let $x=1t$ in 1 kg."),
            "Factor out $x^{3}$ and let $x=t$ in 1 kg."
        );
    }

    #[test]
    fn rk4_is_accurate() {
        let y = rk4_at(&|_, y| vec![y[1], -y[0]], &[1.0, 0.0], 0.0, 2.0);
        assert!((y[0] - 2f64.cos()).abs() < 1e-10);
    }
}

/// `latex` with single-letter variables replaced (each in brackets), as
/// when putting numbers into a solution. Commands such as `\left` are
/// left alone.
pub fn subst(latex: &str, with: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let b = latex.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' {
            let n = latex[i + 1..]
                .bytes()
                .take_while(|c| c.is_ascii_alphabetic())
                .count()
                .max(1);
            out.push_str(&latex[i..i + 1 + n]);
            i += 1 + n;
            continue;
        }
        let c = latex[i..].chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            if let Some((_, v)) = with
                .iter()
                .find(|(name, _)| name.len() == 1 && name.starts_with(c))
            {
                let next = b.get(i + 1).copied();
                put_value(&mut out, v, next);
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// A value put in for a letter, bracketed only where it must be: after a
/// function name, when it is a sum, negative after a sign or before a
/// power, and with `\cdot` where the letter was multiplied.
fn put_value(out: &mut String, v: &str, next: Option<u8>) {
    let wrap = |out: &mut String| out.push_str(&format!("\\left({v}\\right)"));
    let negative = v.starts_with('-');
    let sum = v
        .char_indices()
        .skip(1)
        .any(|(k, c)| (c == '+' || c == '-') && depth(&v[..k]) == 0);
    let plain = !v.is_empty()
        && (v.bytes().all(|c| c.is_ascii_digit() || c == b'.')
            || (v.len() == 1 && v.as_bytes()[0].is_ascii_alphabetic()));
    if sum || (next == Some(b'^') && !plain) {
        wrap(out);
        return;
    }
    let before = out.trim_end();
    let prev = before.as_bytes().last().copied();
    // After a function name: sin(0.5), not sin·0.5.
    let word: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let command = !word.is_empty() && before[..before.len() - word.len()].ends_with('\\');
    if command
        && matches!(
            word.as_str(),
            "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" | "ln" | "log" | "exp" | "arctan"
        )
    {
        wrap(out);
        return;
    }
    let product =
        prev.is_some_and(|p| p.is_ascii_alphanumeric() || p == b'}' || p == b')' || p == b'.');
    if product {
        out.push_str("\\cdot ");
        if negative {
            wrap(out);
        } else {
            out.push_str(v);
        }
        return;
    }
    if negative && matches!(prev, Some(b'+') | Some(b'-')) {
        wrap(out);
        return;
    }
    out.push_str(v);
}

/// Sample points (x, t) inside [0, len] × (0, …).
pub fn xt_samples(len: f64, ts: [f64; 4]) -> Vec<Vec<f64>> {
    [0.13, 0.37, 0.61, 0.88]
        .iter()
        .zip(ts)
        .map(|(f, t)| vec![f * len, t])
        .collect()
}

/// [`expr`] with the samples as a list.
pub fn expr_at(vars: &[&str], latex: impl Into<String>, samples: Vec<Vec<f64>>) -> Expr {
    Expr {
        vars: vars.iter().map(|v| v.to_string()).collect(),
        latex: latex.into(),
        samples,
        plus_c: false,
        tol: 1e-6,
    }
}
