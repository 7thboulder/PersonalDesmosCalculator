//! The "My graphs" list (☰), as Desmos keeps one: every graph file opened
//! or saved here, and the other graph files in the same folders, newest
//! first. Graphs live wherever they were saved, so the list remembers the
//! files rather than owning a folder; the paths are kept in graphs.json
//! beside the autosave.

use crate::files::{data_dir, EXTENSION};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The most remembered files, and folders looked through for others.
const MAX_REMEMBERED: usize = 500;
const MAX_FOLDERS: usize = 40;

pub fn store_path() -> Option<PathBuf> {
    Some(data_dir()?.join("graphs.json"))
}

/// The remembered graph files, most recently used first.
pub fn read(store: &Path) -> Vec<PathBuf> {
    std::fs::read_to_string(store)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["graphs"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|p| p.as_str().map(PathBuf::from))
        .collect()
}

fn write(store: &Path, paths: &[PathBuf]) {
    if let Some(dir) = store.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let value = json!({ "graphs": paths });
    let tmp = store.with_extension("tmp");
    // Losing this only shortens the list.
    if std::fs::write(&tmp, value.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, store);
    }
}

/// Windows paths compare without case.
fn key(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// A graph was opened or saved: it goes to the top of the list.
pub fn remember(store: &Path, path: &Path) {
    let mut paths = read(store);
    let k = key(path);
    paths.retain(|p| key(p) != k);
    paths.insert(0, path.to_path_buf());
    paths.truncate(MAX_REMEMBERED);
    write(store, &paths);
}

/// A graph was deleted: it leaves the list.
pub fn forget(store: &Path, path: &Path) {
    let mut paths = read(store);
    let k = key(path);
    let before = paths.len();
    paths.retain(|p| key(p) != k);
    if paths.len() != before {
        write(store, &paths);
    }
}

pub fn is_graph(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Every graph to list: the remembered ones that still exist, the open
/// one, and the other graph files in their folders, newest first.
pub fn list(remembered: &[PathBuf], current: Option<&Path>) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut found: Vec<(u64, Value)> = Vec::new();
    let mut add = |path: &Path, found: &mut Vec<(u64, Value)>| {
        if !is_graph(path) || !seen.insert(key(path)) {
            return;
        }
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        if !meta.is_file() {
            return;
        }
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = path
            .parent()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        found.push((
            modified,
            json!({ "path": path, "name": name, "folder": folder, "modified": modified }),
        ));
    };
    let files: Vec<&Path> = current
        .into_iter()
        .chain(remembered.iter().map(PathBuf::as_path))
        .collect();
    for path in &files {
        add(path, &mut found);
    }
    let mut folders = HashSet::new();
    for path in &files {
        let Some(dir) = path.parent() else { continue };
        if folders.len() >= MAX_FOLDERS || !folders.insert(key(dir)) {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                add(&entry.path(), &mut found);
            }
        }
    }
    found.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    found.into_iter().map(|(_, v)| v).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("graphcalc-graphs-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn remembers_newest_first_without_repeats() {
        let dir = temp_dir("remember");
        let store = dir.join("graphs.json");
        let (a, b) = (dir.join("a.gcalc"), dir.join("b.gcalc"));
        remember(&store, &a);
        remember(&store, &b);
        remember(&store, &a);
        assert_eq!(read(&store), vec![a.clone(), b.clone()]);
        forget(&store, &a);
        assert_eq!(read(&store), vec![b]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_remembered_graphs_and_their_neighbours() {
        let dir = temp_dir("list");
        let other = dir.join("class");
        std::fs::create_dir_all(&other).unwrap();
        for (path, text) in [
            (dir.join("parabola.gcalc"), "{}"),
            (dir.join("circle.gcalc"), "{}"),
            (dir.join("notes.txt"), "not a graph"),
            (other.join("far.gcalc"), "{}"),
        ] {
            std::fs::write(path, text).unwrap();
        }
        let gone = dir.join("deleted.gcalc");
        let items = list(&[dir.join("parabola.gcalc"), gone], None);
        let mut names: Vec<&str> = items.iter().map(|i| i["name"].as_str().unwrap()).collect();
        names.sort();
        // Its folder's other graph is listed; text files, missing files and
        // graphs in folders never used are not.
        assert_eq!(names, ["circle", "parabola"]);
        assert_eq!(
            items[0]["folder"],
            dir.file_name().unwrap().to_str().unwrap()
        );
        let items = list(&[], Some(&other.join("far.gcalc")));
        assert_eq!(items.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
