//! Drawing the 2D graph: strokes, geometry hits, curves, marks, grid lines
//! and PDE simulations.

use super::*;

impl Engine {
    /// One stroke of a matrix's picture. The transformation view has its
    /// own colours, as in 3Blue1Brown's videos: a blue grid, green and red
    /// arrows for where (1, 0) and (0, 1) go, and the unit square's image
    /// in orange.
    pub(super) fn draw_stroke(&mut self, row: u64, stroke: &Stroke, color: [f32; 4]) {
        let (ink, width, fill) = match stroke.ink {
            Ink::Grid => ("#2d70b3", 1.0, 0.0),
            Ink::IHat => ("#388c46", 3.0, 1.0),
            Ink::JHat => ("#c74440", 3.0, 1.0),
            Ink::Area => ("#fa7e19", 0.0, 0.3),
            Ink::Eigen => ("#6042a6", 2.0, 0.0),
            Ink::Row => ("", DEFAULT_CURVE_WIDTH, 1.0),
            Ink::Arrow => ("#222222", 3.0, 1.0),
            Ink::Glass => ("#7fb6e6", 0.0, 0.3),
            Ink::GlassEdge => ("#4a7fae", 1.5, 0.0),
            Ink::Silver => ("#555555", 4.0, 0.0),
            Ink::Tint(_) => ("", 0.0, 1.0),
        };
        let mut color = if let Ink::Tint(c) = stroke.ink {
            c.map(|v| v as f32 / 255.0)
        } else if ink.is_empty() {
            color
        } else {
            parse_color(ink, 1.0)
        };
        if stroke.ink == Ink::Grid {
            color[3] = 0.45;
        }
        if stroke.filled {
            self.polygons.push(GraphPolygon {
                row: None,
                points: stroke.points.clone(),
                color,
                fill,
                width: 0.0,
                style: LineStyle::Solid,
            });
        } else {
            self.points.push(GraphPoints {
                row,
                points: stroke.points.clone(),
                color,
                size: 0.0,
                style: PointStyle::Filled,
                dots: false,
                line: Some((
                    width,
                    if stroke.dashed {
                        LineStyle::Dashed
                    } else {
                        LineStyle::Solid
                    },
                )),
                drag: None,
                seed: None,
                moves: None,
            });
        }
    }

