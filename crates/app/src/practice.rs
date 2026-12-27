//! Practice mode: new problems like the daily ones, marked against the
//! answers their templates know, with a record of every attempt kept in
//! `practice.json` beside the other settings.
//!
//! The panel keeps the record's logic (what was missed, what to retry);
//! this side makes problems, marks answers and keeps the file.

use std::path::PathBuf;

use graph_expr::practice::{self, Kind, Level, Line, Problem};
use serde_json::{json, Value};

/// A record holds at most this many attempts; the oldest go first.
const MAX_ATTEMPTS: usize = 5000;

pub fn empty() -> Value {
    json!({ "version": 1, "focus": false, "attempts": [] })
}

pub fn path() -> Option<PathBuf> {
    crate::files::autosave_path().map(|p| p.with_file_name("practice.json"))
}

#[cfg_attr(not(gui), allow(dead_code))]
pub fn read() -> Value {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| tidy(&v))
        .unwrap_or_else(empty)
}

pub fn write(record: &Value) -> Result<(), String> {
    let path = path().ok_or("no settings folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string(&tidy(record)).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// A record with anything malformed left out.
pub fn tidy(v: &Value) -> Value {
    let mut out = empty();
    out["focus"] = Value::Bool(v["focus"] == true);
    for key in ["kind", "level"] {
        if let Some(s) = v[key].as_str() {
            out[key] = Value::String(s.to_owned());
        }
    }
    let mut attempts: Vec<Value> = v["attempts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["template"].is_string() && a["seed"].is_u64() && a["at"].is_number())
        .cloned()
        .collect();
    if attempts.len() > MAX_ATTEMPTS {
        attempts.drain(..attempts.len() - MAX_ATTEMPTS);
    }
    out["attempts"] = Value::Array(attempts);
    out
}

/// A problem as the panel shows it. The checks stay here.
pub fn problem_json(p: &Problem) -> Value {
    let lines: Vec<Value> = p
        .lines
        .iter()
        .map(|l| match l {
            Line::Text(t) => json!({ "type": "text", "text": t }),
            Line::Math(m) => json!({ "type": "math", "latex": m }),
        })
        .collect();
    let steps: Vec<Value> = p
        .steps
        .iter()
        .map(|s| json!({ "note": s.note, "latex": s.latex }))
        .collect();
    json!({
        "template": p.template,
        "seed": p.seed,
        "kind": p.kind.name(),
        "level": p.level.name(),
        "topic": p.topic,
        "title": p.title,
        "lines": lines,
        "answer": p.answer,
        "value": p.value,
        "hints": p.hints,
        "steps": steps,
        "scene": p.scene.as_ref().map(crate::physics::scene_json),
    })
}

/// Every template, for the record's topic list: id, kind, level, topic.
pub fn catalog() -> Value {
    Value::Array(
        practice::templates()
            .map(|t| {
                json!({
                    "template": t.id,
                    "kind": t.kind.name(),
                    "level": t.level.name(),
                    "topic": t.topic,
                })
            })
            .collect(),
    )
}

fn seed_of(v: &Value) -> u64 {
    v["seed"].as_u64().unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    }) & ((1 << 53) - 1)
}

/// A new problem for `{ kind, level, seed?, weights?: {template: w}, avoid?: [template] }`.
pub fn new_problem(ask: &Value) -> Value {
    let kind = ask["kind"].as_str().and_then(Kind::from_name);
    let level = ask["level"].as_str().and_then(Level::from_name);
    let weights = ask["weights"].clone();
    let avoid: Vec<String> = ask["avoid"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().map(str::to_owned))
        .collect();
    let avoid: Vec<&str> = avoid.iter().map(String::as_str).collect();
    let weight = |t: &practice::Template| weights[t.id].as_f64().unwrap_or(1.0);
    match practice::generate(kind, level, seed_of(ask), &weight, &avoid) {
        Some(p) => problem_json(&p),
        None => json!({ "error": "There are no practice problems of that kind and level." }),
    }
}

/// One problem for each daily slot (an integral at each level, then a
/// derivative and a differential equation from easy up).
pub fn new_set(ask: &Value) -> Value {
    let mut seed = seed_of(ask);
    let weights = ask["weights"].clone();
    let weight = |t: &practice::Template| weights[t.id].as_f64().unwrap_or(1.0);
    let problems: Vec<Value> = practice::DAILY_SET
        .iter()
        .filter_map(|&(k, l)| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            practice::generate(Some(k), Some(l), seed >> 11, &weight, &[]).map(|p| problem_json(&p))
        })
        .collect();
    Value::Array(problems)
}

