//! Colors as values, as in Desmos: `c = rgb(255, 0, 0)` or
//! `hsv(120, 1, 1)`, which other rows can take their color from.

use crate::analyze::{RowAnalysis, RowKind};

/// The color spaces Desmos's color functions take, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Rgb,
    Hsv,
    Oklab,
    Oklch,
    Okhsv,
}

const SPACES: [(&str, Space); 5] = [
    ("rgb", Space::Rgb),
    ("hsv", Space::Hsv),
    ("oklab", Space::Oklab),
    ("oklch", Space::Oklch),
    ("okhsv", Space::Okhsv),
];

/// Whether a row might be a color.
pub fn is_color_row(latex: &str) -> bool {
    SPACES
        .iter()
        .any(|(n, _)| latex.contains(&format!("\\operatorname{{{n}}}")))
}

/// `c=\operatorname{rgb}\left(a,b,d\right)` as `c=\left(a,b,d\right)`, with
/// whether it was hsv. None unless the whole row (after an optional name)
/// is one rgb or hsv call.
pub fn as_point(latex: &str) -> Option<(String, Space)> {
    let t = latex.trim();
    let (name, call) = match t.find('=') {
        Some(i) if i > 0 && !t[..i].contains("\\left") && !t[..i].contains("operatorname") => {
            (&t[..=i], t[i + 1..].trim())
        }
        _ => ("", t),
    };
    let (rest, hsv) = SPACES.iter().find_map(|(n, space)| {
        call.strip_prefix(&format!("\\operatorname{{{n}}}\\left("))
            .map(|r| (r, *space))
    })?;
    // The call's own \right) must be the last thing in the row.
    let mut depth = 1usize;
    let mut i = 0;
    let b = rest.as_bytes();
    while i < b.len() {
        if rest[i..].starts_with("\\left") {
            depth += 1;
            i += 5;
        } else if rest[i..].starts_with("\\right") {
            depth -= 1;
            if depth == 0 {
                let after = &rest[i + 6..];
                if after.len() != 1 {
                    return None;
                }
                return Some((format!("{name}\\left({}\\right)", &rest[..i]), hsv));
            }
            i += 6;
        } else {
            i += 1;
        }
    }
    None
}

/// The row read as a point, turned into its colors.
pub fn finish(row: &mut RowAnalysis, space: Space) {
    for c in &mut row.colors {
        *c = to_rgb(space, *c);
    }
    for c in &mut row.colors {
        for v in c.iter_mut() {
            *v = if v.is_finite() {
                v.clamp(0.0, 255.0)
            } else {
                0.0
            };
        }
    }
    row.points.clear();
    row.curves3.clear();
    if row.kind == RowKind::Curve {
        row.kind = RowKind::Value;
    }
    if row.error.is_none() && row.colors.is_empty() {
        row.error = Some(match space {
            Space::Hsv => "hsv takes hue (0 to 360), saturation and value (0 to 1), like hsv(120, 1, 1)",
            Space::Okhsv => "okhsv takes hue (0 to 360), saturation and value (0 to 1), like okhsv(120, 1, 1)",
            Space::Oklab => "oklab takes lightness (0 to 1) and a, b (about -0.4 to 0.4), like oklab(0.7, 0.2, -0.2)",
            Space::Oklch => "oklch takes lightness (0 to 1), chroma (0 to 0.4) and hue (0 to 360), like oklch(0.8, 0.2, 235)",
            Space::Rgb => "rgb takes red, green and blue from 0 to 255, like rgb(255, 0, 0)",
        }
        .into());
    }
}

/// A color in `space` as red, green and blue from 0 to 255.
pub fn to_rgb(space: Space, c: [f64; 3]) -> [f64; 3] {
    match space {
        Space::Rgb => c,
        Space::Hsv => hsv_to_rgb(c),
        Space::Oklab => oklab_to_rgb(c),
        Space::Oklch => {
            let h = c[2].to_radians();
            oklab_to_rgb([c[0], c[1] * h.cos(), c[1] * h.sin()])
        }
        Space::Okhsv => okhsv_to_rgb(c),
    }
}

fn srgb_gamma(x: f64) -> f64 {
    if x >= 0.0031308 {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    } else {
        12.92 * x
    }
}

/// Linear sRGB from Oklab (Björn Ottosson's matrices).
fn oklab_to_linear([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l - 0.0894841775 * a - 1.2914855480 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147010 * s3,
    ]
}

pub fn oklab_to_rgb(c: [f64; 3]) -> [f64; 3] {
    oklab_to_linear(c).map(|v| srgb_gamma(v.clamp(0.0, 1.0)) * 255.0)
}

// Okhsv, after Björn Ottosson's reference code (MIT licence).

