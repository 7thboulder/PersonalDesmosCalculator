//! Ray optics, each a whole row:
//!
//! - `lens(f, P)` or `lens(f, P, c)`: a thin lens at x = c (0 when left
//!   out) with focal length f (negative for a diverging lens), an object
//!   arrow from the x axis up to P, the three principal rays and the image.
//! - `mirror(f, P)` or `mirror(f, P, c)`: a curved mirror at x = c, concave
//!   for f > 0 and convex for f < 0, with the same three rays reflected.
//! - `lenses(X, F, P)` or `lenses(X, F, P, n)`: thin lenses at the x
//!   positions X with focal lengths F, and n rays from P traced through
//!   them all, with the final image.
//! - `refract(n_1, n_2, θ)`: a ray meeting the surface y = 0 at the origin
//!   from above, at θ from the normal, with the reflected ray and the
//!   refracted one (or total internal reflection). θ may be a list.
//!
//! - `fringes(I, λ)` or `fringes(I, λ, x_0, x_1)`: what a screen shows for
//!   the intensity I(x), as a strip just under the x axis in the colour of
//!   light of wavelength λ nanometres, bright where I is largest, half as
//!   tall as I's highest point.
//!
//! The x axis is the optical axis. Rays use the row's colour, the object and
//! image arrows are dark, and virtual rays and images are dashed.

use super::*;
use crate::matrix::Ink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpticsFn {
    Lens,
    Mirror,
    Lenses,
    Refract,
    Fringes,
}

impl OpticsFn {
    pub fn from_name(name: &str) -> Option<OpticsFn> {
        Some(match name {
            "lens" => OpticsFn::Lens,
            "mirror" => OpticsFn::Mirror,
            "lenses" => OpticsFn::Lenses,
            "refract" => OpticsFn::Refract,
            "fringes" => OpticsFn::Fringes,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            OpticsFn::Lens => "lens",
            OpticsFn::Mirror => "mirror",
            OpticsFn::Lenses => "lenses",
            OpticsFn::Refract => "refract",
            OpticsFn::Fringes => "fringes",
        }
    }
}

/// The most lenses and the most rays a system draws.
const MAX_LENSES: usize = 50;
const MAX_RAYS: f64 = 60.0;

/// A number to 4 significant figures, as LaTeX.
fn num(v: f64) -> String {
    if !v.is_finite() {
        return "\\infty".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let digits = 3 - v.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits.clamp(-300, 300));
    let r = if digits >= 0 {
        (v * scale).round() / scale
    } else {
        v
    };
    crate::format::value_latex(if r == 0.0 { 0.0 } else { r })
}

/// The pieces a picture is made of.
struct Draw<'a>(&'a mut Vec<Stroke>);

impl Draw<'_> {
    fn line(&mut self, points: Vec<[f64; 2]>, ink: Ink, dashed: bool) {
        self.0.push(Stroke {
            points,
            ink,
            dashed,
            filled: false,
            label: None,
        });
    }
    fn fill(&mut self, points: Vec<[f64; 2]>, ink: Ink) {
        self.0.push(Stroke {
            points,
            ink,
            dashed: false,
            filled: true,
            label: None,
        });
    }
    /// An arrow from `base` to `tip`, with a head `head` long.
    fn arrow(&mut self, base: [f64; 2], tip: [f64; 2], head: f64, dashed: bool) {
        let (dx, dy) = (tip[0] - base[0], tip[1] - base[1]);
        let len = dx.hypot(dy);
        if !(len > 0.0) || !len.is_finite() {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let head = head.min(len * 0.45);
        let back = [tip[0] - ux * head, tip[1] - uy * head];
        let half = head * 0.45;
        self.line(vec![base, back], Ink::Arrow, dashed);
        self.fill(
            vec![
                tip,
                [back[0] - uy * half, back[1] + ux * half],
                [back[0] + uy * half, back[1] - ux * half],
            ],
            Ink::Arrow,
        );
    }
    /// A thin lens at x = c reaching `a` above and below the axis: bulging
    /// for a converging lens, waisted for a diverging one.
    fn lens(&mut self, c: f64, f: f64, a: f64) {
        let w = a * 0.1;
        let steps = 24;
        let half = |y: f64| {
            let t = (y / a).powi(2);
            if f > 0.0 {
                w * (1.0 - t) + w * 0.08
            } else {
                w * 0.25 + w * 0.8 * t
            }
        };
        let mut shape = Vec::with_capacity(2 * steps + 2);
        for i in 0..=steps {
            let y = -a + 2.0 * a * i as f64 / steps as f64;
            shape.push([c + half(y), y]);
        }
        for i in (0..=steps).rev() {
            let y = -a + 2.0 * a * i as f64 / steps as f64;
            shape.push([c - half(y), y]);
        }
        let mut outline = shape.clone();
        outline.push(shape[0]);
        self.fill(shape, Ink::Glass);
        self.line(outline, Ink::GlassEdge, false);
    }
}

