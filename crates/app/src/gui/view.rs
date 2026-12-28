//! Layout, the mouse and keys on the graph, zooming, the corner buttons, the
//! 3D camera and the shown bounds.

use super::*;

impl Running {
    /// The graph fills everything right of the panel.
    pub(super) fn graph_area(&self) -> Area {
        let width = self.config.width;
        let panel = if self.webview.is_some() {
            ((self.list_width() * self.window.scale_factor()).round() as u32)
                .min(width.saturating_sub(1))
        } else {
            0
        };
        Area {
            x: panel,
            y: 0,
            width: width - panel,
            height: self.config.height,
        }
    }

    /// The expression list's width in logical pixels, as dragged, kept
    /// inside what the window can fit.
    pub(super) fn list_width(&self) -> f64 {
        list_width(&self.window, self.docs.panel_width)
    }

    /// Puts the panel where the view, the reference and the list width say,
    /// and tells the list its width (which a small window may have clamped).
    pub(super) fn place_panel(&self) {
        if let Some(webview) = &self.webview {
            let _ = webview.set_bounds(panel_bounds(
                &self.window,
                self.doc_view,
                self.reference_open,
                self.docs.panel_width,
            ));
        }
        if self.panel_ready {
            let size = self
                .window
                .inner_size()
                .to_logical::<f64>(self.window.scale_factor());
            let max = (size.width - GRAPH_MIN_WIDTH).max(PANEL_MIN_WIDTH);
            self.run_script(&format!(
                "window.panel.setListWidth({}, {})",
                self.list_width(),
                max
            ));
        }
    }

    pub(super) fn cursor_in_graph(&self) -> Option<(f64, f64)> {
        let c = self.cursor?;
        let area = self.graph_area();
        let x = c.x - area.x as f64;
        (x >= 0.0).then_some((x, c.y))
    }

