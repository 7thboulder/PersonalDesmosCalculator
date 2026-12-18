//! Colors as values, as in Desmos: `c = rgb(255, 0, 0)` or
//! `hsv(120, 1, 1)`, which other rows can take their color from.

use crate::analyze::{RowAnalysis, RowKind};

const RGB: &str = "\\operatorname{rgb}\\left(";
const HSV: &str = "\\operatorname{hsv}\\left(";

/// Whether a row might be a color.
pub fn is_color_row(latex: &str) -> bool {
    latex.contains("\\operatorname{rgb}") || latex.contains("\\operatorname{hsv}")
}

/// `c=\operatorname{rgb}\left(a,b,d\right)` as `c=\left(a,b,d\right)`, with
/// whether it was hsv. None unless the whole row (after an optional name)
/// is one rgb or hsv call.
pub fn as_point(latex: &str) -> Option<(String, bool)> {
    let t = latex.trim();
    let (name, call) = match t.find('=') {
        Some(i) if i > 0 && !t[..i].contains("\\left") && !t[..i].contains("operatorname") => {
            (&t[..=i], t[i + 1..].trim())
        }
        _ => ("", t),
    };
    let (rest, hsv) = if let Some(r) = call.strip_prefix(RGB) {
        (r, false)
    } else if let Some(r) = call.strip_prefix(HSV) {
        (r, true)
    } else {
        return None;
    };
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
pub fn finish(row: &mut RowAnalysis, hsv: bool) {
    if hsv {
        for c in &mut row.colors {
            *c = hsv_to_rgb(*c);
        }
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
        row.error = Some(if hsv {
            "hsv takes hue (0 to 360), saturation and value (0 to 1), like hsv(120, 1, 1)".into()
        } else {
            "rgb takes red, green and blue from 0 to 255, like rgb(255, 0, 0)".into()
        });
    }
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
            Some(("c=\\left(255,0,0\\right)".into(), false))
        );
        assert_eq!(
            as_point("\\operatorname{hsv}\\left(\\left(a\\right),1,1\\right)"),
            Some(("\\left(\\left(a\\right),1,1\\right)".into(), true))
        );
        assert_eq!(as_point("\\operatorname{rgb}\\left(1,2,3\\right)+1"), None);
        assert_eq!(hex(hsv_to_rgb([120.0, 1.0, 1.0])), "#00ff00");
    }
}
