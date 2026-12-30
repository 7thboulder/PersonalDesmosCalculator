//! Search everything: one query over every graph and document the app
//! knows of, matching words in notes and text and equations in rows and
//! maths lines.
//!
//! Equations match loosely: spacing, `\left`/`\right`, braces and `\cdot`
//! are ignored, so typing `x^2+1` finds `x^{2}+1` and `\sin(x)` finds
//! `\sin\left(x\right)`.

use serde_json::{json, Value};
use std::path::PathBuf;

/// The most matches returned.
pub const MAX_HITS: usize = 60;
/// Files larger than this are skipped (huge generated data rows).
const MAX_FILE: u64 = 4 << 20;

/// A file to look in.
pub struct Source {
    pub kind: &'static str,
    pub path: PathBuf,
    pub name: String,
}

/// Text or LaTeX in comparable form.
pub fn normalize(s: &str) -> String {
    let mut s = s.to_lowercase();
    for (from, to) in [
        ("\\left", ""),
        ("\\right", ""),
        ("\\cdot", "*"),
        ("\\times", "*"),
        ("\\operatorname", ""),
        ("\\mathrm", ""),
        ("\\ ", ""),
        ("\\,", ""),
        ("\\!", ""),
    ] {
        s = s.replace(from, to);
    }
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '{' && *c != '}')
        .collect()
}

/// Every string a file holds that is worth searching, with where it is:
/// (index of the row or line, "latex" or "text", the string).
fn strings(file: &Value) -> Vec<(usize, &'static str, String)> {
    let mut out = Vec::new();
    let items = file["rows"]
        .as_array()
        .or_else(|| file["lines"].as_array());
    if let Some(t) = file["title"].as_str() {
        out.push((usize::MAX, "text", t.to_owned()));
    }
    for (i, item) in items.into_iter().flatten().enumerate() {
        collect(item, i, &mut out, 0);
    }
    out
}

fn collect(v: &Value, i: usize, out: &mut Vec<(usize, &'static str, String)>, depth: usize) {
    if depth > 6 {
        return;
    }
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                match (k.as_str(), x) {
                    ("latex", Value::String(s)) if !s.is_empty() => {
                        out.push((i, "latex", s.clone()))
                    }
                    ("text" | "title" | "code", Value::String(s)) if !s.is_empty() => {
                        out.push((i, "text", s.clone()))
                    }
                    (_, Value::Object(_) | Value::Array(_)) => collect(x, i, out, depth + 1),
                    _ => {}
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                collect(x, i, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// The matches of `query` in one file's text.
pub fn search_text(source: &Source, text: &str, query: &str, hits: &mut Vec<Value>) {
    let q = normalize(query);
    if q.is_empty() {
        return;
    }
    let Ok(file) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect();
    let name_hit = words.iter().all(|w| source.name.to_lowercase().contains(w));
    let mut found = false;
    for (at, what, s) in strings(&file) {
        if hits.len() >= MAX_HITS {
            return;
        }
        let ok = normalize(&s).contains(&q)
            || (what == "text" && {
                let low = s.to_lowercase();
                words.iter().all(|w| low.contains(w))
            });
        if ok {
            found = true;
            hits.push(json!({
                "kind": source.kind,
                "path": source.path,
                "name": source.name,
                "at": if at == usize::MAX { Value::Null } else { json!(at) },
                "what": what,
                "match": s.chars().take(240).collect::<String>(),
            }));
        }
    }
    if name_hit && !found && hits.len() < MAX_HITS {
        hits.push(json!({
            "kind": source.kind,
            "path": source.path,
            "name": source.name,
            "at": Value::Null,
            "what": "name",
            "match": source.name,
        }));
    }
}

/// Looks through every source (read from disk) for `query`.
pub fn search(sources: &[Source], query: &str) -> Vec<Value> {
    let mut hits = Vec::new();
    for s in sources {
        if hits.len() >= MAX_HITS {
            break;
        }
        let small = std::fs::metadata(&s.path)
            .map(|m| m.len() <= MAX_FILE)
            .unwrap_or(false);
        if !small {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&s.path) {
            search_text(s, &text, query, &mut hits);
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(kind: &'static str) -> Source {
        Source {
            kind,
            path: PathBuf::from("/a/Waves.gcalc"),
            name: "Waves".into(),
        }
    }

    #[test]
    fn equations_match_however_they_were_typed() {
        let text = r#"{"rows":[{"latex":"y=x^{2}+1"},{"latex":"f\\left(x\\right)=\\sin\\left(x\\right)"},{"kind":"note","text":"Damped spring example"}]}"#;
        let mut hits = Vec::new();
        search_text(&src("graph"), text, "x^2 + 1", &mut hits);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["at"], 0);
        hits.clear();
        search_text(&src("graph"), text, "\\sin(x)", &mut hits);
        assert_eq!(hits[0]["at"], 1);
        hits.clear();
        search_text(&src("graph"), text, "spring damped", &mut hits);
        assert_eq!(hits[0]["what"], "text");
        assert_eq!(hits[0]["at"], 2);
        hits.clear();
        search_text(&src("graph"), text, "waves", &mut hits);
        assert_eq!(hits[0]["what"], "name");
        hits.clear();
        search_text(&src("graph"), text, "cosh", &mut hits);
        assert!(hits.is_empty());
    }

    #[test]
    fn documents_search_lines_and_titles() {
        let text = r#"{"format":"x","title":"Heat equation notes","lines":[{"type":"text","text":"Separation of variables"},{"type":"math","latex":"u_{t}=ku_{xx}"}]}"#;
        let mut hits = Vec::new();
        search_text(&src("doc"), text, "u_t=ku_xx", &mut hits);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["at"], 1);
        hits.clear();
        search_text(&src("doc"), text, "heat", &mut hits);
        assert_eq!(hits[0]["at"], Value::Null);
    }
}