    pub(super) fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return; // Minimised.
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.gpu.device, &self.config);
        self.place_panel();
        let area = self.graph_area();
        self.viewport.resize(area.width as f64, area.height as f64);
        self.view3.resize(area.width as f64, area.height as f64);
        self.window.request_redraw();
    }

    pub(super) fn three_d(&self) -> bool {
        self.engine.mode == Mode::ThreeD
    }

    /// The graph's mode and 3D view, for saving.
    pub(super) fn space(&self) -> Space {
        Space {
            three_d: self.three_d(),
            geometry: self.engine.geometry,
            physics: self.engine.physics,
            view: Some(BoxView::of(&self.view3)),
            settings: self.engine.grid.clone(),
        }
    }

    /// Switches between a flat graph and a 3D one. The rows stay as they
    /// are and are read again for the new mode.
    pub(super) fn set_mode(&mut self, three_d: bool) {
        self.set_mode_named(if three_d { "3d" } else { "2d" });
    }

    /// Switches to "2d", "3d" or "geometry" (a flat graph with geometry's
    /// tools, as desmos.com/geometry).
    pub(super) fn set_mode_named(&mut self, mode: &str) {
        let three_d = mode == "3d";
        let geometry = mode == "geometry";
        let physics = mode == "physics";
        self.engine.mode = if three_d { Mode::ThreeD } else { Mode::Flat };
        self.engine.geometry = geometry;
        self.engine.physics = physics;
        if !geometry && !physics {
            self.geo_tool = false;
        }
        self.doc.mode_changed(three_d);
        self.doc.geometry_changed(geometry);
        self.doc.physics_changed(physics);
        self.update_title();
        self.run_script(&format!("window.engine.mode('{mode}')"));
        if self.rows_received {
            let results = self.engine.update(&self.rows);
            self.show_analysis(results);
        }
        self.window.request_redraw();
    }

    /// Takes the mode and 3D view of a graph being opened.
    pub(super) fn apply_space(&mut self, space: Space) {
        let area = self.graph_area();
        self.view3 = View3::new(area.width as f64, area.height as f64);
        if let Some(view) = space.view {
            view.apply(&mut self.view3);
        }
        self.glide = None;
        self.trace3 = None;
        self.show_settings(space.settings);
        self.set_mode_named(if space.three_d {
            "3d"
        } else if space.geometry {
            "geometry"
        } else if space.physics {
            "physics"
        } else {
            "2d"
        });
    }

    /// Takes the wrench menu's settings and shows them in the panel. The
    /// rows are read again by whoever changes the mode or rows next, or
    /// here when degree mode changed.
    pub(super) fn show_settings(&mut self, settings: graph_core::GridSettings) {
        // Degrees change every value, and the axis steps are read with the
        // rows.
        let reread = settings.degrees != self.engine.grid.degrees
            || settings.axes != self.engine.grid.axes
            || settings.random_seed != self.engine.grid.random_seed;
        self.doc.settings_changed(&settings);
        let json = files::settings_json(&settings);
        // Clip to box decides how far the 3D view reaches, for clicks and
        // drags as much as for drawing.
        self.view3.set_clip(settings.clip_box);
        if let Some(g) = &mut self.glide {
            g.from.set_clip(settings.clip_box);
            g.to.set_clip(settings.clip_box);
        }
        self.engine.grid = settings;
        self.sync_axes();
        self.run_script(&format!("window.engine.settings({json})"));
        if reread && self.rows_received {
            let results = self.engine.update(&self.rows);
            self.show_analysis(results);
        }
        self.window.request_redraw();
    }

    pub(super) fn cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        let previous = self.cursor;
        self.cursor = Some(position);
        let Some((x, y)) = self.cursor_in_graph() else {
            return;
        };
        let scale = self.window.scale_factor();
        if !self.dragging {
            let over = self.button_at([x, y]);
            if over != self.hover_button {
                self.hover_button = over;
                self.window.request_redraw();
            }
        }
        if self.three_d() {
            if !self.dragging || self.press3.is_none() {
                // A pointer over what a press would act on.
                let pointer = self.hover_button.is_some()
                    || interact3::grab(&self.engine, &self.view3, [x, y], scale).is_some();
                self.window.set_cursor(if pointer {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
                return;
            }
            let Some(previous) = previous else { return };
            let Some(press) = &mut self.press3 else {
                return;
            };
            let slop = CLICK_SLOP_PX * scale;
            if !press.moved {
                if (position.x - press.at.x).hypot(position.y - press.at.y) < slop {
                    return;
                }
                press.moved = true;
            }
            // A point made of sliders follows the mouse: across, or up and
            // down with Shift held.
            if let Some(drag) = &press.drag {
                let vertical = self.modifiers.shift_key();
                if let Some(to) = interact3::drag_to(&self.view3, drag, [x, y], vertical) {
                    let set = interact3::slider_values(drag, to);
                    self.apply(Effect::SetSliders(set));
                }
                return;
            }
            // Dragging turns the box; with Shift held it slides.
            let (dx, dy) = (position.x - previous.x, position.y - previous.y);
            self.glide = None;
            if self.engine.grid.lock_viewport {
                return;
            }
            if self.modifiers.shift_key() {
                self.view3.pan_px(dx, dy);
            } else {
                self.view3.turn_px(dx, dy);
            }
            self.window.request_redraw();
            return;
        }
        let effect = self.interact.moved(&self.engine, &self.viewport, [x, y]);
        let pointer = self.hover_button.is_some()
            || self
                .interact
                .over_something(&self.engine, &self.viewport, [x, y]);
        self.window.set_cursor(if pointer {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        });
        if effect == Effect::Pan && !self.engine.grid.lock_viewport {
            if let (true, Some(previous)) = (self.dragging, previous) {
                self.viewport
                    .pan_px(position.x - previous.x, position.y - previous.y);
                self.window.request_redraw();
            }
            return;
        }
        self.apply(effect);
    }

    pub(super) fn mouse_button(&mut self, pressed: bool) {
        if !pressed {
            self.dragging = false;
            self.interact.release();
            // A press that didn't move is a click on whatever is there.
            if let Some(press) = self.press3.take() {
                if !press.moved && press.drag.is_none() && self.three_d() {
                    self.click_3d(press.at);
                }
            }
            return;
        }
        let Some((x, y)) = self.cursor_in_graph() else {
            return;
        };
        // Take keyboard focus back from the panel, as clicking the graph
        // does in Desmos.
        if let Some(webview) = &self.webview {
            let _ = webview.focus_parent();
        }
        if let Some(button) = self.button_at([x, y]) {
            self.press_button(button);
            return;
        }
        if self.three_d() {
            let scale = self.window.scale_factor();
            let drag = interact3::grab(&self.engine, &self.view3, [x, y], scale);
            if let Some(d) = &drag {
                self.trace3 = None;
                self.apply(Effect::Select(d.row));
            }
            self.press3 = self.cursor.map(|at| Press3 {
                at,
                moved: false,
                drag,
            });
            self.dragging = true;
            return;
        }
        self.interact.scale = self.window.scale_factor();
        // A geometry tool builds objects from clicks instead.
        if self.geo_tool && (self.engine.geometry || self.engine.physics) {
            let reach = GEO_REACH_PX * self.window.scale_factor();
            let hit = self.engine.geometry_hit(&self.viewport, [x, y], reach);
            // Round to about a pixel, as dragged points are.
            let [ux, uy] = self.viewport.local_units(hit.at[0], hit.at[1]);
            let round = |v: f64, units: f64| {
                let k = 10f64.powi((-units.log10()).ceil().clamp(0.0, 12.0) as i32);
                (v * k).round() / k
            };
            let reply = serde_json::json!({
                "x": round(hit.at[0], ux),
                "y": round(hit.at[1], uy),
                "point": hit.point,
                "object": hit.object,
                "t": hit.t.map(|t| (t * 1e4).round() / 1e4),
            });
            self.run_script(&format!("window.engine.geoClick({reply})"));
            return;
        }
        let effect = self.interact.press(&self.engine, &self.viewport, [x, y]);
        self.dragging = true;
        self.apply(effect);
    }

    /// Carries out what a mouse event asked for.
    pub(super) fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::None | Effect::Pan => return,
            Effect::Redraw => {}
            Effect::Select(row) => {
                if self.engine.selected != Some(row) {
                    self.engine.selected = Some(row);
                    self.interact.selection_changed();
                }
                self.run_script(&format!("window.engine.select({row})"));
            }
            Effect::Deselect => {
                self.engine.selected = None;
                self.interact.selection_changed();
                self.run_script("window.engine.select(null)");
            }
            Effect::SetSliders(values) => {
                let pairs: Vec<String> = values
                    .iter()
                    .map(|(row, v)| format!("[{row},{v}]"))
                    .collect();
                self.run_script(&format!("window.engine.setSliders([{}])", pairs.join(",")));
            }
            Effect::MovePoint(row, [x, y]) => {
                self.run_script(&format!("window.engine.movePoint({row},{x},{y})"));
            }
            Effect::Glide(row, t) => {
                self.run_script(&format!("window.engine.glide({row},{t})"));
            }
            Effect::SetSeeds(row, latex) => {
                let latex = serde_json::Value::String(latex).to_string();
                self.run_script(&format!("window.engine.setSeeds({row},{latex})"));
            }
        }
        self.window.request_redraw();
    }

    pub(super) fn zoom(&mut self, factor: f64) {
        // Desmos's "Lock viewport" setting.
        if self.engine.grid.lock_viewport {
            return;
        }
        if self.three_d() {
            // About the box's centre, not toward the mouse. Shift zooms z
            // alone, Alt x and y alone. A 3D fractal is the exception: the
            // box closes in on its surface under the mouse, so the view
            // moves toward it rather than cutting through it.
            let one_axis = self.modifiers.shift_key() || self.modifiers.alt_key();
            let (at, factor) = if one_axis {
                ([0.0; 3], factor)
            } else {
                let area = self.graph_area();
                let px = self
                    .cursor_in_graph()
                    .unwrap_or((area.width as f64 / 2.0, area.height as f64 / 2.0));
                self.engine
                    .zoom_3d_target(&self.view3, [px.0, px.1], factor)
            };
            let factors = if self.modifiers.shift_key() {
                [1.0, 1.0, factor]
            } else if self.modifiers.alt_key() {
                [factor, factor, 1.0]
            } else {
                [factor; 3]
            };
            self.glide = None;
            self.view3.zoom_about(at, factors);
            self.window.request_redraw();
            return;
        }
        let area = self.graph_area();
        // Zoom around the cursor, or the centre when it is over the panel.
        let (x, y) = self
            .cursor_in_graph()
            .unwrap_or((area.width as f64 / 2.0, area.height as f64 / 2.0));
        self.viewport.zoom_at(x, y, factor);
        self.window.request_redraw();
    }

    /// The corner button at graph-area pixel `at`.
    pub(super) fn button_at(&self, at: [f64; 2]) -> Option<Button> {
        let area = self.graph_area();
        let home = if self.three_d() {
            !self.view3.is_home()
        } else {
            !self.is_home_2d()
        };
        let scale = self.window.scale_factor() as f32;
        controls::button_at(area.width as f32, scale, home, at)
    }

    /// The flat graph's starting view at this size: -10 to 10 across.
    pub(super) fn home_2d(&self) -> Viewport {
        let mut home = Viewport::new(self.viewport.width_px, self.viewport.height_px);
        home.y_scale = self.viewport.y_scale;
        home.set_log(self.viewport.log);
        home
    }

    pub(super) fn is_home_2d(&self) -> bool {
        let home = self.home_2d();
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()));
        near(self.viewport.center[0], home.center[0])
            && near(self.viewport.center[1], home.center[1])
            && near(self.viewport.units_per_px, home.units_per_px)
    }

    /// Zoom in, zoom out or Home, from a corner button or a key.
    pub(super) fn press_button(&mut self, button: Button) {
        if self.three_d() {
            let to = match button {
                Button::ZoomIn | Button::ZoomOut => {
                    let factor = if button == Button::ZoomIn {
                        BUTTON_ZOOM
                    } else {
                        1.0 / BUTTON_ZOOM
                    };
                    let mut to = self.glide.as_ref().map_or(self.view3, |g| g.to);
                    // Toward a 3D fractal's surface in the middle of the view.
                    let middle = [to.width_px / 2.0, to.height_px / 2.0];
                    let (at, factor) = self.engine.zoom_3d_target(&to, middle, factor);
                    to.zoom_about(at, [factor; 3]);
                    to
                }
                Button::Home => self.view3.home(),
            };
            self.glide_to(to);
            return;
        }
        let area = self.graph_area();
        let (cx, cy) = (area.width as f64 / 2.0, area.height as f64 / 2.0);
        match button {
            Button::ZoomIn => self.viewport.zoom_at(cx, cy, BUTTON_ZOOM),
            Button::ZoomOut => self.viewport.zoom_at(cx, cy, 1.0 / BUTTON_ZOOM),
            Button::Home => {
                self.engine.anchor = None;
                self.viewport = self.home_2d();
            }
        }
        self.window.request_redraw();
    }

    /// Moves the 3D camera smoothly to `to`.
    pub(super) fn glide_to(&mut self, mut to: View3) {
        to.resize(self.view3.width_px, self.view3.height_px);
        to.reach = self.view3.reach;
        self.glide = Some(Glide {
            from: self.view3,
            to,
            start: Instant::now(),
        });
        self.window.request_redraw();
    }

    /// Turns the box for Spin and moves it along a glide. Says whether it
    /// is still moving, so another frame is wanted.
    pub(super) fn move_camera(&mut self) -> bool {
        let now = Instant::now();
        let mut moving = false;
        if let Some(speed) = self.spin {
            // Long pauses (the window hidden) don't jump the box round.
            let dt = now.duration_since(self.spun_at).as_secs_f64().min(0.1);
            let turn = speed * dt;
            self.view3.turn(turn, 0.0);
            if let Some(g) = &mut self.glide {
                g.from.turn(turn, 0.0);
                g.to.turn(turn, 0.0);
            }
            moving = true;
        }
        self.spun_at = now;
        if let Some(g) = &self.glide {
            let t = now.duration_since(g.start).as_secs_f64() / GLIDE_TIME.as_secs_f64();
            // Eased in and out.
            let eased = if t >= 1.0 {
                1.0
            } else {
                t * t * (3.0 - 2.0 * t)
            };
            let (w, h) = (self.view3.width_px, self.view3.height_px);
            self.view3 = g.from.toward_view(&g.to, eased);
            self.view3.resize(w, h);
            if t >= 1.0 {
                self.glide = None;
            } else {
                moving = true;
            }
        }
        moving
    }

    /// A click on a 3D graph: select what it landed on and show its
    /// coordinates, or clear the selection on empty space.
    pub(super) fn click_3d(&mut self, at: PhysicalPosition<f64>) {
        let area = self.graph_area();
        let px = [at.x - area.x as f64, at.y];
        let scale = self.window.scale_factor();
        match interact3::pick(&self.engine, &self.view3, px, scale) {
            Some(hit) => {
                self.trace3 = Some(interact3::Trace {
                    hit,
                    generation: self.engine.generation,
                });
                self.apply(Effect::Select(hit.row));
            }
            None => {
                self.trace3 = None;
                if self.engine.selected.is_some() {
                    self.apply(Effect::Deselect);
                }
            }
        }
        self.window.request_redraw();
    }

    /// A key pressed while the graph has the keyboard: + and - zoom, and
    /// in 3D the arrows turn the box and Esc clears the trace.
    pub(super) fn graph_key(&mut self, key: &Key) {
        match key {
            Key::Character(c) if c == "+" || c == "=" => self.press_button(Button::ZoomIn),
            Key::Character(c) if c == "-" || c == "_" => self.press_button(Button::ZoomOut),
            Key::Named(named) if self.three_d() => {
                let (yaw, pitch) = match named {
                    NamedKey::ArrowLeft => (KEY_TURN, 0.0),
                    NamedKey::ArrowRight => (-KEY_TURN, 0.0),
                    NamedKey::ArrowUp => (0.0, KEY_TURN),
                    NamedKey::ArrowDown => (0.0, -KEY_TURN),
                    NamedKey::Escape => {
                        self.trace3 = None;
                        self.window.request_redraw();
                        return;
                    }
                    _ => return,
                };
                self.glide = None;
                self.view3.turn(yaw, pitch);
                self.window.request_redraw();
            }
            _ => {}
        }
    }

    /// Shows the box's range in the wrench menu's fields while it is open:
    /// at once when `now`, or else no more often than `BOUNDS_INTERVAL`.
    pub(super) fn show_bounds(&mut self, now: bool) {
        if !self.settings_open || !self.panel_ready {
            self.bounds_due = None;
            return;
        }
        let bounds = self.bounds_now();
        if !now && self.bounds_shown == Some(bounds) {
            return;
        }
        let due = self.bounds_at + BOUNDS_INTERVAL;
        if !now && Instant::now() < due {
            self.bounds_due = Some(due);
            return;
        }
        self.bounds_due = None;
        self.bounds_shown = Some(bounds);
        self.bounds_at = Instant::now();
        let json = serde_json::json!({
            "xmin": bounds[0][0], "xmax": bounds[0][1],
            "ymin": bounds[1][0], "ymax": bounds[1][1],
            "zmin": bounds[2][0], "zmax": bounds[2][1],
        });
        self.run_script(&format!("window.engine.bounds3({json})"));
    }

    /// What the view shows along each axis: the 3D box's range, or the
    /// flat graph's edges (z left at 0 to 0).
    pub(super) fn bounds_now(&self) -> [[f64; 2]; 3] {
        if self.three_d() {
            return self.view3.bounds();
        }
        let vp = &self.viewport;
        let a = vp.to_world(0.0, vp.height_px);
        let b = vp.to_world(vp.width_px, 0.0);
        [[a[0], b[0]], [a[1], b[1]], [0.0, 0.0]]
    }

    /// The flat graph's x and y range typed in the wrench menu, as Desmos's
    /// graph settings take them: each axis shows exactly that range.
    pub(super) fn set_bounds_2d(&mut self, typed: &serde_json::Value) {
        if self.viewport.any_log() {
            return;
        }
        let read = |key: &str| typed[key].as_str().and_then(interact3::constant);
        let now = self.bounds_now();
        let x = match (read("xmin"), read("xmax")) {
            (Some(lo), Some(hi)) if lo < hi => [lo, hi],
            _ => now[0],
        };
        let y = match (read("ymin"), read("ymax")) {
            (Some(lo), Some(hi)) if lo < hi => [lo, hi],
            _ => now[1],
        };
        if [x, y] == [now[0], now[1]] {
            return;
        }
        let vp = &mut self.viewport;
        self.engine.anchor = None;
        vp.center = [(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0];
        vp.units_per_px = (x[1] - x[0]) / vp.width_px;
        vp.y_scale = (y[1] - y[0]) / vp.height_px / vp.units_per_px;
        self.bounds_shown = Some(self.bounds_now());
        self.window.request_redraw();
    }

    /// The wrench menu's range fields, as typed: each axis whose low and
    /// high are numbers, low below high, shows that range.
    pub(super) fn set_bounds_3d(&mut self, typed: &serde_json::Value) {
        if !self.three_d() {
            return self.set_bounds_2d(typed);
        }
        let mut changed = false;
        for (axis, name) in ["x", "y", "z"].iter().enumerate() {
            let read = |end: &str| {
                typed[format!("{name}{end}")]
                    .as_str()
                    .and_then(interact3::constant)
            };
            if let (Some(lo), Some(hi)) = (read("min"), read("max")) {
                let before = self.view3.bounds()[axis];
                if before != [lo, hi] && self.view3.set_bounds(axis, lo, hi) {
                    changed = true;
                }
            }
        }
        if changed {
            self.glide = None;
            // The menu keeps what was typed rather than an echo of it.
            self.bounds_shown = Some(self.view3.bounds());
            self.window.request_redraw();
        }
    }
}