/// Where the thin-lens (or mirror) equation 1/d_o + 1/d_i = 1/f puts the
/// image of an object `d_o` away: None for an object at the focus.
fn image_distance(f: f64, d_o: f64) -> Option<f64> {
    let d = d_o - f;
    if d.abs() <= 1e-12 * f.abs().max(d_o.abs()) {
        None
    } else {
        Some(f * d_o / d)
    }
}

/// What kind of image it is, in words.
fn describe(d_i: f64, m: f64) -> String {
    let real = if d_i > 0.0 { "real" } else { "virtual" };
    let way = if m < 0.0 { "inverted" } else { "upright" };
    let size = if (m.abs() - 1.0).abs() < 1e-9 {
        "same size"
    } else if m.abs() > 1.0 {
        "enlarged"
    } else {
        "reduced"
    };
    format!("{real}, {way}, {size}")
}

impl Env {
    pub(super) fn optics_row(&mut self, id: u64, f: OpticsFn, args: &[Expr]) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let result = match f {
            OpticsFn::Lens => self.lens_row(args, false, &mut row, &mut problems),
            OpticsFn::Mirror => self.lens_row(args, true, &mut row, &mut problems),
            OpticsFn::Lenses => self.lenses_row(args, &mut row, &mut problems),
            OpticsFn::Refract => self.refract_row(args, &mut row, &mut problems),
            OpticsFn::Fringes => self.fringes_row(args, &mut row, &mut problems),
        };
        let missing = slider_names(&problems.missing);
        let error = problems.first_message().or(result.err());
        if error.is_some() || !missing.is_empty() {
            row = RowAnalysis::new(id, RowKind::Curve);
        }
        row.missing = missing;
        row.error = error;
        row
    }

    fn optic_number(
        &mut self,
        e: &Expr,
        what: &str,
        p: &mut Problems,
    ) -> Result<Option<f64>, String> {
        match self.constant(e, p) {
            Some(Value::Number(v)) if v.is_finite() => Ok(Some(v)),
            None => Ok(None),
            _ => Err(format!("{what} must be one number")),
        }
    }

    fn optic_numbers(
        &mut self,
        e: &Expr,
        what: &str,
        p: &mut Problems,
    ) -> Result<Option<Vec<f64>>, String> {
        match self.constant(e, p) {
            Some(Value::Number(v)) if v.is_finite() => Ok(Some(vec![v])),
            Some(Value::Numbers(v)) if v.iter().all(|v| v.is_finite()) => Ok(Some(v)),
            None => Ok(None),
            _ => Err(format!("{what} must be a number or a list of numbers")),
        }
    }

    fn optic_point(&mut self, e: &Expr, p: &mut Problems) -> Result<Option<[f64; 2]>, String> {
        match self.constant(e, p) {
            Some(Value::Point(x, y)) if x.is_finite() && y.is_finite() => Ok(Some([x, y])),
            None => Ok(None),
            _ => Err("The object is a point, the tip of its arrow, such as (-6, 2)".into()),
        }
    }

    /// `lens(f, P, c)` and `mirror(f, P, c)`.
    fn lens_row(
        &mut self,
        args: &[Expr],
        mirror: bool,
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = if mirror {
            "Try mirror(f, P): a mirror at x = 0, concave for f > 0, with the object arrow up to the point P"
        } else {
            "Try lens(f, P): a lens at x = 0 with focal length f (negative to diverge), with the object arrow up to the point P"
        };
        let (f, p, c) = match args {
            [f, p] => (f, p, None),
            [f, p, c] => (f, p, Some(c)),
            _ => return Err(usage.into()),
        };
        let c = match c {
            Some(c) => self.optic_number(c, "The position c", problems)?,
            None => Some(0.0),
        };
        let (Some(f), Some([u, h]), Some(c)) = (
            self.optic_number(f, "The focal length f", problems)?,
            self.optic_point(p, problems)?,
            c,
        ) else {
            return Ok(());
        };
        if f == 0.0 {
            return Err("The focal length can't be 0".into());
        }
        let d_o = c - u;
        if d_o <= 0.0 {
            let side = if mirror {
                "in front of the mirror"
            } else {
                "left of the lens"
            };
            return Err(format!("Put the object {side}: P's x below {}", num(c)));
        }
        let image = image_distance(f, d_o);
        // How far right of the lens (or left of a mirror) rays go.
        let size = d_o.max(2.0 * f.abs()).max(h.abs());
        let mut reach = size * 1.4;
        if let Some(d_i) = image {
            if d_i.abs() < 25.0 * size {
                reach = reach.max(d_i.abs() * 1.3);
            }
        }
        // Each ray: its height at the lens and its slope after it, as height
        // per unit of distance travelled away from the lens (so a mirror's
        // rays travel left).
        let mut rays = vec![(h, -h / f), (0.0, -h / d_o)];
        let y3 = image.map(|_| -h * f / (d_o - f));
        if let Some(y3) = y3 {
            rays.push((y3, 0.0));
        }
        let mut draw = Draw(&mut row.picture);
        let a = rays
            .iter()
            .map(|r| r.0.abs())
            .fold(h.abs(), f64::max)
            .max(size * 0.15)
            * 1.2;
        let dir = if mirror { -1.0 } else { 1.0 };
        let x_at = |s: f64| c + dir * s;
        // The optic itself.
        if mirror {
            let r = 2.0 * f.abs();
            let a = a.min(r * 0.97);
            let arc = |y: f64| c - 2.0 * f + f.signum() * (r * r - y * y).sqrt();
            let pts: Vec<[f64; 2]> = (0..=40)
                .map(|i| {
                    let y = -a + 2.0 * a * i as f64 / 40.0;
                    [arc(y), y]
                })
                .collect();
            // Short strokes on the back of the mirror.
            let tick = a * 0.08;
            for i in 0..=10 {
                let y = -a + 2.0 * a * i as f64 / 10.0;
                let x = arc(y);
                draw.line(vec![[x, y], [x + tick, y + tick]], Ink::GlassEdge, false);
            }
            draw.line(pts, Ink::Silver, false);
        } else {
            draw.lens(c, f, a);
        }
        // The object.
        let head = (h.abs() * 0.18).max(size * 0.02);
        draw.arrow([u, 0.0], [u, h], head, false);
        // Incoming rays, from the tip of the object to the lens.
        for &(y, _) in &rays {
            draw.line(vec![[u, h], [c, y]], Ink::Row, false);
        }
        // Outgoing rays, and dashed lines back to a virtual image.
        for &(y, m) in &rays {
            draw.line(vec![[c, y], [x_at(reach), y + m * reach]], Ink::Row, false);
            if let Some(d_i) = image {
                if d_i < 0.0 && d_i.abs() < 25.0 * size {
                    draw.line(vec![[c, y], [x_at(d_i), y + m * d_i]], Ink::Row, true);
                }
            }
        }
        // Focal points, and the centre of curvature for a mirror.
        row.points.push([c - dir * f, 0.0]);
        if !mirror {
            row.points.push([c + f, 0.0]);
        } else {
            row.points.push([c - 2.0 * f, 0.0]);
        }
        let Some(d_i) = image else {
            row.verdict = Some(format!(
                "\\text{{object at the focus: the rays come out parallel, so there is no image}}\\ \\ f={}",
                num(f)
            ));
            return Ok(());
        };
        let m = -d_i / d_o;
        let hi = m * h;
        if d_i.abs() < 25.0 * size {
            let x = x_at(d_i);
            draw.arrow(
                [x, 0.0],
                [x, hi],
                (hi.abs() * 0.18).max(size * 0.02),
                d_i < 0.0,
            );
        }
        row.verdict = Some(format!(
            "d_{{o}}={},\\ d_{{i}}={},\\ m={}\\ \\ \\text{{({})}}",
            num(d_o),
            num(d_i),
            num(m),
            describe(d_i, m)
        ));
        Ok(())
    }

    /// `lenses(X, F, P, n)`: rays traced through several thin lenses.
    fn lenses_row(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try lenses(X, F, P): lenses at the x positions X with focal lengths F, and the object arrow up to P";
        let (xs, fs, p, n) = match args {
            [x, f, p] => (x, f, p, None),
            [x, f, p, n] => (x, f, p, Some(n)),
            _ => return Err(usage.into()),
        };
        let n = match n {
            Some(n) => match self.optic_number(n, "The number of rays n", problems)? {
                Some(v) if v >= 1.0 => Some(v.round().min(MAX_RAYS) as usize),
                Some(_) => return Err("The number of rays n must be 1 or more".into()),
                None => None,
            },
            None => Some(5),
        };
        let (Some(xs), Some(fs), Some([u, h]), Some(n)) = (
            self.optic_numbers(xs, "The positions X", problems)?,
            self.optic_numbers(fs, "The focal lengths F", problems)?,
            self.optic_point(p, problems)?,
            n,
        ) else {
            return Ok(());
        };
        if xs.len() != fs.len() {
            return Err(format!(
                "X has {} positions but F has {} focal lengths",
                xs.len(),
                fs.len()
            ));
        }
        if xs.is_empty() || xs.len() > MAX_LENSES {
            return Err(format!("Give from 1 to {MAX_LENSES} lenses"));
        }
        if fs.contains(&0.0) {
            return Err("A focal length can't be 0".into());
        }
        let mut lenses: Vec<(f64, f64)> = xs.into_iter().zip(fs).collect();
        lenses.sort_by(|a, b| a.0.total_cmp(&b.0));
        if u >= lenses[0].0 {
            return Err("Put the object left of the first lens".into());
        }
        // The image through each lens in turn: each image is the next
        // lens's object (virtual when it lies past that lens).
        let mut obj_x = u;
        let mut m_total = 1.0;
        let mut finite = true;
        for &(c, f) in &lenses {
            let d_o = c - obj_x;
            match image_distance(f, d_o) {
                Some(d_i) => {
                    m_total *= -d_i / d_o;
                    obj_x = c + d_i;
                }
                None => {
                    finite = false;
                    break;
                }
            }
        }
        let first = lenses[0].0;
        let last = lenses[lenses.len() - 1].0;
        let span = (last - u).max(h.abs());
        let image_near = finite && (obj_x - last).abs() < 10.0 * span;
        let end = if image_near && obj_x > last {
            obj_x + 0.3 * span
        } else {
            last + 0.5 * span
        };
        // Rays leave the tip of the object for heights from h to -h at the
        // first lens, then bend at each lens: slope -= height / f.
        let mut paths = Vec::with_capacity(n);
        let mut a: f64 = h.abs();
        for j in 0..n {
            let y0 = if n == 1 {
                0.0
            } else {
                h - 2.0 * h * j as f64 / (n - 1) as f64
            };
            let mut slope = (y0 - h) / (first - u);
            let mut path = vec![[u, h]];
            let (mut x, mut y) = (u, h);
            for &(c, f) in &lenses {
                y += slope * (c - x);
                x = c;
                path.push([x, y]);
                a = a.max(y.abs());
                slope -= y / f;
            }
            path.push([end, y + slope * (end - x)]);
            paths.push((path, [x, y], slope));
        }
        let a = (a * 1.2).max(span * 0.05);
        let mut draw = Draw(&mut row.picture);
        for &(c, f) in &lenses {
            draw.lens(c, f, a);
            row.points.push([c - f, 0.0]);
            row.points.push([c + f, 0.0]);
        }
        let head = (h.abs() * 0.18).max(span * 0.02);
        draw.arrow([u, 0.0], [u, h], head, false);
        let virtual_image = image_near && obj_x < last;
        for (path, out, slope) in paths {
            draw.line(path, Ink::Row, false);
            if virtual_image {
                draw.line(
                    vec![out, [obj_x, out[1] + slope * (obj_x - out[0])]],
                    Ink::Row,
                    true,
                );
            }
        }
        if !finite || !image_near {
            row.verdict = Some(
                "\\text{the rays leave parallel, or nearly: the final image is at infinity}".into(),
            );
            return Ok(());
        }
        let hi = m_total * h;
        draw.arrow(
            [obj_x, 0.0],
            [obj_x, hi],
            (hi.abs() * 0.18).max(span * 0.02),
            virtual_image,
        );
        let real = if virtual_image { "virtual" } else { "real" };
        let way = if m_total < 0.0 { "inverted" } else { "upright" };
        row.verdict = Some(format!(
            "x_{{i}}={},\\ m={}\\ \\ \\text{{(final image {real}, {way})}}",
            num(obj_x),
            num(m_total)
        ));
        Ok(())
    }

    /// `refract(n_1, n_2, θ)`: Snell's law at y = 0.
    fn refract_row(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try refract(n_1, n_2, θ): light in index n_1 above meets index n_2 below at θ from the normal";
        let [n1, n2, theta] = args else {
            return Err(usage.into());
        };
        let (Some(n1), Some(n2), Some(thetas)) = (
            self.optic_number(n1, "The index n_1", problems)?,
            self.optic_number(n2, "The index n_2", problems)?,
            self.optic_numbers(theta, "The angle θ", problems)?,
        ) else {
            return Ok(());
        };
        if n1 <= 0.0 || n2 <= 0.0 {
            return Err("Refractive indices must be more than 0".into());
        }
        let unit = if self.degrees {
            std::f64::consts::PI / 180.0
        } else {
            1.0
        };
        let shown = |rad: f64| {
            if self.degrees {
                format!("{}^{{\\circ}}", num(rad / unit))
            } else {
                num(rad)
            }
        };
        let len = 5.0;
        let mut draw = Draw(&mut row.picture);
        // The second medium, the surface and the normal.
        draw.fill(
            vec![[-len, 0.0], [len, 0.0], [len, -len], [-len, -len]],
            Ink::Glass,
        );
        draw.line(vec![[-len, 0.0], [len, 0.0]], Ink::GlassEdge, false);
        draw.line(vec![[0.0, -len], [0.0, len]], Ink::GlassEdge, true);
        let mut out = None;
        let mut total = false;
        for &t in &thetas {
            let t = t * unit;
            if !(t.abs() < std::f64::consts::FRAC_PI_2) {
                return Err("θ is measured from the normal, so it must be under 90°".into());
            }
            let (s, c) = (t.sin(), t.cos());
            draw.line(vec![[-len * s, len * c], [0.0, 0.0]], Ink::Row, false);
            let s2 = n1 * s / n2;
            if s2.abs() <= 1.0 {
                let c2 = (1.0 - s2 * s2).sqrt();
                draw.line(vec![[0.0, 0.0], [len * s2, -len * c2]], Ink::Row, false);
                // Some light is always reflected too.
                draw.line(vec![[0.0, 0.0], [len * s, len * c]], Ink::Row, true);
                out.get_or_insert(s2.asin());
            } else {
                total = true;
                draw.line(vec![[0.0, 0.0], [len * s, len * c]], Ink::Row, false);
            }
        }
        let critical = (n2 < n1).then(|| (n2 / n1).asin());
        let mut text = match (thetas.len(), out, total) {
            (1, Some(t2), _) => format!("\\theta_{{2}}={}", shown(t2)),
            (1, None, _) => "\\text{total internal reflection}".to_string(),
            (_, _, true) => "\\text{some rays are totally internally reflected}".to_string(),
            _ => "\\text{every ray refracts}".to_string(),
        };
        if let Some(cr) = critical {
            text.push_str(&format!(",\\ \\theta_{{c}}={}", shown(cr)));
        }
        row.points.push([0.0, 0.0]);
        row.verdict = Some(text);
        Ok(())
    }
}

