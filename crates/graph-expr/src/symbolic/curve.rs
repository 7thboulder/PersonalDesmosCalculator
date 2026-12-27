//! Curve analysis: everything a calculus course asks about the graph of a
//! function, worked out in one go. Domain and range, intercepts, symmetry
//! and period, where it increases and decreases, its local and absolute
//! extrema, concavity and inflection points, and its asymptotes and holes.
//! Implicit curves F(x, y) = G(x, y) get their symmetry, intercepts, dy/dx
//! and the points with horizontal and vertical tangents.
//!
//! The working goes in the steps under headings (notes that start with
//! [`HEADING`]); the findings come back as summary lines, each with a row
//! the graph can draw when there is one.

use super::extrema::{sampled_range, tidy_value};
use super::latex::{latex, name};
use super::limits::{worked_end, End};
use super::solve::{self, integer_name, Outcome};
use super::sym::*;
use super::{diff, nice, partial_derivative, poly, simplify_first, tidy, Steps, SummaryLine};

/// How far from 0 the intervals of an oscillating derivative are listed.
const NEAR: f64 = 12.0;

/// A step note starting with this is a section heading.
pub const HEADING: &str = "§ ";

/// Decimals cut to 6 significant figures, for reading: the rows keep them
/// in full.
pub(crate) fn short_decimals(latex: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = latex.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let starts = c.is_ascii_digit()
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric() && chars[i - 1] != '.');
        if starts {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                j += 1;
            }
            let num: String = chars[i..j].iter().collect();
            let digits = num.chars().filter(|d| d.is_ascii_digit()).count();
            if num.contains('.') && digits > 6 {
                if let Ok(v) = num.parse::<f64>() {
                    let shown = format!(
                        "{:.*}",
                        (5 - v.abs().log10().floor().max(0.0) as i32).max(0) as usize,
                        v
                    );
                    let shown = shown.trim_end_matches('0').trim_end_matches('.').to_owned();
                    out.push_str(&shown);
                    i = j;
                    continue;
                }
            }
            out.push_str(&num);
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn heading(st: &mut Steps, title: &str) {
    st.push(format!("{HEADING}{title}"), "");
}

fn line(label: &str, latex: impl Into<String>, row: Option<String>) -> SummaryLine {
    SummaryLine {
        label: label.into(),
        latex: latex.into(),
        row,
    }
}

fn point(a: &Sym, b: &Sym) -> String {
    format!("\\left({},{}\\right)", latex(a), latex(b))
}

fn points_row(ps: &[(Sym, Sym)]) -> Option<String> {
    if ps.is_empty()
        || ps.iter().any(|(a, b)| {
            a.names().iter().any(|n| !is_constant_name(n))
                || b.names().iter().any(|n| !is_constant_name(n))
        })
    {
        return None;
    }
    if ps.len() == 1 {
        return Some(point(&ps[0].0, &ps[0].1));
    }
    Some(format!(
        "\\left[{}\\right]",
        ps.iter()
            .map(|(a, b)| point(a, b))
            .collect::<Vec<_>>()
            .join(",")
    ))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn sign_of(y: f64) -> Option<i8> {
    if !y.is_finite() {
        None
    } else if y.abs() < 1e-12 {
        Some(0)
    } else if y > 0.0 {
        Some(1)
    } else {
        Some(-1)
    }
}

// ---- Where the function is defined ----------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Need {
    NonZero,
    Positive,
    NonNegative,
}

#[derive(Clone)]
struct Cond {
    u: Sym,
    need: Need,
    why: String,
}

impl Cond {
    fn holds(&self, y: f64) -> bool {
        if !y.is_finite() {
            return false;
        }
        match self.need {
            Need::NonZero => y.abs() > 1e-12,
            Need::Positive => y > 1e-12,
            Need::NonNegative => y >= -1e-12,
        }
    }

    fn shown(&self) -> String {
        let rel = match self.need {
            Need::NonZero => "\\ne ",
            Need::Positive => ">",
            Need::NonNegative => "\\ge ",
        };
        format!("{}{rel}0", latex(&self.u))
    }
}

/// What has to hold for `f` to be defined: denominators not zero, logs of
/// positive numbers, even roots of numbers at least zero, and so on.
/// `unsure` is set when a function's domain isn't known here.
fn conditions(f: &Sym, v: &str, out: &mut Vec<Cond>, unsure: &mut bool) {
    let add = |u: Sym, need: Need, why: &str, out: &mut Vec<Cond>| {
        if !u.has(v) {
            return;
        }
        let u = nice(&u);
        if out.iter().any(|c| c.u == u && c.need == need) {
            return;
        }
        // x² ≠ 0 says x ≠ 0: the same points, an easier equation.
        out.push(Cond {
            u,
            need,
            why: why.into(),
        });
    };
    match f {
        Sym::Add(xs) | Sym::Mul(xs) => {
            for x in xs {
                conditions(x, v, out, unsure);
            }
        }
        Sym::Pow(b, e) => {
            conditions(b, v, out, unsure);
            conditions(e, v, out, unsure);
            if !b.has(v) {
                return;
            }
            match e.as_q() {
                Some(q) => {
                    let even_root = q.d % 2 == 0;
                    if q.n < 0 && even_root {
                        add(
                            (**b).clone(),
                            Need::Positive,
                            "An even root in a denominator needs a positive inside",
                            out,
                        );
                    } else if q.n < 0 {
                        add(
                            (**b).clone(),
                            Need::NonZero,
                            "A denominator can't be zero",
                            out,
                        );
                    } else if even_root {
                        add(
                            (**b).clone(),
                            Need::NonNegative,
                            "An even root needs an inside of at least zero",
                            out,
                        );
                    }
                }
                None if e.has(v) => add(
                    (**b).clone(),
                    Need::Positive,
                    "A power with the variable in its exponent needs a positive base",
                    out,
                ),
                None => match e.as_ref() {
                    Sym::Real(r) if *r < 0.0 => add(
                        (**b).clone(),
                        Need::Positive,
                        "A non-whole negative power needs a positive base",
                        out,
                    ),
                    Sym::Real(_) => add(
                        (**b).clone(),
                        Need::NonNegative,
                        "A non-whole power needs a base of at least zero",
                        out,
                    ),
                    _ => *unsure = true,
                },
            }
        }
        Sym::Fn(g, a) => {
            conditions(a, v, out, unsure);
            let a = (**a).clone();
            match g {
                Func::Ln | Func::Log => add(
                    a,
                    Need::Positive,
                    "A logarithm needs a positive argument",
                    out,
                ),
                Func::Tan | Func::Sec => add(
                    func(Func::Cos, a),
                    Need::NonZero,
                    "$\\tan$ and $\\sec$ are undefined where $\\cos$ is zero",
                    out,
                ),
                Func::Cot | Func::Csc => add(
                    func(Func::Sin, a),
                    Need::NonZero,
                    "$\\cot$ and $\\csc$ are undefined where $\\sin$ is zero",
                    out,
                ),
                Func::Asin | Func::Acos => add(
                    sub(n(1), powi(a, 2)),
                    Need::NonNegative,
                    "$\\arcsin u$ and $\\arccos u$ need $-1\\le u\\le 1$, that is $1-u^{2}\\ge 0$",
                    out,
                ),
                Func::Acosh => add(
                    sub(a, n(1)),
                    Need::NonNegative,
                    "$\\operatorname{arccosh} u$ needs $u\\ge 1$",
                    out,
                ),
                Func::Atanh => add(
                    sub(n(1), powi(a, 2)),
                    Need::Positive,
                    "$\\operatorname{arctanh} u$ needs $-1<u<1$, that is $1-u^{2}>0$",
                    out,
                ),
                Func::Sin
                | Func::Cos
                | Func::Atan
                | Func::Sinh
                | Func::Cosh
                | Func::Tanh
                | Func::Asinh
                | Func::Abs
                | Func::Sign
                | Func::Erf
                | Func::Erfc
                | Func::Erfi
                | Func::Si
                | Func::AiryAi
                | Func::AiryBi => {}
                _ => *unsure = true,
            }
        }
        _ => {}
    }
}

// ---- Points on the x axis and how they repeat -------------------------------

/// A point where something changes: a boundary of the domain, a critical
/// point, a candidate inflection point.
#[derive(Clone, Debug)]
struct Cut {
    at: Sym,
    x: f64,
}

/// The x axis the charts cover: the whole line, or one period [s, s + P)
/// of a periodic function, every answer then repeating every P.
#[derive(Clone)]
struct Frame {
    period: Option<(Sym, f64)>,
    start: f64,
    /// Roots with an integer k in a function that doesn't repeat: only
    /// some of them were taken.
    partial: std::cell::Cell<bool>,
}

impl Frame {
    fn contains(&self, x: f64) -> bool {
        match &self.period {
            Some((_, p)) => x >= self.start - 1e-12 && x < self.start + p - 1e-12,
            None => true,
        }
    }

    /// Exact roots (which may hold the integer k) as the cuts in this frame.
    fn cuts_of(&self, roots: &[Sym], v: &str) -> Vec<Cut> {
        let k = integer_name(v);
        let mut out: Vec<Cut> = Vec::new();
        let take = |at: Sym, out: &mut Vec<Cut>| {
            let x = at.value();
            if x.is_finite() && !out.iter().any(|c| close(c.x, x)) {
                out.push(Cut { at, x });
            }
        };
        for r in roots {
            match (&self.period, r.has(k)) {
                (Some((p, pv)), true) => {
                    for i in -400..=400i128 {
                        let x = r.eval(&|nm| (nm == k).then_some(i as f64));
                        if self.contains(x) {
                            take(tidy_value(&r.subs_var(k, &n(i))), &mut out);
                        }
                    }
                    let _ = (p, pv);
                }
                (Some((p, pv)), false) => {
                    let x = r.value();
                    let shift = ((x - self.start) / pv).floor();
                    let at = if shift == 0.0 {
                        r.clone()
                    } else {
                        tidy_value(&sub(r.clone(), mul(vec![num_f64(shift), p.clone()])))
                    };
                    take(at, &mut out);
                }
                (None, true) => {
                    self.partial.set(true);
                    for i in -3..=3i128 {
                        take(tidy_value(&r.subs_var(k, &n(i))), &mut out);
                    }
                }
                (None, false) => take(r.clone(), &mut out),
            }
        }
        out.sort_by(|a, b| a.x.total_cmp(&b.x));
        out
    }

    /// The pieces between cuts, as (left, right) numbers. On the line the
    /// first and last reach ∓∞; in a period they go around, the last from
    /// the last cut to the first one a period on.
    fn spans(&self, cuts: &[Cut]) -> Vec<(f64, f64)> {
        let m = cuts.len();
        match &self.period {
            None => {
                let mut out = Vec::new();
                let mut left = f64::NEG_INFINITY;
                for c in cuts {
                    out.push((left, c.x));
                    left = c.x;
                }
                out.push((left, f64::INFINITY));
                out
            }
            Some((_, p)) if m == 0 => vec![(self.start, self.start + p)],
            Some((_, p)) => (0..m)
                .map(|j| {
                    let hi = if j + 1 < m {
                        cuts[j + 1].x
                    } else {
                        cuts[0].x + p
                    };
                    (cuts[j].x, hi)
                })
                .collect(),
        }
    }

    /// The spans on either side of cut j.
    fn sides(&self, cuts: &[Cut], j: usize) -> (usize, usize) {
        match &self.period {
            None => (j, j + 1),
            Some(_) => ((j + cuts.len() - 1) % cuts.len(), j),
        }
    }
}

fn test_point((a, b): (f64, f64)) -> f64 {
    match (a.is_finite(), b.is_finite()) {
        (true, true) => 0.5 * (a + b),
        (false, true) => b - 1.0 - 0.5 * b.abs(),
        (true, false) => a + 1.0 + 0.5 * a.abs(),
        _ => 0.37,
    }
}

/// One run of spans with the same sign: its two ends (None for ∓∞) and
/// the cuts at its ends.
#[derive(Clone, Debug)]
struct Run {
    lo: Option<Sym>,
    hi: Option<Sym>,
    lo_cut: Option<usize>,
    hi_cut: Option<usize>,
}

