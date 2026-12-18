/// The visible region of the graph paper.
///
/// An axis can be logarithmic, as the wrench menu sets it: the paper then
/// runs in powers of ten along it. `center` and `units_per_px` are in
/// "paper" units, which are the world's own on a linear axis and the
/// value's base-10 logarithm on a log one, so panning and zooming move
/// the paper evenly either way. `to_screen` and `to_world` take and give
/// world values; a value at or below 0 on a log axis is nowhere on the
/// paper and comes out of `to_screen` not finite.
///
/// Screen coordinates are physical pixels with the origin at the top-left of
/// the graph area and y growing downwards. World coordinates are math units
/// with y growing upwards. Both axes share one scale, like Desmos's default
/// square grid, unless the wrench menu's axis steps stretch y: then each
/// grid cell is one x step wide and one y step tall on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// World point shown at the centre of the graph area.
    pub center: [f64; 2],
    /// World units per physical pixel.
    pub units_per_px: f64,
    pub width_px: f64,
    pub height_px: f64,
    /// How many times more world units a pixel spans up than across; 1
    /// for a square grid.
    pub y_scale: f64,
    /// Whether x and y are logarithmic.
    pub log: [bool; 2],
    /// The wrench menu's extreme fractal zoom: the view may then shrink
    /// far below what f64 places near 1, its centre being kept elsewhere
    /// with more digits while it is that small.
    pub extreme: bool,
}

/// About as fine as f64 can place a pixel near 1, which fractal rows zoom
/// all the way down to.
pub const MIN_UNITS_PER_PX: f64 = 1e-15;
/// How small a pixel gets with extreme zoom: f64's own range, with room
/// for a view's offsets and their products.
pub const EXTREME_MIN_UNITS_PER_PX: f64 = 1e-280;
const MAX_UNITS_PER_PX: f64 = 1e12;

impl Viewport {
    /// Desmos's starting view: x from -10 to 10, centred on the origin.
    pub fn new(width_px: f64, height_px: f64) -> Self {
        let width_px = width_px.max(1.0);
        Self {
            center: [0.0, 0.0],
            units_per_px: 20.0 / width_px,
            width_px,
            height_px: height_px.max(1.0),
            y_scale: 1.0,
            log: [false; 2],
            extreme: false,
        }
    }

    /// Changes the pixel size while keeping the centre and the scale, so
    /// resizing the window reveals more paper instead of stretching it.
    pub fn resize(&mut self, width_px: f64, height_px: f64) {
        self.width_px = width_px.max(1.0);
        self.height_px = height_px.max(1.0);
    }

    /// World units per physical pixel going up.
    pub fn y_units_per_px(&self) -> f64 {
        self.units_per_px * self.y_scale
    }

    /// A world value along axis `i` (0 for x, 1 for y) in paper units.
    pub fn to_paper(&self, i: usize, v: f64) -> f64 {
        if self.log[i] {
            v.log10()
        } else {
            v
        }
    }

    /// A paper position along axis `i` as a world value.
    pub fn from_paper(&self, i: usize, p: f64) -> f64 {
        if self.log[i] {
            10f64.powf(p)
        } else {
            p
        }
    }

    /// Whether either axis is logarithmic.
    pub fn any_log(&self) -> bool {
        self.log[0] || self.log[1]
    }

    /// The same view with both axes linear in paper units: what a world
    /// value's logarithm is plotted on.
    pub fn paper(&self) -> Viewport {
        Viewport {
            log: [false; 2],
            ..*self
        }
    }

    pub fn to_screen(&self, x: f64, y: f64) -> [f64; 2] {
        self.paper_to_screen(self.to_paper(0, x), self.to_paper(1, y))
    }

    pub fn to_world(&self, px: f64, py: f64) -> [f64; 2] {
        let [x, y] = self.screen_to_paper(px, py);
        [self.from_paper(0, x), self.from_paper(1, y)]
    }

    /// Paper coordinates to screen pixels.
    pub fn paper_to_screen(&self, x: f64, y: f64) -> [f64; 2] {
        [
            (x - self.center[0]) / self.units_per_px + self.width_px / 2.0,
            self.height_px / 2.0 - (y - self.center[1]) / self.y_units_per_px(),
        ]
    }

