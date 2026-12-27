//! Laurent series and singular points.

use super::*;

// ---- Laurent series ------------------------------------------------------

/// Σ c[j] t^{lo + j}, known up to (not including) t^{lo + c.len()}.
#[derive(Clone, Debug)]
pub(super) struct Ser {
    lo: i64,
    c: Vec<Sym>,
}

pub(super) const T: &str = "t_{L}";

impl Ser {
    pub(super) fn hi(&self) -> i64 {
        self.lo + self.c.len() as i64
    }
    pub(super) fn at(&self, e: i64) -> Sym {
        if e < self.lo || e >= self.hi() {
            return n(0);
        }
        self.c[(e - self.lo) as usize].clone()
    }
    pub(super) fn constant(s: Sym, hi: i64) -> Ser {
        let len = hi.max(0) as usize;
        let mut c = vec![n(0); len];
        if len > 0 {
            c[0] = s;
        }
        Ser { lo: 0, c }
    }
    /// Drops leading zero terms.
    pub(super) fn normalize(mut self) -> Ser {
        while !self.c.is_empty() && is_zero_c(&self.c[0]) {
            self.c.remove(0);
            self.lo += 1;
        }
        self
    }
    pub(super) fn truncate(mut self, hi: i64) -> Ser {
        if self.hi() > hi {
            let keep = (hi - self.lo).max(0) as usize;
            self.c.truncate(keep);
        }
        self
    }
}

pub(super) fn is_zero_c(s: &Sym) -> bool {
    if s.is_zero() {
        return true;
    }
    if !s.names().iter().all(|n| is_constant_name(n)) {
        return false;
    }
    let c = value_of(s);
    c.finite() && c.abs() < 1e-13
}

pub(super) fn ser_add(a: &Ser, b: &Ser) -> Ser {
    let lo = a.lo.min(b.lo);
    let hi = a.hi().min(b.hi());
    let c = (lo..hi).map(|e| nice(&add2(a.at(e), b.at(e)))).collect();
    Ser { lo, c }
}

pub(super) fn ser_mul(a: &Ser, b: &Ser, hi: i64) -> Ser {
    let lo = a.lo + b.lo;
    let hi = hi.min(a.hi() + b.lo).min(b.hi() + a.lo);
    let mut c = Vec::new();
    for e in lo..hi {
        let mut terms = Vec::new();
        for i in a.lo..a.hi() {
            let j = e - i;
            if j < b.lo || j >= b.hi() {
                continue;
            }
            let (x, y) = (a.at(i), b.at(j));
            if x.is_zero() || y.is_zero() {
                continue;
            }
            terms.push(mul2(x, y));
        }
        c.push(nice(&add(terms)));
    }
    Ser { lo, c }
}

/// 1/a, with a normalized.
pub(super) fn ser_inv(a: &Ser, hi: i64) -> Option<Ser> {
    let a = a.clone().normalize();
    let c0 = a.c.first()?.clone();
    let lo = -a.lo;
    let count = (hi - lo).max(0).min(a.c.len() as i64) as usize;
    let mut d: Vec<Sym> = Vec::with_capacity(count);
    for k in 0..count {
        if k == 0 {
            d.push(nice(&div(n(1), c0.clone())));
            continue;
        }
        let mut terms = Vec::new();
        for j in 1..=k {
            terms.push(mul2(a.c[j].clone(), d[k - j].clone()));
        }
        d.push(nice(&neg(div(add(terms), c0.clone()))));
    }
    Some(Ser { lo, c: d })
}

/// Σ coef(n) wⁿ for a series w with no constant term.
pub(super) fn compose(w: &Ser, hi: i64, coef: &dyn Fn(usize) -> Sym) -> Ser {
    let mut total = Ser::constant(coef(0), hi);
    let mut power = Ser::constant(n(1), hi);
    let mut k = 1usize;
    while (k as i64) < hi && k < 40 {
        power = ser_mul(&power, w, hi);
        let a = coef(k);
        if !a.is_zero() {
            let term = Ser {
                lo: power.lo,
                c: power
                    .c
                    .iter()
                    .map(|x| nice(&mul2(a.clone(), x.clone())))
                    .collect(),
            };
            total = ser_add(&total, &term);
        }
        k += 1;
    }
    total.truncate(hi)
}

