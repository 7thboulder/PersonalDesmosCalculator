//! Playing back `gravity(m, P, V)` rows. The whole run is worked out at
//! once (graph_expr::nbody); playing only moves the time shown, so the
//! time slider can jump anywhere and a slider in the row recomputes the
//! same moment.

use graph_expr::nbody::{NBody, Track};

/// Desmos's colors in order: body 1 takes the row's color, the rest the
/// ones after it.
const COLORS: [&str; 6] = [
    "#c74440", "#2d70b3", "#388c46", "#6042a6", "#fa7e19", "#000000",
];

/// How many energy samples the panel's plot gets.
const ENERGY_SAMPLES: usize = 240;

pub struct OrbitSim {
    pub spec: NBody,
    pub track: Track,
    /// Where the time slider ends.
    pub end: f64,
    /// The time shown.
    pub t: f64,
    /// The wall clock at the last frame while playing.
    last: Option<f64>,
}

impl OrbitSim {
    pub fn new(spec: NBody, end: f64) -> OrbitSim {
        let track = spec.run(end);
        OrbitSim {
            spec,
            track,
            end,
            t: 0.0,
            last: None,
        }
    }

    /// Takes a changed row or end, keeping the time shown.
    pub fn update(&mut self, spec: &NBody, end: f64) {
        if *spec != self.spec || end != self.end {
            self.spec = spec.clone();
            self.end = end;
            self.track = self.spec.run(end);
            self.t = self.t.min(end);
        }
    }

    pub fn advance(&mut self, now: f64, playing: bool, speed: f64) {
        if !playing {
            self.last = None;
            return;
        }
        if let Some(last) = self.last {
            self.t = (self.t + (now - last).clamp(0.0, 0.25) * speed).min(self.track.end());
        }
        self.last = Some(now);
    }

    pub fn seek(&mut self, t: f64) {
        self.t = t.clamp(0.0, self.end);
        self.last = None;
    }

    /// The time actually shown: a run that stopped early holds its end.
    pub fn shown_t(&self) -> f64 {
        self.t.min(self.track.end())
    }

    pub fn ended(&self) -> bool {
        self.t >= self.track.end() - 1e-12
    }

    pub fn busy(&self, playing: bool) -> bool {
        playing && !self.ended()
    }

    /// Why the run stopped early, once playback has reached that point.
    pub fn error(&self) -> Option<String> {
        self.track.error.clone().filter(|_| self.ended())
    }

    /// The energy plot's samples, for the panel: [t, kinetic, potential].
    pub fn energy(&self) -> Vec<[f64; 3]> {
        self.track.energy_samples(ENERGY_SAMPLES)
    }
}

/// Each body's color: the row's, then the palette's next colors.
pub fn body_colors(row_color: &str, bodies: usize) -> Vec<String> {
    let lower = row_color.to_ascii_lowercase();
    match COLORS.iter().position(|c| *c == lower) {
        Some(at) => (0..bodies)
            .map(|i| COLORS[(at + i) % COLORS.len()].to_owned())
            .collect(),
        None => (0..bodies)
            .map(|i| {
                if i == 0 {
                    row_color.to_owned()
                } else {
                    COLORS[(i - 1) % COLORS.len()].to_owned()
                }
            })
            .collect(),
    }
}

/// Each body's dot diameter in logical pixels, bigger for heavier bodies
/// (by the cube root, as a ball's size goes with its mass).
pub fn body_sizes(masses: &[f64]) -> Vec<f32> {
    let heaviest = masses.iter().copied().fold(0.0, f64::max);
    masses
        .iter()
        .map(|m| {
            if heaviest > 0.0 {
                (8.0 + 10.0 * (m / heaviest).cbrt() - 2.0) as f32
            } else {
                10.0
            }
        })
        .map(|s| s.clamp(7.0, 16.0))
        .collect()
}

/// A trail with points closer together than `gap` merged, so a long run
/// draws quickly.
pub fn thin(points: impl Iterator<Item = [f64; 2]>, gap: f64) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut pending: Option<[f64; 2]> = None;
    for p in points {
        match out.last() {
            Some(q) if (p[0] - q[0]).hypot(p[1] - q[1]) < gap => pending = Some(p),
            _ => {
                out.push(p);
                pending = None;
            }
        }
    }
    out.extend(pending);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_follow_the_rows() {
        assert_eq!(body_colors("#2d70b3", 3), ["#2d70b3", "#388c46", "#6042a6"]);
        assert_eq!(body_colors("#123456", 2), ["#123456", "#c74440"]);
    }

    #[test]
    fn playback_stops_at_a_collision() {
        let spec = NBody {
            masses: vec![1.0, 1.0],
            pos: vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            vel: vec![[0.0; 3]; 2],
            g: 1.0,
            dims: 2,
        };
        let mut sim = OrbitSim::new(spec, 10.0);
        assert!(sim.track.end() < 10.0);
        assert!(sim.error().is_none());
        sim.seek(10.0);
        assert!(sim.ended());
        assert!(sim.error().is_some_and(|e| e.contains("collided")));
    }
}
