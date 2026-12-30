//! Quality-of-life features: version history, search everything, copy
//! graph as image, and the window coming back where it was.

use super::*;
use crate::history::{self, Kind};
use crate::search;
use std::path::Path;

impl Running {
    /// Messages from ui/qol.js. Returns false for anything else.
    pub(super) fn qol_message(&mut self, value: &serde_json::Value) -> bool {
        match value["type"].as_str() {
            Some("qol.history") => self.history_list(value),
            Some("qol.restore") => self.history_restore(value),
            Some("qol.search") => self.search_all(value),
            Some("qol.copyImage") => self.copy_graph_image(),
            _ => return false,
        }
        true
    }

    fn reply_qol(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!("window.qol && window.qol.{function}({value})"));
    }

    // ---- Version history ---------------------------------------------------

    /// Keeps `text` as a version of a graph or document, on a thread of its
    /// own (the disk can be slow).
    pub(super) fn history_keep(&self, kind: Kind, path: Option<&Path>, text: String, saved: bool) {
        if self.smoke_test {
            return;
        }
        let Some(root) = history::root() else { return };
        let dir = history::folder(&root, kind, path);
        let name = path
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled graph".into());
        std::thread::spawn(move || {
            let _ = history::snapshot(&dir, &name, &text, saved, history::now_ms());
        });
    }

    /// The graph as it is now, as a version (not while a document's graph
    /// block is open, whose rows belong to the document).
    pub(super) fn history_keep_graph(&self, saved: bool) {
        if self.block_edit.is_some() || !self.rows_received {
            return;
        }
        let text = files::to_file(&self.rows, &self.saved_viewport(), &self.space());
        self.history_keep(Kind::Graph, self.doc.path.as_deref(), text, saved);
    }

    fn history_dir(&self, value: &serde_json::Value) -> Option<(Kind, Option<PathBuf>, PathBuf)> {
        let kind = Kind::named(value["kind"].as_str().unwrap_or("graph"));
        let path = match kind {
            Kind::Graph => self.doc.path.clone(),
            Kind::Doc => value["path"].as_str().map(PathBuf::from),
        };
        let dir = history::folder(&history::root()?, kind, path.as_deref());
        Some((kind, path, dir))
    }

    fn history_list(&mut self, value: &serde_json::Value) {
        let Some((kind, path, dir)) = self.history_dir(value) else {
            return;
        };
        let items = history::list(&dir, kind);
        let name = path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned());
        self.reply_qol(
            "history",
            serde_json::json!({
                "kind": value["kind"],
                "name": name,
                "items": items,
            }),
        );
    }

    /// Puts a version back. The graph or document as it was just before is
    /// kept as a version first, so a restore can itself be undone.
    fn history_restore(&mut self, value: &serde_json::Value) {
        let Some((kind, path, dir)) = self.history_dir(value) else {
            return;
        };
        let Some(text) = value["id"].as_u64().and_then(|id| history::read(&dir, id)) else {
            self.reply_qol(
                "toast",
                serde_json::json!("That version is no longer there."),
            );
            return;
        };
        let now = history::now_ms();
        match kind {
            Kind::Graph => {
                let current = files::to_file(&self.rows, &self.saved_viewport(), &self.space());
                let _ = history::snapshot(&dir, "", &current, false, now);
                match files::from_file(&text) {
                    Ok((rows, view)) => {
                        if let Some(view) = view {
                            self.engine.anchor = None;
                            view.apply(&mut self.viewport);
                        }
                        self.apply_space(files::space_of(&text));
                        self.run_script(&format!("window.engine.load({rows})"));
                        self.window.request_redraw();
                    }
                    Err(e) => self.reply_qol(
                        "toast",
                        serde_json::json!(format!("Could not restore: {e}")),
                    ),
                }
            }
            Kind::Doc => {
                let Some(path) = path else { return };
                if let Ok(current) = std::fs::read_to_string(&path) {
                    let _ = history::snapshot(&dir, "", &current, false, now);
                }
                match docs::from_file(&text) {
                    Ok(doc) => {
                        self.write_doc(path.clone(), &doc);
                        self.doc_open(Some(path));
                    }
                    Err(e) => self.reply_qol(
                        "toast",
                        serde_json::json!(format!("Could not restore: {e}")),
                    ),
                }
            }
        }
        self.reply_qol(
            "restored",
            serde_json::json!({ "kind": value["kind"], "time": value["id"] }),
        );
    }

    // ---- Search everything -------------------------------------------------

    /// Looks through every graph and document for the query, on a thread of
    /// its own; the matches go to the panel with the query's number.
    fn search_all(&mut self, value: &serde_json::Value) {
        let query = value["q"].as_str().unwrap_or("").to_owned();
        let seq = value["seq"].clone();
        let mut sources = Vec::new();
        let remembered = self
            .graph_store()
            .map(|s| graphs::read(&s))
            .unwrap_or_default();
        for item in graphs::list(&remembered, self.doc.path.as_deref()) {
            if let Some(p) = item["path"].as_str() {
                sources.push(search::Source {
                    kind: "graph",
                    path: PathBuf::from(p),
                    name: item["name"].as_str().unwrap_or("").to_owned(),
                });
            }
        }
        for item in docs::list(&self.library()) {
            if let Some(p) = item["path"].as_str() {
                sources.push(search::Source {
                    kind: "doc",
                    path: PathBuf::from(p),
                    name: item["name"].as_str().unwrap_or("").to_owned(),
                });
            }
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let hits = search::search(&sources, &query);
            let reply = serde_json::json!({ "seq": seq, "hits": hits, "files": sources.len() });
            let _ = proxy.send_event(UserEvent::Script(format!(
                "window.qol && window.qol.found({reply})"
            )));
        });
    }

    // ---- Copy graph as image -----------------------------------------------

    /// Draws the graph offscreen, as the window shows it but without the
    /// corner buttons, and puts it on the clipboard.
    fn copy_graph_image(&mut self) {
        let area = self.graph_area();
        let scale = self.window.scale_factor() as f32;
        let graph = record::Graph {
            rows: self.rows.clone(),
            grid: self.engine.grid.clone(),
            mode: self.engine.mode,
            geometry: self.engine.geometry,
            viewport: self.viewport,
            anchor: self.engine.anchor.clone(),
            view3: self.view3,
            scale,
        };
        let (w, h) = (area.width.max(16), area.height.max(16));
        let rgba = record::still(&self.gpu, &graph, w, h);
        let done =
            record::png_bytes(w, h, &rgba).and_then(|png| platform::copy_image(w, h, &rgba, &png));
        let message = match done {
            Ok(()) => format!("Copied the graph as a picture ({w}\u{d7}{h})."),
            Err(e) => format!("Could not copy the graph: {e}"),
        };
        self.reply_qol("toast", serde_json::json!(message));
    }

    // ---- Where the window was ----------------------------------------------

    /// Remembers the window's size and place for the next start.
    pub(super) fn save_window_place(&self) {
        if self.smoke_test {
            return;
        }
        let Some(path) = window_place_path() else {
            return;
        };
        let maximized = self.window.is_maximized();
        let size = self.window.inner_size();
        let pos = self.window.outer_position().ok();
        let mut v = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        v["maximized"] = serde_json::json!(maximized);
        // A maximized window keeps the size it had before, as Windows does.
        if !maximized && !self.window.is_minimized().unwrap_or(false) {
            v["width"] = serde_json::json!(size.width);
            v["height"] = serde_json::json!(size.height);
            if let Some(p) = pos {
                v["x"] = serde_json::json!(p.x);
                v["y"] = serde_json::json!(p.y);
            }
        }
        let _ = files::write_autosave(&path, &v.to_string());
    }
}