/// The runs of spans whose sign is `want`, joined across a cut where
/// `join(j)` (the function is defined and continuous there).
fn runs(
    frame: &Frame,
    cuts: &[Cut],
    signs: &[Option<i8>],
    want: i8,
    join: &dyn Fn(usize) -> bool,
) -> Vec<Run> {
    let m = cuts.len();
    let good = |i: usize| signs[i] == Some(want);
    match &frame.period {
        None => {
            let mut out = Vec::new();
            let mut i = 0;
            while i <= m {
                if !good(i) {
                    i += 1;
                    continue;
                }
                let first = i;
                while i < m && join(i) && good(i + 1) {
                    i += 1;
                }
                out.push(Run {
                    lo: (first > 0).then(|| cuts[first - 1].at.clone()),
                    hi: (i < m).then(|| cuts[i].at.clone()),
                    lo_cut: (first > 0).then(|| first - 1),
                    hi_cut: (i < m).then_some(i),
                });
                i += 1;
            }
            out
        }
        Some(_) if m == 0 => {
            if good(0) {
                vec![Run {
                    lo: None,
                    hi: None,
                    lo_cut: None,
                    hi_cut: None,
                }]
            } else {
                Vec::new()
            }
        }
        Some((p, _)) => {
            // Span j runs from cut j to cut j + 1; start after a break.
            let breaks: Vec<usize> = (0..m)
                .filter(|&j| {
                    let (l, r) = frame.sides(cuts, j);
                    !(join(j) && good(l) == good(r))
                })
                .collect();
            if breaks.is_empty() {
                return if good(0) {
                    vec![Run {
                        lo: None,
                        hi: None,
                        lo_cut: None,
                        hi_cut: None,
                    }]
                } else {
                    Vec::new()
                };
            }
            let start = breaks[0];
            let mut out = Vec::new();
            let mut step = 0;
            while step < m {
                let j = (start + step) % m;
                if !good(j) {
                    step += 1;
                    continue;
                }
                let first = start + step;
                let mut last = first;
                while last + 1 < start + m && join((last + 1) % m) && good((last + 1) % m) {
                    last += 1;
                }
                step = last - start + 1;
                let lo_i = first % m;
                let hi_abs = last + 1;
                let hi_i = hi_abs % m;
                // Ends as exact values, the right one a period on when the
                // run goes past the end of the frame.
                let wraps = (hi_abs / m) as i128 - (first / m) as i128;
                let lo = cuts[lo_i].at.clone();
                let mut hi = cuts[hi_i].at.clone();
                if wraps > 0 || cuts[hi_i].x <= cuts[lo_i].x {
                    hi = tidy_value(&add(vec![hi, p.clone()]));
                }
                // Centred near 0, as (−π/2, π/2) rather than (3π/2, 5π/2).
                let (lv, hv, pv) = (lo.value(), hi.value(), p.value());
                let mut best = 0i128;
                for s in -3..=3i128 {
                    let c = 0.5 * (lv + hv) + s as f64 * pv;
                    let b = 0.5 * (lv + hv) + best as f64 * pv;
                    if c.abs() < b.abs() - 1e-9 {
                        best = s;
                    }
                }
                let shift = |a: Sym| {
                    if best == 0 {
                        a
                    } else {
                        tidy_value(&add(vec![a, mul(vec![n(best), p.clone()])]))
                    }
                };
                out.push(Run {
                    lo: Some(shift(lo)),
                    hi: Some(shift(hi)),
                    lo_cut: Some(lo_i),
                    hi_cut: Some(hi_i),
                });
            }
            out
        }
    }
}

/// `a`, or `a + kP` when the frame is a period.
fn repeating(frame: &Frame, a: &Sym, v: &str) -> Sym {
    match &frame.period {
        Some((p, _)) => tidy_value(&add(vec![
            a.clone(),
            mul(vec![var(integer_name(v)), p.clone()]),
        ])),
        None => a.clone(),
    }
}

/// The points as they repeat: m points evenly spread over a period P are
/// one family a + kP/m (sin x is zero at x = kπ, not 2kπ and 2kπ + π).
fn spread(frame: &Frame, xs: &[Sym], v: &str) -> Vec<Sym> {
    let Some((p, pv)) = &frame.period else {
        return xs.to_vec();
    };
    let m = xs.len();
    if m > 1 {
        let mut vals: Vec<f64> = xs.iter().map(|a| a.value()).collect();
        vals.sort_by(|a, b| a.total_cmp(b));
        let gap = pv / m as f64;
        let even = (0..m).all(|i| {
            let next = if i + 1 < m { vals[i + 1] } else { vals[0] + pv };
            close(next - vals[i], gap)
        });
        if even {
            // The member nearest 0 (or the smallest positive one) starts it.
            let first = xs
                .iter()
                .min_by(|a, b| {
                    let key = |s: &Sym| {
                        let x = s.value();
                        let r = x - gap * (x / gap).floor();
                        r
                    };
                    key(a).total_cmp(&key(b))
                })
                .cloned()
                .unwrap_or_else(|| xs[0].clone());
            let x0 = first.value();
            let shift = (x0 / gap).floor();
            let base = if shift == 0.0 {
                first
            } else {
                tidy_value(&sub(
                    first,
                    mul(vec![num_f64(shift), div(p.clone(), n(m as i128))]),
                ))
            };
            let step = nice(&div(p.clone(), n(m as i128)));
            return vec![tidy_value(&add(vec![
                base,
                mul(vec![var(integer_name(v)), step]),
            ]))];
        }
    }
    xs.iter().map(|a| repeating(frame, a, v)).collect()
}

fn interval_latex(frame: &Frame, r: &Run, closed: (bool, bool), v: &str) -> String {
    let lo =
        r.lo.as_ref()
            .map_or("-\\infty".into(), |a| latex(&repeating(frame, a, v)));
    let hi =
        r.hi.as_ref()
            .map_or("\\infty".into(), |a| latex(&repeating(frame, a, v)));
    format!(
        "{}{lo},{hi}{}",
        if closed.0 && r.lo.is_some() {
            "\\left["
        } else {
            "\\left("
        },
        if closed.1 && r.hi.is_some() {
            "\\right]"
        } else {
            "\\right)"
        }
    )
}

fn union(parts: Vec<String>) -> String {
    if parts.is_empty() {
        "\\text{nowhere}".into()
    } else {
        parts.join("\\cup ")
    }
}

/// "for every integer k" after an answer that repeats.
fn every_k(frame: &Frame, v: &str, s: String) -> String {
    if frame.period.is_some() && s.contains(integer_name(v)) {
        format!("{s}\\ \\text{{for every integer}}\\ {}", integer_name(v))
    } else {
        s
    }
}

/// The period of `f` when it repeats: the smallest of the trig periods
/// (and their multiples and halves) that numerically gives f(x + P) = f(x).
fn period(f: &Sym, v: &str) -> Option<Sym> {
    let mut bases: Vec<Sym> = Vec::new();
    let mut linear = true;
    super::trigint::walk(f, &mut |t| {
        if let Sym::Fn(
            g @ (Func::Sin | Func::Cos | Func::Tan | Func::Sec | Func::Csc | Func::Cot),
            a,
        ) = t
        {
            if !a.has(v) {
                return;
            }
            match poly::coeffs(a, v) {
                Some(c) if c.len() == 2 && c[1].is_constant() && c[1].value() != 0.0 => {
                    let turn = if matches!(g, Func::Tan | Func::Cot) {
                        pi()
                    } else {
                        mul(vec![n(2), pi()])
                    };
                    let c1 = if c[1].value() < 0.0 {
                        neg(c[1].clone())
                    } else {
                        c[1].clone()
                    };
                    bases.push(nice(&div(turn, c1)));
                }
                _ => linear = false,
            }
        }
    });
    if bases.is_empty() || !linear {
        return None;
    }
    let mut cands: Vec<Sym> = Vec::new();
    for b in &bases {
        for (m, d) in [
            (1, 4),
            (1, 2),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 1),
            (6, 1),
            (8, 1),
            (10, 1),
            (12, 1),
        ] {
            cands.push(nice(&mul(vec![frac(m, d), b.clone()])));
        }
    }
    cands.sort_by(|a, b| a.value().total_cmp(&b.value()));
    let tests = [
        0.1234, 0.7391, 1.3, 2.071, -0.55, -1.9, 3.3, 4.71, -2.6, 5.9,
    ];
    for p in cands {
        let pv = p.value();
        if !(pv > 1e-9) {
            continue;
        }
        let mut checked = 0;
        let mut ok = true;
        for t in tests {
            let (a, b) = (f.at(v, t), f.at(v, t + pv));
            if a.is_finite() && b.is_finite() {
                checked += 1;
                if !close(a, b) && (a - b).abs() > 1e-9 {
                    ok = false;
                    break;
                }
            }
        }
        if ok && checked >= 6 {
            return Some(p);
        }
    }
    None
}

/// Exact roots of g = 0, or None when Solve can't find them. An identity
/// (every x) gives Some(empty) with `all` set.
/// Where `d` (a derivative) is undefined, solved exactly: the zeros of its
/// denominators and of what its roots and logs need to be positive.
pub(super) fn undefined_points(d: &Sym, v: &str) -> Vec<Sym> {
    let mut conds = Vec::new();
    let mut unsure = false;
    conditions(d, v, &mut conds, &mut unsure);
    let mut out = Vec::new();
    for c in &conds {
        if let Some(r) = roots_of(&c.u, v, &mut Steps::quiet()) {
            out.extend(r);
        }
    }
    out
}

fn roots_of(g: &Sym, v: &str, st: &mut Steps) -> Option<Vec<Sym>> {
    if !g.has(v) {
        return Some(Vec::new());
    }
    match solve::solve(g.clone(), n(0), v, st, 0) {
        Outcome::Roots(r) => Some(r),
        Outcome::All => Some(Vec::new()),
        Outcome::Fail => None,
    }
}

