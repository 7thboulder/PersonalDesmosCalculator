//! 2D fractals (including deep zoom with perturbation) and shaded rows.

use super::*;

impl Engine {
    /// What the GPU draws for this frame's fractal rows. `origin` is the
    /// world position of the target's pixel (0, 0) and `size` the target's
    /// size in physical pixels. Escape-time sets get a reference orbit
    /// worked out here in f64, at the middle of the target, which is what
    /// lets the GPU's f32 zoom in as far as the view's own f64 can.
    pub fn fractals(
        &self,
        origin: [f64; 2],
        units_per_px: f64,
        size: (u32, u32),
    ) -> Vec<graph_render::Fractal> {
        let reference_px = [size.0 as f64 / 2.0, size.1 as f64 / 2.0];
        let reference = [
            origin[0] + reference_px[0] * units_per_px,
            origin[1] - reference_px[1] * units_per_px,
        ];
        let auto_iterations = || {
            let depth = (4.0 / (units_per_px * size.0.max(1) as f64))
                .log2()
                .max(0.0);
            (250.0 + 150.0 * depth) as u32
        };
        let escape = |f: &GraphFractal, power: u32, julia: Option<[f64; 2]>, iterations: u32| {
            let (orbits, start_len) = match julia {
                Some(c) => {
                    let mut orbits = orbit(reference, c, iterations, power);
                    let start_len = orbits.len() as u32;
                    orbits.extend(orbit([0.0, 0.0], c, iterations, power));
                    (orbits, start_len)
                }
                None => (orbit([0.0, 0.0], reference, iterations, power), 0),
            };
            graph_render::Fractal::Escape(graph_render::Escape {
                orbits,
                start_len,
                julia: julia.is_some(),
                reference_px: reference_px.map(|v| v as f32),
                units_per_px: units_per_px as f32,
                iterations,
                color: f.color,
                power,
                palette: f.style.palette.clone(),
                aa: self.fractal_aa(),
            })
        };
        // Extreme zoom's deep views: the origin is an offset from the
        // anchor, and every fractal follows a reference orbit worked out
        // with as many digits as the view needs. Nothing else is drawn.
        if self.anchor.is_some() {
            return self
                .fractals
                .iter()
                .filter_map(|f| {
                    let r = match &f.fractal {
                        Fractal::Recurrence(r) => r,
                        Fractal::Mandelbrot { .. } | Fractal::Julia { .. } => f.twin.as_ref()?,
                        _ => return None,
                    };
                    let explicit = match &f.fractal {
                        Fractal::Mandelbrot { iterations } | Fractal::Julia { iterations, .. } => {
                            *iterations
                        }
                        _ => None,
                    };
                    let n = f
                        .style
                        .iterations
                        .or(explicit)
                        .unwrap_or_else(auto_iterations);
                    // mandelbrot() keeps its own quick shader while f32
                    // still holds a pixel's offset, following an orbit
                    // worked out with as many digits as the view needs.
                    if matches!(f.fractal, Fractal::Mandelbrot { .. })
                        && units_per_px > 1e-34
                        && !f.style.converge
                    {
                        if let Some(e) = self.deep_escape(f, r, origin, units_per_px, size, n) {
                            return Some(e);
                        }
                    }
                    self.perturbed(f, r, origin, units_per_px, size, n)
                })
                .collect();
        }
        self.fractals
            .iter()
            .filter_map(|f| {
                Some(match &f.fractal {
                    Fractal::Mandelbrot { iterations } => {
                        let n = f
                            .style
                            .iterations
                            .or(*iterations)
                            .unwrap_or_else(auto_iterations);
                        escape(f, 2, None, n)
                    }
                    Fractal::Julia { c, iterations } => {
                        let n = f
                            .style
                            .iterations
                            .or(*iterations)
                            .unwrap_or_else(auto_iterations);
                        escape(f, 2, Some(*c), n)
                    }
                    Fractal::Recurrence(r) => {
                        let n = f.style.iterations.unwrap_or_else(auto_iterations);
                        // z^d + c zooms as deep as f64 allows, unless it is
                        // to be coloured by settling.
                        let scale = (reference[0].hypot(reference[1])).max(1.0);
                        let deep = units_per_px < deep::DEEP_BELOW * scale
                            || std::env::var_os("GRAPHCALC_FORCE_DEEP").is_some();
                        match r.power {
                            Some(p) if !f.style.converge => escape(f, p.d, p.julia, n),
                            _ if deep && f.perturb.is_some() => {
                                self.perturbed(f, r, origin, units_per_px, size, n)?
                            }
                            _ => {
                                let shader = f.formula.as_ref()?;
                                graph_render::Fractal::Formula(graph_render::Formula {
                                    step: shader.step.clone(),
                                    start: shader.start.clone(),
                                    constants: shader.constants.clone(),
                                    center: reference,
                                    reference_px: reference_px.map(|v| v as f32),
                                    units_per_px: units_per_px as f32,
                                    iterations: n,
                                    bailout: f.style.bailout as f32,
                                    converge: f.style.converge,
                                    palette: f.style.palette.clone()?,
                                    opacity: f.color[3],
                                    aa: self.fractal_aa(),
                                })
                            }
                        }
                    }
                    Fractal::Recurrence3(_) => return None,
                    Fractal::Bifurcation { start, .. } => {
                        let shader = f.shader.as_ref()?;
                        graph_render::Fractal::Bifurcation(graph_render::Bifurcation {
                            body: shader.body.clone(),
                            constants: shader.constants.clone(),
                            origin: origin.map(|v| v as f32),
                            units_per_px: units_per_px as f32,
                            start: *start as f32,
                            color: f.color,
                        })
                    }
                })
            })
            .collect()
    }