    /// Screen pixels to paper coordinates.
    pub fn screen_to_paper(&self, px: f64, py: f64) -> [f64; 2] {
        [
            self.center[0] + (px - self.width_px / 2.0) * self.units_per_px,
            self.center[1] - (py - self.height_px / 2.0) * self.y_units_per_px(),
        ]
    }

    /// The world units one pixel spans across and up at the world point
    /// (x, y): the view's own on a linear axis, and in proportion to the
    /// value on a log one. What rounding to "a pixel's precision" means.
    pub fn local_units(&self, x: f64, y: f64) -> [f64; 2] {
        let local = |i: usize, v: f64, upp: f64| {
            if self.log[i] {
                v.abs() * std::f64::consts::LN_10 * upp
            } else {
                upp
            }
        };
        [
            local(0, x, self.units_per_px),
            local(1, y, self.y_units_per_px()),
        ]
    }

    /// Halfway between two values of axis `i` on the paper: the plain mean
    /// on a linear axis and the geometric one on a log axis.
    pub fn midpoint(&self, i: usize, a: f64, b: f64) -> f64 {
        if self.log[i] && a > 0.0 && b > 0.0 {
            (a * b).sqrt()
        } else {
            (a + b) / 2.0
        }
    }

    pub fn x_range(&self) -> (f64, f64) {
        (
            self.to_world(0.0, 0.0)[0],
            self.to_world(self.width_px, 0.0)[0],
        )
    }

    pub fn y_range(&self) -> (f64, f64) {
        (
            self.to_world(0.0, self.height_px)[1],
            self.to_world(0.0, 0.0)[1],
        )
    }

    /// Shows world x from `x.0` to `x.1` and y from `y.0` to `y.1`, which
    /// on a log axis must be above 0. The grid need not stay square.
    pub fn show_range(&mut self, x: (f64, f64), y: (f64, f64)) {
        let (x0, x1) = (self.to_paper(0, x.0), self.to_paper(0, x.1));
        let (y0, y1) = (self.to_paper(1, y.0), self.to_paper(1, y.1));
        if !(x1 > x0 && y1 > y0 && (x1 - x0).is_finite() && (y1 - y0).is_finite()) {
            return;
        }
        self.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.units_per_px = ((x1 - x0) / self.width_px).clamp(MIN_UNITS_PER_PX, MAX_UNITS_PER_PX);
        self.y_scale = (y1 - y0) / self.height_px / self.units_per_px;
    }

    /// Makes axes logarithmic or linear while showing about the same
    /// stretch of the world. A log axis can only show positive values, so
    /// one that showed none, or 0 and below, starts from its top value
    /// down at least two powers of ten (0.1 to 10 for Desmos's starting
    /// view). The y scale is kept only while both axes stay linear and
    /// the grid is square; a log axis gets the scale that fits its range.
    pub fn set_log(&mut self, log: [bool; 2]) {
        if log == self.log {
            return;
        }
        let ranges = [self.x_range(), self.y_range()];
        let mut paper = [(0.0, 0.0); 2];
        for i in 0..2 {
            let (lo, hi) = ranges[i];
            paper[i] = if log[i] && !self.log[i] {
                let hi = if hi > 0.0 && hi.is_finite() { hi } else { 10.0 };
                let lo = if lo > 0.0 && lo < hi {
                    lo
                } else {
                    (1.0 / hi).min(hi / 100.0)
                };
                (lo.log10(), hi.log10())
            } else if log[i] {
                (lo.log10(), hi.log10())
            } else {
                (lo, hi)
            };
        }
        self.log = log;
        let [(x0, x1), (y0, y1)] = paper;
        self.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.units_per_px = ((x1 - x0) / self.width_px).clamp(MIN_UNITS_PER_PX, MAX_UNITS_PER_PX);
        self.y_scale = if log[0] || log[1] {
            (y1 - y0) / self.height_px / self.units_per_px
        } else {
            1.0
        };
        if !(self.y_scale.is_finite() && self.y_scale > 0.0) {
            self.y_scale = 1.0;
        }
    }