/// Where `f` stops being defined, found by scanning when the conditions
/// can't be solved: each change between defined and not, and each sign
/// change through a huge value (a pole), made exact where it can be.
fn scanned_edges(f: &Sym, v: &str, frame: &Frame) -> Vec<Sym> {
    let (a, b) = match &frame.period {
        Some((_, p)) => (frame.start, frame.start + p),
        None => (-60.0, 60.0),
    };
    let steps = 6000;
    let h = (b - a) / steps as f64;
    let ok = |x: f64| f.at(v, x).is_finite();
    let mut out = Vec::new();
    let mut prev = (a + 1e-7, f.at(v, a + 1e-7));
    for i in 1..=steps {
        let x = a + i as f64 * h + 1e-7;
        let y = f.at(v, x);
        let edge = prev.1.is_finite() != y.is_finite();
        let pole = prev.1.is_finite()
            && y.is_finite()
            && prev.1.signum() != y.signum()
            && prev.1.abs().min(y.abs()) > 1e3 * (1.0 / h);
        if edge || pole {
            let (mut lo, mut hi) = (prev.0, x);
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                let split = if edge {
                    ok(mid) == prev.1.is_finite()
                } else {
                    f.at(v, mid).signum() == prev.1.signum() && f.at(v, mid).is_finite()
                };
                if split {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            out.push(super::vecalc::exact(0.5 * (lo + hi)));
        }
        prev = (x, y);
    }
    out
}

/// The domain: which cuts and spans of the line `f` is defined on.
struct Domain {
    conds: Vec<Cond>,
    cuts: Vec<Cut>,
    /// The function itself, for points no condition explains.
    f: Sym,
    v: String,
}

impl Domain {
    fn has(&self, x: f64) -> bool {
        self.conds.iter().all(|c| c.holds(c.u.at(&self.v, x))) && self.f.at(&self.v, x).is_finite()
    }

    /// Whether the exact point `c` is in the domain: a condition that is
    /// zero there decides it (≥ 0 holds, > 0 and ≠ 0 don't), the others
    /// are checked numerically.
    fn has_cut(&self, c: &Cut) -> bool {
        let mut explained = false;
        for cond in &self.conds {
            let y = cond.u.at(&self.v, c.x);
            if y.abs() < 1e-9 {
                if cond.need != Need::NonNegative {
                    return false;
                }
                explained = true;
            } else if !cond.holds(y) {
                return false;
            }
        }
        explained
            || self.f.at(&self.v, c.x).is_finite()
            || tidy_value(&self.f.subs_var(&self.v, &c.at))
                .value()
                .is_finite()
    }
}

// ---- The analysis --------------------------------------------------------

/// The slider values other rows give (a = 2), to put into the function.
pub(crate) fn slider_values(others: &[String]) -> Vec<(String, Sym, String)> {
    use crate::ast::{Expr, Relation, Statement};
    let defs = super::convert::Defs::from_rows(&[]);
    let mut out = Vec::new();
    for o in others {
        if let Ok(Statement::Relation(Expr::Var(nm), Relation::Eq, value)) = crate::parse(o) {
            if value.as_literal().is_some() {
                if let Ok(val) = super::convert::to_sym(&value, &defs) {
                    let shown = o
                        .split_once('=')
                        .map(|(_, r)| r.trim().to_owned())
                        .unwrap_or_default();
                    out.push((nm, val, shown));
                }
            }
        }
    }
    out
}

/// f over one fraction bar, top and bottom multiplied out: the form the
/// limit working at ∞ reads best.
fn one_fraction(s: &Sym) -> Sym {
    let (a, b) = num_den(&together(s));
    div(expand(&a), expand(&b))
}

/// A one-sided limit the engine only had a rough number for, settled by
/// closing in: f at c ± 10⁻⁴, 10⁻⁶, … 10⁻¹². A value that keeps shrinking
/// towards 0 (as √x ln x at 0⁺) is 0; one that stops moving is that value,
/// made exact where a simple value fits.
fn settle(f: &Sym, v: &str, c: f64, side: i8) -> Option<Sym> {
    let ys: Vec<f64> = (2..=6)
        .map(|k| {
            f.at(
                v,
                c + f64::from(side) * 10f64.powi(-2 * k) * (1.0 + c.abs()),
            )
        })
        .collect();
    if ys.iter().any(|y| !y.is_finite()) {
        return None;
    }
    let shrinking = ys.windows(2).all(|w| w[1].abs() < 0.6 * w[0].abs()) && ys[4].abs() < 1e-4;
    if shrinking {
        return Some(n(0));
    }
    let last = ys[4];
    if (ys[4] - ys[3]).abs() < 1e-6 * (1.0 + last.abs()) {
        return Some(super::recognize(last).unwrap_or_else(|| num_f64(last)));
    }
    None
}

/// Whether f is a straight line mx + b (then it is its own asymptote,
/// which isn't worth saying).
fn is_line(f: &Sym, v: &str) -> bool {
    poly::coeffs(&expand(f), v).is_some_and(|c| c.len() <= 2 && c.iter().all(|t| t.is_constant()))
}

/// The value of f at an exact point.
fn value_at(f: &Sym, v: &str, at: &Sym) -> Sym {
    tidy_value(&f.subs_var(v, at))
}

/// Analyzes y = f(v). The working goes into `st`, the findings into the
/// summary lines.
pub(crate) fn explicit(
    f: &Sym,
    v: &str,
    fname: &str,
    others: &[String],
    st: &mut Steps,
) -> Result<Vec<SummaryLine>, String> {
    let x = name(v);
    let fl = name(fname);
    let mut f = f.clone();
    // Letters with slider values: the curve on the graph.
    let sliders = slider_values(others);
    let mut put_in = Vec::new();
    for (nm, val, shown) in &sliders {
        if nm != v && f.has(nm) {
            f = f.subs_var(nm, val);
            put_in.push(format!("${}={shown}$", name(nm)));
        }
    }
    if !put_in.is_empty() {
        st.push(
            format!("Put in {} from the graph", put_in.join(", ")),
            format!("{fl}\\left({x}\\right)={}", latex(&f)),
        );
    }
    let others_letters: Vec<String> = f
        .names()
        .into_iter()
        .filter(|nm| nm != v && !is_constant_name(nm))
        .collect();
    if let Some(a) = others_letters.first() {
        return Err(format!(
            "Curve analysis needs a number for ${}$: add a slider for it, or analyze an implicit curve instead",
            name(a)
        ));
    }
    if !f.has(v) {
        return Err(format!(
            "${fl}$ is constant: its graph is a horizontal line"
        ));
    }
    // The domain comes from the function as typed: (x² − 4)/(x − 2) is
    // undefined at 2 even though it simplifies to x + 2.
    let typed = f.clone();
    let f = simplify_first(&f, "function", st);
    let fx = format!("{fl}\\left({x}\\right)");
    let mut lines: Vec<SummaryLine> = Vec::new();

    // Period: then everything is worked out over one period.
    let p = period(&f, v);
    let frame = Frame {
        period: p.clone().map(|p| {
            let pv = p.value();
            (p, pv)
        }),
        start: 0.0,
        partial: std::cell::Cell::new(false),
    };

    // -- Domain
    heading(st, "Domain");
    let mut conds = Vec::new();
    let mut unsure = false;
    conditions(&typed, v, &mut conds, &mut unsure);
    let mut roots = Vec::new();
    let mut scanned = unsure;
    if conds.is_empty() && !unsure {
        st.push(
            format!("Nothing in ${fx}$ can be undefined, so it is defined for every ${x}$"),
            "",
        );
    }
    for c in &conds {
        let mut quiet = Steps::quiet();
        match roots_of(&c.u, v, &mut quiet) {
            Some(r) => {
                let shown = match c.need {
                    Need::NonZero if r.is_empty() => {
                        format!("{}\\ne 0\\ \\text{{for every}}\\ {x}", latex(&c.u))
                    }
                    Need::NonZero => format!(
                        "{}\\ne 0\\Rightarrow {}",
                        latex(&c.u),
                        r.iter()
                            .map(|a| format!("{x}\\ne {}", latex(a)))
                            .collect::<Vec<_>>()
                            .join(",\\ ")
                    ),
                    _ => {
                        let rel = if c.need == Need::Positive {
                            crate::ast::Relation::Gt
                        } else {
                            crate::ast::Relation::Ge
                        };
                        match solve::inequality(c.u.clone(), rel, n(0), v, &mut Steps::quiet()) {
                            Ok((res, _)) => format!("{}\\Rightarrow {res}", c.shown()),
                            Err(_) => c.shown(),
                        }
                    }
                };
                st.push(c.why.clone(), shown);
                roots.extend(r);
            }
            None => {
                st.push(c.why.clone(), c.shown());
                scanned = true;
            }
        }
    }
    let mut cuts = frame.cuts_of(&roots, v);
    if scanned {
        let found = scanned_edges(&typed, v, &frame);
        let extra = frame.cuts_of(&found, v);
        let before = cuts.len();
        for c in extra {
            if !cuts.iter().any(|d| close(d.x, c.x)) {
                cuts.push(c);
            }
        }
        cuts.sort_by(|a, b| a.x.total_cmp(&b.x));
        if cuts.len() > before {
            st.push(
                "Some of these can't be solved exactly here, so their edges were found numerically",
                cuts.iter()
                    .map(|c| format!("{x}={}", latex(&c.at)))
                    .collect::<Vec<_>>()
                    .join(",\\ "),
            );
        }
    }
    let dom = Domain {
        conds: conds.clone(),
        cuts: cuts.clone(),
        f: typed.clone(),
        v: v.to_owned(),
    };
    let spans = frame.spans(&dom.cuts);
    let in_span: Vec<Option<i8>> = spans
        .iter()
        .map(|s| Some(dom.has(test_point(*s)) as i8))
        .collect();
    let in_cut: Vec<bool> = dom.cuts.iter().map(|c| dom.has_cut(c)).collect();
    if in_span.iter().all(|s| *s == Some(0)) && !in_cut.iter().any(|c| *c) {
        return Err(format!("${fx}$ isn't defined for any real ${x}$"));
    }
    let pieces = runs(&frame, &dom.cuts, &in_span, 1, &|j| in_cut[j]);
    let isolated: Vec<usize> = (0..dom.cuts.len())
        .filter(|&j| {
            let (l, r) = frame.sides(&dom.cuts, j);
            in_cut[j] && in_span[l] == Some(0) && in_span[r] == Some(0)
        })
        .collect();
    let domain_latex = if in_span.iter().all(|s| *s == Some(1)) && !in_cut.contains(&false) {
        "\\left(-\\infty,\\infty\\right)".to_owned()
    } else if in_span.iter().all(|s| *s == Some(1)) {
        let excluded: Vec<Sym> = dom
            .cuts
            .iter()
            .zip(&in_cut)
            .filter(|(_, i)| !**i)
            .map(|(c, _)| c.at.clone())
            .collect();
        let out: Vec<String> = spread(&frame, &excluded, v)
            .iter()
            .map(|a| format!("{x}\\ne {}", latex(a)))
            .collect();
        every_k(&frame, v, out.join(",\\ "))
    } else {
        let mut parts: Vec<String> = pieces
            .iter()
            .map(|r| {
                let closed = (
                    r.lo_cut.is_some_and(|j| in_cut[j]),
                    r.hi_cut.is_some_and(|j| in_cut[j]),
                );
                interval_latex(&frame, r, closed, v)
            })
            .collect();
        for j in &isolated {
            parts.push(format!(
                "\\left\\{{{}\\right\\}}",
                latex(&repeating(&frame, &dom.cuts[*j].at, v))
            ));
        }
        every_k(&frame, v, union(parts))
    };
    st.push("So the domain is", domain_latex.clone());
    lines.push(line("Domain", domain_latex, None));
    if let Some(p) = &p {
        lines.push(line("Period", latex(p), None));
    }

    // -- Symmetry
    heading(st, "Symmetry");
    let mirrored = nice(&f.subs_var(v, &neg(var(v))));
    let samples = [0.37, 0.81, 1.29, 1.93, 2.47, 3.11, 4.6, 0.11];
    let compare = |sign: f64| {
        let mut seen = 0;
        for t in samples {
            let (a, b) = (f.at(v, -t), f.at(v, t));
            if a.is_finite() && b.is_finite() {
                seen += 1;
                if !close(a, sign * b) && (a - sign * b).abs() > 1e-10 {
                    return false;
                }
            }
        }
        seen >= 3
    };
    let symmetry = if compare(1.0) {
        st.push(
            format!("Put in $-{x}$: it gives ${fx}$ back, so ${fl}$ is even"),
            format!("{fl}\\left(-{x}\\right)={}={fx}", latex(&mirrored)),
        );
        Some("\\text{even (symmetric about the}\\ y\\ \\text{axis)}")
    } else if compare(-1.0) {
        st.push(
            format!("Put in $-{x}$: it gives $-{fx}$, so ${fl}$ is odd"),
            format!("{fl}\\left(-{x}\\right)={}=-{fx}", latex(&mirrored)),
        );
        Some("\\text{odd (symmetric about the origin)}")
    } else {
        st.push(
            format!("Put in $-{x}$: it is neither ${fx}$ nor $-{fx}$"),
            format!("{fl}\\left(-{x}\\right)={}", latex(&mirrored)),
        );
        None
    };
    lines.push(line(
        "Symmetry",
        symmetry.unwrap_or("\\text{neither even nor odd}"),
        None,
    ));

    // -- Intercepts
    heading(st, "Intercepts");
    let zero = Cut { at: n(0), x: 0.0 };
    let zero_in = if dom.cuts.iter().any(|c| c.x.abs() < 1e-12) {
        dom.has_cut(&zero)
    } else {
        dom.has(0.0)
    };
    if zero_in {
        let y0 = value_at(&f, v, &n(0));
        st.push(
            format!("Put in ${x}=0$ for the ${}$ intercept", "y"),
            format!("{fl}\\left(0\\right)={}", latex(&y0)),
        );
        lines.push(line(
            "y-intercept",
            point(&n(0), &y0),
            Some(point(&n(0), &y0)),
        ));
    } else {
        st.push(
            format!("${x}=0$ isn't in the domain, so there is no $y$ intercept"),
            "",
        );
        lines.push(line("y-intercept", "\\text{none}", None));
    }
    st.push(
        format!("Solve ${fx}=0$ for the ${x}$ intercepts"),
        format!("{}=0", latex(&f)),
    );
    let mark = st.mark();
    match roots_of(&f, v, st) {
        Some(r) if frame.period.is_none() && r.iter().any(|a| a.has(integer_name(v))) => {
            // Infinitely many zeros of a function that doesn't repeat, as
            // sin x / x: the family, less the members that aren't zeros.
            let k = integer_name(v);
            let mut shown = Vec::new();
            for a in &r {
                if !a.has(k) {
                    let c = Cut {
                        at: a.clone(),
                        x: a.value(),
                    };
                    if dom.has_cut(&c) && f.at(v, c.x).abs() < 1e-7 {
                        shown.push(format!("{x}={}", latex(a)));
                    }
                    continue;
                }
                let missing: Vec<String> = (-6..=6i128)
                    .filter(|i| {
                        let at = tidy_value(&a.subs_var(k, &n(*i)));
                        let c = Cut { x: at.value(), at };
                        !(dom.has_cut(&c) && f.at(v, c.x).abs() < 1e-7)
                    })
                    .map(|i| i.to_string())
                    .collect();
                let except = if missing.is_empty() {
                    String::new()
                } else {
                    format!("\\ \\left({k}\\ne {}\\right)", missing.join(",\\ "))
                };
                shown.push(format!("{x}={}{except}", latex(a)));
            }
            lines.push(line(
                "x-intercepts",
                format!("{}\\ \\text{{for every integer}}\\ {k}", shown.join(",\\ ")),
                None,
            ));
        }
        Some(r) => {
            let zs: Vec<Cut> = frame
                .cuts_of(&r, v)
                .into_iter()
                .filter(|c| dom.has_cut(c) && f.at(v, c.x).abs() < 1e-7)
                .collect();
            if zs.is_empty() {
                st.push(format!("${fl}$ is never zero"), "");
                lines.push(line("x-intercepts", "\\text{none}", None));
            } else {
                let at: Vec<Sym> = zs.iter().map(|c| c.at.clone()).collect();
                let shown: Vec<String> = spread(&frame, &at, v)
                    .iter()
                    .map(|a| format!("{x}={}", latex(a)))
                    .collect();
                let pts: Vec<(Sym, Sym)> = zs.iter().map(|c| (c.at.clone(), n(0))).collect();
                let row = if frame.period.is_some() || frame.partial.get() {
                    None
                } else {
                    points_row(&pts)
                };
                lines.push(line(
                    "x-intercepts",
                    every_k(&frame, v, shown.join(",\\ ")),
                    row,
                ));
            }
        }
        None => {
            st.undo(mark);
            st.push(format!("Solve couldn't solve ${fx}=0$ exactly"), "");
            lines.push(line("x-intercepts", "\\text{not found exactly}", None));
        }
    }

    // -- First derivative: increasing, decreasing, extrema
    heading(st, "Increasing and decreasing");
    st.push(
        format!("Differentiate ${fx}$"),
        format!("{fx}={}", latex(&f)),
    );
    let d = partial_derivative(&f, &[v.to_owned()], st)?;
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    st.push(
        format!("Critical points are where ${fl}'\\left({x}\\right)=0$ or is undefined"),
        format!("{fl}'\\left({x}\\right)={}=0", latex(&d)),
    );
    let mut crit_roots = Vec::new();
    // Zeros found only numerically and many of them: f′ oscillates, so only
    // the part near 0 is described.
    let osc1;
    let mark = st.mark();
    match roots_of(&d, v, st) {
        Some(r) => {
            osc1 = r.iter().filter(|a| super::has_decimal(a)).count() > 8;
            crit_roots.extend(r)
        }
        None => {
            st.undo(mark);
            let found = scanned_zeros(&d, v, &frame);
            st.push(
                format!("Solve couldn't solve ${fl}'\\left({x}\\right)=0$ exactly, so its zeros were found numerically"),
                found.iter().map(|a| format!("{x}\\approx {}", latex(a))).collect::<Vec<_>>().join(",\\ "),
            );
            osc1 = found.len() > 8;
            crit_roots.extend(found);
        }
    }
    // Where f' is undefined but f is: corners and cusps.
    let mut dconds = Vec::new();
    let mut dunsure = false;
    conditions(&d, v, &mut dconds, &mut dunsure);
    let mut undefined_d = Vec::new();
    for c in &dconds {
        if let Some(r) = roots_of(&c.u, v, &mut Steps::quiet()) {
            undefined_d.extend(r);
        }
    }
    let both_sides_in = |c: &Cut| dom.has_cut(c) && dom.has(c.x - 1e-6) && dom.has(c.x + 1e-6);
    let mut crits: Vec<Cut> = frame
        .cuts_of(&crit_roots, v)
        .into_iter()
        .filter(|c| dom.has_cut(c) && d.at(v, c.x).abs() < 1e-6 * (1.0 + f.at(v, c.x).abs()))
        .collect();
    for c in frame.cuts_of(&undefined_d, v) {
        if both_sides_in(&c) && !crits.iter().any(|d| close(d.x, c.x)) {
            st.push(format!("${fl}'$ is undefined at ${x}={}$, where ${fl}$ is defined: a critical point too", latex(&c.at)), "");
            crits.push(c);
        }
    }
    crits.sort_by(|a, b| a.x.total_cmp(&b.x));
    // The sign chart of f′, split at the critical points and the domain's
    // edges.
    let mut chart_cuts = dom.cuts.clone();
    for c in &crits {
        if !chart_cuts.iter().any(|d| close(d.x, c.x)) {
            chart_cuts.push(c.clone());
        }
    }
    chart_cuts.sort_by(|a, b| a.x.total_cmp(&b.x));
    let cspans = frame.spans(&chart_cuts);
    let dsign: Vec<Option<i8>> = cspans
        .iter()
        .map(|s| {
            let t = test_point(*s);
            if dom.has(t) {
                sign_of(d.at(v, t))
            } else {
                None
            }
        })
        .collect();
    let chart = sign_chart(&cspans, &dsign, &d, v, &format!("{fl}'"));
    if !chart.is_empty() {
        st.push(format!("Test one value of ${x}$ in each interval"), chart);
    }
    // A run goes on through a cut only where f is defined and the
    // derivative charted is too: x^{2/3} is concave down on each side of
    // its cusp, not across it.
    let joins_dom = |cuts: &[Cut], g: &Sym| -> Vec<bool> {
        cuts.iter()
            .map(|c| dom.has_cut(c) && g.at(v, c.x).is_finite())
            .collect()
    };
    let cjoin = joins_dom(&chart_cuts, &d);
    let inc = runs(&frame, &chart_cuts, &dsign, 1, &|j| cjoin[j]);
    let dec = runs(&frame, &chart_cuts, &dsign, -1, &|j| cjoin[j]);
    let near = |a: &Option<Sym>| a.as_ref().is_some_and(|a| a.value().abs() <= NEAR);
    let show_runs = |rs: &[Run], osc: bool| {
        let shown: Vec<String> = rs
            .iter()
            .filter(|r| !osc || (near(&r.lo) && near(&r.hi)))
            .map(|r| interval_latex(&frame, r, (false, false), v))
            .collect();
        let tail = if osc { "\\cup \\ldots" } else { "" };
        format!("{}{tail}", every_k(&frame, v, union(shown)))
    };
    let inc_l = show_runs(&inc, osc1);
    let dec_l = show_runs(&dec, osc1);
    if osc1 {
        st.push(format!("${fl}'$ changes sign over and over, so only the intervals with $|{x}|\\le {NEAR}$ are listed"), "");
    }
    st.push(format!("${fl}'>0$: increasing on"), inc_l.clone());
    st.push(format!("${fl}'<0$: decreasing on"), dec_l.clone());
    if inc.is_empty() && dec.is_empty() {
        lines.push(line("Increasing / decreasing", "\\text{constant}", None));
    } else {
        lines.push(line("Increasing on", inc_l, None));
        lines.push(line("Decreasing on", dec_l, None));
    }

    heading(st, "Maxima and minima");
    let (lo_all, hi_all) = sampled_range(&f, v);
    let mut maxima: Vec<(Sym, Sym, f64)> = Vec::new();
    let mut minima: Vec<(Sym, Sym, f64)> = Vec::new();
    for c in &crits {
        if osc1 && c.x.abs() > NEAR {
            continue;
        }
        let Some(j) = chart_cuts.iter().position(|d| close(d.x, c.x)) else {
            continue;
        };
        let (l, r) = frame.sides(&chart_cuts, j);
        let y = value_at(&f, v, &c.at);
        let where_ = format!("{x}={}", latex(&c.at));
        let at_pt = format!("{fl}\\left({}\\right)={}", latex(&c.at), latex(&y));
        match (dsign[l], dsign[r]) {
            (Some(1), Some(-1)) => {
                st.push(
                    format!("At ${where_}$, ${fl}'$ changes from $+$ to $-$: a local maximum"),
                    at_pt,
                );
                maxima.push((c.at.clone(), y, f.at(v, c.x)));
            }
            (Some(-1), Some(1)) => {
                st.push(
                    format!("At ${where_}$, ${fl}'$ changes from $-$ to $+$: a local minimum"),
                    at_pt,
                );
                minima.push((c.at.clone(), y, f.at(v, c.x)));
            }
            _ => st.push(
                format!(
                    "At ${where_}$, ${fl}'$ doesn't change sign: neither a maximum nor a minimum"
                ),
                at_pt,
            ),
        }
    }
    let tol = |y: f64| 1e-7 * (1.0 + y.abs());
    let describe = |ps: &[(Sym, Sym, f64)], top: bool| -> (String, Option<String>) {
        if ps.is_empty() {
            return ("\\text{none}".into(), None);
        }
        let best = if top {
            ps.iter().map(|p| p.2).fold(f64::NEG_INFINITY, f64::max)
        } else {
            ps.iter().map(|p| p.2).fold(f64::INFINITY, f64::min)
        };
        let absolute = if top {
            hi_all <= best + tol(best)
        } else {
            lo_all >= best - tol(best)
        };
        let parts: Vec<String> = ps
            .iter()
            .map(|(a, y, val)| {
                let mark = if absolute && close(*val, best) {
                    "\\ \\text{(absolute)}"
                } else {
                    ""
                };
                format!("{}{mark}", point(&repeating(&frame, a, v), y))
            })
            .collect();
        let pts: Vec<(Sym, Sym)> = ps.iter().map(|(a, y, _)| (a.clone(), y.clone())).collect();
        let row = if frame.period.is_some() || frame.partial.get() {
            None
        } else {
            points_row(&pts)
        };
        let tail = if osc1 { ",\\ \\ldots" } else { "" };
        (
            format!("{}{tail}", every_k(&frame, v, parts.join(",\\ "))),
            row,
        )
    };
    let (mx, mx_row) = describe(&maxima, true);
    let (mn, mn_row) = describe(&minima, false);
    if crits.is_empty() {
        st.push(
            format!("${fl}$ has no critical points, so no local maxima or minima"),
            "",
        );
    }
    lines.push(line("Local maxima", mx, mx_row));
    lines.push(line("Local minima", mn, mn_row));

    // -- Second derivative: concavity and inflection points
    heading(st, "Concavity and inflection points");
    st.push(
        format!("Differentiate again"),
        format!("{fl}'\\left({x}\\right)={}", latex(&d)),
    );
    let d2 = match partial_derivative(&d, &[v.to_owned()], st) {
        Ok(d2) => d2,
        Err(e) => return Err(e),
    };
    let d2 = if d2.size() < 150 {
        tidy::final_form(&d2, st)
    } else {
        d2
    };
    st.push(
        format!("Inflection points can be where ${fl}''\\left({x}\\right)=0$ or is undefined"),
        format!("{fl}''\\left({x}\\right)={}=0", latex(&d2)),
    );
    let mut infl_roots = Vec::new();
    let osc2;
    let mark = st.mark();
    match roots_of(&d2, v, st) {
        Some(r) => {
            osc2 = r.iter().filter(|a| super::has_decimal(a)).count() > 8;
            infl_roots.extend(r)
        }
        None => {
            st.undo(mark);
            let found = scanned_zeros(&d2, v, &frame);
            st.push(
                format!("Solve couldn't solve ${fl}''\\left({x}\\right)=0$ exactly, so its zeros were found numerically"),
                found.iter().map(|a| format!("{x}\\approx {}", latex(a))).collect::<Vec<_>>().join(",\\ "),
            );
            osc2 = found.len() > 8;
            infl_roots.extend(found);
        }
    }
    let mut d2conds = Vec::new();
    conditions(&d2, v, &mut d2conds, &mut dunsure);
    for c in &d2conds {
        if let Some(r) = roots_of(&c.u, v, &mut Steps::quiet()) {
            infl_roots.extend(r);
        }
    }
    let cands: Vec<Cut> = frame
        .cuts_of(&infl_roots, v)
        .into_iter()
        .filter(|c| both_sides_in(c))
        .collect();
    let mut ccuts = dom.cuts.clone();
    for c in &cands {
        if !ccuts.iter().any(|d| close(d.x, c.x)) {
            ccuts.push(c.clone());
        }
    }
    ccuts.sort_by(|a, b| a.x.total_cmp(&b.x));
    let c2spans = frame.spans(&ccuts);
    let csign: Vec<Option<i8>> = c2spans
        .iter()
        .map(|s| {
            let t = test_point(*s);
            if dom.has(t) {
                sign_of(d2.at(v, t))
            } else {
                None
            }
        })
        .collect();
    let chart = sign_chart(&c2spans, &csign, &d2, v, &format!("{fl}''"));
    if !chart.is_empty() {
        st.push(format!("Test one value of ${x}$ in each interval"), chart);
    }
    let c2join = joins_dom(&ccuts, &d2);
    let up = runs(&frame, &ccuts, &csign, 1, &|j| c2join[j]);
    let down = runs(&frame, &ccuts, &csign, -1, &|j| c2join[j]);
    let up_l = show_runs(&up, osc2);
    let down_l = show_runs(&down, osc2);
    st.push(format!("${fl}''>0$: concave up on"), up_l.clone());
    st.push(format!("${fl}''<0$: concave down on"), down_l.clone());
    if up.is_empty() && down.is_empty() {
        lines.push(line("Concavity", "\\text{none (a straight line)}", None));
    } else {
        lines.push(line("Concave up on", up_l, None));
        lines.push(line("Concave down on", down_l, None));
    }
    let mut inflections: Vec<(Sym, Sym)> = Vec::new();
    for c in &cands {
        if osc2 && c.x.abs() > NEAR {
            continue;
        }
        let Some(j) = ccuts.iter().position(|d| close(d.x, c.x)) else {
            continue;
        };
        let (l, r) = frame.sides(&ccuts, j);
        if matches!((csign[l], csign[r]), (Some(a), Some(b)) if a != 0 && b != 0 && a != b) {
            let y = value_at(&f, v, &c.at);
            st.push(
                format!(
                    "At ${x}={}$, ${fl}''$ changes sign: an inflection point",
                    latex(&c.at)
                ),
                point(&c.at, &y),
            );
            inflections.push((c.at.clone(), y));
        }
    }
    if inflections.is_empty() {
        lines.push(line("Inflection points", "\\text{none}", None));
    } else {
        let same_y = inflections.iter().all(|(_, y)| y == &inflections[0].1);
        let shown: Vec<String> = if same_y {
            let at: Vec<Sym> = inflections.iter().map(|(a, _)| a.clone()).collect();
            spread(&frame, &at, v)
                .iter()
                .map(|a| point(a, &inflections[0].1))
                .collect()
        } else {
            inflections
                .iter()
                .map(|(a, y)| point(&repeating(&frame, a, v), y))
                .collect()
        };
        let row = if frame.period.is_some() || frame.partial.get() {
            None
        } else {
            points_row(&inflections)
        };
        let tail = if osc2 { ",\\ \\ldots" } else { "" };
        lines.push(line(
            "Inflection points",
            format!("{}{tail}", every_k(&frame, v, shown.join(",\\ "))),
            row,
        ));
    }

    // -- Asymptotes and holes
    heading(st, "Asymptotes");
    let mut verticals: Vec<Sym> = Vec::new();
    let mut holes: Vec<(Sym, Sym)> = Vec::new();
    let mut jumps: Vec<String> = Vec::new();
    for (j, c) in dom.cuts.iter().enumerate() {
        if in_cut[j] {
            continue;
        }
        let (l, r) = frame.sides(&dom.cuts, j);
        let mut ends: Vec<(i8, End)> = Vec::new();
        for (side, span) in [(-1i8, l), (1i8, r)] {
            if in_span[span] != Some(1) {
                continue;
            }
            let mark = st.mark();
            let end = match worked_end(&f, v, Some(&c.at), 0, side, st) {
                End::Number(y) => settle(&f, v, c.x, side).map_or(End::Number(y), End::Exact),
                e => e,
            };
            let arrow = format!(
                "\\lim_{{{x}\\to {}^{{{}}}}}{fx}",
                latex(&c.at),
                if side < 0 { "-" } else { "+" }
            );
            match &end {
                End::Exact(s) => st.push("", format!("{arrow}={}", latex(s))),
                End::Infinite(sg) => st.push(
                    "",
                    format!("{arrow}={}\\infty", if *sg < 0 { "-" } else { "" }),
                ),
                End::Number(y) => st.push(
                    "",
                    format!("{arrow}\\approx {}", crate::format::value_latex(*y)),
                ),
                End::None => {
                    st.undo(mark);
                    st.push("", format!("{arrow}\\ \\text{{doesn't exist}}"));
                }
            }
            ends.push((side, end));
        }
        let infinite = ends.iter().any(|(_, e)| matches!(e, End::Infinite(_)));
        let values: Vec<f64> = ends
            .iter()
            .filter_map(|(_, e)| match e {
                End::Exact(s) => Some(s.value()),
                End::Number(y) => Some(*y),
                _ => None,
            })
            .collect();
        let shown = latex(&repeating(&frame, &c.at, v));
        if infinite {
            st.push(
                format!("${fl}$ goes to $\\pm\\infty$ there: a vertical asymptote"),
                format!("{x}={shown}"),
            );
            verticals.push(c.at.clone());
        } else if !values.is_empty()
            && values.len() == ends.len()
            && values.iter().all(|y| close(*y, values[0]))
        {
            let y = ends
                .iter()
                .find_map(|(_, e)| {
                    if let End::Exact(s) = e {
                        Some(s.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| num_f64(values[0]));
            if ends.len() == 2 {
                st.push(format!("Both sides go to the same value, but ${fl}$ is undefined at ${x}={}$: a hole", latex(&c.at)), point(&c.at, &y));
                holes.push((c.at.clone(), y));
            }
        } else if values.len() == 2 {
            st.push("The two sides go to different values: a jump", "");
            jumps.push(format!("{x}={shown}"));
        }
    }
    let shown_vert: Vec<String> = spread(&frame, &verticals, v)
        .iter()
        .map(|a| format!("{x}={}", latex(a)))
        .collect();
    let vert_row =
        (!verticals.is_empty() && frame.period.is_none() && !frame.partial.get()).then(|| {
            if verticals.len() == 1 {
                format!("x={}", latex(&verticals[0]))
            } else {
                format!(
                    "x=\\left[{}\\right]",
                    verticals.iter().map(latex).collect::<Vec<_>>().join(",")
                )
            }
        });
    lines.push(line(
        "Vertical asymptotes",
        if shown_vert.is_empty() {
            "\\text{none}".to_owned()
        } else {
            every_k(&frame, v, shown_vert.join(",\\ "))
        },
        vert_row,
    ));
    // Out to ±∞, when the domain goes there and f doesn't repeat.
    let mut far: Vec<(i8, String, Option<String>)> = Vec::new();
    if frame.period.is_none() {
        for sign in [1i8, -1] {
            let reaches = if sign > 0 {
                *in_span.last().unwrap_or(&None) == Some(1)
            } else {
                *in_span.first().unwrap_or(&None) == Some(1)
            };
            if !reaches {
                continue;
            }
            let inf = if sign > 0 { "\\infty" } else { "-\\infty" };
            let arrow = format!("\\lim_{{{x}\\to {inf}}}");
            match worked_end(&f, v, None, sign, 0, st) {
                End::Exact(l) => {
                    st.push(
                        format!("As ${x}\\to {inf}$, ${fl}$ settles: a horizontal asymptote"),
                        format!("{arrow}{fx}={}", latex(&l)),
                    );
                    far.push((
                        sign,
                        format!("y={}", latex(&l)),
                        Some(format!("y={}", latex(&l))),
                    ));
                }
                End::Infinite(s) => {
                    st.push(
                        "",
                        format!("{arrow}{fx}={}\\infty", if s < 0 { "-" } else { "" }),
                    );
                    // y = mx + b: m = lim f/x, then b = lim (f − mx).
                    let ratio = one_fraction(&div(f.clone(), var(v)));
                    let mark = st.mark();
                    let m = worked_end(&ratio, v, None, sign, 0, st);
                    let slant = match m {
                        End::Exact(m) if !m.is_zero() && !is_line(&f, v) => {
                            st.push(
                                "For a slant asymptote $y=mx+b$, first $m$",
                                format!("m={arrow}\\frac{{{fx}}}{{{x}}}={}", latex(&m)),
                            );
                            let rest = one_fraction(&sub(f.clone(), mul(vec![m.clone(), var(v)])));
                            match worked_end(&rest, v, None, sign, 0, st) {
                                End::Exact(b) => {
                                    let ln =
                                        nice(&add(vec![mul(vec![m.clone(), var(v)]), b.clone()]));
                                    st.push(
                                        "then $b$",
                                        format!(
                                            "b={arrow}\\left({fx}-{}\\right)={}",
                                            latex(&mul(vec![m.clone(), var(v)])),
                                            latex(&b)
                                        ),
                                    );
                                    Some(format!("y={}", latex(&ln.subs_var(v, &var("x")))))
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    match slant {
                        Some(s) => {
                            st.push(format!("A slant asymptote as ${x}\\to {inf}$"), s.clone());
                            far.push((sign, s.clone(), Some(s)));
                        }
                        None => {
                            st.undo(mark);
                            st.push(format!("${fl}$ grows without bound and no line $y=mx+b$ fits: no asymptote as ${x}\\to {inf}$"), "");
                        }
                    }
                }
                End::Number(y) if y.abs() < 1e-6 => {
                    st.push(
                        format!("As ${x}\\to {inf}$, ${fl}$ settles: a horizontal asymptote"),
                        format!("{arrow}{fx}=0"),
                    );
                    far.push((sign, "y=0".into(), Some("y=0".into())));
                }
                End::Number(y) => {
                    let shown = crate::format::value_latex(y);
                    st.push(
                        format!("As ${x}\\to {inf}$, ${fl}$ settles near ${shown}$"),
                        format!("{arrow}{fx}\\approx {shown}"),
                    );
                    far.push((
                        sign,
                        format!("y\\approx {shown}"),
                        Some(format!("y={shown}")),
                    ));
                }
                End::None => st.push(
                    format!("As ${x}\\to {inf}$, ${fl}$ keeps oscillating: no asymptote that way"),
                    "",
                ),
            }
        }
    }
    let far_line = match far.as_slice() {
        [] => "\\text{none}".to_owned(),
        [(s, a, _)] => format!(
            "{a}\\ \\text{{as}}\\ {x}\\to {}",
            if *s > 0 { "\\infty" } else { "-\\infty" }
        ),
        [(_, a, _), (_, b, _)] if a == b => format!("{a}\\ \\text{{both ways}}"),
        [(_, a, _), (_, b, _)] => {
            format!("{a}\\ \\text{{as}}\\ {x}\\to \\infty,\\ {b}\\ \\text{{as}}\\ {x}\\to -\\infty")
        }
        _ => unreachable!(),
    };
    let far_row = match far.as_slice() {
        [(_, _, r)] => r.clone(),
        [(_, a, r), (_, b, _)] if a == b => r.clone(),
        _ => None,
    };
    let label = if far.iter().any(|(_, a, _)| a.contains(x.as_str())) {
        "Slant asymptotes"
    } else {
        "Horizontal asymptotes"
    };
    if frame.period.is_none() {
        lines.push(line(label, far_line, far_row));
    }
    if !holes.is_empty() {
        let shown: Vec<String> = holes
            .iter()
            .map(|(a, y)| point(&repeating(&frame, a, v), y))
            .collect();
        lines.push(line("Holes", every_k(&frame, v, shown.join(",\\ ")), None));
    }
    if !jumps.is_empty() {
        lines.push(line("Jumps", every_k(&frame, v, jumps.join(",\\ ")), None));
    }

    // -- Range, from the extreme values and the limits at each piece's ends.
    heading(st, "Range");
    match range(
        &f, v, &frame, &dom, &pieces, &in_cut, &crits, &maxima, &minima,
    ) {
        Some((shown, steps)) => {
            for (note, l) in steps {
                st.push(note, l);
            }
            st.push("So the range is", shown.clone());
            let at = lines
                .iter()
                .position(|l| l.label == "Domain")
                .map_or(0, |i| i + 1);
            lines.insert(at, line("Range", shown, None));
        }
        None => {
            st.push("The range couldn't be pinned down exactly here", "");
        }
    }
    if frame.partial.get() {
        st.push(
            format!("Only a few of the infinitely many points (for small $k$) are shown"),
            "",
        );
    }
    Ok(lines)
}

/// The sign chart of g on each span: "x = t: g > 0".
fn sign_chart(spans: &[(f64, f64)], signs: &[Option<i8>], g: &Sym, v: &str, gl: &str) -> String {
    let x = name(v);
    let mut out = Vec::new();
    for (s, sign) in spans.iter().zip(signs) {
        let Some(sign) = sign else { continue };
        let t = test_point(*s);
        let shown_t = crate::format::value_latex((t * 100.0).round() / 100.0);
        let y = g.at(v, t);
        out.push(format!(
            "{x}={shown_t}:\\ {gl}\\approx {}{}",
            crate::format::value_latex((y * 1000.0).round() / 1000.0),
            match sign {
                1 => ">0",
                -1 => "<0",
                _ => "=0",
            }
        ));
    }
    if out.len() > 12 {
        out.truncate(12);
        out.push("\\ldots".into());
    }
    out.join(",\\quad ")
}

/// Zeros of g found numerically in the frame (or −60..60), made exact
/// where a simple value fits.
fn scanned_zeros(g: &Sym, v: &str, frame: &Frame) -> Vec<Sym> {
    let (a, b) = match &frame.period {
        Some((_, p)) => (frame.start, frame.start + p),
        None => (-60.0, 60.0),
    };
    let steps = 6000;
    let h = (b - a) / steps as f64;
    let mut out = Vec::new();
    let mut prev = (a, g.at(v, a));
    for i in 1..=steps {
        let x = a + i as f64 * h;
        let y = g.at(v, x);
        if prev.1.is_finite() && y.is_finite() && (prev.1 == 0.0 || prev.1.signum() != y.signum()) {
            let (mut lo, mut hi) = (prev.0, x);
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                if g.at(v, mid).signum() == g.at(v, lo).signum() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let r = 0.5 * (lo + hi);
            // A sign change through a pole isn't a zero.
            if g.at(v, r).abs() < 1e-6 {
                out.push(super::vecalc::exact(r));
            }
        }
        prev = (x, y);
    }
    out
}

/// One end of a range interval: its value, whether it is reached, and
/// ±∞.
#[derive(Clone)]
struct Bound {
    value: Option<Sym>,
    x: f64,
    reached: bool,
}

#[allow(clippy::too_many_arguments)]
fn range(
    f: &Sym,
    v: &str,
    frame: &Frame,
    dom: &Domain,
    pieces: &[Run],
    in_cut: &[bool],
    crits: &[Cut],
    maxima: &[(Sym, Sym, f64)],
    minima: &[(Sym, Sym, f64)],
) -> Option<(String, Vec<(String, String)>)> {
    let x = name(v);
    let mut notes = Vec::new();
    let mut intervals: Vec<(Bound, Bound)> = Vec::new();
    for piece in pieces {
        let (lo_x, hi_x) = match (&piece.lo, &piece.hi) {
            (Some(a), Some(b)) => (a.value(), b.value()),
            (Some(a), None) => (a.value(), f64::INFINITY),
            (None, Some(b)) => (f64::NEG_INFINITY, b.value()),
            (None, None) => (f64::NEG_INFINITY, f64::INFINITY),
        };
        let mut cands: Vec<Bound> = Vec::new();
        // Critical values inside the piece (all of them, in a period).
        for c in crits {
            let inside = (c.x > lo_x + 1e-12 && c.x < hi_x - 1e-12)
                || (frame.period.is_some() && piece.lo.is_none())
                || {
                    // A run of a period may sit a period away from the frame.
                    frame.period.as_ref().is_some_and(|(_, p)| {
                        (-3..=3).any(|s| {
                            let y = c.x + s as f64 * p;
                            y > lo_x + 1e-12 && y < hi_x - 1e-12
                        })
                    })
                };
            if inside {
                let y = value_at(f, v, &c.at);
                cands.push(Bound {
                    x: y.value(),
                    value: Some(y),
                    reached: true,
                });
            }
        }
        let _ = (maxima, minima);
        let mut end = |at: Option<&Sym>, cut: Option<usize>, side: i8, sign: i8| -> Option<Bound> {
            match (at, cut) {
                (Some(a), Some(j)) if in_cut[j] => {
                    let y = value_at(f, v, a);
                    Some(Bound {
                        x: y.value(),
                        value: Some(y),
                        reached: true,
                    })
                }
                (Some(a), _) => match super::limits::end_value(f, v, Some(a), 0, side) {
                    End::Number(_) if settle(f, v, a.value(), side).is_some() => {
                        let s = settle(f, v, a.value(), side)?;
                        Some(Bound {
                            x: s.value(),
                            value: Some(s),
                            reached: false,
                        })
                    }
                    End::Exact(s) => {
                        notes.push((
                            String::new(),
                            format!(
                                "\\lim_{{{x}\\to {}^{{{}}}}}={}",
                                latex(a),
                                if side < 0 { "-" } else { "+" },
                                latex(&s)
                            ),
                        ));
                        Some(Bound {
                            x: s.value(),
                            value: Some(s),
                            reached: false,
                        })
                    }
                    End::Infinite(s) => Some(Bound {
                        value: None,
                        x: f64::from(s) * f64::INFINITY,
                        reached: false,
                    }),
                    _ => None,
                },
                (None, _) => match super::limits::end_value(f, v, None, sign, 0) {
                    End::Exact(s) => Some(Bound {
                        x: s.value(),
                        value: Some(s),
                        reached: false,
                    }),
                    End::Infinite(s) => Some(Bound {
                        value: None,
                        x: f64::from(s) * f64::INFINITY,
                        reached: false,
                    }),
                    _ => None,
                },
            }
        };
        if !(frame.period.is_some() && piece.lo.is_none()) {
            cands.push(end(piece.lo.as_ref(), piece.lo_cut, 1, -1)?);
            cands.push(end(piece.hi.as_ref(), piece.hi_cut, -1, 1)?);
        }
        if cands.is_empty() {
            return None;
        }
        let pick = |top: bool| -> Bound {
            let mut best = cands[0].clone();
            for c in &cands[1..] {
                let better = if top {
                    c.x > best.x + 1e-12
                } else {
                    c.x < best.x - 1e-12
                };
                if better {
                    best = c.clone();
                } else if (c.x - best.x).abs() <= 1e-12 * (1.0 + c.x.abs()) && c.reached {
                    best.reached = true;
                }
            }
            best
        };
        let (lo, hi) = (pick(false), pick(true));
        // A sanity check against the function itself.
        let t = test_point((lo_x.max(-1e6), hi_x.min(1e6)));
        let y = f.at(v, t);
        if y.is_finite()
            && (y < lo.x - 1e-6 * (1.0 + lo.x.abs()) || y > hi.x + 1e-6 * (1.0 + hi.x.abs()))
        {
            return None;
        }
        intervals.push((lo, hi));
    }
    let _ = dom;
    if intervals.is_empty() {
        return None;
    }
    // Union, merging overlaps.
    intervals.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut merged: Vec<(Bound, Bound)> = Vec::new();
    for (lo, hi) in intervals {
        if let Some(last) = merged.last_mut() {
            let touches = lo.x < last.1.x - 1e-12
                || ((lo.x - last.1.x).abs() <= 1e-12 * (1.0 + lo.x.abs())
                    && (lo.reached || last.1.reached));
            if touches {
                if hi.x > last.1.x + 1e-12 {
                    last.1 = hi;
                } else if (hi.x - last.1.x).abs() <= 1e-12 * (1.0 + hi.x.abs()) && hi.reached {
                    last.1.reached = true;
                }
                if (lo.x - last.0.x).abs() <= 1e-12 * (1.0 + lo.x.abs()) && lo.reached {
                    last.0.reached = true;
                }
                continue;
            }
        }
        merged.push((lo, hi));
    }
    let shown: Vec<String> = merged
        .iter()
        .map(|(lo, hi)| {
            if let (Some(a), Some(_)) = (&lo.value, &hi.value) {
                if close(lo.x, hi.x) {
                    return format!("\\left\\{{{}\\right\\}}", latex(a));
                }
            }
            format!(
                "{}{},{}{}",
                if lo.reached { "\\left[" } else { "\\left(" },
                lo.value.as_ref().map_or("-\\infty".into(), latex),
                hi.value.as_ref().map_or("\\infty".into(), latex),
                if hi.reached { "\\right]" } else { "\\right)" }
            )
        })
        .collect();
    Some((union(shown), notes))
}

// ---- Implicit curves -------------------------------------------------------

/// Numbers to try for letters the curve leaves free (n in |xyⁿ| = x² + |y|).
const PARAM_TRY: [f64; 2] = [3.0, 2.0];

struct Curve {
    h: Sym,
    params: Vec<String>,
}

impl Curve {
    fn at(&self, s: &Sym, x: f64, y: f64, which: usize) -> f64 {
        s.eval(&|nm| match nm {
            "x" => Some(x),
            "y" => Some(y),
            _ if self.params.iter().any(|p| p == nm) => Some(PARAM_TRY[which % PARAM_TRY.len()]),
            _ => None,
        })
    }

    /// Whether `s` is (numerically) zero at the point for the trial values
    /// of the free letters.
    fn zero_at(&self, s: &Sym, px: &Sym, py: &Sym) -> bool {
        (0..PARAM_TRY.len()).all(|w| {
            let x = self.at(px, 0.0, 0.0, w);
            let y = self.at(py, 0.0, 0.0, w);
            let val = self.at(s, x, y, w);
            x.is_finite()
                && y.is_finite()
                && val.is_finite()
                && val.abs() < 1e-7 * (1.0 + x.abs() + y.abs())
        })
    }
}

/// A sample of points to compare a curve's equation at, away from the axes.
const SAMPLE: [(f64, f64); 8] = [
    (0.37, 1.21),
    (1.43, 0.58),
    (2.11, 1.97),
    (0.83, 2.64),
    (1.77, 0.29),
    (2.9, 1.1),
    (0.51, 0.77),
    (1.2, 3.1),
];

/// Whether the zero set of H is unchanged by (x, y) → swap(x, y): H at the
/// moved point is ±H.
fn symmetric(c: &Curve, map: &dyn Fn(f64, f64) -> (f64, f64)) -> bool {
    let quads: [(f64, f64); 4] = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    for sign in [1.0, -1.0] {
        let mut seen = 0;
        let mut ok = true;
        'outer: for (qx, qy) in quads {
            for (a, b) in SAMPLE {
                let (x, y) = (qx * a, qy * b);
                let (u, w) = map(x, y);
                let (p, q) = (c.at(&c.h, x, y, 0), c.at(&c.h, u, w, 0));
                if p.is_finite() && q.is_finite() {
                    seen += 1;
                    if !close(p, sign * q) && (p - sign * q).abs() > 1e-10 {
                        ok = false;
                        break 'outer;
                    }
                }
            }
        }
        if ok && seen >= 6 {
            return true;
        }
    }
    false
}

/// H with each |u| written as u or −u, from u's sign where x, y > 0, when
/// that sign is the same at every sample point there.
fn first_quadrant(c: &Curve) -> Option<Sym> {
    let mut ok = true;
    let out = tidy::map(&c.h, &|t| match t {
        Sym::Fn(Func::Abs, u) => {
            let signs: Vec<f64> = SAMPLE
                .iter()
                .flat_map(|(a, b)| (0..PARAM_TRY.len()).map(move |w| (*a, *b, w)))
                .map(|(a, b, w)| c.at(u, a, b, w))
                .collect();
            if signs.iter().all(|y| *y > 0.0) {
                Some((**u).clone())
            } else if signs.iter().all(|y| *y < 0.0) {
                Some(neg((**u).clone()))
            } else {
                None
            }
        }
        _ => None,
    });
    let mut left = false;
    super::trigint::walk(&out, &mut |t| left |= matches!(t, Sym::Fn(Func::Abs, _)));
    if left {
        ok = false;
    }
    (ok && out != c.h).then(|| nice(&out))
}

/// (aᵇ)ᶜ as a^{bc} for a positive number a, and 1/a^b as (1/a)... kept as
/// a^{−b}: the forms letters in exponents leave behind.
fn merged_powers(s: &Sym) -> Sym {
    let out = tidy::map(s, &|t| match t {
        Sym::Pow(inner, c) => match inner.as_ref() {
            Sym::Pow(a, b) if a.is_constant() && a.value() > 0.0 => Some(pow(
                (**a).clone(),
                nice(&expand(&mul(vec![(**b).clone(), (**c).clone()]))),
            )),
            _ => None,
        },
        _ => None,
    });
    let out = nice(&out);
    if out != *s {
        merged_powers(&out)
    } else {
        out
    }
}

/// a·wᵖ + b·w^q = 0 for w > 0, with exponents that may hold letters (as
/// y^{2n}/4 − y = 0): w^{p−q} = −b/a, then the (p − q)th root.
fn two_powers(e: &Sym, w: &str, st: &mut Steps) -> Option<Vec<Sym>> {
    let e = expand(e);
    let terms = e.terms();
    if terms.len() != 2 {
        return None;
    }
    let split = |t: &Sym| -> Option<(Sym, Sym)> {
        let mut coef = Vec::new();
        let mut power = None;
        for f in t.factors() {
            match &f {
                Sym::Var(x) if x == w && power.is_none() => power = Some(n(1)),
                Sym::Pow(b, p)
                    if matches!(b.as_ref(), Sym::Var(x) if x == w)
                        && !p.has(w)
                        && power.is_none() =>
                {
                    power = Some((**p).clone())
                }
                _ if f.has(w) => return None,
                _ => coef.push(f),
            }
        }
        Some((mul(coef), power.unwrap_or_else(|| n(0))))
    };
    let (a, p) = split(&terms[0])?;
    let (b, q) = split(&terms[1])?;
    // Divide by the simpler power: y, not y^{2n}.
    let ((a, p), (b, q)) = if q.size() > p.size() {
        ((b, q), (a, p))
    } else {
        ((a, p), (b, q))
    };
    let gap = nice(&expand(&sub(p, q.clone())));
    if gap.is_zero() {
        return None;
    }
    let wl = name(w);
    let right = nice(&neg(div(b, a.clone())));
    if !q.is_zero() {
        st.push(
            format!(
                "With ${wl}>0$, divide by ${}$",
                latex(&pow(var(w), q.clone()))
            ),
            format!("{}={}", latex(&pow(var(w), gap.clone())), latex(&right)),
        );
    } else {
        st.push(
            "Move the other term across and divide",
            format!("{}={}", latex(&pow(var(w), gap.clone())), latex(&right)),
        );
    }
    let root = merged_powers(&nice(&pow(right, div(n(1), gap.clone()))));
    st.push(
        format!("Take the ${}$th root", latex(&gap)),
        format!("{wl}={}", latex(&root)),
    );
    Some(vec![root])
}

/// The points where `a` = 0 on the curve `b` = 0: solve `a` for one letter,
/// put it into `b`, solve for the other. None when that can't be done.
fn on_curve(
    a: &Sym,
    b: &Sym,
    c: &Curve,
    positive: bool,
    st: &mut Steps,
) -> Option<Vec<(Sym, Sym)>> {
    if !a.has("x") && !a.has("y") {
        return Some(Vec::new());
    }
    for (u, w) in [("x", "y"), ("y", "x")] {
        if !a.has(u) {
            continue;
        }
        let mark = st.mark();
        let mut quiet = Steps::quiet();
        let Outcome::Roots(gs) = solve::solve(a.clone(), n(0), u, &mut quiet, 0) else {
            continue;
        };
        st.push(
            format!("From ${}=0$", latex(a)),
            gs.iter()
                .map(|g| format!("{}={}", name(u), latex(g)))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
        let mut out = Vec::new();
        let mut failed = false;
        for g in &gs {
            let put = nice(&expand(&b.subs_var(u, g)));
            st.push(
                format!("Put ${}={}$ into the curve", name(u), latex(g)),
                format!("{}=0", latex(&put)),
            );
            if !put.has(w) {
                // Every point of the line, or none of it.
                if put.is_zero() {
                    failed = true;
                }
                continue;
            }
            let mut quiet = Steps::quiet();
            let found = match solve::solve(put.clone(), n(0), w, &mut quiet, 0) {
                Outcome::Roots(ws) => {
                    // Again with the working shown.
                    let _ = solve::solve(put.clone(), n(0), w, st, 0);
                    Some(ws)
                }
                _ if positive => two_powers(&put, w, st),
                _ => None,
            };
            match found {
                Some(ws) => {
                    for r in ws {
                        let ur = merged_powers(&tidy_value(&g.subs_var(w, &r)));
                        let (px, py) = if u == "x" { (ur, r) } else { (r, ur) };
                        if c.zero_at(a, &px, &py)
                            && c.zero_at(b, &px, &py)
                            && !out.iter().any(|(p, q): &(Sym, Sym)| p == &px && q == &py)
                        {
                            out.push((px, py));
                        }
                    }
                }
                _ => failed = true,
            }
        }
        if !failed {
            return Some(out);
        }
        st.undo(mark);
    }
    if c.params.is_empty() {
        let found = super::vecalc::roots_of(
            &[a.clone(), b.clone()],
            &["x".to_owned(), "y".to_owned()],
            &[],
        );
        st.push(
            "Solve couldn't separate the letters, so the points were found numerically",
            found
                .iter()
                .map(|p| point(&p[0], &p[1]))
                .collect::<Vec<_>>()
                .join(",\\ "),
        );
        return Some(
            found
                .into_iter()
                .map(|p| (p[0].clone(), p[1].clone()))
                .collect(),
        );
    }
    None
}

/// Analyzes the implicit curve l = r in x and y.
pub(crate) fn implicit(
    l: &Sym,
    r: &Sym,
    others: &[String],
    st: &mut Steps,
) -> Result<Vec<SummaryLine>, String> {
    let mut h = nice(&sub(l.clone(), r.clone()));
    let mut put_in = Vec::new();
    for (nm, val, shown) in slider_values(others) {
        if nm != "x" && nm != "y" && h.has(&nm) {
            h = h.subs_var(&nm, &val);
            put_in.push(format!("${}={shown}$", name(&nm)));
        }
    }
    let h = nice(&h);
    if !put_in.is_empty() {
        st.push(
            format!("Put in {} from the graph", put_in.join(", ")),
            format!("{}=0", latex(&h)),
        );
    } else {
        st.push("Move everything to one side", format!("{}=0", latex(&h)));
    }
    let params: Vec<String> = h
        .names()
        .into_iter()
        .filter(|nm| nm != "x" && nm != "y" && !is_constant_name(nm))
        .collect();
    if !h.has("x") || !h.has("y") {
        return Err("Curve analysis of an equation needs both $x$ and $y$ in it".into());
    }
    let c = Curve {
        h: h.clone(),
        params: params.clone(),
    };
    let mut lines = Vec::new();
    if !params.is_empty() {
        let shown: Vec<String> = params.iter().map(|p| name(p)).collect();
        st.push(
            format!(
                "${}$ has no value, so the answers keep it as a letter",
                shown.join(",\\ ")
            ),
            "",
        );
    }

    heading(st, "Symmetry");
    let about_y = symmetric(&c, &|x, y| (-x, y));
    let about_x = symmetric(&c, &|x, y| (x, -y));
    let origin = symmetric(&c, &|x, y| (-x, -y));
    let diagonal = symmetric(&c, &|x, y| (y, x));
    let mut sym_parts = Vec::new();
    if about_y {
        st.push(
            "Putting in $-x$ for $x$ leaves the equation the same: symmetric about the $y$ axis",
            "",
        );
        sym_parts.push("y\\ \\text{axis}");
    }
    if about_x {
        st.push(
            "Putting in $-y$ for $y$ leaves it the same: symmetric about the $x$ axis",
            "",
        );
        sym_parts.push("x\\ \\text{axis}");
    }
    if origin {
        st.push(
            "Putting in $-x$ and $-y$ leaves it the same: symmetric about the origin",
            "",
        );
        sym_parts.push("\\text{the origin}");
    }
    if diagonal {
        st.push(
            "Swapping $x$ and $y$ leaves it the same: symmetric about $y=x$",
            "",
        );
        sym_parts.push("y=x");
    }
    if sym_parts.is_empty() {
        st.push(
            "Putting in $-x$, $-y$ or swapping them changes the equation: no symmetry",
            "",
        );
    }
    lines.push(line(
        "Symmetry",
        if sym_parts.is_empty() {
            "\\text{none}".to_owned()
        } else {
            format!("\\text{{about}}\\ {}", sym_parts.join(",\\ "))
        },
        None,
    ));

    heading(st, "Intercepts");
    for (u, w, label) in [("x", "y", "x-intercepts"), ("y", "x", "y-intercepts")] {
        let on_axis = nice(&expand(&h.subs_var(w, &n(0))));
        st.push(
            format!("Put ${w}=0$ and solve for ${u}$"),
            format!("{}=0", latex(&on_axis)),
        );
        let found = if on_axis.has(u) {
            match solve::solve(on_axis.clone(), n(0), u, st, 0) {
                Outcome::Roots(rs) => Some(rs),
                _ => None,
            }
        } else if on_axis.is_zero() {
            None
        } else {
            Some(Vec::new())
        };
        let (shown, row) = match found {
            Some(rs) if rs.is_empty() => ("\\text{none}".to_owned(), None),
            Some(rs) => {
                let pts: Vec<(Sym, Sym)> = rs
                    .iter()
                    .map(|r| {
                        if u == "x" {
                            (r.clone(), n(0))
                        } else {
                            (n(0), r.clone())
                        }
                    })
                    .collect();
                (
                    pts.iter()
                        .map(|(a, b)| point(a, b))
                        .collect::<Vec<_>>()
                        .join(",\\ "),
                    points_row(&pts),
                )
            }
            None => ("\\text{not found exactly}".to_owned(), None),
        };
        lines.push(line(label, shown, row));
    }

    heading(st, "Slope");
    st.push("Differentiate both sides in $x$, with $y$ a function of $x$: $F_{x}+F_{y}\\frac{dy}{dx}=0$", "");
    let hx = nice(&partial_derivative(&h, &["x".to_owned()], st)?);
    let hy = nice(&partial_derivative(&h, &["y".to_owned()], st)?);
    let slope = nice(&neg(div(hx.clone(), hy.clone())));
    let slope_l = format!(
        "\\frac{{dy}}{{dx}}=-\\frac{{F_{{x}}}}{{F_{{y}}}}={}",
        latex(&slope)
    );
    st.push("So", slope_l.clone());
    let slope_line = lines.len();
    lines.push(line(
        "Slope",
        format!("\\frac{{dy}}{{dx}}={}", latex(&slope)),
        None,
    ));

    // Where the curve is symmetric about both axes and has |…|: one
    // quadrant is enough, the rest by reflection.
    let quadrant = if (about_x && about_y) || ((about_x || about_y) && origin) {
        first_quadrant(&c)
    } else {
        None
    };
    let (work, mirror) = match &quadrant {
        Some(q) => {
            st.push(
                "By the symmetry, work where $x>0$ and $y>0$, where each $|\\ldots|$ has one sign",
                format!("{}=0", latex(q)),
            );
            (q.clone(), true)
        }
        None => (h.clone(), false),
    };
    let wc = Curve {
        h: work.clone(),
        params: params.clone(),
    };
    if mirror {
        let qx = nice(&diff::derivative(&work, "x"));
        let qy = nice(&diff::derivative(&work, "y"));
        let s1 = nice(&neg(div(qx, qy)));
        st.push(
            "There the slope is",
            format!("\\frac{{dy}}{{dx}}={}", latex(&s1)),
        );
        lines[slope_line] = line(
            "Slope where x, y > 0",
            format!("\\frac{{dy}}{{dx}}={}", latex(&s1)),
            None,
        );
    }
    let (wx, wy) = if mirror {
        (
            nice(&diff::derivative(&work, "x")),
            nice(&diff::derivative(&work, "y")),
        )
    } else {
        (hx.clone(), hy.clone())
    };
    let mirrored = |ps: Vec<(Sym, Sym)>| -> Vec<(Sym, Sym)> {
        if !mirror {
            return ps;
        }
        let mut out = Vec::new();
        for (a, b) in ps {
            let positive = (0..PARAM_TRY.len())
                .all(|w| wc.at(&a, 0.0, 0.0, w) > 1e-12 && wc.at(&b, 0.0, 0.0, w) > 1e-12);
            if !positive {
                continue;
            }
            for (sx, sy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                let p = (
                    nice(&mul(vec![n(sx), a.clone()])),
                    nice(&mul(vec![n(sy), b.clone()])),
                );
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out
    };
    let mut tangents =
        |title: &str, label: &str, a: &Sym, other: &Sym, st: &mut Steps| -> Vec<(Sym, Sym)> {
            heading(st, title);
            let which = if label.starts_with("Horizontal") {
                "F_{x}"
            } else {
                "F_{y}"
            };
            st.push(
                format!("Solve ${which}=0$ together with the curve's equation"),
                format!("{}=0,\\ {}=0", latex(a), latex(&work)),
            );
            match on_curve(a, &work, &wc, mirror, st) {
                Some(ps) => {
                    let kept: Vec<(Sym, Sym)> = ps
                        .into_iter()
                        .filter(|(px, py)| !wc.zero_at(other, px, py))
                        .collect();
                    let quarter = kept.clone();
                    let all = mirrored(kept);
                    let shown = if all.is_empty() {
                        "\\text{none}".to_owned()
                    } else if mirror {
                        // (±a, ±b): one point in each quadrant.
                        quarter
                            .iter()
                            .filter(|(a, b)| all.contains(&(a.clone(), b.clone())))
                            .map(|(a, b)| {
                                format!("\\left(\\pm {},\\pm {}\\right)", latex(a), latex(b))
                            })
                            .collect::<Vec<_>>()
                            .join(",\\ ")
                    } else {
                        all.iter()
                            .map(|(a, b)| point(a, b))
                            .collect::<Vec<_>>()
                            .join(",\\ ")
                    };
                    if mirror && !all.is_empty() {
                        st.push("Reflect into the other quadrants", shown.clone());
                    }
                    lines.push(line(label, shown, points_row(&all)));
                    all
                }
                None => {
                    st.push("Solve couldn't solve these together", "");
                    lines.push(line(label, "\\text{not found exactly}", None));
                    Vec::new()
                }
            }
        };
    let flat = tangents("Horizontal tangents", "Horizontal tangents", &wx, &wy, st);
    let _ = tangents("Vertical tangents", "Vertical tangents", &wy, &wx, st);
    // Highest and lowest points: y'' = −F_xx/F_y where F_x = 0.
    if params.is_empty() && !flat.is_empty() && !mirror {
        let hxx = nice(&diff::derivative(&hx, "x"));
        let mut tops = Vec::new();
        let mut bottoms = Vec::new();
        for (a, b) in &flat {
            let (xv, yv) = (a.value(), b.value());
            let y2 = -c.at(&hxx, xv, yv, 0) / c.at(&hy, xv, yv, 0);
            if y2 < -1e-12 {
                tops.push(point(a, b));
            } else if y2 > 1e-12 {
                bottoms.push(point(a, b));
            }
        }
        if !tops.is_empty() || !bottoms.is_empty() {
            st.push(
                "Where $F_{x}=0$, $\\frac{d^{2}y}{dx^{2}}=-\\frac{F_{xx}}{F_{y}}$: negative is a local top of the curve, positive a local bottom",
                format!("F_{{xx}}={}", latex(&hxx)),
            );
        }
        if !tops.is_empty() {
            lines.push(line("Local tops", tops.join(",\\ "), None));
        }
        if !bottoms.is_empty() {
            lines.push(line("Local bottoms", bottoms.join(",\\ "), None));
        }
    }
    // Both zero: where the curve crosses itself or has a cusp.
    if !mirror {
        let mut quiet = Steps::quiet();
        if let Some(ps) = on_curve(&hx, &h, &c, false, &mut quiet) {
            let sing: Vec<(Sym, Sym)> = ps
                .into_iter()
                .filter(|(px, py)| c.zero_at(&hy, px, py))
                .collect();
            if !sing.is_empty() {
                let shown = sing
                    .iter()
                    .map(|(a, b)| point(a, b))
                    .collect::<Vec<_>>()
                    .join(",\\ ");
                heading(st, "Singular points");
                st.push("$F_{x}$ and $F_{y}$ are both zero there: the curve crosses itself, has a cusp or an isolated point", shown.clone());
                lines.push(line("Singular points", shown, points_row(&sing)));
            }
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: &str) -> Vec<(String, String)> {
        let r = super::super::run(f, &[], Some("analyze"));
        assert!(r.error.is_none(), "{f}: {:?}", r.error);
        r.summary
            .iter()
            .map(|l| (l.label.clone(), l.latex.clone()))
            .collect()
    }

    fn get(lines: &[(String, String)], label: &str) -> String {
        lines
            .iter()
            .find(|l| l.0 == label)
            .map(|l| l.1.clone())
            .unwrap_or_else(|| panic!("no {label} in {lines:?}"))
    }

    #[test]
    fn rational_function() {
        let l = run("f(x)=\\frac{x^{2}-1}{x-2}");
        assert_eq!(get(&l, "Domain"), "x\\ne 2");
        assert_eq!(get(&l, "Vertical asymptotes"), "x=2");
        assert!(get(&l, "Slant asymptotes").starts_with("y=x+2"), "{l:?}");
        assert_eq!(
            get(&l, "Local maxima"),
            "\\left(2-\\sqrt{3},4-2\\sqrt{3}\\right)"
        );
        assert_eq!(get(&l, "Inflection points"), "\\text{none}");
    }

    #[test]
    fn cubic() {
        let l = run("y=x^{3}-3x");
        assert_eq!(get(&l, "Domain"), "\\left(-\\infty,\\infty\\right)");
        assert_eq!(
            get(&l, "Increasing on"),
            "\\left(-\\infty,-1\\right)\\cup \\left(1,\\infty\\right)"
        );
        assert_eq!(get(&l, "Decreasing on"), "\\left(-1,1\\right)");
        assert_eq!(get(&l, "Local maxima"), "\\left(-1,2\\right)");
        assert_eq!(get(&l, "Local minima"), "\\left(1,-2\\right)");
        assert_eq!(get(&l, "Inflection points"), "\\left(0,0\\right)");
        assert!(get(&l, "Symmetry").contains("odd"));
    }

    #[test]
    fn holes_logs_and_cusps() {
        let l = run("f(x)=\\frac{x^{2}-4}{x-2}");
        assert_eq!(get(&l, "Domain"), "x\\ne 2");
        assert_eq!(get(&l, "Holes"), "\\left(2,4\\right)");
        let l = run("f(x)=\\ln\\left(x^{2}-1\\right)");
        assert_eq!(
            get(&l, "Domain"),
            "\\left(-\\infty,-1\\right)\\cup \\left(1,\\infty\\right)"
        );
        assert_eq!(get(&l, "Vertical asymptotes"), "x=-1,\\ x=1");
        let l = run("f(x)=x^{\\frac{2}{3}}");
        assert_eq!(
            get(&l, "Local minima"),
            "\\left(0,0\\right)\\ \\text{(absolute)}"
        );
        assert_eq!(
            get(&l, "Concave down on"),
            "\\left(-\\infty,0\\right)\\cup \\left(0,\\infty\\right)"
        );
        let l = run("f(x)=\\sqrt{x}\\ln x");
        assert_eq!(get(&l, "Range"), "\\left[-\\frac{2}{e},\\infty\\right)");
    }

    #[test]
    fn periodic_functions() {
        let l = run("f(x)=\\sin x");
        assert_eq!(get(&l, "Period"), "2\\pi ");
        assert_eq!(get(&l, "Range"), "\\left[-1,1\\right]");
        assert!(get(&l, "x-intercepts").starts_with("x=\\pi k"), "{l:?}");
        assert!(
            get(&l, "Increasing on")
                .starts_with("\\left(2\\pi k-\\frac{\\pi }{2},2\\pi k+\\frac{\\pi }{2}\\right)"),
            "{l:?}"
        );
        let l = run("f(x)=\\tan x");
        assert!(
            get(&l, "Vertical asymptotes").starts_with("x=\\pi k+\\frac{\\pi }{2}"),
            "{l:?}"
        );
    }

    #[test]
    fn horizontal_asymptotes_and_sliders() {
        let l = run("f(x)=\\frac{1}{x^{2}+1}");
        assert_eq!(get(&l, "Range"), "\\left(0,1\\right]");
        assert!(get(&l, "Horizontal asymptotes").starts_with("y=0"));
        let r = super::super::run("f(x)=ax^{2}", &["a=-2".into()], Some("analyze"));
        assert!(r.error.is_none(), "{:?}", r.error);
        let l: Vec<(String, String)> = r
            .summary
            .iter()
            .map(|l| (l.label.clone(), l.latex.clone()))
            .collect();
        assert_eq!(
            get(&l, "Local maxima"),
            "\\left(0,0\\right)\\ \\text{(absolute)}"
        );
    }

    #[test]
    fn implicit_curves() {
        let l = run("x^{2}+y^{2}=25");
        assert_eq!(get(&l, "Slope"), "\\frac{dy}{dx}=-\\frac{x}{y}");
        assert_eq!(
            get(&l, "Horizontal tangents"),
            "\\left(0,5\\right),\\ \\left(0,-5\\right)"
        );
        let l = run("x^{3}+y^{3}=6xy");
        assert_eq!(get(&l, "Singular points"), "\\left(0,0\\right)");
        // The daily problem of 2026-12-26: four stationary points.
        let l = run("\\left|xy^{n}\\right|=x^{2}+\\left|y\\right|");
        assert_eq!(
            get(&l, "Horizontal tangents"),
            "\\left(\\pm \\frac{4^{\\frac{n}{2n-1}}}{2},\\pm 4^{\\frac{1}{2n-1}}\\right)"
        );
    }
}