/// The colour of light of wavelength `nm` nanometres (380 to 780), as red,
/// green and blue from 0 to 1, after Dan Bruton's approximation. Outside the
/// visible range: a pale grey.
pub fn wavelength_rgb(nm: f64) -> [f64; 3] {
    let (r, g, b) = match nm {
        w if (380.0..440.0).contains(&w) => (-(w - 440.0) / 60.0, 0.0, 1.0),
        w if (440.0..490.0).contains(&w) => (0.0, (w - 440.0) / 50.0, 1.0),
        w if (490.0..510.0).contains(&w) => (0.0, 1.0, -(w - 510.0) / 20.0),
        w if (510.0..580.0).contains(&w) => ((w - 510.0) / 70.0, 1.0, 0.0),
        w if (580.0..645.0).contains(&w) => (1.0, -(w - 645.0) / 65.0, 0.0),
        w if (645.0..=780.0).contains(&w) => (1.0, 0.0, 0.0),
        _ => return [0.55, 0.55, 0.55],
    };
    // Dimmer towards the ends, where the eye sees less.
    let k = match nm {
        w if w < 420.0 => 0.3 + 0.7 * (w - 380.0) / 40.0,
        w if w > 700.0 => 0.3 + 0.7 * (780.0 - w) / 80.0,
        _ => 1.0,
    };
    [r * k, g * k, b * k].map(|v: f64| v.powf(0.8))
}