/// The same problem again, from `{ template, seed }`.
pub fn remake(ask: &Value) -> Value {
    let (Some(id), Some(seed)) = (ask["template"].as_str(), ask["seed"].as_u64()) else {
        return json!({ "error": "That problem can't be made again." });
    };
    match practice::remake(id, seed) {
        Some(p) => problem_json(&p),
        None => json!({ "error": "That problem's template is gone in this build." }),
    }
}

/// Marks `{ latex, template, seed }`. The right value comes from the
/// template, not from the panel.
pub fn mark(ask: &Value) -> Value {
    let given = ask["latex"].as_str().unwrap_or_default();
    let want = match (ask["template"].as_str(), ask["seed"].as_u64()) {
        (Some(id), Some(seed)) => practice::remake(id, seed).map(|p| p.value),
        _ => None,
    };
    let Some(want) = want else {
        return json!({ "problem": "That problem can't be marked in this build." });
    };
    let m = practice::mark(given, want);
    json!({ "right": m.right, "value": m.value, "problem": m.problem })
}

/// The panel's practice messages, answered as a script to run (None for
/// messages that only save). `record` is the record the app keeps.
pub fn reply(msg: &Value, record: &mut Value) -> Option<String> {
    let token = msg["token"].clone();
    let call = |f: &str, v: Value| Some(format!("window.practice && window.practice.{f}({v})"));
    match msg["type"].as_str()? {
        "practiceInit" => call("init", json!({ "record": record, "catalog": catalog() })),
        "practiceNew" => call(
            "problem",
            json!({ "token": token, "problem": new_problem(msg) }),
        ),
        "practiceSet" => call("set", json!({ "token": token, "problems": new_set(msg) })),
        "practiceRemake" => call("problem", json!({ "token": token, "problem": remake(msg) })),
        "practiceMark" => call("marked", json!({ "token": token, "result": mark(msg) })),
        "practiceSave" => {
            *record = tidy(&msg["record"]);
            if let Err(e) = write(record) {
                return call(
                    "status",
                    json!({ "error": format!("Couldn't save the practice record: {e}") }),
                );
            }
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_marks_and_remakes() {
        let mut record = empty();
        let p = new_problem(&json!({ "kind": "integral", "level": "EASY", "seed": 3 }));
        assert_eq!(p["kind"], "integral");
        assert_eq!(p["level"], "EASY");
        assert!(
            p["seed"].as_u64().unwrap() < 1 << 53,
            "JavaScript can't hold the seed"
        );
        let again = remake(&json!({ "template": p["template"], "seed": p["seed"] }));
        assert_eq!(p, again);
        let right =
            mark(&json!({ "latex": p["answer"], "template": p["template"], "seed": p["seed"] }));
        assert_eq!(right["right"], true, "{right}");
        let wrong =
            mark(&json!({ "latex": "12345", "template": p["template"], "seed": p["seed"] }));
        assert_eq!(wrong["right"], false);
        let script = reply(&json!({ "type": "practiceInit" }), &mut record).unwrap();
        assert!(script.starts_with("window.practice && window.practice.init("));
    }

    #[test]
    fn a_set_has_one_problem_per_daily_slot() {
        let set = new_set(&json!({ "seed": 9 }));
        let set = set.as_array().unwrap();
        assert_eq!(set.len(), 10);
        assert_eq!(set[0]["level"], "BEGINNER");
        assert_eq!(set[9]["kind"], "differential");
    }

    #[test]
    fn weights_steer_the_choice() {
        let mut w = serde_json::Map::new();
        for t in practice::templates() {
            w.insert(
                t.id.to_string(),
                Value::from(if t.id == "int-gauss" { 1.0 } else { 0.0 }),
            );
        }
        for seed in 0..20 {
            let p = new_problem(
                &json!({ "kind": "integral", "seed": seed, "weights": Value::Object(w.clone()) }),
            );
            assert_eq!(p["template"], "int-gauss");
        }
    }

    #[test]
    fn tidy_drops_bad_attempts() {
        let r = tidy(&json!({ "focus": true, "attempts": [
            { "template": "int-poly", "seed": 1, "at": 5 },
            { "seed": 2 },
        ] }));
        assert_eq!(r["attempts"].as_array().unwrap().len(), 1);
        assert_eq!(r["focus"], true);
    }
}
