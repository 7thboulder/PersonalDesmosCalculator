//! Graph tabs: several graphs open at once, as browser tabs. The graph
//! showing lives in `Running` as it always has; the others wait in
//! `Tabs` with everything needed to bring them back (rows, view, mode and
//! whether they were saved), and the panel keeps each one's undo history.

use super::*;
use std::cell::RefCell;

/// A graph put aside in a tab that isn't showing.
pub(super) struct Parked {
    doc: Document,
    rows: serde_json::Value,
    viewport: Viewport,
    space: Space,
    /// Whether it had unsaved changes, for a tab brought back from the last
    /// session before its rows have been through the panel.
    dirty: Option<bool>,
}

pub(super) struct Tab {
    id: u64,
    /// None for the tab showing.
    parked: Option<Parked>,
}

pub(super) struct Tabs {
    list: Vec<Tab>,
    at: usize,
    next: u64,
    /// What the panel was last sent, so typing doesn't resend the same bar.
    shown: RefCell<String>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            list: vec![Tab {
                id: 1,
                parked: None,
            }],
            at: 0,
            next: 2,
            shown: RefCell::new(String::new()),
        }
    }
}

impl Tabs {
    fn index_of(&self, id: u64) -> Option<usize> {
        self.list.iter().position(|t| t.id == id)
    }

    fn active_id(&self) -> u64 {
        self.list[self.at].id
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next;
        self.next += 1;
        id
    }
}

impl Running {
    /// A tab bar message from the panel: `{ action, id }`.
    pub(super) fn tab_message(&mut self, value: &serde_json::Value) {
        let id = value["id"].as_u64();
        match value["action"].as_str() {
            Some("new") => self.new_tab(),
            Some("switch") => {
                if let Some(id) = id {
                    self.switch_tab(id);
                }
            }
            Some("close") => self.close_tab(id.unwrap_or(self.tabs.active_id())),
            Some("next") => self.step_tab(1),
            Some("previous") => self.step_tab(-1),
            Some("number") => {
                // Ctrl+1..8 pick that tab; Ctrl+9 the last, as browsers do.
                let n = value["n"].as_u64().unwrap_or(1) as usize;
                let len = self.tabs.list.len();
                let at = if n >= 9 { len - 1 } else { n.saturating_sub(1) };
                if at < len {
                    let id = self.tabs.list[at].id;
                    self.switch_tab(id);
                }
            }
            Some("move") => {
                // Dragged to a new place in the bar.
                let (Some(id), Some(to)) = (id, value["to"].as_u64()) else {
                    return;
                };
                let Some(from) = self.tabs.index_of(id) else {
                    return;
                };
                let active = self.tabs.active_id();
                let tab = self.tabs.list.remove(from);
                let to = (to as usize).min(self.tabs.list.len());
                self.tabs.list.insert(to, tab);
                self.tabs.at = self.tabs.index_of(active).unwrap_or(0);
                self.show_tabs();
            }
            _ => {}
        }
    }

    /// The tab bar for the panel: each tab's name and whether it has
    /// unsaved changes. Sent only when it changed.
    pub(super) fn show_tabs(&self) {
        if !self.panel_ready {
            return;
        }
        let tabs: Vec<serde_json::Value> = self
            .tabs
            .list
            .iter()
            .map(|t| {
                let (name, dirty) = match &t.parked {
                    None => (self.doc.name(), self.doc.dirty()),
                    Some(p) => (p.doc.name(), p.dirty.unwrap_or_else(|| p.doc.dirty())),
                };
                serde_json::json!({ "id": t.id, "name": name, "dirty": dirty })
            })
            .collect();
        let reply =
            serde_json::json!({ "tabs": tabs, "active": self.tabs.active_id() }).to_string();
        if *self.tabs.shown.borrow() == reply {
            return;
        }
        self.run_script(&format!(
            "window.engine.tabs && window.engine.tabs({reply})"
        ));
        *self.tabs.shown.borrow_mut() = reply;
    }

    /// Puts the graph showing aside, for its tab to keep.
    fn park(&mut self) -> Parked {
        Parked {
            doc: std::mem::take(&mut self.doc),
            rows: self.rows.clone(),
            viewport: self.saved_viewport(),
            space: self.space(),
            dirty: None,
        }
    }