    /// What a geometry tool's click at `at` (in pixels) lands on: the
    /// nearest single point within `reach` pixels, and the nearest object
    /// (a segment, circle, polygon…) with how far along it the click is.
    pub fn geometry_hit(&self, vp: &Viewport, at: [f64; 2], reach: f64) -> GeoHit {
        let [x, y] = vp.to_world(at[0], at[1]);
        let px = |p: [f64; 2]| {
            let s = vp.to_screen(p[0], p[1]);
            (s[0] - at[0]).hypot(s[1] - at[1])
        };
        let point = self
            .points
            .iter()
            .filter(|p| p.points.len() == 1 && p.dots)
            .map(|p| (p.row, px(p.points[0])))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(row, _)| row);
        let units = vp.local_units(x, y)[0].max(1e-300);
        let object = self
            .geos
            .iter()
            .filter(|g| !matches!(g.geo, graph_expr::geometry::Geo::Angle { .. }))
            .map(|g| {
                (
                    g.row,
                    g.geo.distance_to([x, y]) / units,
                    g.geo.param_of([x, y]),
                )
            })
            .filter(|(_, d, _)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(row, _, t)| (row, t));
        // Inside a polygon counts too, after its outline.
        let polygon = || {
            self.polygons.iter().rev().find_map(|p| {
                let row = p.row?;
                inside(&p.points, [x, y]).then_some(row)
            })
        };
        GeoHit {
            at: [x, y],
            point,
            object: object.map(|o| o.0).or_else(polygon),
            t: object.and_then(|o| o.1),
        }
    }

    /// Calls `draw` with everything to plot in `vp`, in the form graph-core
    /// takes. `scale` is the display's DPI scale.
    pub fn with_plot<R>(&self, vp: &Viewport, scale: f32, draw: impl FnOnce(&Plot) -> R) -> R {
        self.with_plot_marks(vp, scale, &[], draw)
    }

    /// As `with_plot`, with marks (points of interest, a trace point) on top.
    pub fn with_plot_marks<R>(
        &self,
        vp: &Viewport,
        scale: f32,
        marks: &[Mark],
        draw: impl FnOnce(&Plot) -> R,
    ) -> R {
        let ((x0, x1), (y0, y1)) = (vp.x_range(), vp.y_range());
        *self.last_view.lock().unwrap_or_else(|e| e.into_inner()) = Some([x0, x1, y0, y1]);
        self.advance_sims();
        // Simulations on a line draw u against x; in the plane, colors.
        let mut sim_lines: Vec<(Vec<[f64; 2]>, &GraphSim)> = Vec::new();
        let mut sim_grids: Vec<(Vec<f64>, Vec<f64>, Vec<f64>, f64, f32, bool)> = Vec::new();
        for g in &self.sims {
            let Ok(sim) = g.sim.lock() else { continue };
            if !sim.on_plane() {
                sim_lines.push((sim.line(), g));
            } else {
                let (xs, ys, values, scale, opacity) = sim_grid(&sim, g.opacity);
                sim_grids.push((xs, ys, values, scale, opacity, sim.spec.polar));
            }
        }
        // Gravity rows: each body's trail so far, then the body itself.
        let mut orbit_lines: Vec<(Vec<[f64; 2]>, [f32; 4], f32, LineStyle)> = Vec::new();
        let mut orbit_dots: Vec<([[f64; 2]; 1], [f32; 4], f32)> = Vec::new();
        for g in &self.orbits {
            let Ok(sim) = g.sim.lock() else { continue };
            let t = sim.shown_t();
            for b in 0..sim.spec.len() {
                let color = g.colors[b];
                let trail = sim.track.trail(b, g.trail.map_or(0.0, |l| t - l), t);
                let flat =
                    crate::orbits::thin(trail.iter().map(|p| [p[0], p[1]]), vp.units_per_px * 0.75);
                orbit_lines.push((flat, color, g.width * 0.6, g.style));
                let p = sim.track.at(b, t);
                orbit_dots.push(([[p[0], p[1]]], color, g.sizes[b]));
            }
        }
        let maps: Vec<graph_core::ColorMap> = sim_grids
            .iter()
            .map(
                |(xs, ys, values, scale, opacity, polar)| graph_core::ColorMap {
                    xs,
                    ys,
                    values,
                    scale: *scale,
                    opacity: *opacity * SIM_OPACITY,
                    polar: *polar,
                },
            )
            .collect();
        let fns: Vec<_> = self
            .curves
            .iter()
            .map(|c| move |t: f64| c.program.eval(t))
            .collect();
        let curves: Vec<Curve> = self
            .curves
            .iter()
            .zip(&fns)
            .map(|(c, f)| Curve {
                f,
                axis: c.axis,
                color: c.color,
                width: c.width,
                style: c.style,
                key: Some(c.key),
            })
            .collect();
        let sweeps: Vec<_> = self
            .parametrics
            .iter()
            .map(|p| (move |t: f64| p.x.eval(t), move |t: f64| p.y.eval(t)))
            .collect();
        let grids = self.grid_lines(vp, scale);
        let warps: Vec<_> = grids
            .iter()
            .map(|g| {
                let (c, vertical) = (g.at, g.vertical);
                let at = move |t: f64| if vertical { (c, t) } else { (t, c) };
                let (re, im) = (&g.of.re, &g.of.im);
                (
                    move |t: f64| {
                        let (x, y) = at(t);
                        re.eval2(x, y)
                    },
                    move |t: f64| {
                        let (x, y) = at(t);
                        im.eval2(x, y)
                    },
                )
            })
            .collect();
        let mut parametrics: Vec<Parametric> = self
            .parametrics
            .iter()
            .zip(&sweeps)
            .map(|(p, (x, y))| Parametric {
                x,
                y,
                domain: p.domain,
                color: p.color,
                width: p.width,
                style: p.style,
                key: Some(p.key),
            })
            .collect();
        parametrics.extend(grids.iter().zip(&warps).map(|(g, (x, y))| {
            let mut color = g.of.color;
            if !g.vertical {
                color[3] *= GRID_IM_ALPHA;
            }
            Parametric {
                x,
                y,
                domain: g.domain,
                color,
                width: g.of.width,
                style: g.of.style,
                key: Some(g.key),
            }
        }));
        // Only the boundaries the GPU cannot draw are traced here.
        let traced: Vec<&GraphRegion> = self
            .regions
            .iter()
            .filter(|r| !r.boundary_on_gpu())
            .collect();
        let fields: Vec<RegionField> = traced.iter().map(|r| RegionField(&r.program)).collect();
        let implicits: Vec<Implicit> = traced
            .iter()
            .zip(&fields)
            .map(|(r, field)| Implicit {
                field,
                color: r.color,
                width: r.width,
                style: r.style,
                key: Some(r.key),
            })
            .collect();
        // Geometric objects become polylines for this view.
        let px = (x1 - x0) / vp.width_px.max(1.0) * scale as f64;
        let geo_lines: Vec<(Vec<[f64; 2]>, &GraphGeo)> = self
            .geos
            .iter()
            .flat_map(|g| {
                g.geo
                    .strokes([x0, x1, y0, y1], px)
                    .into_iter()
                    .map(move |line| (line, g))
            })
            .collect();
        // Each Dirac delta is an arrow up from the curve, as tall as its weight.
        let spike_lines: Vec<(Vec<[f64; 2]>, &GraphCurve)> = self
            .curves
            .iter()
            .flat_map(|c| {
                spike_arrows(c, [x0, x1, y0, y1], vp, scale)
                    .into_iter()
                    .map(move |line| (line, c))
            })
            .collect();
        let mut points: Vec<Points> = self
            .points
            .iter()
            .map(|p| Points {
                points: &p.points,
                color: p.color,
                size: p.size,
                style: p.style,
                dots: p.dots,
                line: p.line,
            })
            .collect();
        points.extend(spike_lines.iter().map(|(line, c)| Points {
            points: line,
            color: c.color,
            size: 0.0,
            style: PointStyle::Filled,
            dots: false,
            line: Some((c.width, LineStyle::Solid)),
        }));
        points.extend(sim_lines.iter().map(|(line, g)| Points {
            points: line,
            color: g.color,
            size: 0.0,
            style: PointStyle::Filled,
            dots: false,
            line: Some((g.width, g.style)),
        }));
        points.extend(
            orbit_lines
                .iter()
                .map(|(line, color, width, style)| Points {
                    points: line,
                    color: *color,
                    size: 0.0,
                    style: PointStyle::Filled,
                    dots: false,
                    line: Some((*width, *style)),
                }),
        );
        points.extend(orbit_dots.iter().map(|(at, color, size)| Points {
            points: at,
            color: *color,
            size: *size,
            style: PointStyle::Filled,
            dots: true,
            line: None,
        }));
        points.extend(geo_lines.iter().map(|(line, g)| Points {
            points: line,
            color: g.color,
            size: 0.0,
            style: PointStyle::Filled,
            dots: false,
            line: Some((g.width, g.style)),
        }));
        let mut polygons: Vec<Polygon> = self
            .polygons
            .iter()
            .map(|p| Polygon {
                points: &p.points,
                color: p.color,
                fill: p.fill,
                width: p.width,
                style: p.style,
            })
            .collect();
        // The normal helper's shading, with its probability written on it.
        let mut marks = marks.to_vec();
        marks.extend(self.names.iter().cloned());
        if let Some(shade) = &self.axes.shade {
            polygons.push(Polygon {
                points: &shade.outline,
                color: parse_color(NORMAL_SHADE, 1.0),
                fill: SHADE_OPACITY,
                width: 0.0,
                style: LineStyle::Solid,
            });
            marks.push(Mark {
                at: shade.note_at,
                color: [0.0; 4],
                kind: graph_core::scene::MarkKind::Note,
                label: Some(shade.note.clone()),
            });
        }
        let exponents: Vec<std::sync::Arc<Vec<Vec<[f64; 2]>>>> = self
            .lyapunovs
            .iter()
            .map(|l| self.lyapunov_lines(l, vp))
            .collect();
        for (l, lines) in self.lyapunovs.iter().zip(&exponents) {
            for line in lines.iter() {
                points.push(Points {
                    points: line,
                    color: l.color,
                    size: 0.0,
                    style: PointStyle::Filled,
                    dots: false,
                    line: Some((l.width, l.style)),
                });
            }
        }
        let fns: Vec<OdeFns> = self.odes.iter().map(|o| OdeFns::of(&o.ode)).collect();
        // A vector field's arrows read it at t = 0.
        let planes: Vec<Option<_>> = self
            .odes
            .iter()
            .map(|o| match (&o.vector, &o.ode) {
                (Some(_), Ode::System { f, g }) => {
                    Some(move |x: f64, y: f64| (f.eval3(x, y, 0.0), g.eval3(x, y, 0.0)))
                }
                _ => None,
            })
            .collect();
        let spread: Vec<std::sync::Arc<Vec<Vec<[f64; 2]>>>> = self
            .odes
            .iter()
            .zip(&planes)
            .map(|(o, plane)| match (&o.vector, plane) {
                (Some(style), Some(plane)) if style.streamlines && style.flow => {
                    self.spread_lines(o, plane, vp, scale, style)
                }
                _ => Default::default(),
            })
            .collect();
        let time = clock();
        let fields: Vec<SlopeField> = self
            .odes
            .iter()
            .zip(&fns)
            .zip(planes.iter().zip(&spread))
            .map(|((o, fns), (plane, spread))| SlopeField {
                equation: fns.equation(&o.ode),
                axes: o.axes,
                autonomous: o.autonomous,
                starts: &o.starts,
                color: o.color,
                width: o.width,
                style: o.style,
                vector: match (&o.vector, plane) {
                    (Some(style), Some(plane)) => Some(VectorDraw {
                        f: plane,
                        style: *style,
                        streamlines: spread.as_slice(),
                        time,
                    }),
                    _ => None,
                },
            })
            .collect();
        draw(&Plot {
            curves: &curves,
            parametrics: &parametrics,
            implicits: &implicits,
            polygons: &polygons,
            points: &points,
            fields: &fields,
            maps: &maps,
            marks: &marks,
            grid: self.grid.clone(),
            steps: if self.mode == Mode::Flat {
                self.axes.steps
            } else {
                Default::default()
            },
        })
    }

    /// The evenly spread flow lines of a vector field over `vp`, kept
    /// while the view and the field stay the same (particles redraw the
    /// graph every frame).
    pub(super) fn spread_lines(
        &self,
        o: &GraphOde,
        plane: &(dyn Fn(f64, f64) -> (f64, f64) + Sync),
        vp: &Viewport,
        scale: f32,
        style: &VectorStyle,
    ) -> std::sync::Arc<Vec<Vec<[f64; 2]>>> {
        let fingerprint = match &o.ode {
            Ode::System { f, g } => mix(f.fingerprint(), g.fingerprint()),
            _ => 0,
        };
        let (x0, x1) = vp.x_range();
        let (y0, y1) = vp.y_range();
        let mut key = mix(fingerprint, style.density.to_bits());
        for v in [x0, x1, y0, y1, vp.width_px, vp.height_px, scale as f64] {
            key = mix(key, v.to_bits());
        }
        let mut cache = self.streamlines.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, lines)) = cache.iter().find(|(k, _)| *k == key) {
            return lines.clone();
        }
        let lines =
            std::sync::Arc::new(vector::streamlines(plane, vp, scale as f64, style.density));
        cache.push((key, lines.clone()));
        if cache.len() > 16 {
            cache.remove(0);
        }
        lines
    }

    /// A `lyapunov(f)` row's curve over `vp`: the exponent at each pixel
    /// column's r, broken where the orbit escapes. Kept while the view and
    /// the function stay the same.
    pub(super) fn lyapunov_lines(
        &self,
        l: &GraphLyapunov,
        vp: &Viewport,
    ) -> std::sync::Arc<Vec<Vec<[f64; 2]>>> {
        let (x0, x1) = vp.x_range();
        let columns = (vp.width_px.max(1.0) as usize).clamp(2, 4000);
        let mut key = mix(0x1a9u64, mix(l.program.fingerprint(), l.start.to_bits()));
        for v in [x0, x1, columns as f64] {
            key = mix(key, v.to_bits());
        }
        let mut cache = self.streamlines.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, lines)) = cache.iter().find(|(k, _)| *k == key) {
            return lines.clone();
        }
        drop(cache);
        let program = &l.program;
        let rs: Vec<f64> = (0..=columns)
            .map(|i| x0 + (x1 - x0) * i as f64 / columns as f64)
            .collect();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = rs.len().div_ceil(threads);
        let values: Vec<f64> = std::thread::scope(|s| {
            let jobs: Vec<_> = rs
                .chunks(chunk.max(1))
                .map(|part| {
                    s.spawn(move || {
                        part.iter()
                            .map(|&r| {
                                graph_expr::chaos::lyapunov(
                                    &|x| program.eval2(r, x),
                                    l.start,
                                    graph_expr::chaos::LYAPUNOV_SETTLE,
                                    graph_expr::chaos::LYAPUNOV_STEPS,
                                )
                            })
                            .collect::<Vec<f64>>()
                    })
                })
                .collect();
            jobs.into_iter()
                .flat_map(|j| j.join().unwrap_or_default())
                .collect()
        });
        let mut lines: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut line = Vec::new();
        for (&r, &v) in rs.iter().zip(&values) {
            if v.is_finite() {
                line.push([r, v]);
            } else if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        let lines = std::sync::Arc::new(lines);
        let mut cache = self.streamlines.lock().unwrap_or_else(|e| e.into_inner());
        cache.push((key, lines.clone()));
        if cache.len() > 16 {
            cache.remove(0);
        }
        lines
    }

    /// Each 3D surface with its mesh for the view last drawn, for picking
    /// what the mouse clicked. Empty until a frame has been drawn.
    /// Some surface was last meshed as a draft, to redo in full.
    pub fn has_draft_meshes(&self) -> bool {
        self.meshes.iter().any(|(_, _, coarse)| *coarse)
    }

    pub fn surface_meshes(&self) -> impl Iterator<Item = (&GraphSurface, &Mesh)> {
        let ready = self.meshes.len() == self.surfaces.len();
        self.surfaces
            .iter()
            .zip(self.meshes.iter().map(|(_, m, _)| m))
            .filter(move |_| ready)
    }

    /// Whether any vector field shows moving particles, so the graph has
    /// to keep redrawing.
    #[cfg_attr(not(gui), allow(dead_code))]
    pub fn animating(&self) -> bool {
        self.sims
            .iter()
            .any(|g| g.sim.lock().is_ok_and(|s| s.busy(g.playing)))
            || self
                .orbits
                .iter()
                .any(|g| g.sim.lock().is_ok_and(|s| s.busy(g.playing)))
            || (self.mode == Mode::Flat
                && self
                    .odes
                    .iter()
                    .any(|o| o.vector.is_some_and(|v| v.particles)))
    }

    /// Steps every playing simulation up to the wall clock.
    pub fn advance_sims(&self) {
        let now = clock();
        for g in &self.sims {
            if let Ok(mut sim) = g.sim.lock() {
                sim.advance(now, g.playing, g.speed);
            }
        }
        for g in &self.orbits {
            if let Ok(mut sim) = g.sim.lock() {
                sim.advance(now, g.playing, g.speed);
            }
        }
    }

    /// Moves row `id`'s simulation to time `t`, as its time slider does.
    pub fn seek_sim(&mut self, id: u64, t: f64) {
        for g in &mut self.sims {
            if g.row == id && t.is_finite() {
                g.sim.get_mut().unwrap_or_else(|e| e.into_inner()).seek(t);
            }
        }
        for g in &mut self.orbits {
            if g.row == id && t.is_finite() {
                g.sim.get_mut().unwrap_or_else(|e| e.into_inner()).seek(t);
            }
        }
    }

    /// Where each simulation has got to, for the panel: its time, whether
    /// it is keeping up with real time, and any failure.
    pub fn sim_status(&self) -> Value {
        Value::Array(
            self.sims
                .iter()
                .filter_map(|g| {
                    let sim = g.sim.lock().ok()?;
                    Some(json!({
                        "id": g.row,
                        "t": crate::pdesim::short(sim.shown_t()),
                        "value": sim.shown_t(),
                        "ended": sim.ended(),
                        "slowed": sim.slowed,
                        "error": sim.error,
                    }))
                })
                .chain(self.orbits.iter().filter_map(|g| {
                    let sim = g.sim.lock().ok()?;
                    let t = sim.shown_t();
                    let (k, u) = sim.track.energy_at(t);
                    Some(json!({
                        "id": g.row,
                        "t": crate::pdesim::short(t),
                        "value": t,
                        "ended": sim.ended(),
                        "slowed": false,
                        "error": sim.error(),
                        "energy": [k, u],
                    }))
                }))
                .collect(),
        )
    }

    /// The grid lines of the view that complex rows drawn as grids carry
    /// through their functions: the view's minor lines of constant real
    /// and imaginary part, each over a stretch a little past the view, in
    /// steps so panning reuses the lines already drawn.
    pub(super) fn grid_lines(&self, vp: &Viewport, scale: f32) -> Vec<GridLine<'_>> {
        let warped: Vec<&GraphComplex> = self.complex.iter().filter(|c| !c.colors()).collect();
        if warped.is_empty() {
            return Vec::new();
        }
        let spacing = grid_spacing(vp.units_per_px, MAJOR_SPACING_LOGICAL * scale as f64).minor;
        let (xs, ys) = (vp.x_range(), vp.y_range());
        // The lines run a view's width past each side, rounded out to whole
        // multiples of a larger step.
        let stretch = |(lo, hi): (f64, f64)| {
            let step = spacing * 20.0;
            let span = hi - lo;
            (
                ((lo - span) / step).floor() * step,
                ((hi + span) / step).ceil() * step,
            )
        };
        let (x_domain, y_domain) = (stretch(xs), stretch(ys));
        let mut lines = Vec::new();
        for of in warped {
            for (vertical, (lo, hi), domain) in [(true, xs, y_domain), (false, ys, x_domain)] {
                for i in line_indices(lo, hi, spacing) {
                    let at = i as f64 * spacing;
                    let key = mix(
                        mix(of.key, at.to_bits() ^ vertical as u64),
                        mix(domain.0.to_bits(), domain.1.to_bits()),
                    );
                    lines.push(GridLine {
                        of,
                        vertical,
                        at,
                        domain,
                        key,
                    });
                }
            }
        }
        lines
    }

    /// How many things are drawn, for the smoke test's report.
    #[cfg_attr(not(gui), allow(dead_code))]
    pub fn drawn(&self) -> usize {
        self.curves.len()
            + self.parametrics.len()
            + self.regions.len()
            + self.complex.len()
            + self.points.len()
            + self.polygons.len()
            + self.odes.len()
            + self.surfaces.len()
            + self.points3.len()
            + self.curves3.len()
            + self.fractals.len()
    }
}
