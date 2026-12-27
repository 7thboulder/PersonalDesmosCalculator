//! Where the function is defined, and points on the x axis and how they
//! repeat.

use super::*;

// ---- Where the function is defined ----------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Need {
    NonZero,
    Positive,
    NonNegative,
}

#[derive(Clone)]
pub(super) struct Cond {
    pub(super) u: Sym,
    pub(super) need: Need,
    pub(super) why: String,
}

impl Cond {
    pub(super) fn holds(&self, y: f64) -> bool {
        if !y.is_finite() {
            return false;
        }
        match self.need {
            Need::NonZero => y.abs() > 1e-12,
            Need::Positive => y > 1e-12,
            Need::NonNegative => y >= -1e-12,
        }
    }

    pub(super) fn shown(&self) -> String {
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
pub(super) fn conditions(f: &Sym, v: &str, out: &mut Vec<Cond>, unsure: &mut bool) {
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
pub(super) struct Cut {
    pub(super) at: Sym,
    pub(super) x: f64,
}

/// The x axis the charts cover: the whole line, or one period [s, s + P)
/// of a periodic function, every answer then repeating every P.
#[derive(Clone)]
pub(super) struct Frame {
    pub(super) period: Option<(Sym, f64)>,
    pub(super) start: f64,
    /// Roots with an integer k in a function that doesn't repeat: only
    /// some of them were taken.
    pub(super) partial: std::cell::Cell<bool>,
}

impl Frame {
    pub(super) fn contains(&self, x: f64) -> bool {
        match &self.period {
            Some((_, p)) => x >= self.start - 1e-12 && x < self.start + p - 1e-12,
            None => true,
        }
    }

    /// Exact roots (which may hold the integer k) as the cuts in this frame.
    pub(super) fn cuts_of(&self, roots: &[Sym], v: &str) -> Vec<Cut> {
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
    pub(super) fn spans(&self, cuts: &[Cut]) -> Vec<(f64, f64)> {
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
    pub(super) fn sides(&self, cuts: &[Cut], j: usize) -> (usize, usize) {
        match &self.period {
            None => (j, j + 1),
            Some(_) => ((j + cuts.len() - 1) % cuts.len(), j),
        }
    }
}

pub(super) fn test_point((a, b): (f64, f64)) -> f64 {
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
pub(super) struct Run {
    pub(super) lo: Option<Sym>,
    pub(super) hi: Option<Sym>,
    pub(super) lo_cut: Option<usize>,
    pub(super) hi_cut: Option<usize>,
}

/// The runs of spans whose sign is `want`, joined across a cut where
/// `join(j)` (the function is defined and continuous there).
pub(super) fn runs(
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
pub(super) fn repeating(frame: &Frame, a: &Sym, v: &str) -> Sym {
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
pub(super) fn spread(frame: &Frame, xs: &[Sym], v: &str) -> Vec<Sym> {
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

pub(super) fn interval_latex(frame: &Frame, r: &Run, closed: (bool, bool), v: &str) -> String {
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

pub(super) fn union(parts: Vec<String>) -> String {
    if parts.is_empty() {
        "\\text{nowhere}".into()
    } else {
        parts.join("\\cup ")
    }
}

/// "for every integer k" after an answer that repeats.
pub(super) fn every_k(frame: &Frame, v: &str, s: String) -> String {
    if frame.period.is_some() && s.contains(integer_name(v)) {
        format!("{s}\\ \\text{{for every integer}}\\ {}", integer_name(v))
    } else {
        s
    }
}

/// The period of `f` when it repeats: the smallest of the trig periods
/// (and their multiples and halves) that numerically gives f(x + P) = f(x).
pub(super) fn period(f: &Sym, v: &str) -> Option<Sym> {
    let mut bases: Vec<Sym> = Vec::new();
    let mut linear = true;
    crate::symbolic::trigint::walk(f, &mut |t| {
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
pub(in crate::symbolic) fn undefined_points(d: &Sym, v: &str) -> Vec<Sym> {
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

pub(super) fn roots_of(g: &Sym, v: &str, st: &mut Steps) -> Option<Vec<Sym>> {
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
pub(super) fn scanned_edges(f: &Sym, v: &str, frame: &Frame) -> Vec<Sym> {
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
            out.push(crate::symbolic::vecalc::exact(0.5 * (lo + hi)));
        }
        prev = (x, y);
    }
    out
}

/// The domain: which cuts and spans of the line `f` is defined on.
pub(super) struct Domain {
    pub(super) conds: Vec<Cond>,
    pub(super) cuts: Vec<Cut>,
    /// The function itself, for points no condition explains.
    pub(super) f: Sym,
    pub(super) v: String,
}

impl Domain {
    pub(super) fn has(&self, x: f64) -> bool {
        self.conds.iter().all(|c| c.holds(c.u.at(&self.v, x))) && self.f.at(&self.v, x).is_finite()
    }

    /// Whether the exact point `c` is in the domain: a condition that is
    /// zero there decides it (≥ 0 holds, > 0 and ≠ 0 don't), the others
    /// are checked numerically.
    pub(super) fn has_cut(&self, c: &Cut) -> bool {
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
