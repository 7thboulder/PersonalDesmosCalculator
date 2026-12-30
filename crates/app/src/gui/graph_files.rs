//! Analysis results, fitting the view, document graph blocks, and opening,
//! saving and autosaving graphs.

use super::*;

impl Running {
    /// Hands the panel the rows' results, and the wrench menu what its
    /// axis fields came to; the grid takes the steps' scale.
    pub(super) fn show_analysis(&mut self, results: serde_json::Value) {
        self.run_script(&format!("window.engine.analysis({results})"));
        let axes = &self.engine.axes.json;
        self.run_script(&format!("window.engine.axes({axes})"));
        self.sync_axes();
    }

    /// Gives the viewport the wrench menu's log axes, and on linear axes
    /// the y scale the axis steps make. A log graph keeps its own.
    pub(super) fn sync_axes(&mut self) {
        self.viewport.log = self.engine.grid.log_axes();
        if !self.viewport.any_log() {
            self.viewport.y_scale = self.engine.axes.steps.y_scale();
        }
    }

    /// Zooms to the whole bell of the normal helper's μ and σ.
    /// Extreme zoom's anchor follows the view: once a pixel is smaller than
    /// f64 can place near the view, the view's centre moves into the anchor
    /// (kept with as many digits as needed) and the viewport keeps only the
    /// offset from it; zooming back out puts it back.
    /// Fractals draw one sample per pixel while the view changes, so it
    /// keeps up, and smoothed again a moment after it stops.
    pub(super) fn draft_fractals(&mut self, changed: bool) {
        let smoothing = self.engine.grid.fractal_quality > 1 && self.engine.has_fractals();
        self.engine.fractal_draft = changed && smoothing;
        if self.engine.fractal_draft {
            self.smooth_due = Some(Instant::now() + SMOOTH_AFTER);
        }
    }

    /// Surfaces are meshed coarsely while the graph keeps changing, frame
    /// after frame: a slider dragged or playing, or the view zoomed. A single
    /// change (a key typed) is meshed in full straight away.
    pub(super) fn draft_meshes(&mut self, view_changed: bool) {
        let rows_changed = self.drawn_generation != self.engine.generation;
        self.drawn_generation = self.engine.generation;
        let now = Instant::now();
        if view_changed || rows_changed {
            self.engine.mesh_draft = self
                .last_change3
                .is_some_and(|t| now.duration_since(t) < DRAFT_WITHIN);
            self.last_change3 = Some(now);
        } else {
            self.engine.mesh_draft = false;
        }
    }

    pub(super) fn settle_anchor(&mut self) {
        let extreme = self.engine.grid.extreme_zoom && !self.viewport.any_log();
        self.viewport.extreme = extreme;
        let upp = self.viewport.units_per_px;
        if !extreme {
            self.unanchor();
            self.viewport.units_per_px = upp.max(graph_core::viewport::MIN_UNITS_PER_PX);
            return;
        }
        let center = self.viewport.center;
        match &self.engine.anchor {
            Some(_) if upp >= 2.0 * crate::deep::ANCHOR_BELOW => self.unanchor(),
            Some(a) => {
                if center != [0.0, 0.0] {
                    let moved = a.shifted(center, crate::deep::bits_for(upp));
                    self.engine.anchor = Some(moved);
                    self.viewport.center = [0.0, 0.0];
                }
            }
            None if upp < crate::deep::ANCHOR_BELOW => {
                self.engine.anchor = Some(crate::deep::Anchor::new(center));
                self.viewport.center = [0.0, 0.0];
            }
            None => {}
        }
    }

    /// Puts an extreme zoom's anchor back into the view's centre.
    pub(super) fn unanchor(&mut self) {
        if let Some(a) = self.engine.anchor.take() {
            let at = a.to_f64();
            self.viewport.center[0] += at[0];
            self.viewport.center[1] += at[1];
        }
    }

    /// The view with its centre in world units, as files keep it.
    pub(super) fn saved_viewport(&self) -> Viewport {
        let mut vp = self.viewport;
        if let Some(a) = &self.engine.anchor {
            let at = a.to_f64();
            vp.center = [vp.center[0] + at[0], vp.center[1] + at[1]];
        }
        vp
    }

