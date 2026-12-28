//! Fetching daily problems, and small calls into the panel.

use super::*;

impl Running {
    pub(super) fn daily_reply(&self, function: &str, value: serde_json::Value) {
        self.run_script(&format!("window.daily.{function}({value})"));
    }

    pub(super) fn daily_save(&mut self) {
        if self.smoke_test {
            return;
        }
        if let Err(e) = daily::write(&self.daily) {
            self.daily_reply(
                "status",
                serde_json::json!({ "error": format!("Could not save the archive: {e}") }),
            );
        }
    }

    /// The archive's page starts: what is saved, and whether a fetch is
    /// running. The first start in a run of the app also starts the clock
    /// that fetches each new day as soon as the site puts it up (and today's
    /// straight away, if it isn't saved yet).
    pub(super) fn daily_init(&mut self) {
        self.daily_reply(
            "init",
            serde_json::json!({ "archive": self.daily, "busy": self.daily_fetch.is_some() }),
        );
        self.daily_schedule();
        if !self.daily_opened {
            self.daily_opened = true;
            if !self.smoke_test {
                let proxy = self.proxy.clone();
                std::thread::spawn(move || loop {
                    if proxy.send_event(UserEvent::DailyClock).is_err() {
                        break;
                    }
                    std::thread::sleep(DAILY_CLOCK);
                });
            }
        }
    }

    /// Tells the page when the next day comes out, and whether it will be
    /// fetched then.
    pub(super) fn daily_schedule(&self) {
        let now = now_secs();
        let next = daily::release_time(daily::site_day(now) + 1);
        self.daily_reply(
            "schedule",
            serde_json::json!({
                "auto": self.daily["autoFetch"] == true,
                "next": next * 1000,
            }),
        );
    }

    /// Once a minute (and when the app opens): if the site's current day
    /// isn't all saved, fetch it, trying again a little later each time it
    /// doesn't all come, up to a few hours.
    pub(super) fn daily_clock(&mut self) {
        if self.smoke_test || self.daily["autoFetch"] != true || self.daily_fetch.is_some() {
            return;
        }
        let now = now_secs();
        let today = daily::site_day(now);
        if daily::has_day(&self.daily, today) {
            return;
        }
        let (day, tries, next) = &mut self.daily_auto;
        if *day != today {
            *day = today;
            *tries = 0;
            *next = daily::release_time(today) + DAILY_RELEASE_GRACE;
        }
        if now < *next {
            return;
        }
        *tries += 1;
        *next = match daily::retry_after(*tries) {
            Some(wait) => now + wait,
            // Given up on today: wait for tomorrow.
            None => i64::MAX,
        };
        self.daily_start(true);
    }

    pub(super) fn daily_start(&mut self, auto: bool) {
        if self.daily_fetch.is_some() {
            return;
        }
        let proxy = self.proxy.clone();
        let url = format!("{}{}", daily::SITE, daily::PAGES[0].path);
        // Off screen and hidden: it only loads the pages.
        let webview = WebViewBuilder::new()
            .with_bounds(Rect {
                position: wry::dpi::LogicalPosition::new(-2000.0, -2000.0).into(),
                size: wry::dpi::LogicalSize::new(1000.0, 800.0).into(),
            })
            .with_visible(false)
            .with_initialization_script(daily::CAPTURE_SCRIPT)
            .with_navigation_handler(|url| daily::allowed_url(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                let _ = proxy.send_event(UserEvent::DailyCaptured(request.body().clone()));
            })
            .with_url(&url)
            .build_as_child(&self.window);
        match webview {
            Ok(webview) => {
                self.daily_fetch = Some(DailyFetch {
                    webview,
                    page: 0,
                    seq: 0,
                    puzzle: false,
                    hints: [false; 2],
                    saved: 0,
                    failed: Vec::new(),
                    auto,
                });
                self.daily_progress();
                self.daily_timer(0, DAILY_PAGE_TIMEOUT);
            }
            Err(e) => self.daily_reply(
                "fetched",
                serde_json::json!({ "error": format!("Could not open the site: {e}") }),
            ),
        }
    }