pub(super) fn factorial(k: usize) -> Sym {
    let mut f: i128 = 1;
    for j in 2..=k as i128 {
        f = f.saturating_mul(j);
    }
    n(f)
}

/// Splits a series with lo ≥ 0 into its constant term and the rest.
pub(super) fn split_constant(u: &Ser) -> Option<(Sym, Ser)> {
    if u.lo < 0 {
        return None;
    }
    let u0 = u.at(0);
    let mut rest = u.clone();
    if rest.lo == 0 && !rest.c.is_empty() {
        rest.c[0] = n(0);
    }
    Some((u0, rest.normalize()))
}

/// The series of `s` in T, up to (not including) T^hi.
pub(super) fn ser(s: &Sym, hi: i64, depth: usize) -> Option<Ser> {
    if depth > 30 || crate::symbolic::out_of_time() {
        return None;
    }
    if !s.has(T) {
        return Some(Ser::constant(s.clone(), hi));
    }
    match s {
        Sym::Var(_) => {
            let len = (hi - 1).max(0) as usize;
            let mut c = vec![n(0); len];
            if len > 0 {
                c[0] = n(1);
            }
            Some(Ser { lo: 1, c })
        }
        Sym::Add(xs) => {
            let mut total: Option<Ser> = None;
            for x in xs {
                let s = ser(x, hi, depth + 1)?;
                total = Some(match total {
                    None => s,
                    Some(t) => ser_add(&t, &s),
                });
            }
            total.map(Ser::normalize)
        }
        Sym::Mul(xs) => {
            // Each factor's leading power, so the others are worked out far
            // enough.
            let first: Vec<Ser> = xs
                .iter()
                .map(|x| ser(x, hi, depth + 1).map(Ser::normalize))
                .collect::<Option<_>>()?;
            let total_lo: i64 = first.iter().map(|s| s.lo).sum();
            let mut acc = Ser::constant(n(1), hi - total_lo + 1);
            for (x, s) in xs.iter().zip(first) {
                let need = hi - (total_lo - s.lo);
                let s = if s.hi() < need {
                    ser(x, need, depth + 1)?.normalize()
                } else {
                    s
                };
                acc = ser_mul(&acc, &s, hi.max(acc.lo + s.lo + 1));
            }
            Some(acc.truncate(hi).normalize())
        }
        Sym::Pow(b, e) if **b == var("e") => {
            let u = ser(e, hi.max(1), depth + 1)?.normalize();
            let (u0, w) = split_constant(&u)?;
            let series = compose(&w, hi, &|k| div(n(1), factorial(k)));
            let scale = nice(&exp(u0));
            Some(
                Ser {
                    lo: series.lo,
                    c: series
                        .c
                        .iter()
                        .map(|x| nice(&mul2(scale.clone(), x.clone())))
                        .collect(),
                }
                .normalize(),
            )
        }
        Sym::Pow(b, e) if !e.has(T) => {
            let q = e.as_q();
            let base = ser(b, hi, depth + 1)?.normalize();
            if let Some(q) = q.filter(|q| q.is_int() && q.n.abs() <= 30) {
                let k = q.n;
                if k == 0 {
                    return Some(Ser::constant(n(1), hi));
                }
                let m = k.unsigned_abs() as i64;
                // Each factor's lowest power is ±base.lo.
                let unit_lo = if k > 0 { base.lo } else { -base.lo };
                let need = hi - (m - 1) * unit_lo;
                let base_need = if k > 0 {
                    need
                } else {
                    // 1/b to T^need needs b to relative order need + b.lo.
                    base.lo + (need + base.lo)
                };
                let base = if base.hi() < base_need {
                    ser(b, base_need, depth + 1)?.normalize()
                } else {
                    base
                };
                let unit = if k > 0 { base } else { ser_inv(&base, need)? };
                let mut acc = unit.clone();
                for _ in 1..m {
                    acc = ser_mul(&acc, &unit, hi);
                }
                return Some(acc.truncate(hi).normalize());
            }
            // A non-whole power: only where the base isn't 0.
            if base.lo != 0 {
                return None;
            }
            let c0 = base.at(0);
            let (_, w) = split_constant(&base)?;
            let w = Ser {
                lo: w.lo,
                c: w.c
                    .iter()
                    .map(|x| nice(&div(x.clone(), c0.clone())))
                    .collect(),
            };
            let a = (**e).clone();
            let series = compose(&w, hi, &|k| {
                // binom(a, k)
                let mut top = vec![];
                for j in 0..k {
                    top.push(sub(a.clone(), n(j as i128)));
                }
                div(mul(top), factorial(k))
            });
            let scale = nice(&pow(c0, a.clone()));
            Some(
                Ser {
                    lo: series.lo,
                    c: series
                        .c
                        .iter()
                        .map(|x| nice(&mul2(scale.clone(), x.clone())))
                        .collect(),
                }
                .normalize(),
            )
        }
        Sym::Pow(b, e) => {
            // b^e = e^{e ln b}.
            ser(
                &exp(mul2((**e).clone(), func(Func::Ln, (**b).clone()))),
                hi,
                depth + 1,
            )
        }
        Sym::Fn(f, a) => {
            let u = ser(a, hi.max(1), depth + 1)?.normalize();
            match f {
                Func::Sin | Func::Cos | Func::Sinh | Func::Cosh => {
                    let (u0, w) = split_constant(&u)?;
                    let hyper = matches!(f, Func::Sinh | Func::Cosh);
                    let sign = |k: usize| {
                        if hyper || (k / 2).is_multiple_of(2) {
                            1
                        } else {
                            -1
                        }
                    };
                    let even = compose(&w, hi, &|k| {
                        if k % 2 == 0 {
                            div(n(sign(k)), factorial(k))
                        } else {
                            n(0)
                        }
                    });
                    let odd = compose(&w, hi, &|k| {
                        if k % 2 == 1 {
                            div(n(sign(k - 1)), factorial(k))
                        } else {
                            n(0)
                        }
                    });
                    // sin(u0 + w) = sin u0 cos w + cos u0 sin w, and so on.
                    let (p, q) = match f {
                        Func::Sin => (func(Func::Sin, u0.clone()), func(Func::Cos, u0)),
                        Func::Cos => (func(Func::Cos, u0.clone()), neg(func(Func::Sin, u0))),
                        Func::Sinh => (func(Func::Sinh, u0.clone()), func(Func::Cosh, u0)),
                        _ => (func(Func::Cosh, u0.clone()), func(Func::Sinh, u0)),
                    };
                    let scale = |s: &Ser, k: Sym| Ser {
                        lo: s.lo,
                        c: s.c
                            .iter()
                            .map(|x| nice(&mul2(k.clone(), x.clone())))
                            .collect(),
                    };
                    Some(ser_add(&scale(&even, nice(&p)), &scale(&odd, nice(&q))).normalize())
                }
                Func::Tan | Func::Tanh | Func::Cot | Func::Sec | Func::Csc => {
                    let (s_, c_) = if *f == Func::Tanh {
                        (Func::Sinh, Func::Cosh)
                    } else {
                        (Func::Sin, Func::Cos)
                    };
                    let a = (**a).clone();
                    let sin_s = ser(&func(s_, a.clone()), hi + 4, depth + 1)?.normalize();
                    let cos_s = ser(&func(c_, a), hi + 4, depth + 1)?.normalize();
                    let (top, bottom) = match f {
                        Func::Tan | Func::Tanh => (sin_s, cos_s),
                        Func::Cot => (cos_s, sin_s),
                        Func::Sec => (Ser::constant(n(1), hi + 4), cos_s),
                        _ => (Ser::constant(n(1), hi + 4), sin_s),
                    };
                    let inv = ser_inv(&bottom, hi - top.lo)?;
                    Some(ser_mul(&top, &inv, hi).normalize())
                }
                Func::Ln => {
                    if u.lo != 0 {
                        return None;
                    }
                    let c0 = u.at(0);
                    let (_, w) = split_constant(&u)?;
                    let w = Ser {
                        lo: w.lo,
                        c: w.c
                            .iter()
                            .map(|x| nice(&div(x.clone(), c0.clone())))
                            .collect(),
                    };
                    let series = compose(&w, hi, &|k| {
                        if k == 0 {
                            n(0)
                        } else {
                            frac(if k % 2 == 1 { 1 } else { -1 }, k as i128)
                        }
                    });
                    Some(ser_add(&series, &Ser::constant(func(Func::Ln, c0), hi)).normalize())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A Laurent series about a point.
pub(super) struct Laurent {
    /// Terms by power of (v − a), lowest first, and whether more follow.
    pub(super) terms: Vec<(i64, Sym)>,
    /// The expansion was found in powers of 1/(v − a): infinitely many
    /// negative powers.
    pub(super) essential: bool,
    pub(super) residue: Sym,
    /// The lowest power, when there are finitely many negative ones.
    pub(super) lowest: Option<i64>,
}

/// f's Laurent series in v about a, through (v − a)^{upto}.
pub(super) fn laurent(f: &Sym, v: &str, a: &Sym, upto: i64, alone: bool) -> Option<Laurent> {
    let shifted = f.subs_var(v, &add2(a.clone(), var(T)));
    if let Some(s) = ser(&shifted, upto + 1, 0) {
        let s = s.normalize();
        let terms: Vec<(i64, Sym)> = (s.lo..s.hi())
            .map(|e| (e, s.at(e)))
            .filter(|(_, c)| !is_zero_c(c))
            .collect();
        return Some(Laurent {
            residue: s.at(-1),
            lowest: Some(s.lo),
            terms,
            essential: false,
        });
    }
    // e^{1/z} and the like: in powers of s = 1/(v − a), valid on the
    // whole punctured plane when a is the only singular point.
    if !alone {
        return None;
    }
    let inverted = f.subs_var(v, &add2(a.clone(), div(n(1), var(T))));
    let s = ser(&inverted, 7, 0)?.normalize();
    let terms: Vec<(i64, Sym)> = (s.lo..s.hi())
        .map(|e| (-e, s.at(e)))
        .filter(|(_, c)| !is_zero_c(c))
        .collect();
    Some(Laurent {
        residue: s.at(1),
        lowest: None,
        terms,
        essential: true,
    })
}

/// The series as LaTeX in powers of (v − a).
pub(super) fn laurent_latex(l: &Laurent, v: &str, a: &Sym) -> String {
    let base = nice(&sub(var(v), a.clone()));
    let mut terms = l.terms.clone();
    // Principal part first, most negative power first, unless essential
    // (then the positive powers come first, as there are finitely many).
    if l.essential {
        terms.sort_by_key(|(e, _)| -e);
    } else {
        terms.sort_by_key(|(e, _)| *e);
    }
    let mut out = String::new();
    for (e, c) in &terms {
        let t = term_latex(c, &base, *e);
        if out.is_empty() {
            out = t;
        } else if t.starts_with('-') {
            out.push_str(&t);
        } else {
            out.push('+');
            out.push_str(&t);
        }
    }
    if out.is_empty() {
        out = "0".into();
    }
    format!("{out}+\\cdots")
}

/// c·base^e without multiplying the power out.
pub(super) fn term_latex(c: &Sym, base: &Sym, e: i64) -> String {
    if e == 0 {
        return latex(c);
    }
    let (c, sign) = if c.is_negative() {
        (nice(&neg(c.clone())), "-")
    } else {
        (c.clone(), "")
    };
    let b = wrap(base);
    let power = match e.abs() {
        1 => latex(base),
        k => format!("{b}^{{{k}}}"),
    };
    let (top, bottom) = num_den(&c);
    let top_l = if matches!(top, Sym::Add(_)) {
        format!("\\left({}\\right)", latex(&top))
    } else {
        latex(&top)
    };
    if e > 0 {
        let p = if e == 1 { b.clone() } else { power };
        return if bottom.is_one() {
            if top.is_one() {
                format!("{sign}{p}")
            } else {
                format!("{sign}{top_l}{p}")
            }
        } else if top.is_one() {
            format!("{sign}\\frac{{{p}}}{{{}}}", latex(&bottom))
        } else {
            format!("{sign}\\frac{{{top_l}{p}}}{{{}}}", latex(&bottom))
        };
    }
    let below = if bottom.is_one() {
        power
    } else {
        format!("{}{}", latex(&bottom), if e == -1 { b } else { power })
    };
    format!("{sign}\\frac{{{}}}{{{below}}}", latex(&top))
}

// ---- Singular points ---------------------------------------------------------

pub(super) enum Singular {
    Points(Vec<Sym>),
    /// Infinitely many: the general solutions in k.
    Infinite(Vec<Sym>),
}

/// Where f(v) isn't defined: the zeros of what it divides by.
pub(super) fn singular_points(f: &Sym, v: &str) -> Result<Singular, String> {
    let mut bases: Vec<Sym> = Vec::new();
    let mut branch = false;
    walk(f, &mut |s| match s {
        Sym::Pow(b, e) if b.has(v) && **b != var("e") => match e.as_q() {
            Some(q) if q.is_int() && q.n < 0 => {
                if !bases.contains(b) {
                    bases.push((**b).clone());
                }
            }
            Some(q) if q.is_int() => {}
            _ => branch = true,
        },
        Sym::Fn(Func::Ln | Func::Log, a) if a.has(v) => branch = true,
        Sym::Fn(Func::Tan | Func::Sec, a) if a.has(v) => {
            bases.push(func(Func::Cos, (**a).clone()));
        }
        Sym::Fn(Func::Cot | Func::Csc, a) if a.has(v) => {
            bases.push(func(Func::Sin, (**a).clone()));
        }
        Sym::Fn(Func::Tanh, a) if a.has(v) => {
            bases.push(func(Func::Cosh, (**a).clone()));
        }
        _ => {}
    });
    if branch {
        return Err("This has a logarithm or a fractional power of the variable: it has a branch cut, not isolated singular points".into());
    }
    let mut points: Vec<Sym> = Vec::new();
    let mut general: Vec<Sym> = Vec::new();
    let mut quiet = Steps::quiet();
    for b in bases {
        match solve_for(&b, v, &mut quiet)? {
            Roots::Exact(list) => {
                for p in list {
                    let target = if p.has("k") {
                        &mut general
                    } else {
                        &mut points
                    };
                    if !target.iter().any(|q| tidy_same(q, &p)) {
                        target.push(p);
                    }
                }
            }
            Roots::Numeric(list) => {
                for c in list {
                    let p = rect(&num_f64(round(c.re)), &num_f64(round(c.im)));
                    if !points.iter().any(|q| tidy_same(q, &p)) {
                        points.push(p);
                    }
                }
            }
            Roots::Every => return Err("This is undefined everywhere".into()),
        }
    }
    points.sort_by(|a, b| {
        let (x, y) = (value_of(a), value_of(b));
        x.abs()
            .total_cmp(&y.abs())
            .then(x.arg().total_cmp(&y.arg()))
    });
    if !general.is_empty() {
        return Ok(Singular::Infinite(general));
    }
    Ok(Singular::Points(points))
}

pub(super) fn walk(s: &Sym, f: &mut dyn FnMut(&Sym)) {
    f(s);
    match s {
        Sym::Add(xs) | Sym::Mul(xs) => xs.iter().for_each(|x| walk(x, f)),
        Sym::Pow(a, b) => {
            walk(a, f);
            walk(b, f);
        }
        Sym::Fn(_, a) => walk(a, f),
        _ => {}
    }
}

/// The singular points of a general family (in k) within distance `reach`
/// of the origin.
pub(super) fn enumerate(general: &[Sym], reach: f64) -> Vec<Sym> {
    let mut out: Vec<Sym> = Vec::new();
    for g in general {
        for k in -60..=60 {
            let p = nice(&g.subs_var("k", &n(k)));
            if value_of(&p).abs() <= reach && !out.iter().any(|q| tidy_same(q, &p)) {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| {
        let (x, y) = (value_of(a), value_of(b));
        x.abs()
            .total_cmp(&y.abs())
            .then(x.arg().total_cmp(&y.arg()))
    });
    out
}

/// The residue of f at a, with the working.
pub(super) fn residue_at(
    f: &Sym,
    v: &str,
    a: &Sym,
    alone: bool,
    st: &mut Steps,
) -> Result<Sym, String> {
    let x = name(v);
    let at = latex(a);
    let gap = latex(&nice(&sub(var(v), a.clone())));
    let gap_p = if a.is_zero() {
        gap.clone()
    } else {
        format!("({gap})")
    };
    let l = laurent(f, v, a, 0, alone).ok_or_else(|| {
        format!("Solve can't expand this about ${x}={at}$, so it can't find the residue there")
    })?;
    let res = match number_parts(&l.residue) {
        Some((p, q)) => rect(&p, &q),
        None => nice(&l.residue),
    };
    let shown = latex(&res);
    match (l.essential, l.lowest) {
        (true, _) => st.push(
            format!("${x}={at}$ is an essential singularity: the residue is the coefficient of $\\frac{{1}}{{{}}}$ in the Laurent series", latex(&nice(&sub(var(v), a.clone())))),
            format!("\\operatorname{{Res}}_{{{x}={at}}}={shown}"),
        ),
        (false, Some(lo)) if lo >= 0 => st.push(
            format!("${x}={at}$ is a removable singularity, so the residue is $0$"),
            format!("\\operatorname{{Res}}_{{{x}={at}}}=0"),
        ),
        (false, Some(-1)) => {
            // A simple pole: lim (z − a) f(z), or P(a)/Q'(a).
            let (top, bottom) = num_den(f);
            let formula = if bottom.has(v) && !top.is_zero() {
                let dq = crate::symbolic::diff::derivative(&bottom, v);
                let pa = nice(&top.subs_var(v, a));
                let dqa = nice(&dq.subs_var(v, a));
                if is_zero_c(&dqa) {
                    String::new()
                } else {
                    format!(
                        "=\\frac{{P({at})}}{{Q'({at})}}=\\frac{{{}}}{{{}}}",
                        latex(&pa),
                        latex(&dqa)
                    )
                }
            } else {
                String::new()
            };
            st.push(
                format!("${x}={at}$ is a simple pole: $\\operatorname{{Res}}=\\lim_{{{x}\\to {at}}}{gap_p}f({x})$, which for $f=\\frac{{P}}{{Q}}$ is $\\frac{{P(a)}}{{Q'(a)}}$"),
                format!("\\operatorname{{Res}}_{{{x}={at}}}{formula}={shown}"),
            );
        }
        (false, Some(lo)) => {
            let m = -lo;
            st.push(
                format!(
                    "${x}={at}$ is a pole of order ${m}$: $\\operatorname{{Res}}=\\frac{{1}}{{({m}-1)!}}\\lim_{{{x}\\to {at}}}\\frac{{d^{{{}}}}}{{d{x}^{{{}}}}}\\left[{gap_p}^{{{m}}}f({x})\\right]$, the coefficient of $\\frac{{1}}{{{gap}}}$",
                    m - 1,
                    m - 1
                ),
                format!("\\operatorname{{Res}}_{{{x}={at}}}={shown}"),
            );
        }
        _ => {}
    }
    Ok(res)
}
