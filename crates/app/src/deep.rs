//! Reference orbits for zooming a typed fractal past f32: the GPU follows
//! each pixel's difference from one reference point whose orbit is worked
//! out here, so it must be one that lasts (doesn't escape early) and, for
//! very deep views, is worked out with more digits than f64 has.

use graph_expr::Recurrence;

/// Views narrower than this share of their distance from 0 (per pixel) go
/// by perturbation; above it plain f32 is sharp enough and quicker.
pub const DEEP_BELOW: f64 = 1e-5;

/// The orbit of `p`, z_0 first, in f64, until it escapes or the iterations
/// run out. Settling fractals carry on to the end.
pub fn orbit_f64(
    r: &Recurrence,
    p: [f64; 2],
    iterations: u32,
    bailout2: f64,
    converge: bool,
) -> Vec<[f32; 2]> {
    let mut z = r.first(p);
    let mut prev = [0.0, 0.0];
    let mut out = Vec::with_capacity(iterations as usize + 1);
    out.push(z.map(|v| v as f32));
    for n in 0..iterations {
        let next = r.next(z, p, prev, n as f64);
        if !(next[0].is_finite() && next[1].is_finite()) {
            break;
        }
        prev = z;
        z = next;
        out.push(z.map(|v| v as f32));
        if !converge && z[0] * z[0] + z[1] * z[1] > bailout2 {
            break;
        }
    }
    out
}

/// A point of the view whose orbit lasts longest, nearest the middle
/// first, with its orbit. `orbit` works one out for a point given as its
/// offset from `center`.
pub fn choose_reference<T: Copy>(
    candidates: &[([f64; 2], T)],
    iterations: u32,
    orbit: &mut dyn FnMut(T) -> Vec<[f32; 2]>,
) -> Option<([f64; 2], Vec<[f32; 2]>)> {
    let mut best: Option<([f64; 2], Vec<[f32; 2]>)> = None;
    for &(offset, p) in candidates {
        let o = orbit(p);
        let full = o.len() > iterations as usize;
        if best.as_ref().is_none_or(|(_, b)| o.len() > b.len()) {
            best = Some((offset, o));
        }
        if full {
            break;
        }
    }
    best
}

/// Offsets from the middle of a view `half` wide and high (each way) to
/// try as references: the middle, then a spreading grid.
pub fn candidate_offsets(half: [f64; 2]) -> Vec<[f64; 2]> {
    let mut out = vec![[0.0, 0.0]];
    for ring in 1..=3 {
        let f = ring as f64 / 3.5;
        for (i, j) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            out.push([i as f64 * f * half[0], j as f64 * f * half[1]]);
        }
    }
    out
}

/// `v` as an f32 mantissa and a power of two.
pub fn mantissa_exponent(v: f64) -> (f32, i32) {
    if v == 0.0 || !v.is_finite() {
        return (v as f32, 0);
    }
    let e = v.abs().log2().floor() as i32;
    let m = v / 2f64.powi(e);
    (m as f32, e)
}
