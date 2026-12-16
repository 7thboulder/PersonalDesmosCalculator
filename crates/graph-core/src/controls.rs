//! The buttons in the graph's top right corner, as Desmos has them: zoom
//! in and out in one box, and Home under them once the view has moved.
//! They are drawn with the graph, so they need no window of their own.

use crate::tess::{disc, fill_polygon, fill_rect, Vertex};

/// One of the corner buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    ZoomIn,
    ZoomOut,
    Home,
}

/// Each button's side, in logical pixels.
const SIDE: f32 = 32.0;
/// Space between the buttons and the graph's edges.
const MARGIN: f32 = 10.0;
/// Space between the zoom box and Home.
const GAP: f32 = 8.0;
const RADIUS: f32 = 4.0;

const FACE: [f32; 4] = rgb(0xff, 0xff, 0xff);
const HOVER: [f32; 4] = rgb(0xee, 0xee, 0xee);
const BORDER: [f32; 4] = rgb(0xc8, 0xc8, 0xc8);
const SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.08];
const ICON: [f32; 4] = rgb(0x4a, 0x4a, 0x4a);

const fn rgb(r: u8, g: u8, b: u8) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// The buttons' boxes in graph-area pixels: left, top, right, bottom.
fn boxes(width: f32, scale: f32, home: bool) -> Vec<(Button, [f32; 4])> {
    let (side, margin) = (SIDE * scale, MARGIN * scale);
    let x1 = width - margin;
    let x0 = x1 - side;
    let mut out = vec![
        (Button::ZoomIn, [x0, margin, x1, margin + side]),
        (
            Button::ZoomOut,
            [x0, margin + side, x1, margin + 2.0 * side],
        ),
    ];
    if home {
        let y0 = margin + 2.0 * side + GAP * scale;
        out.push((Button::Home, [x0, y0, x1, y0 + side]));
    }
    out
}

/// The button under graph-area pixel `at`, if any. `home` says whether
/// the Home button shows.
pub fn button_at(width: f32, scale: f32, home: bool, at: [f64; 2]) -> Option<Button> {
    let (x, y) = (at[0] as f32, at[1] as f32);
    boxes(width, scale, home)
        .into_iter()
        .find(|(_, b)| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3])
        .map(|(button, _)| button)
}

/// A rectangle with rounded corners, as a polygon.
fn rounded(b: [f32; 4], r: f32) -> Vec<[f32; 2]> {
    let mut points = Vec::new();
    let corners = [
        ([b[2] - r, b[1] + r], -90.0f32),
        ([b[2] - r, b[3] - r], 0.0),
        ([b[0] + r, b[3] - r], 90.0),
        ([b[0] + r, b[1] + r], 180.0),
    ];
    for (c, start) in corners {
        for k in 0..=6 {
            let a = (start + 15.0 * k as f32).to_radians();
            points.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
        }
    }
    points
}

