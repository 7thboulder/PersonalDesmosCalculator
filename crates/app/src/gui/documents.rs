//! The document view: its library, saving, opening and PDF export.

use super::*;

impl Running {
    /// Shows the Document view (the panel fills the window) or the graph.
    pub(super) fn set_view(&mut self, doc_view: bool) {
        if doc_view == self.doc_view {
            return;
        }
        self.doc_view = doc_view;
        self.place_panel();
        if let Some(webview) = &self.webview {
            if doc_view {
                let _ = webview.focus();
            }
        }
        self.docs.doc_view = doc_view;
        self.remember_docs();
        self.window.request_redraw();
    }

    pub(super) fn library(&self) -> PathBuf {
        self.docs
            .library
            .clone()
            .unwrap_or_else(|| documents_dir().join(docs::LIBRARY_NAME))
    }

    pub(super) fn remember_docs(&self) {
        if !self.smoke_test {
            docs::write_state(&self.docs);
        }
    }

    /// Runs `work` on its own thread; the script it returns runs in the
    /// panel when it is done.
    pub(super) fn in_background(&self, work: impl FnOnce() -> String + Send + 'static) {
        let proxy = self.proxy.clone();
        // Solve's working recurses deeply on big rows (nested sums): a
        // large stack, reserved but only committed as it is used, keeps a
        // deep one from taking the whole app down.
        let spawned = std::thread::Builder::new()
            .stack_size(crate::solve::STACK)
            .spawn(move || {
                let _ = proxy.send_event(UserEvent::Script(work()));
            });
        if let Err(e) = spawned {
            eprintln!("couldn't start a background thread: {e}");
        }
    }