    /// Shows a parked graph; the panel brings back its undo history.
    fn bring(&mut self, parked: Parked) {
        self.doc = parked.doc;
        self.engine.anchor = None;
        let area = self.graph_area();
        self.viewport = parked.viewport;
        self.viewport.resize(area.width as f64, area.height as f64);
        self.rows = parked.rows;
        self.apply_space(parked.space);
        let rows = &self.rows;
        let id = self.tabs.active_id();
        self.run_script(&format!("window.engine.loadTab({rows}, {id})"));
    }

    /// The tab showing hands its undo history to the panel's keeping.
    fn park_history(&self) {
        let id = self.tabs.active_id();
        self.run_script(&format!(
            "window.engine.parkHistory && window.engine.parkHistory({id})"
        ));
    }

    fn after_tab_change(&mut self) {
        // A tab picked from the document view (the command palette) shows
        // the graph.
        self.run_script(
            "if (document.body.classList.contains('doc-view') && window.doc) window.doc.show(false)",
        );
        self.set_view(false);
        self.update_title();
        self.window.request_redraw();
    }

    /// A new tab with a blank graph, showing.
    pub(super) fn new_tab(&mut self) {
        self.end_block_edit(false);
        self.park_history();
        let parked = self.park();
        self.tabs.list[self.tabs.at].parked = Some(parked);
        let id = self.tabs.new_id();
        self.tabs.at += 1;
        self.tabs
            .list
            .insert(self.tabs.at, Tab { id, parked: None });
        self.blank_graph();
        self.after_tab_change();
    }

    pub(super) fn switch_tab(&mut self, id: u64) {
        self.end_block_edit(false);
        let Some(to) = self.tabs.index_of(id) else {
            return;
        };
        if to == self.tabs.at {
            self.after_tab_change();
            return;
        }
        let Some(incoming) = self.tabs.list[to].parked.take() else {
            return;
        };
        self.park_history();
        let leaving = self.park();
        self.tabs.list[self.tabs.at].parked = Some(leaving);
        self.tabs.at = to;
        self.bring(incoming);
        self.after_tab_change();
    }

    fn step_tab(&mut self, by: isize) {
        let len = self.tabs.list.len() as isize;
        let to = (self.tabs.at as isize + by).rem_euclid(len) as usize;
        let id = self.tabs.list[to].id;
        self.switch_tab(id);
    }

    /// Closes a tab, offering to save its changes first. The last tab
    /// closed leaves a blank graph.
    pub(super) fn close_tab(&mut self, id: u64) {
        let Some(at) = self.tabs.index_of(id) else {
            return;
        };
        let dirty = match &self.tabs.list[at].parked {
            None => self.doc.dirty(),
            Some(p) => p.dirty.unwrap_or_else(|| p.doc.dirty()),
        };
        if dirty {
            // Saving needs the graph showing.
            self.switch_tab(id);
            if self.keep_changes() {
                return;
            }
        } else {
            self.end_block_edit(false);
        }
        let Some(at) = self.tabs.index_of(id) else {
            return;
        };
        self.run_script(&format!(
            "window.engine.dropHistory && window.engine.dropHistory({id})"
        ));
        if self.tabs.list.len() == 1 {
            // A fresh graph in the last tab's place.
            self.doc = Document::default();
            self.blank_graph();
            self.after_tab_change();
            return;
        }
        if at != self.tabs.at {
            self.tabs.list.remove(at);
            if at < self.tabs.at {
                self.tabs.at -= 1;
            }
            self.show_tabs();
            return;
        }
        // The tab showing: its right-hand neighbour shows next, else the left.
        self.tabs.list.remove(at);
        let to = at.min(self.tabs.list.len() - 1);
        self.tabs.at = to;
        if let Some(incoming) = self.tabs.list[to].parked.take() {
            self.bring(incoming);
        }
        self.after_tab_change();
    }

