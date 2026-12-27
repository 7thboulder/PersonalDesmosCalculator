//! Checking answers numerically.

use super::*;

// ---- Checking ---------------------------------------------------------------------

/// Σ ∫ g(x)·kernel(x) dx over the pieces, numerically; None when a piece
/// hasn't died away where the integral is cut off, or has δ in it… δ is
/// done exactly.
pub(super) fn integral_num(
    ps: &[Piece],
    x: &str,
    kernel: &dyn Fn(f64) -> cplx::C,
) -> Option<cplx::C> {
    let at = |g: &Sym, t: f64| cplx::ceval(g, &|n| (n == x).then_some(cplx::C::new(t, 0.0)));
    let mut total = cplx::C::new(0.0, 0.0);
    let add = |a: cplx::C, b: cplx::C| cplx::C::new(a.re + b.re, a.im + b.im);
    for p in ps {
        if let Some(a) = &p.delta {
            let a = a.value();
            let (g, k) = (at(&p.g, a), kernel(a));
            total = add(
                total,
                cplx::C::new(g.re * k.re - g.im * k.im, g.re * k.im + g.im * k.re),
            );
            continue;
        }
        const CUT: f64 = 60.0;
        let lo = p.win.lo.as_ref().map_or(-CUT, |s| s.value().max(-CUT));
        let hi = p.win.hi.as_ref().map_or(CUT, |s| s.value().min(CUT));
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        if hi <= lo {
            continue;
        }
        let open = [
            p.win.lo.is_none().then_some(lo),
            p.win.hi.is_none().then_some(hi),
        ];
        for end in open.into_iter().flatten() {
            let g = at(&p.g, end);
            if !(g.re.abs() + g.im.abs() < 1e-11) {
                return None;
            }
        }
        // In unit chunks, so a narrow bump in a long range isn't missed.
        let part = |re: bool| {
            let chunks = ((hi - lo).ceil() as usize).max(1);
            let width = (hi - lo) / chunks as f64;
            (0..chunks)
                .map(|c| {
                    crate::calculus::integrate(
                        &mut |t| {
                            let (g, k) = (at(&p.g, t), kernel(t));
                            if re {
                                g.re * k.re - g.im * k.im
                            } else {
                                g.re * k.im + g.im * k.re
                            }
                        },
                        lo + c as f64 * width,
                        lo + (c + 1) as f64 * width,
                    )
                })
                .sum::<f64>()
        };
        total = add(total, cplx::C::new(part(true), part(false)));
    }
    Some(total)
}

/// The value of the pieces at a point; None with δ in them.
pub(super) fn pieces_value(ps: &[Piece], x: &str, t: f64) -> Option<cplx::C> {
    let mut total = cplx::C::new(0.0, 0.0);
    for p in ps {
        if p.delta.is_some() {
            return None;
        }
        let inside = p.win.lo.as_ref().is_none_or(|a| t >= a.value())
            && p.win.hi.as_ref().is_none_or(|b| t < b.value());
        if inside {
            let c = cplx::ceval(&p.g, &|n| (n == x).then_some(cplx::C::new(t, 0.0)));
            total = cplx::C::new(total.re + c.re, total.im + c.im);
        }
    }
    Some(total)
}

/// An answer as pieces; None with δ in it.
pub(super) fn outs_pieces(outs: &[Out]) -> Option<Vec<Piece>> {
    outs.iter()
        .map(|o| match o {
            Out::Plain(s) => Some(Piece {
                g: s.clone(),
                win: Window::ALL,
                delta: None,
            }),
            Out::Step { coef, at, right } => Some(Piece {
                g: coef.clone(),
                win: if *right {
                    Window {
                        lo: Some(at.clone()),
                        hi: None,
                    }
                } else {
                    Window {
                        lo: None,
                        hi: Some(at.clone()),
                    }
                },
                delta: None,
            }),
            Out::Delta { .. } => None,
        })
        .collect()
}

