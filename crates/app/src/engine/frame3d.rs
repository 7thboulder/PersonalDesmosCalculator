//! Drawing a 3D frame, 3D zoom targets and 3D fractals.

use super::*;

/// Cells along each of r and θ for a polar simulation's surface in 3D.
const POLAR_SIM_SAMPLES: usize = 120;

impl Engine {
    /// Calls `draw` with a 3D frame of `view` and the 2D overlay (the
    /// box's numbers) to draw over it. Surface meshes are kept while the
    /// surface and the box's range stay the same, so turning the box
    /// costs nothing here.
    pub fn with_frame_3d<R>(
        &mut self,
        view: &View3,
        scale: f32,
        text: &mut TextAtlas,
        extra: &[Vertex],
        draw: impl FnOnce(&Frame3, &[Vertex], &TextAtlas) -> R,
    ) -> R {
        // The wrench menu's "Clip to box" decides how far graphs reach.
        let mut view = *view;
        view.set_clip(self.grid.clip_box);
        let view = &view;
        // The wrench menu's "Translucent surfaces" shows what is behind
        // every surface that isn't see-through already.
        let translucent = self.grid.translucent;
        let shown_color = |c: [f32; 4]| {
            if translucent && c[3] >= 0.999 {
                [c[0], c[1], c[2], TRANSLUCENT]
            } else {
                c
            }
        };
        let range = view
            .center
            .iter()
            .chain(&view.half)
            .chain(std::iter::once(&view.reach))
            .fold(0, |k, v| mix(k, v.to_bits()));
        let keys: Vec<u64> = self
            .surfaces
            .iter()
            .map(|s| {
                let color = shown_color(s.color)
                    .iter()
                    .fold(0, |k, c| mix(k, c.to_bits() as u64));
                mix(mix(s.key, color), range)
            })
            .collect();
        let mut kept: Vec<(u64, Mesh, bool)> = Vec::with_capacity(keys.len());
        let draft = self.mesh_draft;
        let fine = if draft {
            three::IMPLICIT_SAMPLES / 2
        } else {
            three::IMPLICIT_SAMPLES
        };
        for (s, &key) in self.surfaces.iter().zip(&keys) {
            let color = shown_color(s.color);
            // A draft is kept while drafting, and redone in full after.
            let found = self
                .meshes
                .iter()
                .position(|(k, _, coarse)| *k == key && (draft || !coarse));
            let coarse = found.map_or(
                draft && matches!(s.shape, Shape::Implicit(_) | Shape::Solid { .. }),
                |i| self.meshes[i].2,
            );
            let mesh = match found {
                Some(i) => self.meshes.swap_remove(i).1,
                None => match &s.shape {
                    Shape::Explicit(p) => {
                        let f = |x: f64, y: f64| p.eval2(x, y);
                        three::surface_mesh(view, &f, color, three::SURFACE_SAMPLES)
                    }
                    Shape::Implicit(p) => {
                        let f = |x: f64, y: f64, z: f64| p.eval3(x, y, z);
                        three::implicit_mesh(view, &f, color, fine)
                    }
                    Shape::Solid { program, above } => {
                        let sign = if *above { -1.0 } else { 1.0 };
                        let f = |x: f64, y: f64, z: f64| sign * program.eval3(x, y, z);
                        three::solid_mesh(view, &f, color, fine)
                    }
                    Shape::Polygon(corners) => three::polygon_mesh(view, corners, color),
                    Shape::Facets(facets) => {
                        let mut mesh = Mesh::default();
                        for corners in facets {
                            let piece = three::polygon_mesh(view, corners, color);
                            let base = mesh.vertices.len() as u32;
                            mesh.vertices.extend(piece.vertices);
                            mesh.indices.extend(piece.indices.iter().map(|i| i + base));
                        }
                        mesh
                    }
                    Shape::Slice { program, axis, at } => {
                        let f = |x: f64, y: f64, z: f64| program.eval3(x, y, z);
                        three::slice_mesh(view, &f, *axis, *at, color[3], three::SURFACE_SAMPLES)
                    }
                    Shape::Box(b) => three::box_mesh(view, *b, color),
                    Shape::Parametric { x, y, z, u, v } => {
                        let f = |a: f64, b: f64| [x.eval2(a, b), y.eval2(a, b), z.eval2(a, b)];
                        three::parametric_mesh(view, &f, *u, *v, color, three::PARAMETRIC_SAMPLES)
                    }
                },
            };
            kept.push((key, mesh, coarse));
        }
        self.meshes = kept;
        // Simulations in the plane are surfaces z = u; on a line, a curve
        // in the xz plane. Both change every frame while they play.
        self.advance_sims();
        let mut sim_meshes: Vec<Mesh> = Vec::new();
        let mut sim_lines: Vec<three::LineVertex> = Vec::new();
        let mut sims_key = 0u64;
        for g in &self.sims {
            let Ok(sim) = g.sim.lock() else { continue };
            sims_key = mix(mix(sims_key, sim.generation), sim.key);
            // The mesh is made in the box's own coordinates and colors, so
            // a paused simulation still needs a new one when the box pans
            // or zooms, or its color changes; otherwise the old picture
            // rides along with the camera.
            let color = shown_color(g.color)
                .iter()
                .fold(0, |k, c| mix(k, c.to_bits() as u64));
            sims_key = mix(mix(sims_key, range), color);
            if sim.spec.polar {
                // A disk (or ring) lifted to z = u(r, θ).
                let [r0, r1] = sim.spec.domain[0];
                let [a0, a1] = sim.spec.domain[1];
                let f = |r: f64, a: f64| [r * a.cos(), r * a.sin(), sim.sample(r, a)];
                sim_meshes.push(three::parametric_mesh(
                    view,
                    &f,
                    (r0, r1),
                    (a0, a1),
                    shown_color(g.color),
                    POLAR_SIM_SAMPLES,
                ));
            } else if sim.spec.dims == 2 {
                let f = |x: f64, y: f64| sim.sample(x, y);
                sim_meshes.push(three::surface_mesh(
                    view,
                    &f,
                    shown_color(g.color),
                    three::SURFACE_SAMPLES,
                ));
            } else {
                let [lo, hi] = sim.spec.domain[0];
                three::curve_3d(
                    view,
                    &|t| t,
                    &|_| 0.0,
                    &|t| sim.sample(t, 0.0),
                    (lo, hi),
                    g.width * scale,
                    g.color,
                    &mut sim_lines,
                );
            }
        }
        // Gravity rows: trails and bodies, in the plane z = 0 unless
        // their points are in space.
        for g in &self.orbits {
            let Ok(sim) = g.sim.lock() else { continue };
            let t = sim.shown_t();
            for b in 0..sim.spec.len() {
                let color = g.colors[b];
                let trail = sim.track.trail(b, g.trail.map_or(0.0, |l| t - l), t);
                let step = (trail.len() / 20_000).max(1);
                let mut thin: Vec<[f64; 3]> = trail.iter().step_by(step).copied().collect();
                if let Some(last) = trail.last() {
                    thin.push(*last);
                }
                three::path_3d(
                    view,
                    &thin,
                    g.width * 0.6 * scale,
                    &|_| color,
                    &mut sim_lines,
                );
                three::points_3d(
                    view,
                    &[sim.track.at(b, t)],
                    g.sizes[b] * scale,
                    color,
                    &mut sim_lines,
                );
            }
        }
        let mut meshes: Vec<&Mesh> = self.meshes.iter().map(|(_, m, _)| m).collect();
        meshes.extend(sim_meshes.iter());
        let selected = self.selected;
        let lines_key = mix(
            mix(self.generation, range),
            mix(scale.to_bits() as u64, selected.map_or(0, |r| r + 1)),
        );
        // The selected row's curves and points stand out, as in 2D.
        let bold = |row: u64| {
            if Some(row) == selected {
                SELECTED_WIDTH
            } else {
                1.0
            }
        };
        if !matches!(&self.lines3, Some((k, _)) if *k == lines_key) {
            let mut lines = Vec::new();
            // Each curve is a few thousand segments: split them over the
            // cores, keeping their order.
            let threads = std::thread::available_parallelism()
                .map_or(1, |n| n.get())
                .min(self.curves3.len())
                .max(1);
            let per = self.curves3.len().div_ceil(threads).max(1);
            let parts: Vec<Vec<_>> = std::thread::scope(|scope| {
                let jobs: Vec<_> = self
                    .curves3
                    .chunks(per)
                    .map(|chunk| {
                        scope.spawn(move || {
                            let mut part = Vec::new();
                            for c in chunk {
                                three::curve_3d(
                                    view,
                                    &|t| c.x.eval(t),
                                    &|t| c.y.eval(t),
                                    &|t| c.z.eval(t),
                                    c.domain,
                                    c.width * scale * bold(c.row),
                                    c.color,
                                    &mut part,
                                );
                            }
                            part
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .map(|j| j.join().unwrap_or_default())
                    .collect()
            });
            lines.reserve(parts.iter().map(Vec::len).sum());
            for part in parts {
                lines.extend(part);
            }
            for p in &self.paths3 {
                let width = p.width * scale * bold(p.row);
                let color = p.color;
                three::path_3d(view, &p.points, width, &|_| color, &mut lines);
            }
            for p in &self.polygons3 {
                let width = p.width * scale * bold(p.row);
                three::polygon_outline_3d(view, &p.corners, width, p.color, &mut lines);
            }
            for p in &self.points3 {
                let size = p.size * scale * bold(p.row);
                three::points_3d(view, &p.points, size, p.color, &mut lines);
            }
            for field in &self.fields3 {
                field_3d(view, field, scale, &mut lines);
            }
            self.lines3 = Some((lines_key, lines));
        }
        let style = three::BoxStyle::of(&self.grid);
        let lines = three::box_lines(view, scale, &style);
        let mut marks = self.lines3.as_ref().map_or(&[][..], |(_, l)| &l[..]);
        let joined: Vec<three::LineVertex>;
        if !sim_lines.is_empty() {
            joined = marks.iter().copied().chain(sim_lines).collect();
            marks = &joined;
        }
        let fractals = self.fractals_3d(view);
        // Numbers behind a 3D fractal are hidden, as behind a surface: a ray
        // marched on the CPU, with a budget so turning stays smooth.
        let mut solid = self.solid_fractals(&fractals);
        solid.retain(|(_, f)| f.opacity > 0.5);
        let budget = std::cell::Cell::new(4000u32);
        let hidden = |b: [f64; 3]| !solid.is_empty() && fractal_hides(view, &solid, b, &budget);
        let mut overlay = three::box_labels_hiding(view, scale, &style, text, &hidden);
        overlay.extend_from_slice(extra);
        let step = three::steps(view);
        // Surfaces carry the square grid's lines; without it, lines so far
        // apart that none shows.
        let grid = if style.grid && !style.polar {
            [
                (step[0] / view.half[0]) as f32,
                (step[1] / view.half[1]) as f32,
                (-view.center[0] / view.half[0]) as f32,
                (-view.center[1] / view.half[1]) as f32,
            ]
        } else {
            [1e6, 1e6, 5e5, 5e5]
        };
        let frame = Frame3 {
            matrix: view.matrix(),
            toward: view.toward().map(|v| v as f32),
            grid,
            reach: view.reach as f32,
            depth: view.depth_terms().map(|v| v as f32),
            surfaces: &meshes,
            surfaces_key: mix(
                keys.iter().fold(keys.len() as u64, |k, &v| mix(k, v)),
                sims_key,
            ),
            lines: &lines,
            marks,
            marks_key: mix(lines_key, sims_key),
            fractals: &fractals,
            rays: (!fractals.is_empty()).then(|| {
                let (axes, focal, eye) = view.camera();
                graph_render::Rays {
                    matrix: view.matrix(),
                    axes: axes.map(|a| a.map(|v| v as f32)),
                    focal: focal as f32,
                    eye: eye as f32,
                    center: view.center,
                    half: view.half,
                    reach: view.reach as f32,
                }
            }),
        };
        draw(&frame, &overlay, text)
    }

    /// The 3D fractal rows with what the GPU would draw them with.
    pub(super) fn solid_fractals<'a>(
        &'a self,
        drawn: &'a [graph_render::Fractal3],
    ) -> Vec<(&'a graph_expr::Recurrence3, &'a graph_render::Fractal3)> {
        self.fractals
            .iter()
            .filter_map(|f| match &f.fractal {
                Fractal::Recurrence3(r) => Some(r),
                _ => None,
            })
            .zip(drawn)
            .collect()
    }

    /// Where a 3D zoom should close in on, and how far, so that zooming
    /// into a 3D fractal moves toward its surface rather than through it:
    /// the box shrinks about the fractal's surface under graph-area pixel
    /// `px` (or under the middle of the view). With neither over the
    /// fractal it shrinks about the box's centre, more slowly the nearer
    /// the fractal is. Without 3D fractals, the centre and `factor` as
    /// they are.
    pub fn zoom_3d_target(&self, view: &View3, px: [f64; 2], factor: f64) -> ([f64; 3], f64) {
        let (at, factor) = self.zoom_3d_anchor(view, px, factor);
        if !view.is_world() || factor <= 1.0 {
            return (at, factor);
        }
        // In the open world the camera moves in with the zoom, straight
        // toward the anchor, and nothing would show once it went inside
        // the set: move it at most half way to the surface nearest it.
        let drawn = self.fractals_3d(view);
        let fractals = self.solid_fractals(&drawn);
        if fractals.is_empty() {
            return (at, factor);
        }
        let (axes, _, eye_distance) = view.camera();
        let eye = axes[2].map(|v| v * eye_distance);
        let gap = fractal_gap(view, &fractals, eye, 120, 1e-9);
        let to_anchor = (0..3).map(|i| (eye[i] - at[i]).powi(2)).sum::<f64>().sqrt();
        if !(gap.is_finite() && to_anchor > 0.0) {
            return (at, factor);
        }
        // The camera moves (1 - 1/factor) of the way to the anchor.
        let most = 1.0 / (1.0 - (0.5 * gap / to_anchor).min(0.9));
        (at, factor.min(most).max(1.0))
    }

    pub(super) fn zoom_3d_anchor(
        &self,
        view: &View3,
        px: [f64; 2],
        factor: f64,
    ) -> ([f64; 3], f64) {
        let drawn = self.fractals_3d(view);
        let fractals = self.solid_fractals(&drawn);
        if fractals.is_empty() {
            return ([0.0; 3], factor);
        }
        // The surface as drawn, so the anchor sits on what's on screen.
        let iterations = 120;
        let budget = std::cell::Cell::new(40_000u32);
        let middle = [view.width_px / 2.0, view.height_px / 2.0];
        let mut near = Vec::new();
        for at in [px, middle] {
            let (eye, dir) = view.ray(at);
            let length = dir.iter().map(|v| v * v).sum::<f64>().sqrt();
            let dir = dir.map(|v| v / length);
            let found = march_ray(
                view,
                &fractals,
                eye,
                dir,
                f64::INFINITY,
                iterations,
                0.5,
                &budget,
            );
            if let Some(t) = found.hit {
                return (
                    [0, 1, 2].map(|i| (eye[i] + dir[i] * t).clamp(-view.reach, view.reach)),
                    factor,
                );
            }
            if let Some((t, _)) = found.closest {
                near.push([0, 1, 2].map(|i| eye[i] + dir[i] * t));
            }
        }
        // The rays only pass by it (the drawn surface recedes a little as
        // more iterations show finer detail): close in on the surface point
        // nearest where they came closest, found by stepping down the
        // distance estimate's slope.
        for start in near {
            if let Some(b) = settle_on_surface(view, &fractals, start, iterations, &budget) {
                return (b, factor);
            }
        }
        if factor <= 1.0 {
            return ([0.0; 3], factor);
        }
        // Nothing near the view: close in on the centre, slowing down as
        // the fractal's surface comes near it so it can't jump inside.
        let gap = fractal_gap(view, &fractals, [0.0; 3], iterations, 1e-6);
        let slow = (gap / 0.5).clamp(0.1, 1.0);
        ([0.0; 3], 1.0 + (factor - 1.0) * slow)
    }

    /// Whether any row draws as a fractal.
    pub fn has_fractals(&self) -> bool {
        !self.fractals.is_empty()
    }

    /// Samples per pixel along each side for fractals this frame.
    pub fn fractal_aa(&self) -> u32 {
        if self.fractal_draft {
            1
        } else {
            self.grid.fractal_quality.clamp(1, 4)
        }
    }

    /// The 3D fractal rows, ready for the GPU to march rays through.
    pub fn fractals_3d(&self, view: &View3) -> Vec<graph_render::Fractal3> {
        // More iterations as the box shrinks, so finer detail shows.
        let zoom = (5.0 / view.half.iter().fold(0.0f64, |a, &b| a.max(b)))
            .log2()
            .max(0.0);
        let auto = (12.0 + 3.0 * zoom).min(60.0) as u32;
        self.fractals
            .iter()
            .filter_map(|f| {
                let Fractal::Recurrence3(r) = &f.fractal else {
                    return None;
                };
                let shader = f.formula.as_ref()?;
                Some(graph_render::Fractal3 {
                    step: shader.step.clone(),
                    start: shader.start.clone(),
                    constants: shader.constants.clone(),
                    bulb: r
                        .bulb
                        .map(|b| (b.d as f32, b.julia.map(|c| c.map(|v| v as f32)))),
                    iterations: f.style.iterations.unwrap_or(auto).min(5000),
                    bailout: f.style.bailout as f32,
                    trap: f.style.trap,
                    palette: f.style.palette.clone()?,
                    opacity: f.color[3],
                    aa: self.fractal_aa(),
                })
            })
            .collect()
    }
}
