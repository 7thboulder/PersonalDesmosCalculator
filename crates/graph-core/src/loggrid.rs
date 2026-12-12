//! Grid lines and numbers along a logarithmic axis, as on log paper.
//!
//! The paper is even in powers of ten, so the lines are picked by how many
//! pixels a power of ten spans:
//!
//! - crowded: a major line every 2, 5, 10, … powers of ten, minor lines
//!   at the powers of ten between;
//! - normal: a major line at each power of ten, minor lines at 2, 3, …, 9
//!   times it;
//! - zoomed in: majors at 1, 2 and 5 times each power of ten as well;
//! - zoomed in further: each stretch from m to m + 1 times a power of ten
//!   gets evenly spaced lines of its own, 1-2-5 as on a linear axis.
//!
//! Every major line is numbered.

use crate::grid::grid_spacing;

/// One line along a log axis.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    /// The world value, always above 0.
    pub at: f64,
    pub major: bool,
    /// The number written at a major line: digits and, for very large or
    /// small values, a raised power of ten.
    pub label: Option<(String, Option<String>)>,
}

/// log10(10/9): the narrowest gap between the 2…9 lines of one power of
/// ten, between 9 and 10, as a fraction of the power of ten.
const NINE_TO_TEN: f64 = 0.045_757_490_560_675_13;
/// log10(2): the narrowest gap between 1, 2, 5 and 10.
const ONE_TO_TWO: f64 = std::f64::consts::LOG10_2;
/// The most lines one axis draws, however far it is zoomed out.
const MAX_LINES: usize = 4000;

/// The lines across the paper from `p0` to `p1` (powers of ten, so the
/// view shows 10^p0 to 10^p1), at `upp` powers of ten per pixel. Major
/// lines aim to be at least `target_px` × 0.6 apart; minor ones no closer
/// than `min_minor_px`.
pub fn log_lines(p0: f64, p1: f64, upp: f64, target_px: f64, min_minor_px: f64) -> Vec<LogLine> {
    let mut out = Vec::new();
    if !(p0.is_finite() && p1.is_finite() && p1 > p0 && upp > 0.0) {
        return out;
    }
    // Pixels a power of ten spans.
    let decade = 1.0 / upp;
    let least = 0.6 * target_px;
    let (k0, k1) = (p0.floor() as i64, p1.ceil() as i64);
    let inside = |v: f64| {
        let p = v.log10();
        p >= p0 - 1e-9 && p <= p1 + 1e-9
    };
    if decade < least {
        // Several powers of ten to a major line: 1, 2, 5, 10, 20, …
        let mut n: i64 = 1;
        'grow: for base in [1i64, 10, 100, 1000, 10_000] {
            for m in [1, 2, 5] {
                n = m * base;
                if n as f64 * decade >= least {
                    break 'grow;
                }
            }
        }
        // Minor lines every n/5 or n/2 powers, when they are not a smear.
        let minor_n = match n {
            1 => 0,
            n if n % 5 == 0 => n / 5,
            n => n / 2,
        };
        let minor_n = if minor_n > 0 && minor_n as f64 * decade >= min_minor_px {
            minor_n
        } else {
            0
        };
        let step = if minor_n > 0 { minor_n } else { n };
        let mut k = k0.div_euclid(step) * step;
        while k <= k1 && out.len() < MAX_LINES {
            let at = 10f64.powi(k as i32);
            if at > 0.0 && at.is_finite() && inside(at) {
                let major = k.rem_euclid(n) == 0;
                out.push(LogLine {
                    at,
                    major,
                    label: major.then(|| power_label(k)),
                });
            }
            k += step;
        }
        return finish(out);
    }
    if decade * ONE_TO_TWO < least {
        // Powers of ten, with 2…9 between.
        for k in k0..=k1 {
            let at = 10f64.powi(k as i32);
            if inside(at) {
                out.push(LogLine {
                    at,
                    major: true,
                    label: Some(power_label(k)),
                });
            }
        }
        if decade * NINE_TO_TEN >= min_minor_px * 0.4 {
            push_multiples(&mut out, k0, k1, &inside, |_| false);
        }
        return finish(out);
    }
    if decade * NINE_TO_TEN < least {
        // 1, 2 and 5 times each power of ten are numbered.
        for k in k0..=k1 {
            let at = 10f64.powi(k as i32);
            if inside(at) {
                out.push(LogLine {
                    at,
                    major: true,
                    label: Some(power_label(k)),
                });
            }
        }
        push_multiples(&mut out, k0, k1, &inside, |m| m == 2 || m == 5);
        return finish(out);
    }
    // Zoomed in: each stretch from m to m + 1 times a power of ten is
    // split evenly, as finely as the screen there allows. The top of a
    // stretch is where its lines are closest together.
    for k in k0..=k1 {
        let unit = 10f64.powi(k as i32);
        for m in 1..=9i64 {
            let (lo, hi) = (m as f64 * unit, (m + 1) as f64 * unit);
            if hi.log10() < p0 || lo.log10() > p1 {
                continue;
            }
            let world_per_px = hi * std::f64::consts::LN_10 * upp;
            let s = grid_spacing(world_per_px, target_px);
            let (major, minor) = if s.major < unit {
                (s.major, s.minor)
            } else {
                (unit, unit / 5.0)
            };
            let minor = if minor / world_per_px >= min_minor_px {
                minor
            } else {
                major
            };
            let ratio = (major / minor).round().max(1.0) as i64;
            let count = ((hi - lo) / minor).round() as i64;
            let start = out.len();
            for j in 0..count {
                if out.len() - start > MAX_LINES {
                    break;
                }
                let at = lo + j as f64 * minor;
                if !inside(at) {
                    continue;
                }
                let is_major = j % ratio == 0;
                out.push(LogLine {
                    at,
                    major: is_major,
                    label: is_major.then(|| value_label(at, if j == 0 { unit } else { major })),
                });
            }
        }
    }
    finish(out)
}