/// The transform worked out numerically at a few points against the
/// answer, one way or (when that integral doesn't settle) the other.
pub(super) fn check(
    pieces: &[Piece],
    v: &str,
    outs: &[Out],
    w: &str,
    which: Which,
) -> Option<bool> {
    let answer = outs_pieces(outs);
    let half = |ps: &[Piece]| -> Vec<Piece> {
        ps.iter()
            .filter_map(|q| {
                q.win
                    .meet(&Window {
                        lo: Some(n(0)),
                        hi: None,
                    })
                    .ok()
                    .flatten()
                    .map(|win| Piece { win, ..q.clone() })
            })
            .collect()
    };
    let expi = |sign: f64, p: f64| move |t: f64| cplx::C::new((p * t).cos(), sign * (p * t).sin());
    let tau = 2.0 * std::f64::consts::PI;
    let scaled = |c: cplx::C, k: f64| cplx::C::new(c.re * k, c.im * k);
    // (the integral, the value it should have) at p, each way round.
    let way = |p: f64, first: bool| -> Option<(cplx::C, cplx::C)> {
        let ans = answer.as_deref()?;
        match (which, first) {
            (Which::Forward, true) => Some((
                integral_num(pieces, v, &expi(-1.0, p))?,
                pieces_value(ans, w, p)?,
            )),
            (Which::Forward, false) => Some((
                scaled(integral_num(ans, w, &expi(1.0, p))?, 1.0 / tau),
                pieces_value(pieces, v, p)?,
            )),
            (Which::Inverse, true) => Some((
                integral_num(ans, w, &expi(-1.0, p))?,
                pieces_value(pieces, v, p)?,
            )),
            (Which::Inverse, false) => Some((
                scaled(integral_num(pieces, v, &expi(1.0, p))?, 1.0 / tau),
                pieces_value(ans, w, p)?,
            )),
            (Which::Hilbert, _) => None,
            (_, _) if p <= 0.0 => None,
            (Which::Cosine | Which::Sine | Which::InverseCosine | Which::InverseSine, _) => {
                let cos = matches!(which, Which::Cosine | Which::InverseCosine);
                let forward_kind = matches!(which, Which::Cosine | Which::Sine);
                let k = move |t: f64| {
                    cplx::C::new(if cos { (p * t).cos() } else { (p * t).sin() }, 0.0)
                };
                // F = ∫₀^∞ f·trig and f = (2/π)∫₀^∞ F·trig.
                let (from, from_var, to, to_var, factor) = match (forward_kind, first) {
                    (true, true) => (half(pieces), v, ans.to_vec(), w, 1.0),
                    (true, false) => (half(ans), w, pieces.to_vec(), v, 2.0 / std::f64::consts::PI),
                    (false, true) => (half(pieces), v, ans.to_vec(), w, 2.0 / std::f64::consts::PI),
                    (false, false) => (half(ans), w, pieces.to_vec(), v, 1.0),
                };
                Some((
                    scaled(integral_num(&from, from_var, &k)?, factor),
                    pieces_value(&to, to_var, p)?,
                ))
            }
        }
    };
    let close = |a: cplx::C, b: cplx::C| {
        let size = 1.0 + b.re.abs() + b.im.abs();
        ((a.re - b.re).abs() + (a.im - b.im).abs()) / size < 1e-5
    };
    for first in [true, false] {
        let mut passed = 0;
        let mut failed = false;
        for p in [0.7, 1.9, -1.3, 2.6] {
            let Some((num, ans)) = way(p, first) else {
                continue;
            };
            if !(num.re.is_finite()
                && num.im.is_finite()
                && ans.re.is_finite()
                && ans.im.is_finite())
            {
                continue;
            }
            if close(num, ans) {
                passed += 1;
            } else {
                failed = true;
            }
        }
        if failed {
            return Some(false);
        }
        if passed >= 2 {
            return Some(true);
        }
    }
    None
}