    /// Shows exactly this stretch of a 2D graph (on linear axes).
    pub(super) fn show_range(&mut self, [x0, x1, y0, y1]: [f64; 4]) {
        if self.three_d() || self.viewport.any_log() || !(x1 > x0 && y1 > y0) {
            return;
        }
        let area = self.graph_area();
        let (w, h) = (area.width as f64, area.height as f64);
        self.engine.anchor = None;
        self.viewport.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.viewport.units_per_px = (x1 - x0) / w;
        self.viewport.y_scale = ((y1 - y0) / h) / self.viewport.units_per_px;
        self.window.request_redraw();
    }

    pub(super) fn zoom_fit(&mut self) {
        if self.three_d() || self.viewport.any_log() {
            return;
        }
        let Some([x0, x1, y0, y1]) = self.engine.data_bounds() else {
            return;
        };
        let area = self.graph_area();
        let (w, h) = (area.width as f64, area.height as f64);
        // A margin round the data, and some size for a single point.
        let (dx, dy) = ((x1 - x0).max(1e-9), (y1 - y0).max(1e-9));
        let (dx, dy) = if dx < 1e-6 && dy < 1e-6 {
            (2.0, 2.0)
        } else {
            (dx, dy)
        };
        let (dx, dy) = (dx.max(dy * 1e-3), dy.max(dx * 1e-3));
        self.engine.anchor = None;
        self.viewport.center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        self.viewport.units_per_px = dx * 1.2 / w;
        self.viewport.y_scale = (dy * 1.2 / h) / self.viewport.units_per_px;
        self.window.request_redraw();
    }

    pub(super) fn fit_normal(&mut self) {
        let Some(normal) = self.engine.axes.normal else {
            return;
        };
        if self.viewport.any_log() {
            return;
        }
        let area = self.graph_area();
        let y_scale = self.engine.axes.steps.y_scale();
        let (center, units) =
            crate::axes::fit(normal, y_scale, area.width as f64, area.height as f64);
        self.engine.anchor = None;
        self.viewport.center = center;
        self.viewport.units_per_px = units;
        self.viewport.y_scale = y_scale;
        self.window.request_redraw();
    }

    pub(super) fn update_title(&self) {
        if self.block_edit.is_some() {
            self.window.set_title("Graph in a document");
        } else {
            self.window.set_title(&self.doc.title());
        }
        self.show_tabs();
    }

    /// Opens a document's graph block in the graph view: its rows and view
    /// replace the graph until Done, which puts the graph back.
    pub(super) fn start_block_edit(&mut self, value: &serde_json::Value) {
        if self.block_edit.is_none() {
            self.block_edit = Some(BlockEdit {
                doc: std::mem::take(&mut self.doc),
                rows: self.rows.clone(),
                viewport: self.saved_viewport(),
                space: self.space(),
            });
        }
        self.set_mode(false);
        let area = self.graph_area();
        let mut vp = Viewport::new(area.width as f64, area.height as f64);
        let view = &value["view"];
        if let (Some(x), Some(y), Some(w)) =
            (view["x"].as_f64(), view["y"].as_f64(), view["w"].as_f64())
        {
            if w > 0.0 && w.is_finite() {
                vp.center = [x, y];
                vp.units_per_px = w / area.width.max(1) as f64;
                // A log graph's own scale up, as a ratio to across.
                if let Some(ys) = view["ys"].as_f64().filter(|v| v.is_finite() && *v > 0.0) {
                    vp.y_scale = ys;
                }
            }
        }
        self.engine.anchor = None;
        self.viewport = vp;
        self.show_settings(files::settings_from(&value["settings"]));
        let rows = headless::block_rows(&value["rows"]);
        let title = serde_json::Value::String(value["title"].as_str().unwrap_or("").to_owned());
        self.run_script(&format!("window.engine.load({rows})"));
        self.run_script(&format!("window.engine.blockMode({title})"));
        self.set_view(false);
        self.update_title();
        self.window.request_redraw();
    }