    /// Whether the graph showing is an untouched new graph, which a graph
    /// being opened can take the place of.
    pub(super) fn graph_is_blank(&self) -> bool {
        if self.doc.path.is_some() || self.doc.dirty() || self.block_edit.is_some() {
            return false;
        }
        let rows = self.rows.as_array().map_or(&[][..], Vec::as_slice);
        rows.iter().all(|r| {
            r.as_object().is_some_and(|o| {
                o.get("latex")
                    .and_then(|l| l.as_str())
                    .unwrap_or("")
                    .trim()
                    .is_empty()
                    && !o.keys().any(|k| {
                        matches!(
                            k.as_str(),
                            "table" | "note" | "folder" | "script" | "physics" | "ticker" | "image"
                        )
                    })
            })
        })
    }

    /// Before a graph is opened: a new tab for it, unless the graph
    /// showing is blank. Nothing to save, so nothing to cancel.
    pub(super) fn make_room(&mut self) {
        if !self.graph_is_blank() {
            self.new_tab();
        }
    }

    /// The tab that has `path` open, if any.
    pub(super) fn tab_with(&self, path: &std::path::Path) -> Option<u64> {
        self.tabs.list.iter().find_map(|t| {
            let open = match &t.parked {
                None => self.doc.path.as_deref(),
                Some(p) => p.doc.path.as_deref(),
            };
            (open == Some(path)).then_some(t.id)
        })
    }

    /// A graph file deleted: tabs that had it open keep their graph, now
    /// unsaved.
    pub(super) fn forget_path_in_tabs(&mut self, path: &std::path::Path) {
        for t in &mut self.tabs.list {
            if let Some(p) = &mut t.parked {
                if p.doc.path.as_deref() == Some(path) {
                    p.doc.path = None;
                }
            }
        }
    }

    /// Every tab's autosave, in order, with which one shows; None when only
    /// one tab is open (the autosave is then as before).
    pub(super) fn tabs_autosave(&self, showing: &str) -> Option<String> {
        if self.tabs.list.len() < 2 {
            return None;
        }
        let entries: Vec<serde_json::Value> = self
            .tabs
            .list
            .iter()
            .map(|t| match &t.parked {
                None => serde_json::from_str(showing).unwrap_or(serde_json::Value::Null),
                Some(p) => {
                    let text = files::autosave_contents(&p.doc, &p.rows, &p.viewport, &p.space);
                    let mut v: serde_json::Value =
                        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
                    v["dirty"] = serde_json::json!(p.dirty.unwrap_or_else(|| p.doc.dirty()));
                    v
                }
            })
            .collect();
        // The graph showing stays at the top level, so builds without tabs
        // still bring it back.
        let mut top: serde_json::Value = serde_json::from_str(showing).ok()?;
        top["tabs"] = serde_json::Value::Array(entries);
        top["tab"] = serde_json::json!(self.tabs.at);
        Some(top.to_string())
    }

    /// The other tabs of the last session, from its autosave, around the
    /// graph showing (which `restore` has already brought back).
    pub(super) fn restore_tabs(&mut self, text: &str) {
        let Ok(saved) = serde_json::from_str::<serde_json::Value>(text) else {
            return;
        };
        let Some(entries) = saved["tabs"].as_array() else {
            return;
        };
        let showing = saved["tab"].as_u64().unwrap_or(0) as usize;
        if showing >= entries.len() {
            return;
        }
        let area = self.graph_area();
        let mut list = Vec::new();
        let mut at = 0;
        for (i, entry) in entries.iter().enumerate() {
            let id = self.tabs.new_id();
            if i == showing {
                at = list.len();
                list.push(Tab { id, parked: None });
                continue;
            }
            let Some(restored) = files::read_autosave(&entry.to_string()) else {
                continue;
            };
            let mut doc = Document::default();
            restored.resume(&mut doc);
            let mut viewport = Viewport::new(area.width as f64, area.height as f64);
            if let Some(view) = restored.view {
                view.apply(&mut viewport);
            }
            list.push(Tab {
                id,
                parked: Some(Parked {
                    doc,
                    rows: restored.rows,
                    viewport,
                    space: restored.space,
                    dirty: Some(entry["dirty"] == true),
                }),
            });
        }
        self.tabs.list = list;
        self.tabs.at = at;
        self.show_tabs();
    }
}
