//! Version history: earlier copies of each graph and document, kept in the
//! app's data folder so a bad edit can be undone even after a restart.
//!
//! Each graph or document has a folder of its own under `history/`, named
//! after its file (or `unsaved-graph` for a graph that has no file yet).
//! A version is one JSON file, `<milliseconds>.json`, holding the file's
//! text as it would be saved. While editing goes on, the newest version is
//! rewritten until [`GAP_MS`] has passed, so a burst of typing makes one
//! version, not hundreds; saving always starts a new one.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Edits closer together than this share a version.
pub const GAP_MS: u64 = 45_000;
/// Versions kept for each graph or document (the oldest go first).
pub const KEEP: usize = 100;

/// "graph" or "doc".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Graph,
    Doc,
}

impl Kind {
    pub fn named(name: &str) -> Kind {
        if name == "doc" {
            Kind::Doc
        } else {
            Kind::Graph
        }
    }
    fn word(self) -> &'static str {
        match self {
            Kind::Graph => "graph",
            Kind::Doc => "doc",
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The history folder in the app's data folder.
pub fn root() -> Option<PathBuf> {
    Some(crate::files::data_dir()?.join("history"))
}

/// The folder of versions for one file (`None` = an unsaved graph).
pub fn folder(root: &Path, kind: Kind, path: Option<&Path>) -> PathBuf {
    let Some(path) = path else {
        return root.join(format!("unsaved-{}", kind.word()));
    };
    let mut s = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        s = s.to_lowercase();
    }
    let stem: String = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    root.join(format!("{}-{stem}-{:016x}", kind.word(), fnv(&s)))
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The versions in `dir`, newest first, as (time, file).
fn versions(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut out: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                return None;
            }
            let t = p.file_stem()?.to_str()?.parse::<u64>().ok()?;
            Some((t, p))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

/// Keeps `content` as a version of the file. `saved` marks a version made
/// by saving, which always starts a new version. Returns whether anything
/// was written (nothing is when the newest version holds the same text).
pub fn snapshot(
    dir: &Path,
    name: &str,
    content: &str,
    saved: bool,
    now: u64,
) -> Result<bool, String> {
    let list = versions(dir);
    let mut target = dir.join(format!("{now}.json"));
    if let Some((t, newest)) = list.first() {
        let old: Value = std::fs::read_to_string(newest)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        if old["content"].as_str() == Some(content) {
            if saved && old["saved"] != true {
                // The same text, now saved: mark the version.
                let mut v = old.clone();
                v["saved"] = json!(true);
                std::fs::write(newest, v.to_string()).map_err(|e| e.to_string())?;
            }
            return Ok(false);
        }
        // Typing goes on: the newest version follows it, unless it was a
        // save, which stays as it was.
        if !saved && old["saved"] != true && now.saturating_sub(*t) < GAP_MS {
            target = newest.clone();
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let v = json!({ "name": name, "content": content, "saved": saved });
    let tmp = target.with_extension("tmp");
    std::fs::write(&tmp, v.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    // A rewritten version keeps its first time: rename it to now so the
    // list shows when it last changed.
    if target != dir.join(format!("{now}.json")) {
        let _ = std::fs::rename(&target, dir.join(format!("{now}.json")));
    }
    for (_, old) in versions(dir).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old);
    }
    Ok(true)
}

/// The versions of a file for the panel, newest first: `{id, time, saved,
/// summary}`.
pub fn list(dir: &Path, kind: Kind) -> Vec<Value> {
    versions(dir)
        .into_iter()
        .filter_map(|(t, p)| {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).ok()?).ok()?;
            let content = v["content"].as_str()?;
            Some(json!({
                "id": t,
                "time": t,
                "saved": v["saved"] == true,
                "name": v["name"],
                "summary": summary(kind, content),
            }))
        })
        .collect()
}

/// The text of version `id`.
pub fn read(dir: &Path, id: u64) -> Option<String> {
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?)
            .ok()?;
    v["content"].as_str().map(str::to_owned)
}

/// What a version holds, for the list: how many rows or lines, and the
/// first few, as LaTeX where they are maths.
pub fn summary(kind: Kind, content: &str) -> Value {
    let v: Value = serde_json::from_str(content).unwrap_or(Value::Null);
    let items = match kind {
        Kind::Graph => v["rows"].as_array().cloned().unwrap_or_default(),
        Kind::Doc => v["lines"].as_array().cloned().unwrap_or_default(),
    };
    let mut first = Vec::new();
    for item in &items {
        if first.len() >= 3 {
            break;
        }
        if let Some(l) = item["latex"].as_str().filter(|l| !l.trim().is_empty()) {
            first.push(json!({ "latex": l }));
        } else if let Some(t) = item["text"].as_str().filter(|t| !t.trim().is_empty()) {
            first.push(json!({ "text": t.chars().take(80).collect::<String>() }));
        }
    }
    json!({
        "count": items.len(),
        "title": v["title"],
        "first": first,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("graphcalc-history-{name}-{}", now_ms()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn typing_shares_a_version_and_saves_start_new_ones() {
        let dir = temp("burst");
        assert!(snapshot(&dir, "g", r#"{"rows":[{"latex":"y=x"}]}"#, false, 1_000).unwrap());
        assert!(snapshot(&dir, "g", r#"{"rows":[{"latex":"y=x^2"}]}"#, false, 2_000).unwrap());
        assert_eq!(list(&dir, Kind::Graph).len(), 1);
        // Same text: nothing new.
        assert!(!snapshot(&dir, "g", r#"{"rows":[{"latex":"y=x^2"}]}"#, false, 3_000).unwrap());
        // Long enough later: a new version.
        assert!(snapshot(&dir, "g", r#"{"rows":[{"latex":"y=x^3"}]}"#, false, 100_000).unwrap());
        let l = list(&dir, Kind::Graph);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0]["summary"]["first"][0]["latex"], "y=x^3");
        assert_eq!(l[1]["summary"]["first"][0]["latex"], "y=x^2");
        // A save always keeps its own version, and the next edit doesn't
        // overwrite it.
        assert!(snapshot(&dir, "g", r#"{"rows":[{"latex":"y=x^4"}]}"#, true, 101_000).unwrap());
        assert!(snapshot(&dir, "g", r#"{"rows":[{"latex":"y=x^5"}]}"#, false, 102_000).unwrap());
        let l = list(&dir, Kind::Graph);
        assert_eq!(l.len(), 4);
        assert_eq!(l[1]["saved"], true);
        let id = l[1]["id"].as_u64().unwrap();
        assert_eq!(read(&dir, id).unwrap(), r#"{"rows":[{"latex":"y=x^4"}]}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_newest_versions_are_kept() {
        let dir = temp("keep");
        for i in 0..(KEEP as u64 + 5) {
            snapshot(
                &dir,
                "d",
                &format!(r#"{{"lines":[],"n":{i}}}"#),
                true,
                1_000 + i,
            )
            .unwrap();
        }
        assert_eq!(list(&dir, Kind::Doc).len(), KEEP);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_file_has_its_own_folder() {
        let root = Path::new("/h");
        let a = folder(root, Kind::Graph, Some(Path::new("/x/a.gcalc")));
        let b = folder(root, Kind::Graph, Some(Path::new("/y/a.gcalc")));
        assert_ne!(a, b);
        assert_eq!(folder(root, Kind::Graph, None), root.join("unsaved-graph"));
        assert_ne!(a, folder(root, Kind::Doc, Some(Path::new("/x/a.gcalc"))));
    }
}