fn window_place_path() -> Option<PathBuf> {
    Some(files::data_dir()?.join("window.json"))
}

/// The window as it was last closed: its size, place and whether it was
/// maximized. Sizes too small to use are ignored.
pub(super) fn place_window(
    attributes: winit::window::WindowAttributes,
) -> winit::window::WindowAttributes {
    let Some(v) = window_place_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return attributes;
    };
    let mut attributes = attributes;
    let (w, h) = (v["width"].as_u64(), v["height"].as_u64());
    if let (Some(w), Some(h)) = (w, h) {
        if (400..20_000).contains(&w) && (300..20_000).contains(&h) {
            attributes = attributes.with_inner_size(PhysicalSize::new(w as u32, h as u32));
            if let (Some(x), Some(y)) = (v["x"].as_i64(), v["y"].as_i64()) {
                // Kept only when it is plausibly on a screen; `on_screen`
                // checks again once the window exists.
                if (-10_000..20_000).contains(&x) && (-10_000..20_000).contains(&y) {
                    attributes =
                        attributes.with_position(PhysicalPosition::new(x as i32, y as i32));
                }
            }
        }
    }
    if v["maximized"] == true {
        attributes = attributes.with_maximized(true);
    }
    attributes
}

/// Moves the window back onto a screen if the one it was last on is gone
/// (a laptop unplugged from its monitor).
pub(super) fn keep_on_screen(window: &Window) {
    let Ok(pos) = window.outer_position() else {
        return;
    };
    let size = window.outer_size();
    let visible = window.available_monitors().any(|m| {
        let (mp, ms) = (m.position(), m.size());
        let (cx, cy) = (pos.x + 60, pos.y + 20);
        cx >= mp.x && cy >= mp.y && cx < mp.x + ms.width as i32 && cy < mp.y + ms.height as i32
    });
    if !visible {
        if let Some(m) = window
            .primary_monitor()
            .or_else(|| window.available_monitors().next())
        {
            let (mp, ms) = (m.position(), m.size());
            let x = mp.x + (ms.width as i32 - size.width as i32).max(0) / 2;
            let y = mp.y + (ms.height as i32 - size.height as i32).max(0) / 2;
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
    }
}