    /// Moves the paper with the mouse: dragging right shows what was on the left.
    pub fn pan_px(&mut self, dx: f64, dy: f64) {
        self.center[0] -= dx * self.units_per_px;
        self.center[1] += dy * self.y_units_per_px();
    }

    /// Zooms by `factor` (above 1 zooms in) keeping the world point under the
    /// cursor fixed, as Desmos does with the scroll wheel.
    pub fn zoom_at(&mut self, px: f64, py: f64, factor: f64) {
        let before = self.screen_to_paper(px, py);
        let min = if self.extreme {
            EXTREME_MIN_UNITS_PER_PX
        } else {
            MIN_UNITS_PER_PX
        };
        self.units_per_px = (self.units_per_px / factor).clamp(min, MAX_UNITS_PER_PX);
        let after = self.screen_to_paper(px, py);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
    }

    #[test]
    fn default_view_spans_minus_ten_to_ten() {
        let vp = Viewport::new(1000.0, 600.0);
        let (x0, x1) = vp.x_range();
        assert!(close(x0, -10.0) && close(x1, 10.0));
        let (y0, y1) = vp.y_range();
        assert!(close(y0, -6.0) && close(y1, 6.0));
    }

    #[test]
    fn screen_and_world_round_trip() {
        let mut vp = Viewport::new(800.0, 500.0);
        vp.center = [3.5, -2.0];
        vp.units_per_px = 0.037;
        let [px, py] = vp.to_screen(1.25, 7.5);
        let [x, y] = vp.to_world(px, py);
        assert!(close(x, 1.25) && close(y, 7.5));
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        let mut vp = Viewport::new(800.0, 500.0);
        let anchor = vp.to_world(123.0, 456.0);
        vp.zoom_at(123.0, 456.0, 1.7);
        let after = vp.to_world(123.0, 456.0);
        assert!(close(anchor[0], after[0]) && close(anchor[1], after[1]));
    }

    #[test]
    fn log_axes_round_trip_and_zoom_about_the_cursor() {
        let mut vp = Viewport::new(800.0, 500.0);
        vp.set_log([true, true]);
        let (x0, x1) = vp.x_range();
        assert!(close(x0, 0.1) && close(x1, 10.0), "{x0} {x1}");
        // A power of ten every 400 px across.
        let a = vp.to_screen(1.0, 1.0);
        let b = vp.to_screen(10.0, 1.0);
        assert!(close(b[0] - a[0], 400.0));
        let [x, y] = vp.to_world(123.0, 77.0);
        let back = vp.to_screen(x, y);
        assert!(close(back[0], 123.0) && close(back[1], 77.0));
        assert!(!vp.to_screen(-1.0, 1.0)[0].is_finite());
        assert!(!vp.to_screen(1.0, 0.0)[1].is_finite());
        let anchor = vp.to_world(300.0, 200.0);
        vp.zoom_at(300.0, 200.0, 3.0);
        let after = vp.to_world(300.0, 200.0);
        assert!(close(anchor[0], after[0]) && close(anchor[1], after[1]));
        // Back to linear keeps the stretch shown, square again.
        vp.set_log([false, false]);
        assert_eq!(vp.y_scale, 1.0);
        let (x0, x1) = vp.x_range();
        assert!(x0 > 0.0 && x1 > x0);
    }

    #[test]
    fn a_positive_range_stays_when_an_axis_turns_log() {
        let mut vp = Viewport::new(1000.0, 600.0);
        vp.center = [55.0, 0.0];
        vp.units_per_px = 0.09; // x from 10 to 100
        vp.set_log([true, false]);
        let (x0, x1) = vp.x_range();
        assert!(close(x0, 10.0) && close(x1, 100.0), "{x0} {x1}");
        let (y0, y1) = vp.y_range();
        assert!(close(y0, -27.0) && close(y1, 27.0), "{y0} {y1}");
    }

    #[test]
    fn pan_moves_paper_with_drag() {
        let mut vp = Viewport::new(1000.0, 600.0);
        vp.pan_px(100.0, 50.0);
        // Dragging right by 100 px (2 units) moves the centre left by 2 units.
        assert!(close(vp.center[0], -2.0) && close(vp.center[1], 1.0));
    }
}