    pub(super) fn daily_timer(&self, seq: u64, after: Duration) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(after);
            let _ = proxy.send_event(UserEvent::DailyTick { seq });
        });
    }

    pub(super) fn daily_progress(&self) {
        if let Some(fetch) = &self.daily_fetch {
            let page = daily::PAGES[fetch.page];
            self.daily_reply(
                "progress",
                serde_json::json!({
                    "at": fetch.page,
                    "total": daily::PAGES.len(),
                    "kind": page.kind,
                    "level": page.level,
                }),
            );
        }
    }

    /// Something the page loaded. Its own problem and hints go in the
    /// archive; once all three have come, the next page loads.
    pub(super) fn daily_captured(&mut self, message: &str) {
        let Some(fetch) = &mut self.daily_fetch else {
            return;
        };
        let Some(captured) = daily::parse_capture(message) else {
            return;
        };
        let page = daily::PAGES[fetch.page];
        let (kind, level) = match &captured {
            daily::Captured::Puzzle { kind, level, .. } => (kind, level),
            daily::Captured::Hint { kind, level, .. } => (kind, level),
        };
        let mine = kind == page.kind && *level == page.level;
        let mut first_puzzle = false;
        if mine {
            match &captured {
                daily::Captured::Puzzle { .. } => {
                    first_puzzle = !fetch.puzzle;
                    if first_puzzle {
                        fetch.saved += 1;
                    }
                    fetch.puzzle = true;
                }
                daily::Captured::Hint { index, .. } => fetch.hints[*index] = true,
            }
        }
        let (done, seq) = (fetch.puzzle && fetch.hints == [true; 2], fetch.seq);
        if daily::add(&mut self.daily, &captured) {
            self.daily_save();
            self.daily_reply("archive", self.daily.clone());
        }
        if done {
            self.daily_next();
        } else if first_puzzle {
            // Some levels have no hints: don't wait the whole page timeout.
            self.daily_timer(seq, DAILY_HINT_WAIT);
        }
    }

    pub(super) fn daily_tick(&mut self, seq: u64) {
        let Some(fetch) = &mut self.daily_fetch else {
            return;
        };
        if fetch.seq != seq {
            return;
        }
        if !fetch.puzzle {
            let page = daily::PAGES[fetch.page];
            fetch.failed.push(format!("{} {}", page.kind, page.level));
        }
        self.daily_next();
    }

    pub(super) fn daily_next(&mut self) {
        let Some(fetch) = &mut self.daily_fetch else {
            return;
        };
        fetch.page += 1;
        fetch.seq += 1;
        fetch.puzzle = false;
        fetch.hints = [false; 2];
        if fetch.page < daily::PAGES.len() {
            let url = format!("{}{}", daily::SITE, daily::PAGES[fetch.page].path);
            let _ = fetch.webview.load_url(&url);
            let seq = fetch.seq;
            self.daily_progress();
            self.daily_timer(seq, DAILY_PAGE_TIMEOUT);
            return;
        }
        let fetch = self.daily_fetch.take().expect("fetching");
        drop(fetch.webview);
        if fetch.saved > 0 {
            self.daily["lastFetch"] = serde_json::Value::String(now_stamp());
            self.daily_save();
        }
        let today = daily::site_day(now_secs());
        self.daily_reply(
            "fetched",
            serde_json::json!({
                "saved": fetch.saved,
                "failed": fetch.failed,
                "archive": self.daily,
                "auto": fetch.auto,
                "complete": daily::has_day(&self.daily, today),
            }),
        );
        self.daily_schedule();
    }

    /// A whole day as a new document, in the library's Daily Integrals
    /// folder, opened in the Document view.
    pub(super) fn daily_new_doc(&mut self, doc: &serde_json::Value, folder: Option<&str>) {
        let title = doc["title"].as_str().unwrap_or_default();
        // Practice problems go in their own folder.
        let folder = match folder {
            Some("Practice") => "Practice",
            _ => "Daily Integrals",
        };
        let dir = self.library().join(folder);
        let path = docs::free_path(&dir, title, None);
        let written = docs::to_file(doc).and_then(|text| docs::write(&path, &text));
        match written {
            Ok(()) => {
                self.doc_open(Some(path));
                self.doc_list();
                self.daily_reply("opened", serde_json::json!({}));
            }
            Err(e) => self.daily_reply(
                "status",
                serde_json::json!({ "error": format!("Could not make the document: {e}") }),
            ),
        }
    }

    /// Problems added at the bottom of a document that isn't open (the
    /// panel adds them itself to the open one), which then opens.
    pub(super) fn daily_append(&mut self, value: &serde_json::Value) {
        let Some(path) = value["path"].as_str().map(PathBuf::from) else {
            return;
        };
        let added = value["lines"].as_array().cloned().unwrap_or_default();
        let result = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| docs::from_file(&t))
            .and_then(|mut doc| {
                if let Some(lines) = doc["lines"].as_array_mut() {
                    // A document's last line is often an empty one to type in.
                    while lines.len() > 1
                        && lines.last().is_some_and(|l| {
                            l["type"] == "math" && l["latex"].as_str().unwrap_or("").is_empty()
                        })
                    {
                        lines.pop();
                    }
                    lines.extend(added);
                }
                docs::to_file(&doc).and_then(|text| docs::write(&path, &text))
            });
        match result {
            Ok(()) => {
                self.doc_open(Some(path));
                self.doc_list();
                self.daily_reply("opened", serde_json::json!({}));
            }
            Err(e) => self.daily_reply(
                "status",
                serde_json::json!({ "error": format!("Could not add to {}: {e}", path.display()) }),
            ),
        }
    }

    /// Gives the panel the keyboard and opens its command palette, for
    /// Ctrl+Shift+P or Ctrl+K pressed while the graph has the keyboard.
    pub(super) fn open_palette(&self) {
        if let Some(webview) = &self.webview {
            let _ = webview.focus();
        }
        self.run_script("window.palette && window.palette.open('')");
    }

    pub(super) fn run_script(&self, js: &str) {
        if let Some(webview) = &self.webview {
            let _ = webview.evaluate_script(js);
        }
    }
}