    /// Ends editing a graph block: the document gets its rows and view, and
    /// the graph that was put aside comes back.
    pub(super) fn end_block_edit(&mut self, to_doc: bool) {
        let Some(saved) = self.block_edit.take() else {
            if to_doc {
                self.set_view(true);
            }
            return;
        };
        let area = self.graph_area();
        let vp = self.saved_viewport();
        let mut view = serde_json::json!({
            "x": vp.center[0],
            "y": vp.center[1],
            "w": self.viewport.units_per_px * area.width as f64,
        });
        if self.viewport.any_log() {
            view["ys"] = serde_json::json!(self.viewport.y_scale);
        }
        let settings = files::settings_json(&self.engine.grid);
        self.doc_reply(
            "graphEdited",
            serde_json::json!({ "rows": self.rows, "view": view, "settings": settings, "done": true }),
        );
        self.doc = saved.doc;
        self.engine.anchor = None;
        self.viewport = saved.viewport;
        self.apply_space(saved.space);
        let rows = saved.rows.clone();
        self.rows = saved.rows;
        self.run_script("window.engine.blockMode(null)");
        self.run_script(&format!("window.engine.load({rows})"));
        if to_doc {
            self.set_view(true);
        }
        self.update_title();
        self.window.request_redraw();
    }

    /// New, open, save or save as, from the panel's menu or a shortcut.
    pub(super) fn file_command(&mut self, command: &str) {
        if self.block_edit.is_some() {
            // The document saves the block itself; anything else puts the
            // graph back first.
            if command == "save" || command == "saveAs" {
                return;
            }
            self.end_block_edit(false);
        }
        match command {
            // A new graph opens in a tab of its own.
            "new" => self.new_tab(),
            "open" => {
                if let Some(path) = dialogs::open(&self.window) {
                    self.open_in_tab(path);
                }
            }
            "save" => match self.doc.path.clone() {
                Some(path) => self.save_to(path),
                None => self.file_command("saveAs"),
            },
            "saveAs" => {
                if let Some(path) = dialogs::save(&self.window, self.doc.path.as_deref()) {
                    self.save_to(files::with_extension(path));
                }
            }
            _ => {}
        }
        self.update_title();
        self.window.request_redraw();
    }

    /// Starts an empty, unsaved graph, as New graph does.
    pub(super) fn blank_graph(&mut self) {
        self.doc.loading(None);
        let area = self.graph_area();
        self.engine.anchor = None;
        self.viewport = Viewport::new(area.width as f64, area.height as f64);
        // A new graph keeps the mode, with the box as it starts.
        self.apply_space(Space {
            three_d: self.three_d(),
            geometry: self.engine.geometry,
            physics: self.engine.physics,
            view: None,
            settings: Default::default(),
        });
        self.run_script("window.engine.load([])");
    }