/// The lines at m × 10^k for m = 2 … 9, majors where `major(m)` says.
fn push_multiples(
    out: &mut Vec<LogLine>,
    k0: i64,
    k1: i64,
    inside: &dyn Fn(f64) -> bool,
    major: impl Fn(i64) -> bool,
) {
    for k in k0..=k1 {
        if out.len() >= MAX_LINES {
            break;
        }
        let unit = 10f64.powi(k as i32);
        for m in 2..=9 {
            let at = m as f64 * unit;
            if inside(at) {
                let is_major = major(m);
                out.push(LogLine {
                    at,
                    major: is_major,
                    label: is_major.then(|| value_label(at, unit)),
                });
            }
        }
    }
}

/// The lines in order up the axis.
fn finish(mut out: Vec<LogLine>) -> Vec<LogLine> {
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// 10^k as Desmos numbers an axis: plain from 0.0001 to 100000, and a
/// raised power of ten beyond.
pub fn power_label(k: i64) -> (String, Option<String>) {
    if (-4..6).contains(&k) {
        let places = (-k).max(0) as usize;
        (format!("{:.places$}", 10f64.powi(k as i32)), None)
    } else {
        (
            "10".to_string(),
            Some(k.to_string().replace('-', "\u{2212}")),
        )
    }
}

/// A value at a major line `step` apart from the next: as many places as
/// the step needs, or m×10ⁿ for very large or small values.
fn value_label(v: f64, step: f64) -> (String, Option<String>) {
    let e = (v.log10() + 1e-9).floor() as i32;
    let step_e = (step.log10() + 1e-9).floor() as i32;
    let trim = |s: String| {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s
        }
    };
    if (-4..6).contains(&e) {
        let places = (-step_e).max(0) as usize;
        return (trim(format!("{v:.places$}")), None);
    }
    let mantissa = v / 10f64.powi(e);
    if (mantissa - 1.0).abs() < 1e-9 {
        return power_label(e as i64);
    }
    let places = (e - step_e).clamp(0, 6) as usize;
    (
        format!("{}\u{d7}10", trim(format!("{mantissa:.places$}"))),
        Some(e.to_string().replace('-', "\u{2212}")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn majors(lines: &[LogLine]) -> Vec<f64> {
        lines.iter().filter(|l| l.major).map(|l| l.at).collect()
    }

    fn close(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x / y - 1.0).abs() < 1e-9)
    }

    #[test]
    fn powers_of_ten_with_two_to_nine_between() {
        // 0.01 to 1000 across 600 px: 120 px a power of ten.
        let lines = log_lines(-2.0, 3.0, 5.0 / 600.0, 100.0, 6.0);
        assert!(close(
            &majors(&lines),
            &[0.01, 0.1, 1.0, 10.0, 100.0, 1000.0]
        ));
        let labels: Vec<_> = lines.iter().filter_map(|l| l.label.clone()).collect();
        assert_eq!(labels[0].0, "0.01");
        assert_eq!(labels[5].0, "1000");
        // 2…9 between each.
        assert_eq!(lines.len(), 6 + 5 * 8);
    }

    #[test]
    fn crowded_powers_skip_to_every_few() {
        // 1e-30 to 1e30 across 600 px: 10 px a power of ten.
        let lines = log_lines(-30.0, 30.0, 0.1, 100.0, 6.0);
        let m = majors(&lines);
        assert!(close(&m[..3], &[1e-30, 1e-20, 1e-10]), "{m:?}");
        let top = lines.iter().rev().find(|l| l.major).unwrap();
        assert_eq!(top.label, Some(("10".into(), Some("30".into()))));
        // Minor lines every other power, 20 px apart.
        assert!(lines
            .iter()
            .any(|l| !l.major && (l.at / 1e2 - 1.0).abs() < 1e-9));
    }

    #[test]
    fn zoomed_in_numbers_two_and_five() {
        // 1 to 10 across 600 px.
        let lines = log_lines(0.0, 1.0, 1.0 / 600.0, 100.0, 6.0);
        assert!(close(&majors(&lines), &[1.0, 2.0, 5.0, 10.0]));
    }

    #[test]
    fn zoomed_far_in_splits_evenly() {
        // 2 to 3 across 1000 px: lines every 0.1, numbered every 0.2 or so.
        let (p0, p1) = (2f64.log10(), 3f64.log10());
        let lines = log_lines(p0, p1, (p1 - p0) / 1000.0, 100.0, 6.0);
        let m = majors(&lines);
        assert!(m.len() >= 5 && m.len() <= 12, "{m:?}");
        assert!(lines
            .iter()
            .any(|l| l.label.as_ref().is_some_and(|t| t.0 == "2.5")));
    }

    #[test]
    fn labels_turn_to_powers_far_out() {
        assert_eq!(power_label(6), ("10".into(), Some("6".into())));
        assert_eq!(power_label(-5), ("10".into(), Some("\u{2212}5".into())));
        assert_eq!(power_label(-2).0, "0.01");
        assert_eq!(
            value_label(2e7, 1e7),
            ("2\u{d7}10".into(), Some("7".into()))
        );
    }
}
