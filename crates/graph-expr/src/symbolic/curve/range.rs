//! Sign charts and the range of the function.

use super::*;

/// The sign chart of g on each span: "x = t: g > 0".
pub(super) fn sign_chart(
    spans: &[(f64, f64)],
    signs: &[Option<i8>],
    g: &Sym,
    v: &str,
    gl: &str,
) -> String {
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
pub(super) fn scanned_zeros(g: &Sym, v: &str, frame: &Frame) -> Vec<Sym> {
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
                out.push(crate::symbolic::vecalc::exact(r));
            }
        }
        prev = (x, y);
    }
    out
}

/// One end of a range interval: its value, whether it is reached, and
/// ±∞.
#[derive(Clone)]
pub(super) struct Bound {
    pub(super) value: Option<Sym>,
    pub(super) x: f64,
    pub(super) reached: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn range(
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
                (Some(a), _) => match crate::symbolic::limits::end_value(f, v, Some(a), 0, side) {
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
                (None, _) => match crate::symbolic::limits::end_value(f, v, None, sign, 0) {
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