/// Draws the buttons into `out` (graph-area pixels, drawn over the graph),
/// with `hover` shaded.
pub fn draw_controls(
    width: f32,
    scale: f32,
    home: bool,
    hover: Option<Button>,
    out: &mut Vec<Vertex>,
) {
    let all = boxes(width, scale, home);
    let border = scale.max(1.0);
    let r = RADIUS * scale;
    // The zoom pair shares one box; Home has its own.
    let zoom_box = [all[0].1[0], all[0].1[1], all[1].1[2], all[1].1[3]];
    let mut outlines = vec![zoom_box];
    if let Some((_, b)) = all.get(2) {
        outlines.push(*b);
    }
    for b in &outlines {
        let shadow = [b[0], b[1] + border, b[2], b[3] + 2.0 * border];
        fill_polygon(&rounded(grow(shadow, border), r + border), SHADOW, out);
        fill_polygon(&rounded(grow(*b, border), r + border), BORDER, out);
        fill_polygon(&rounded(*b, r), FACE, out);
    }
    for (button, b) in &all {
        if Some(*button) == hover {
            // Shade inside the border, keeping the rounded corners on the
            // outside ends of the zoom pair.
            let cut = match button {
                Button::ZoomIn => [b[0], b[1], b[2], b[3] - border / 2.0],
                Button::ZoomOut => [b[0], b[1] + border / 2.0, b[2], b[3]],
                Button::Home => *b,
            };
            let mut poly = rounded(cut, r);
            if *button == Button::ZoomIn {
                poly = square_bottom(cut, r);
            } else if *button == Button::ZoomOut {
                poly = square_top(cut, r);
            }
            fill_polygon(&poly, HOVER, out);
        }
    }
    // The line between zoom in and zoom out.
    let mid = all[0].1[3];
    fill_rect(
        zoom_box[0] + 6.0 * scale,
        mid - border / 2.0,
        zoom_box[2] - 6.0 * scale,
        mid + border / 2.0,
        BORDER,
        out,
    );
    for (button, b) in &all {
        let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let (arm, thick) = (6.5 * scale, 1.0 * scale.max(1.0));
        match button {
            Button::ZoomIn => {
                fill_rect(
                    c[0] - arm,
                    c[1] - thick,
                    c[0] + arm,
                    c[1] + thick,
                    ICON,
                    out,
                );
                fill_rect(
                    c[0] - thick,
                    c[1] - arm,
                    c[0] + thick,
                    c[1] + arm,
                    ICON,
                    out,
                );
            }
            Button::ZoomOut => {
                fill_rect(
                    c[0] - arm,
                    c[1] - thick,
                    c[0] + arm,
                    c[1] + thick,
                    ICON,
                    out,
                );
            }
            Button::Home => house(c, scale, out),
        }
    }
}

fn grow(b: [f32; 4], by: f32) -> [f32; 4] {
    [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
}

/// A box rounded only at its top corners.
fn square_bottom(b: [f32; 4], r: f32) -> Vec<[f32; 2]> {
    let mut p = rounded([b[0], b[1], b[2], b[3] + 2.0 * r], r);
    for q in &mut p {
        q[1] = q[1].min(b[3]);
    }
    p
}

/// A box rounded only at its bottom corners.
fn square_top(b: [f32; 4], r: f32) -> Vec<[f32; 2]> {
    let mut p = rounded([b[0], b[1] - 2.0 * r, b[2], b[3]], r);
    for q in &mut p {
        q[1] = q[1].max(b[1]);
    }
    p
}

/// A small filled house with a door, centred on `c`.
fn house(c: [f32; 2], scale: f32, out: &mut Vec<Vertex>) {
    let s = scale;
    let p = |x: f32, y: f32| [c[0] + x * s, c[1] + y * s];
    fill_polygon(
        &[
            p(0.0, -7.5),
            p(7.5, -0.5),
            p(5.5, -0.5),
            p(5.5, 6.5),
            p(-5.5, 6.5),
            p(-5.5, -0.5),
            p(-7.5, -0.5),
        ],
        ICON,
        out,
    );
    fill_rect(
        c[0] - 1.6 * s,
        c[1] + 2.0 * s,
        c[0] + 1.6 * s,
        c[1] + 6.5 * s,
        FACE,
        out,
    );
    // Keeps the roof's peak from looking clipped at small sizes.
    disc(p(0.0, -7.0), 0.6 * s, ICON, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_sit_in_the_top_right_corner() {
        let w = 800.0;
        assert_eq!(
            button_at(w, 1.0, false, [775.0, 25.0]),
            Some(Button::ZoomIn)
        );
        assert_eq!(
            button_at(w, 1.0, false, [775.0, 60.0]),
            Some(Button::ZoomOut)
        );
        // Home only shows once the view has moved.
        assert_eq!(button_at(w, 1.0, false, [775.0, 95.0]), None);
        assert_eq!(button_at(w, 1.0, true, [775.0, 95.0]), Some(Button::Home));
        assert_eq!(button_at(w, 1.0, true, [400.0, 25.0]), None);
        // At 150% everything is half as big again.
        assert_eq!(button_at(w, 1.5, true, [770.0, 140.0]), Some(Button::Home));
        let mut out = Vec::new();
        draw_controls(w, 1.0, true, Some(Button::Home), &mut out);
        assert!(!out.is_empty());
        assert!(out.iter().all(|v| v.pos[0] > 700.0 && v.pos[1] < 130.0));
    }
}