    /// A practice problem's graph or live simulation, in a new graph (after
    /// asking to save the one open): `{ rows: [latex], threeD, range? }`.
    pub(super) fn practice_graph(&mut self, value: &serde_json::Value) {
        if self.block_edit.is_some() {
            self.end_block_edit(false);
        }
        // In a tab of its own, unless the graph showing is blank.
        if self.graph_is_blank() {
            self.blank_graph();
        } else {
            self.new_tab();
        }
        self.apply_space(Space {
            three_d: value["threeD"] == true,
            geometry: false,
            physics: false,
            view: None,
            settings: Default::default(),
        });
        if let Some([x0, x1, y0, y1]) = value["range"]
            .as_array()
            .map(|r| r.iter().filter_map(|v| v.as_f64()).collect::<Vec<_>>())
            .and_then(|r| <[f64; 4]>::try_from(r).ok())
        {
            if value["threeD"] != true && x1 > x0 && y1 > y0 {
                self.viewport.show_range((x0, x1), (y0, y1));
            }
        }
        let rows: Vec<serde_json::Value> = value["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str())
            .map(|l| serde_json::json!({ "latex": l }))
            .collect();
        let rows = headless::block_rows(&serde_json::Value::Array(rows));
        self.run_script(&format!("window.engine.load({rows})"));
        self.set_view(false);
        self.update_title();
        self.window.request_redraw();
    }

    /// ☰ → Delete graph: the panel asks to be sure before anything goes.
    pub(super) fn ask_delete_graph(&mut self) {
        if self.block_edit.is_some() {
            return;
        }
        let reply = match &self.doc.path {
            Some(path) => serde_json::json!({
                "path": path,
                "name": path.file_stem().map(|s| s.to_string_lossy().into_owned()),
            }),
            None => serde_json::json!({ "unsaved": true }),
        };
        self.run_script(&format!("window.engine.confirmDelete({reply})"));
    }

    /// The person said yes: the graph file goes to the Recycle Bin (the
    /// Trash on a Mac). When it is the open graph, a new graph takes its
    /// place. Only graph files.
    pub(super) fn delete_graph(&mut self, asked: Option<&str>) {
        let Some(path) = asked.map(PathBuf::from) else {
            return;
        };
        if !graphs::is_graph(&path) {
            return;
        }
        let open = self.doc.path.as_ref() == Some(&path);
        if open && self.block_edit.is_some() {
            return;
        }
        match platform::move_to_trash(&path) {
            Ok(()) => {
                if let Some(store) = self.graph_store() {
                    graphs::forget(&store, &path);
                }
                self.forget_path_in_tabs(&path);
                if open {
                    self.blank_graph();
                }
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let reply = serde_json::json!({ "name": name });
                self.run_script(&format!("window.engine.deleted({reply})"));
                self.graph_list();
                self.update_title();
                self.window.request_redraw();
            }
            Err(e) => show_error(&format!("Could not delete {}.\n\n{e}", path.display())),
        }
    }

    /// Where the My graphs list is kept; nowhere in the smoke test.
    pub(super) fn graph_store(&self) -> Option<PathBuf> {
        if self.smoke_test {
            None
        } else {
            graphs::store_path()
        }
    }

    pub(super) fn remember_graph(&self, path: &std::path::Path) {
        if let Some(store) = self.graph_store() {
            graphs::remember(&store, path);
        }
    }

    /// ☰ → My graphs: every graph file opened or saved here, and the others
    /// beside them.
    pub(super) fn graph_list(&self) {
        let remembered = self
            .graph_store()
            .map(|s| graphs::read(&s))
            .unwrap_or_default();
        let items = graphs::list(&remembered, self.doc.path.as_deref());
        let reply = serde_json::json!({ "items": items, "current": self.doc.path });
        self.run_script(&format!("window.engine.graphs({reply})"));
    }

    /// A graph picked in My graphs, after offering to save this one.
    pub(super) fn open_graph(&mut self, path: Option<&str>) {
        let Some(path) = path.map(PathBuf::from) else {
            return;
        };
        if self.doc.path.as_ref() == Some(&path) && self.block_edit.is_none() {
            return;
        }
        self.end_block_edit(false);
        self.open_in_tab(path);
        self.update_title();
        self.window.request_redraw();
    }

    /// Opens a graph file: in the tab that already has it, else in a new
    /// tab (or this one, when it is a blank graph).
    pub(super) fn open_in_tab(&mut self, path: PathBuf) {
        if let Some(id) = self.tab_with(&path) {
            self.switch_tab(id);
            return;
        }
        self.make_room();
        self.open_path(path);
    }

    /// When the graph has unsaved changes, asks whether to save them first.
    /// Returns true when the person cancelled, so nothing should happen.
    pub(super) fn keep_changes(&mut self) -> bool {
        if !self.doc.dirty() {
            return false;
        }
        match dialogs::ask_to_save(&self.window, &self.doc.title()) {
            dialogs::Answer::Save => {
                self.file_command("save");
                self.doc.dirty()
            }
            dialogs::Answer::Discard => false,
            dialogs::Answer::Cancel => true,
        }
    }

    pub(super) fn save_to(&mut self, path: PathBuf) {
        let text = files::to_file(&self.rows, &self.saved_viewport(), &self.space());
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.remember_graph(&path);
                self.doc.saved_to(path);
                self.history_keep_graph(true);
                self.autosave();
            }
            Err(e) => show_error(&format!("Could not save {}.\n\n{e}", path.display())),
        }
    }

    pub(super) fn open_path(&mut self, path: PathBuf) {
        let opened = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| Ok((files::open_any(&text)?, files::space_of(&text))));
        match opened {
            Ok(((rows, view, imported), space)) => {
                // An imported Desmos graph saves to a new graph file.
                if !imported {
                    self.remember_graph(&path);
                }
                self.doc.loading((!imported).then_some(path));
                if let Some(view) = view {
                    self.engine.anchor = None;
                    view.apply(&mut self.viewport);
                }
                self.apply_space(space);
                self.run_script(&format!("window.engine.load({rows})"));
            }
            Err(e) => show_error(&format!("Could not open {}.\n\n{e}", path.display())),
        }
    }

    /// A Desmos graph pasted into the panel: a desmos.com link, which is
    /// fetched, or the text `Calc.getState()` gives, which opens at once.
    pub(super) fn paste(&mut self, text: &str) {
        self.end_block_edit(false);
        if let Some(url) = files::desmos_link(text) {
            self.run_script("window.engine.fetching(true)");
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                let reply = fetch_desmos(&url);
                let _ = proxy.send_event(UserEvent::Fetched { url, reply });
            });
        } else if files::desmos_state(text).is_some() {
            self.open_desmos(text, false);
        } else {
            show_error(
                "That isn't a Desmos graph.\n\nPaste a desmos.com/calculator or desmos.com/3d link, or the text \
                 Calc.getState() gives in Desmos's browser console.",
            );
        }
    }

    pub(super) fn fetched(&mut self, url: &str, reply: Result<String, String>) {
        self.run_script("window.engine.fetching(false)");
        match reply {
            Ok(body) if files::desmos_state(&body).is_some() => {
                self.open_desmos(&body, url.contains("desmos.com/3d/"))
            }
            Ok(_) => show_error(&format!("desmos.com did not send a graph for {url}.")),
            Err(e) => show_error(&format!("Could not get {url}.\n\n{e}")),
        }
    }

    /// Opens Desmos's state for a graph, in 3D when it is from Desmos 3D
    /// (or `three_d`, for a desmos.com/3d link).
    pub(super) fn open_desmos(&mut self, text: &str, three_d: bool) {
        match files::open_any(text) {
            Ok((rows, view, _)) => {
                // In a tab of its own, unless the graph showing is blank.
                self.make_room();
                // Like an opened Desmos file, it saves to a new graph file.
                self.doc.loading(None);
                if let Some(view) = view {
                    self.engine.anchor = None;
                    view.apply(&mut self.viewport);
                }
                let mut space = files::space_of(text);
                space.three_d |= three_d;
                self.apply_space(space);
                self.run_script(&format!("window.engine.load({rows})"));
                self.update_title();
            }
            Err(e) => show_error(&format!("Could not open the Desmos graph.\n\n{e}")),
        }
    }

    /// Brings back the last session, unsaved changes included.
    pub(super) fn restore(&mut self) {
        let Some(path) = files::autosave_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let Some(restored) = files::read_autosave(&text) else {
            return;
        };
        restored.resume(&mut self.doc);
        self.restore_tabs(&text);
        if let Some(view) = restored.view {
            self.engine.anchor = None;
            view.apply(&mut self.viewport);
        }
        self.apply_space(restored.space);
        self.run_script(&format!("window.engine.load({})", restored.rows));
    }

    /// Saves the session now, before the app closes or restarts.
    pub(super) fn autosave(&mut self) {
        if let Some((path, contents, seq)) = self.autosave_job() {
            // Losing the autosave is not worth interrupting anyone over.
            let _ = files::write_autosave_numbered(&path, &contents, seq);
        }
    }

    /// Saves the session while typing goes on: the disk (and a virus
    /// scanner looking at each new file) can take a while, so the write
    /// happens on a thread of its own.
    pub(super) fn autosave_in_background(&mut self) {
        if let Some((path, contents, seq)) = self.autosave_job() {
            std::thread::spawn(move || {
                let _ = files::write_autosave_numbered(&path, &contents, seq);
            });
        }
    }

    pub(super) fn autosave_job(&mut self) -> Option<(PathBuf, String, u64)> {
        self.autosave_due = None;
        if self.smoke_test || !self.rows_received {
            return None;
        }
        let path = files::autosave_path()?;
        // Each pause in editing also keeps a version for version history.
        self.history_keep_graph(false);
        let contents = match &self.block_edit {
            Some(b) => files::autosave_contents(&b.doc, &b.rows, &b.viewport, &b.space),
            None => {
                let vp = self.saved_viewport();
                files::autosave_contents(&self.doc, &self.rows, &vp, &self.space())
            }
        };
        let contents = self.tabs_autosave(&contents).unwrap_or(contents);
        self.autosave_seq += 1;
        Some((path, contents, self.autosave_seq))
    }
}