    pub(super) fn update_reply(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!(
            "window.updater && window.updater.{function}({value})"
        ));
    }

    pub(super) fn doc_reply(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!("window.doc.{function}({value})"));
    }

    pub(super) fn doc_error(&self, message: String) {
        self.doc_reply("error", serde_json::Value::String(message));
    }

    /// The panel's document view starts: which document to show and where
    /// the library is. The view comes back as it was left.
    pub(super) fn doc_init(&mut self) {
        let mut opened = serde_json::Value::Null;
        if let Some(path) = self.docs.path.clone() {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| docs::from_file(&t))
            {
                Ok(doc) => opened = serde_json::json!({ "path": path, "doc": doc }),
                // Moved or deleted since: start with a new document.
                Err(_) => self.docs.path = None,
            }
        }
        let view = self.docs.doc_view && !self.smoke_test && self.open_on_start.is_none();
        self.doc_reply(
            "init",
            serde_json::json!({
                "library": self.library(),
                "opened": opened,
                "view": if view { "doc" } else { "graph" },
                "shortcuts": docs::read_shortcuts(),
                "pdf": self.docs.pdf,
                "complex": self.docs.complex,
            }),
        );
        self.doc_list();
    }

    /// Writes the document. A new one gets a file in the library named
    /// after its title.
    pub(super) fn doc_save(&mut self, value: &serde_json::Value) {
        let title = value["doc"]["title"].as_str().unwrap_or_default();
        let path = match value["path"].as_str() {
            Some(p) => PathBuf::from(p),
            None => docs::free_path(&self.library(), title, None),
        };
        self.write_doc(path, &value["doc"]);
    }

    pub(super) fn write_doc(&mut self, path: PathBuf, doc: &serde_json::Value) {
        let written = docs::to_file(doc).and_then(|text| docs::write(&path, &text).map(|_| text));
        match written {
            Ok(text) => {
                self.history_keep(crate::history::Kind::Doc, Some(path.as_path()), text, false);
                let fresh = self.docs.path.as_ref() != Some(&path);
                self.docs.path = Some(path.clone());
                self.remember_docs();
                self.doc_reply("saved", serde_json::json!({ "path": path }));
                if fresh {
                    self.doc_list();
                }
            }
            Err(e) => self.doc_error(format!("Could not save {}: {e}", path.display())),
        }
    }

    pub(super) fn doc_save_as(&mut self, value: &serde_json::Value) {
        let title = value["doc"]["title"].as_str().unwrap_or_default();
        let start = docs::free_path(&self.library(), title, None);
        if let Some(path) = dialogs::save_doc(&self.window, &start) {
            let path = path.with_extension(docs::EXTENSION);
            self.write_doc(path, &value["doc"]);
        }
    }

    /// Opens a document from the library, or one picked in the open dialog.
    pub(super) fn doc_open(&mut self, path: Option<PathBuf>) {
        let Some(path) = path.or_else(|| dialogs::open_doc(&self.window, &self.library())) else {
            return;
        };
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| docs::from_file(&t))
        {
            Ok(doc) => {
                self.docs.path = Some(path.clone());
                self.remember_docs();
                self.doc_reply("load", serde_json::json!({ "path": path, "doc": doc }));
            }
            Err(e) => self.doc_error(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Moves a math document to the Recycle Bin (the Trash on a Mac),
    /// once the panel has asked to be sure. Only .gcdoc files.
    pub(super) fn doc_delete(&mut self, path: Option<&str>) {
        let Some(path) = path.map(PathBuf::from) else {
            return;
        };
        if path.extension().and_then(|e| e.to_str()) != Some(docs::EXTENSION) {
            return;
        }
        match platform::move_to_trash(&path) {
            Ok(()) => {
                if self.docs.path.as_ref() == Some(&path) {
                    self.docs.path = None;
                    self.remember_docs();
                }
                self.doc_reply("deleted", serde_json::json!({ "path": path }));
                self.doc_list();
            }
            Err(e) => {
                self.doc_error(format!("Could not delete {}: {e}", path.display()));
                self.doc_list();
            }
        }
    }

    /// Renames the document's file after its title changed.
    pub(super) fn doc_rename(&mut self, value: &serde_json::Value) {
        let Some(old) = value["path"].as_str().map(PathBuf::from) else {
            return;
        };
        let Some(dir) = old.parent() else { return };
        let new = docs::free_path(dir, value["title"].as_str().unwrap_or_default(), Some(&old));
        if new == old {
            return;
        }
        match std::fs::rename(&old, &new) {
            Ok(()) => {
                self.docs.path = Some(new.clone());
                self.remember_docs();
                self.doc_reply("saved", serde_json::json!({ "path": new }));
                self.doc_list();
            }
            Err(e) => self.doc_error(format!("Could not rename {}: {e}", old.display())),
        }
    }

    /// Asks where to save, then has WebView2 print the document (with its
    /// print styles) to a PDF. The panel has already laid it out for print.
    pub(super) fn export_pdf(&mut self, value: &serde_json::Value) {
        let options = &value["options"];
        self.docs.pdf = options.clone();
        self.remember_docs();
        let title = value["title"].as_str().unwrap_or_default();
        let start = match &self.docs.path {
            Some(doc) => doc.with_extension("pdf"),
            None => self
                .library()
                .join(format!("{}.pdf", docs::file_stem(title))),
        };
        let Some(path) = dialogs::save_pdf(&self.window, &start) else {
            self.doc_reply("pdfDone", serde_json::json!({ "cancelled": true }));
            return;
        };
        let path = path.with_extension("pdf");
        let letter = options["page"] != "a4";
        let header = options["header"] != false;
        let name = options["name"].as_str().unwrap_or_default().trim();
        let header_title = match (name.is_empty(), title.trim().is_empty()) {
            (false, false) => format!("{name} \u{b7} {}", title.trim()),
            (false, true) => name.to_owned(),
            _ => title.trim().to_owned(),
        };
        let settings = pdf::Settings {
            width: if letter { 8.5 } else { 8.27 },
            height: if letter { 11.0 } else { 11.69 },
            header,
            title: header_title,
        };
        let open = options["open"] != false;
        let proxy = self.proxy.clone();
        let done_path = path.clone();
        let started = match &self.webview {
            Some(webview) => pdf::print(webview, &path, &settings, move |result| {
                let _ = proxy.send_event(UserEvent::PdfSaved {
                    path: done_path,
                    result,
                    open,
                });
            }),
            None => Err("the panel is not running".into()),
        };
        if let Err(e) = started {
            self.pdf_saved(path, Err(e), false);
        }
    }

    pub(super) fn pdf_saved(&mut self, path: PathBuf, result: Result<(), String>, open: bool) {
        match result {
            Ok(()) => {
                self.doc_reply("pdfDone", serde_json::json!({ "path": path }));
                if open {
                    open_file(&path);
                }
            }
            Err(e) => self.doc_reply(
                "pdfDone",
                serde_json::json!({ "error": format!("Could not save the PDF: {e}") }),
            ),
        }
    }

    pub(super) fn doc_list(&self) {
        let library = self.library();
        let items = docs::list(&library);
        self.doc_reply(
            "library",
            serde_json::json!({ "folder": library, "items": items }),
        );
    }

    // ---- Daily problems archive --------------------------------------------
}