/// The most saturation a hue (a, b, a unit vector) can take in sRGB.
fn max_saturation(a: f64, b: f64) -> f64 {
    let (k0, k1, k2, k3, k4, wl, wm, ws) = if -1.88170328 * a - 0.80936493 * b > 1.0 {
        (
            1.19086277,
            1.76576728,
            0.59662641,
            0.75515197,
            0.56771245,
            4.0767416621,
            -3.3077115913,
            0.2309699292,
        )
    } else if 1.81444104 * a - 1.19445276 * b > 1.0 {
        (
            0.73956515,
            -0.45954404,
            0.08285427,
            0.12541070,
            0.14503204,
            -1.2684380046,
            2.6097574011,
            -0.3413193965,
        )
    } else {
        (
            1.35733652,
            -0.00915799,
            -1.15130210,
            -0.50559606,
            0.00692167,
            -0.0041960863,
            -0.7034186147,
            1.7076147010,
        )
    };
    let mut s = k0 + k1 * a + k2 * b + k3 * a * a + k4 * a * b;
    let kl = 0.3963377774 * a + 0.2158037573 * b;
    let km = -0.1055613458 * a - 0.0638541728 * b;
    let ks = -0.0894841775 * a - 1.2914855480 * b;
    let (l_, m_, s_) = (1.0 + s * kl, 1.0 + s * km, 1.0 + s * ks);
    let (l, m, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let (ldt, mdt, sdt) = (3.0 * kl * l_ * l_, 3.0 * km * m_ * m_, 3.0 * ks * s_ * s_);
    let (ldt2, mdt2, sdt2) = (6.0 * kl * kl * l_, 6.0 * km * km * m_, 6.0 * ks * ks * s_);
    let f = wl * l + wm * m + ws * s3;
    let f1 = wl * ldt + wm * mdt + ws * sdt;
    let f2 = wl * ldt2 + wm * mdt2 + ws * sdt2;
    s -= f * f1 / (f1 * f1 - 0.5 * f * f2);
    s
}

/// The lightness and chroma of a hue's most colorful sRGB color.
fn find_cusp(a: f64, b: f64) -> (f64, f64) {
    let s = max_saturation(a, b);
    let rgb = oklab_to_linear([1.0, s * a, s * b]);
    let l = (1.0 / rgb[0].max(rgb[1]).max(rgb[2])).cbrt();
    (l, l * s)
}

fn toe_inv(x: f64) -> f64 {
    let (k1, k2) = (0.206, 0.03);
    let k3 = (1.0 + k1) / (1.0 + k2);
    (x * x + k1 * x) / (k3 * (x + k2))
}

pub fn okhsv_to_rgb([h, s, v]: [f64; 3]) -> [f64; 3] {
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    if v == 0.0 {
        return [0.0; 3];
    }
    let h = h.rem_euclid(360.0) / 360.0 * std::f64::consts::TAU;
    let (a, b) = (h.cos(), h.sin());
    let (cl, cc) = find_cusp(a, b);
    let s_max = cc / cl;
    let t_max = cc / (1.0 - cl);
    let s0 = 0.5;
    let k = 1.0 - s0 / s_max;
    let l_v = 1.0 - s * s0 / (s0 + t_max - t_max * k * s);
    let c_v = s * t_max * s0 / (s0 + t_max - t_max * k * s);
    let (mut l, mut c) = (v * l_v, v * c_v);
    let l_vt = toe_inv(l_v);
    let c_vt = c_v * l_vt / l_v;
    let l_new = toe_inv(l);
    c = c * l_new / l;
    l = l_new;
    let rgb_scale = oklab_to_linear([l_vt, a * c_vt, b * c_vt]);
    let scale = (1.0 / rgb_scale[0].max(rgb_scale[1]).max(rgb_scale[2]).max(0.0)).cbrt();
    let (l, c) = (l * scale, c * scale);
    oklab_to_rgb([l, c * a, c * b])
}

/// Hue in degrees, saturation and value from 0 to 1, as red, green and
/// blue from 0 to 255.
pub fn hsv_to_rgb([h, s, v]: [f64; 3]) -> [f64; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
}

/// `#rrggbb` for a color.
pub fn hex([r, g, b]: [f64; 3]) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        r.round() as u8,
        g.round() as u8,
        b.round() as u8
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_read_as_points() {
        assert_eq!(
            as_point("c=\\operatorname{rgb}\\left(255,0,0\\right)"),
            Some(("c=\\left(255,0,0\\right)".into(), Space::Rgb))
        );
        assert_eq!(
            as_point("\\operatorname{hsv}\\left(\\left(a\\right),1,1\\right)"),
            Some(("\\left(\\left(a\\right),1,1\\right)".into(), Space::Hsv))
        );
        assert_eq!(as_point("\\operatorname{rgb}\\left(1,2,3\\right)+1"), None);
        assert_eq!(hex(hsv_to_rgb([120.0, 1.0, 1.0])), "#00ff00");
    }

    #[test]
    fn ok_spaces() {
        assert_eq!(hex(to_rgb(Space::Oklab, [1.0, 0.0, 0.0])), "#ffffff");
        assert_eq!(hex(to_rgb(Space::Oklab, [0.0, 0.0, 0.0])), "#000000");
        // Pure red is about oklab(0.628, 0.225, 0.126).
        assert_eq!(
            hex(to_rgb(Space::Oklab, [0.62796, 0.22486, 0.12585])),
            "#ff0000"
        );
        assert_eq!(
            hex(to_rgb(Space::Oklch, [0.62796, 0.25768, 29.2339])),
            "#ff0000"
        );
        // okhsv at full saturation and value is the hue's most vivid color.
        assert_eq!(hex(to_rgb(Space::Okhsv, [29.2339, 1.0, 1.0])), "#ff0000");
        assert_eq!(hex(to_rgb(Space::Okhsv, [0.0, 0.0, 1.0])), "#ffffff");
    }
}