    /// Extreme zoom's reference orbit: a point of the view `center` (an
    /// offset from `anchor`) whose orbit lasts, worked out with as many
    /// digits as `units_per_px` needs, and its offset from `center`. The
    /// last one is kept while it stays in view, since trig and exp at a
    /// few hundred bits take a while.
    /// mandelbrot() in an extreme zoom's view, drawn by the escape shader
    /// around the many-digit orbit of the view's centre.
    pub(super) fn deep_escape(
        &self,
        f: &GraphFractal,
        r: &graph_expr::Recurrence,
        origin: [f64; 2],
        units_per_px: f64,
        size: (u32, u32),
        iterations: u32,
    ) -> Option<graph_render::Fractal> {
        let anchor = self.anchor.as_ref()?;
        let half = [size.0 as f64 / 2.0, size.1 as f64 / 2.0];
        let center = [
            origin[0] + half[0] * units_per_px,
            origin[1] - half[1] * units_per_px,
        ];
        let half_world = [half[0] * units_per_px, half[1] * units_per_px];
        // The escape shader's own bailout, so the orbit runs as far.
        let (offset, orbits) = self.big_reference(
            r,
            anchor,
            center,
            half_world,
            units_per_px,
            iterations,
            4096.0,
            false,
            true,
        )?;
        Some(graph_render::Fractal::Escape(graph_render::Escape {
            orbits,
            start_len: 0,
            julia: false,
            reference_px: [
                (half[0] + offset[0] / units_per_px) as f32,
                (half[1] - offset[1] / units_per_px) as f32,
            ],
            units_per_px: units_per_px as f32,
            iterations,
            color: f.color,
            power: 2,
            palette: f.style.palette.clone(),
            aa: self.fractal_aa(),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn big_reference(
        &self,
        r: &graph_expr::Recurrence,
        anchor: &deep::Anchor,
        center: [f64; 2],
        half_world: [f64; 2],
        units_per_px: f64,
        iterations: u32,
        bailout2: f64,
        converge: bool,
        rebase: bool,
    ) -> Option<([f64; 2], Vec<[f32; 2]>)> {
        use std::hash::{Hash, Hasher};
        let bits = deep::bits_for(units_per_px);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for p in r.step.iter().chain(&r.start) {
            p.fingerprint().hash(&mut h);
        }
        // Not the number of steps, which changes with every frame of a
        // zoom: an orbit worked out for more (or one that escaped) serves.
        (bailout2.to_bits(), converge, bits).hash(&mut h);
        let key = h.finish();
        let mut cache = self.deep_orbit.lock().ok()?;
        let offset_of = |point: &deep::Anchor| {
            let d = point.minus(anchor);
            [d[0] - center[0], d[1] - center[1]]
        };
        if let Some(c) = cache.as_ref().filter(|c| c.key == key) {
            let o = offset_of(&c.point);
            let inside = o[0].abs() <= half_world[0] && o[1].abs() <= half_world[1];
            let escaped = c.orbit.len() <= c.iterations as usize;
            let enough = escaped || c.iterations >= iterations;
            let full = c.orbit.len() > iterations as usize;
            if inside && enough && (full || rebase || c.chosen) {
                let keep = c.orbit.len().min(iterations as usize + 1);
                return Some((o, c.orbit[..keep].to_vec()));
            }
        }
        let mut eval = deep::BigEval::new(bits)?;
        let offsets = if rebase {
            vec![[0.0, 0.0]]
        } else {
            deep::candidate_offsets(half_world)
        };
        let start = std::time::Instant::now();
        // A quarter more steps than asked, as zooming in asks a few more
        // each frame and this one can then serve the frames that follow.
        let ahead = iterations.saturating_add(iterations / 4);
        let mut best: Option<(deep::Anchor, Vec<[f32; 2]>)> = None;
        for o in offsets {
            let point = anchor.shifted([center[0] + o[0], center[1] + o[1]], bits);
            let orbit = eval.orbit(r, &point, ahead, bailout2, converge);
            let full = orbit.len() > iterations as usize;
            if best.as_ref().is_none_or(|(_, b)| orbit.len() > b.len()) {
                best = Some((point, orbit));
            }
            if full || start.elapsed() > std::time::Duration::from_millis(800) {
                break;
            }
        }
        let (point, orbit) = best?;
        let o = offset_of(&point);
        *cache = Some(deep::CachedOrbit {
            key,
            point,
            orbit: orbit.clone(),
            iterations: ahead,
            chosen: true,
        });
        let keep = orbit.len().min(iterations as usize + 1);
        Some((o, orbit[..keep].to_vec()))
    }

    /// A typed fractal zoomed in past f32: the GPU follows each pixel's
    /// difference from a reference point's orbit, worked out here in f64.
    pub(super) fn perturbed(
        &self,
        f: &GraphFractal,
        r: &graph_expr::Recurrence,
        origin: [f64; 2],
        units_per_px: f64,
        size: (u32, u32),
        iterations: u32,
    ) -> Option<graph_render::Fractal> {
        let shader = f.perturb.as_ref()?;
        let plain = f.formula.as_ref()?;
        let half = [size.0 as f64 / 2.0, size.1 as f64 / 2.0];
        let center = [
            origin[0] + half[0] * units_per_px,
            origin[1] - half[1] * units_per_px,
        ];
        let bailout2 = f.style.bailout * f.style.bailout;
        let converge = f.style.converge;
        // A pixel may move onto the start of the reference orbit when z
        // starts at 0 for every point and nothing else carries over.
        let rebase = r.starts_at_zero && !r.uses_previous && !converge;
        let half_world = [half[0] * units_per_px, half[1] * units_per_px];
        let (offset, orbit, point) = match &self.anchor {
            Some(anchor) => {
                let (offset, orbit) = self.big_reference(
                    r,
                    anchor,
                    center,
                    half_world,
                    units_per_px,
                    iterations,
                    bailout2,
                    converge,
                    rebase,
                )?;
                let at = anchor.to_f64();
                let point = [at[0] + center[0] + offset[0], at[1] + center[1] + offset[1]];
                (offset, orbit, point)
            }
            None => {
                let offsets = if rebase {
                    vec![[0.0, 0.0]]
                } else {
                    deep::candidate_offsets(half_world)
                };
                let candidates: Vec<([f64; 2], [f64; 2])> = offsets
                    .iter()
                    .map(|o| (*o, [center[0] + o[0], center[1] + o[1]]))
                    .collect();
                let (offset, orbit) = deep::choose_reference(&candidates, iterations, &mut |p| {
                    deep::orbit_f64(r, p, iterations, bailout2, converge)
                })?;
                let point = [center[0] + offset[0], center[1] + offset[1]];
                (offset, orbit, point)
            }
        };
        // mandelbrot() and julia() without a gradient keep their row's colour.
        let palette = f
            .style
            .palette
            .clone()
            .unwrap_or_else(|| row_color_palette(f.color));
        Some(graph_render::Fractal::Perturbed(graph_render::Perturbed {
            step_d: shader.step.clone(),
            start_d: shader.start.clone(),
            step_f: plain.step.clone(),
            constants: shader.constants.clone(),
            constants_f: plain.constants.clone(),
            orbit,
            reference: point.map(|v| v as f32),
            reference_px: [
                (half[0] + offset[0] / units_per_px) as f32,
                (half[1] - offset[1] / units_per_px) as f32,
            ],
            units_per_px: deep::mantissa_exponent(units_per_px),
            wide: units_per_px < 1e-30,
            rebase,
            iterations,
            bailout: f.style.bailout as f32,
            converge,
            palette,
            opacity: f.color[3],
            aa: self.fractal_aa(),
        }))
    }

    /// What the GPU draws for this frame: the fill inside every inequality
    /// it can evaluate, and the boundary of every solid-styled one.
    /// `origin` is the paper position of the target's pixel (0, 0), and
    /// `units` the paper units per pixel across and up (as the viewport has
    /// them: powers of ten along a log axis, which `log` names), and
    /// `scale` the display's DPI scale.
    pub fn shadings(
        &self,
        origin: [f64; 2],
        units: [f64; 2],
        log: [bool; 2],
        scale: f32,
    ) -> Vec<Shading> {
        let origin = [origin[0] as f32, origin[1] as f32];
        let [units_per_px, y_units_per_px] = units;
        // Complex colorings go first, so inequalities shade over them.
        let colorings = self.complex.iter().filter(|c| c.colors()).filter_map(|c| {
            let shader = c.shader.as_ref()?;
            Some(Shading {
                body: shader.body.clone(),
                constants: shader.constants.clone(),
                test: None,
                color: c.color,
                fill_opacity: c.opacity * COLORING_OPACITY,
                line_px: 0.0,
                origin,
                units_per_px: units_per_px as f32,
                y_units_per_px: y_units_per_px as f32,
                log,
                complex: true,
                heat: false,
            })
        });
        let regions = self.regions.iter().filter_map(|r| {
            let test = match r.compare {
                Compare::Lt => Some(Test::Less),
                Compare::Le => Some(Test::LessOrEqual),
                Compare::Gt => Some(Test::Greater),
                Compare::Ge => Some(Test::GreaterOrEqual),
                Compare::Eq => None,
            };
            // A negative width asks the shader for a dashed line.
            let line_px = if r.boundary_on_gpu() {
                if r.strict_dash {
                    -r.width * scale
                } else {
                    r.width * scale
                }
            } else {
                0.0
            };
            if test.is_none() && line_px == 0.0 {
                return None; // Nothing here for the GPU to do.
            }
            Some(Shading {
                body: r.shader.as_ref()?.body.clone(),
                constants: r.shader.as_ref()?.constants.clone(),
                test,
                color: r.color,
                fill_opacity: SHADE_OPACITY,
                line_px,
                origin,
                units_per_px: units_per_px as f32,
                y_units_per_px: y_units_per_px as f32,
                log,
                complex: false,
                heat: false,
            })
        });
        let view = self
            .last_view
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .unwrap_or([
                origin[0] as f64,
                origin[0] as f64 + units_per_px * 800.0,
                origin[1] as f64 - y_units_per_px * 600.0,
                origin[1] as f64,
            ]);
        let heats = self.heats.iter().filter_map(|h| {
            let shader = h.shader.as_ref()?;
            Some(Shading {
                body: shader.body.clone(),
                constants: shader.constants.clone(),
                test: None,
                color: [0.0; 4],
                fill_opacity: h.opacity * HEAT_OPACITY,
                line_px: heat_scale(&h.program, view) as f32,
                origin,
                units_per_px: units_per_px as f32,
                y_units_per_px: y_units_per_px as f32,
                log,
                complex: true,
                heat: true,
            })
        });
        heats.chain(colorings).chain(regions).collect()
    }
}
