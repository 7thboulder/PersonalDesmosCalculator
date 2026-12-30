//! Messages from the panel.

use super::*;

impl Running {
    /// Has the engine read the rows the panel last sent, if it hasn't
    /// yet. Anything that reads the engine's results calls this first.
    pub(super) fn flush_rows(&mut self) {
        if !self.rows_pending {
            return;
        }
        self.rows_pending = false;
        let start = Instant::now();
        let results = self.engine.update(&self.rows);
        self.update_time = start.elapsed();
        self.show_analysis(results);
        self.window.request_redraw();
    }

    pub(super) fn on_panel_message(&mut self, message: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(message) else {
            return;
        };
        // Other messages see the engine as the panel left it.
        if value["type"] != "rows" {
            self.flush_rows();
        }
        match value["type"].as_str() {
            Some("ready") => {
                self.panel_ready = true;
                crate::giac::warm_up();
                self.place_panel();
                let info = format!(
                    "{}, {}x MSAA",
                    self.gpu.describe(),
                    self.renderer.sample_count()
                );
                let info = serde_json::to_string(&info).unwrap_or_default();
                self.run_script(&format!("window.engine.info({info})"));
                if self.smoke_test {
                    // Add a slider and play it, so the report shows the frame
                    // rate while the graph animates.
                    self.run_script("window.engine.demo()");
                } else if let Some(path) = self.open_on_start.take() {
                    self.open_path(path);
                } else {
                    self.restore();
                }
                self.update_title();
                self.window.request_redraw();
            }
            Some("select") => {
                let row = value["id"].as_u64();
                if self.engine.selected != row {
                    self.engine.selected = row;
                    self.interact.selection_changed();
                    self.window.request_redraw();
                }
            }
            Some("paste") => {
                let text = value["text"].as_str().unwrap_or_default().to_owned();
                self.paste(&text);
            }
            // A geometry tool is chosen (or Select, which is none): clicks
            // on the graph go to the panel to build objects.
            Some("geoTool") => {
                self.geo_tool = value["on"].as_bool().unwrap_or(false);
            }
            Some("mode") => {
                let mode = value["mode"].as_str().unwrap_or("2d");
                let now = if self.three_d() {
                    "3d"
                } else if self.engine.geometry {
                    "geometry"
                } else if self.engine.physics {
                    "physics"
                } else {
                    "2d"
                };
                if mode != now {
                    self.set_mode_named(mode);
                    if !self.smoke_test && self.autosave_due.is_none() {
                        self.autosave_due = Some(Instant::now() + AUTOSAVE_DELAY);
                    }
                }
            }
            // The wrench menu opened or closed: its 3D range fields follow
            // the box while it is open.
            Some("settingsOpen") => {
                self.settings_open = value["open"] == true;
                self.bounds_shown = None;
                self.show_bounds(true);
            }
            // The wrench menu's 3D range fields, as typed.
            Some("bounds3") => self.set_bounds_3d(&value["bounds"]),
            // The wrench menu's view buttons: Default, Top, Front, Side.
            Some("facing") => {
                if let Some(facing) = value["facing"].as_str().and_then(Facing::named) {
                    let to = self.glide.as_ref().map_or(self.view3, |g| g.to);
                    self.glide_to(to.facing(facing));
                }
            }
            // The wrench menu's Spin, and its speed (1 is the usual).
            Some("spin") => {
                let speed = value["speed"]
                    .as_f64()
                    .filter(|s| s.is_finite())
                    .unwrap_or(1.0);
                self.spin = (value["on"] == true).then_some(SPIN_SPEED * speed);
                self.spun_at = Instant::now();
                self.window.request_redraw();
            }
            // The wrench menu's "Zoom to fit" for the normal helper.
            Some("fitNormal") => self.fit_normal(),
            // Desmos's Zoom Fit (Shift+Alt+Z): every point and polygon in view.
            Some("zoomFit") => self.zoom_fit(),
            // Desmos's Zoom Square: one unit as tall as it is wide.
            Some("zoomSquare") => {
                if !self.three_d() {
                    self.viewport.y_scale = 1.0;
                    self.window.request_redraw();
                }
            }
            // A tool's view of the plane: [xmin, xmax, ymin, ymax].
            Some("bounds2") => {
                let r: Vec<f64> = value["range"]
                    .as_array()
                    .map(|a| a.iter().filter_map(serde_json::Value::as_f64).collect())
                    .unwrap_or_default();
                if let (&[x0, x1, y0, y1], false) = (&r[..], self.three_d()) {
                    self.viewport.show_range((x0, x1), (y0, y1));
                    self.window.request_redraw();
                }
            }
            // The wrench menu.
            Some("settings") => {
                let settings = files::settings_from(&value["settings"]);
                if settings != self.engine.grid {
                    // Turning an axis log (or back) keeps about the same
                    // stretch of the world in view.
                    self.unanchor();
                    self.viewport.set_log(settings.log_axes());
                    self.show_settings(settings);
                    if self.block_edit.is_some() {
                        let reply = serde_json::json!({
                            "rows": self.rows,
                            "settings": value["settings"],
                            "done": false,
                        });
                        self.doc_reply("graphEdited", reply);
                    } else {
                        self.update_title();
                        if !self.smoke_test && self.autosave_due.is_none() {
                            self.autosave_due = Some(Instant::now() + AUTOSAVE_DELAY);
                        }
                    }
                }
            }
            Some("exportDesmos") => {
                let (state, warnings) =
                    files::to_desmos(&self.rows, &self.saved_viewport(), &self.space());
                let reply = serde_json::json!({
                    "state": state.to_string(),
                    "threeD": self.three_d(),
                    "warnings": warnings,
                });
                self.run_script(&format!("window.engine.exported({reply})"));
            }
            Some(command @ ("new" | "open" | "save" | "saveAs")) => {
                let command = command.to_owned();
                self.file_command(&command);
            }
            Some("reference") => {
                self.reference_open = value["open"] == true;
                self.place_panel();
            }
            // The divider on the list's edge was dragged (or double-clicked
            // back to the default). The graph follows live; the width is
            // remembered once the drag ends.
            // Solve's complex letters were chosen: the default for graphs
            // and documents that haven't chosen their own.
            Some("complexDefault") => {
                self.docs.complex = value["value"].clone();
                self.remember_docs();
            }
            Some("recordInfo") => self.record_info(),
            Some("recordStart") => self.record_start(&value),
            Some("recordCancel") => {
                if let Some(job) = &self.export {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Some("recordStop") => self.record_stop(),
            Some("recordOpen") => {
                if let Some(path) = value["path"].as_str() {
                    open_file(std::path::Path::new(path));
                }
            }
            Some("listWidth") => {
                if let Some(width) = value["width"].as_f64().filter(|w| w.is_finite()) {
                    self.docs.panel_width = Some(list_width(&self.window, Some(width)));
                    self.place_panel();
                    let area = self.graph_area();
                    self.viewport.resize(area.width as f64, area.height as f64);
                    self.view3.resize(area.width as f64, area.height as f64);
                    self.window.request_redraw();
                }
                if value["done"] == true {
                    self.remember_docs();
                }
            }
            Some(t) if t.starts_with("qol.") => {
                self.qol_message(&value);
            }
            Some("view") => {
                let doc_view = value["view"] == "doc";
                if doc_view && self.block_edit.is_some() {
                    self.end_block_edit(true);
                } else {
                    self.set_view(doc_view);
                }
            }
            // A graph block drawn for the page.
            Some("docGraph") => {
                let reply = match headless::block_image(&self.gpu, &mut self.text, &value) {
                    Ok(png) => {
                        serde_json::json!({ "id": value["id"], "seq": value["seq"], "png": png })
                    }
                    Err(e) => {
                        serde_json::json!({ "id": value["id"], "seq": value["seq"], "error": e })
                    }
                };
                self.doc_reply("graphRendered", reply);
            }
            Some("graphEdit") => self.start_block_edit(&value),
            Some("graphDone") => self.end_block_edit(true),
            Some("docInit") => self.doc_init(),
            Some("docSave") => self.doc_save(&value),
            Some("docSaveAs") => self.doc_save_as(&value),
            Some("docOpen") => self.doc_open(value["path"].as_str().map(PathBuf::from)),
            Some("docRename") => self.doc_rename(&value),
            Some("docList") => self.doc_list(),
            Some("exportPdf") => self.export_pdf(&value),
            Some("shortcutsSave") => {
                if let Err(e) = docs::write_shortcuts(&value["list"]) {
                    self.doc_error(format!("Could not save the shortcuts: {e}"));
                }
            }
            Some("updateInit") => self.update_reply("init", crate::update::status()),
            Some("updateSettings") => {
                let mut settings = crate::update::read_settings();
                for key in [
                    "autoCheck",
                    "autoInstall",
                    "intervalMinutes",
                    "changelogSeen",
                ] {
                    if !value[key].is_null() {
                        settings[key] = value[key].clone();
                    }
                }
                if let Err(e) = crate::update::write_settings(&settings) {
                    show_error(&format!("Couldn't save the update settings.\n\n{e}"));
                }
                self.update_reply("init", crate::update::status());
            }
            Some("updateCheck") if !self.smoke_test => {
                let quiet = value["quiet"] == true;
                self.in_background(move || {
                    let mut found = crate::update::check();
                    found["quiet"] = serde_json::json!(quiet);
                    format!("window.updater && window.updater.checked({found})")
                });
            }
            Some("updateInstall") if !self.smoke_test => {
                let url = value["exe"].as_str().unwrap_or("").to_owned();
                let label = value["label"]
                    .as_str()
                    .unwrap_or("the new build")
                    .to_owned();
                let then = value["then"].clone();
                self.in_background(move || {
                    let mut done = crate::update::install(&url, &label);
                    done["then"] = then;
                    format!("window.updater && window.updater.installed({done})")
                });
            }
            Some("updateGoBack") => {
                let done = crate::update::go_back();
                self.update_reply("wentBack", done);
            }
            Some("updateRestart") => self.restart = true,
            Some("dailyInit") => self.daily_init(),
            Some("dailyFetch") => self.daily_start(false),
            Some("dailySetting") => {
                self.daily["autoFetch"] = serde_json::Value::Bool(value["autoFetch"] == true);
                self.daily_save();
                self.daily_schedule();
                self.daily_clock();
            }
            Some("dailySolve") => {
                let token = value["token"].clone();
                let latex = value["latex"].as_str().unwrap_or_default().to_owned();
                let op = value["op"].as_str().map(str::to_owned);
                let rows = crate::solve::doc_rows(&value["lines"]);
                let complex = crate::solve::complex_letters(&value["complex"]);
                self.in_background(move || {
                    graph_expr::symbolic::cplx::set_complex_letters(complex);
                    let reply = crate::solve::reply(&rows, 0, &latex, op.as_deref());
                    let reply = serde_json::json!({ "token": token, "reply": reply });
                    format!("window.daily.solved({reply})")
                });
            }
            Some("physics") => {
                // Solving can take a moment; drawing is quick but shares the path.
                let msg = value.clone();
                self.in_background(move || {
                    let reply = crate::physics::reply(&msg);
                    format!("window.physics && window.physics.reply({reply})")
                });
            }
            Some("practiceInit" | "practiceSave") => {
                if let Some(script) = crate::practice::reply(&value, &mut self.practice) {
                    self.run_script(&script);
                }
            }
            Some("practiceGraph") => self.practice_graph(&value),
            Some(t) if t.starts_with("practice") => {
                // Making a problem or marking an answer runs the engine.
                let msg = value.clone();
                self.in_background(move || {
                    crate::practice::reply(&msg, &mut serde_json::Value::Null).unwrap_or_default()
                });
            }
            Some("dailyNewDoc") => self.daily_new_doc(&value["doc"], value["folder"].as_str()),
            Some("dailyAppend") => self.daily_append(&value),
            Some("deleteGraph") => self.ask_delete_graph(),
            Some("deleteGraphConfirmed") => self.delete_graph(value["path"].as_str()),
            Some("graphList") => self.graph_list(),
            Some("openGraph") => self.open_graph(value["path"].as_str()),
            Some("docDelete") => self.doc_delete(value["path"].as_str()),
            Some("docNew") => {
                self.docs.path = None;
                self.remember_docs();
            }
            // Solving runs off the UI thread, so the window never freezes.
            // A Python script row's Run (python.rs), off the UI thread.
            Some("runScript") => {
                let id = value["id"].as_u64().unwrap_or(0);
                let code = value["code"].as_str().unwrap_or_default().to_owned();
                let tick = value["tick"].as_u64().unwrap_or(0);
                let run = value["run"].as_u64().unwrap_or(0);
                let rows = self.rows.clone();
                let degrees = self.engine.grid.degrees;
                let digits = self
                    .engine
                    .grid
                    .round_script_data
                    .then_some(crate::python::SCRIPT_DIGITS);
                // A script that sleeps shows its progress as it goes.
                let proxy = self.proxy.clone();
                self.in_background(move || {
                    let progress = move |so_far: serde_json::Value| {
                        let _ = proxy.send_event(UserEvent::Script(format!(
                            "window.engine.scriptProgress({so_far})"
                        )));
                    };
                    let reply = crate::python::run_script(
                        &rows, id, run, &code, tick, degrees, digits, &progress,
                    );
                    format!("window.engine.scriptDone({reply})")
                });
            }
            Some("pdeSeek") => {
                let t = value["t"].as_f64().unwrap_or(f64::NAN);
                self.engine.seek_sim(value["id"].as_u64().unwrap_or(0), t);
                self.window.request_redraw();
            }
            Some("stopScript") => crate::python::cancel(value["run"].as_u64().unwrap_or(0)),
            Some("scriptShown") => crate::python::progress_shown(),
            Some("solve") => {
                let id = value["id"].as_u64().unwrap_or(0);
                let latex = value["latex"].as_str().unwrap_or_default().to_owned();
                let op = value["op"].as_str().map(str::to_owned);
                let rows = self.rows.clone();
                let degrees = self.engine.grid.degrees;
                let complex = crate::solve::complex_letters(&value["complex"]);
                self.in_background(move || {
                    graph_expr::symbolic::cplx::set_complex_letters(complex);
                    let reply = crate::solve::reply_in(&rows, id, &latex, op.as_deref(), degrees);
                    format!("window.engine.solved({reply})")
                });
            }
            Some("docSolve") => {
                let token = value["token"].clone();
                let latex = value["latex"].as_str().unwrap_or_default().to_owned();
                let op = value["op"].as_str().map(str::to_owned);
                let rows = crate::solve::doc_rows(&value["lines"]);
                let complex = crate::solve::complex_letters(&value["complex"]);
                self.in_background(move || {
                    graph_expr::symbolic::cplx::set_complex_letters(complex);
                    let reply = crate::solve::reply(&rows, 0, &latex, op.as_deref());
                    let reply = serde_json::json!({ "token": token, "reply": reply });
                    format!("window.doc.solved({reply})")
                });
            }
            // F9: whether each step follows, worked out off the UI thread.
            Some("docCheck") => {
                let request = value.clone();
                self.in_background(move || {
                    let reply = crate::solve::check_reply(&request);
                    format!("window.doc.checked({reply})")
                });
            }
            // Show correct step: the step a wrong line should have been,
            // worked out by Solve off the UI thread.
            Some("checkFix") => {
                let request = value.clone();
                let target = if value["doc"].as_bool().unwrap_or(false) {
                    "window.doc.fixed"
                } else {
                    "window.engine.fixed"
                };
                self.in_background(move || {
                    let reply = crate::solve::fix_reply(&request);
                    format!("{target}({reply})")
                });
            }
            // Esc while solving: Giac stops; the answer is dropped.
            Some("docCancel") => crate::giac::cancel(),
            // The live lines, in chunks: a name defined again starts a new
            // chunk, so each definition holds for the lines below it.
            Some("docEval") => {
                let chunks = value["chunks"].as_array().map_or(&[][..], Vec::as_slice);
                let results: Vec<serde_json::Value> = chunks
                    .iter()
                    .map(|rows| self.doc_engine.update(rows))
                    .collect();
                let reply = serde_json::json!({ "seq": value["seq"], "results": results });
                self.doc_reply("evaluated", reply);
            }
            Some("rows") => {
                self.rows = value["rows"].clone();
                // A graph with a script row gets Python ready before Run.
                let scripts = self
                    .rows
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|r| r.get("script").is_some()));
                if scripts {
                    crate::python::warm_up();
                }
                if self.block_edit.is_some() {
                    // The document keeps the block's rows as they change.
                    let reply = serde_json::json!({ "rows": self.rows, "done": false });
                    self.doc_reply("graphEdited", reply);
                } else {
                    self.doc.rows_changed(&self.rows);
                    self.update_title();
                    if !self.smoke_test && self.autosave_due.is_none() {
                        self.autosave_due = Some(Instant::now() + AUTOSAVE_DELAY);
                    }
                }
                self.rows_received = true;
                self.rows_pending = true;
            }
            _ => {}
        }
    }
}