/// Slices across a fringe strip.
const FRINGE_SLICES: usize = 800;

impl Env {
    /// `fringes(I, λ, x_0, x_1)`: the pattern on a screen.
    fn fringes_row(
        &mut self,
        args: &[Expr],
        row: &mut RowAnalysis,
        problems: &mut Problems,
    ) -> Result<(), String> {
        let usage = "Try fringes(I, λ): the intensity I(x) on a screen, in the colour of light of wavelength λ nm";
        let (i, lambda, range) = match args {
            [i, l] => (i, l, None),
            [i, l, a, b] => (i, l, Some((a, b))),
            _ => return Err(usage.into()),
        };
        let body = self.tool_body(i, usage)?;
        let (x0, x1) = match range {
            Some((a, b)) => match (
                self.optic_number(a, "x_0", problems)?,
                self.optic_number(b, "x_1", problems)?,
            ) {
                (Some(a), Some(b)) if a < b => (a, b),
                (Some(_), Some(_)) => return Err("The screen runs from x_0 up to x_1 > x_0".into()),
                _ => return Ok(()),
            },
            None => (-12.0, 12.0),
        };
        let (Some((_, program)), Some(nm)) = (
            self.in_x(&body, problems)?,
            self.optic_number(lambda, "The wavelength λ", problems)?,
        ) else {
            return Ok(());
        };
        let w = (x1 - x0) / FRINGE_SLICES as f64;
        let values: Vec<f64> = (0..FRINGE_SLICES)
            .map(|k| program.eval(x0 + (k as f64 + 0.5) * w))
            .collect();
        let top = values
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(0.0, f64::max);
        if !(top > 0.0) {
            return Err("I(x) must be more than 0 somewhere on the screen".into());
        }
        let rgb = wavelength_rgb(nm).map(|v| (v * 255.0).round() as u8);
        // The strip's height goes with I's, so the curve and strip fit together.
        let (y0, y1) = (-0.56 * top, -0.06 * top);
        // A dark screen behind, then each slice lit by its intensity.
        row.picture.push(Stroke {
            points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            ink: Ink::Tint([20, 20, 20, 255]),
            dashed: false,
            filled: true,
            label: None,
        });
        for (k, v) in values.into_iter().enumerate() {
            let t = if v.is_finite() {
                (v / top).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if t < 0.004 {
                continue;
            }
            let a = x0 + k as f64 * w;
            // A hair wider than the slice, so no seams show between them.
            let b = a + w * 1.05;
            row.picture.push(Stroke {
                points: vec![[a, y0], [b, y0], [b, y1], [a, y1]],
                ink: Ink::Tint([rgb[0], rgb[1], rgb[2], (t.powf(0.7) * 255.0).round() as u8]),
                dashed: false,
                filled: true,
                label: None,
            });
        }
        row.verdict = Some(format!(
            "\\text{{screen from }}x={}\\text{{ to }}{}\\text{{, at }}\\lambda={}\\text{{ nm}}",
            num(x0),
            num(x1),
            num(nm)
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_lens_images() {
        // An object 30 from a lens of focal length 10: image 15 beyond,
        // half size, inverted.
        let d_i = image_distance(10.0, 30.0).unwrap();
        assert!((d_i - 15.0).abs() < 1e-12);
        assert_eq!(describe(d_i, -d_i / 30.0), "real, inverted, reduced");
        // Inside the focal length: a virtual, upright, enlarged image.
        let d_i = image_distance(10.0, 5.0).unwrap();
        assert!((d_i + 10.0).abs() < 1e-12);
        assert_eq!(describe(d_i, -d_i / 5.0), "virtual, upright, enlarged");
        assert!(image_distance(10.0, 10.0).is_none());
    }
}
