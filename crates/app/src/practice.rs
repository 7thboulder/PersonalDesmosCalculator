//! Practice mode: new problems like the daily ones, marked against the
//! answers their templates know, with a record of every attempt kept in
//! `practice.json` beside the other settings.
//!
//! The panel keeps the record's logic (what was missed, what to retry);
//! this side makes problems, marks answers and keeps the file.

use std::path::PathBuf;

use graph_expr::practice::{self, Kind, Level, Line, PartKind, Problem};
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
    // Spaced review ({template: {box, due}}), saved custom sets and the
    // timed mode's settings are the panel's own; they're kept as they are.
    if v["review"].is_object() {
        out["review"] = v["review"].clone();
    }
    if v["sets"].is_array() {
        out["sets"] = v["sets"].clone();
    }
    if v["settings"].is_object() {
        out["settings"] = v["settings"].clone();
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
    let step = |s: &practice::Step| json!({ "note": s.note, "latex": s.latex, "why": s.why, "heading": s.heading });
    let steps: Vec<Value> = p.steps.iter().map(step).collect();
    let verify: Vec<Value> = p.verify.iter().map(step).collect();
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
        "idea": p.idea,
        "verify": verify,
        "scene": p.scene.as_ref().map(crate::physics::scene_json),
        "parts": parts_json(p),
        "graph": p.graph.as_ref().map(|g| json!({
            "rows": g.rows,
            "threeD": g.three_d,
            "range": g.range,
        })),
        "motion": p.motion.as_ref().map(|m| json!({
            "picture": m.picture,
            "params": m.params,
            "names": m.names,
            "t": m.t,
            "series": m.series,
        })),
    })
}

/// The answer boxes: one per part, each with what it asks for. A problem
/// with one plain number has one unlabeled part.
fn parts_json(p: &Problem) -> Value {
    Value::Array(
        p.parts
            .iter()
            .map(|part| {
                let mut v = json!({
                    "label": part.label,
                    "ask": part.ask,
                    "prefix": part.prefix,
                    "answer": part.answer,
                    "working": part.working.is_some(),
                });
                match &part.kind {
                    PartKind::Number(x) => {
                        v["kind"] = json!("number");
                        v["value"] = json!(x);
                    }
                    PartKind::Function(e) => {
                        v["kind"] = json!("function");
                        v["vars"] = json!(e.vars);
                        v["plusC"] = json!(e.plus_c);
                    }
                    PartKind::Equations(e) => {
                        v["kind"] = json!("equations");
                        v["count"] = json!(e.eqs.len());
                        v["unknowns"] = json!(e.unknowns);
                        v["eqs"] = json!(e.eqs);
                    }
                }
                v
            })
            .collect(),
    )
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

/// Marks `{ latex, template, seed, part? }`: `latex` is one answer, or
/// a list of them for a part that asks for several equations. The right
/// answer comes from the template, not from the panel.
pub fn mark(ask: &Value) -> Value {
    let given: Vec<String> = match &ask["latex"] {
        Value::Array(list) => list
            .iter()
            .filter_map(|l| l.as_str())
            .map(str::to_owned)
            .collect(),
        v => vec![v.as_str().unwrap_or_default().to_owned()],
    };
    let problem = match (ask["template"].as_str(), ask["seed"].as_u64()) {
        (Some(id), Some(seed)) => practice::remake(id, seed),
        _ => None,
    };
    let Some(problem) = problem else {
        return json!({ "problem": "That problem can't be marked in this build." });
    };
    let at = ask["part"].as_u64().unwrap_or(0) as usize;
    let Some(part) = problem.parts.get(at) else {
        // Before parts, every problem had one number.
        let m = practice::mark(
            given.first().map(String::as_str).unwrap_or_default(),
            problem.value,
        );
        return json!({ "right": m.right, "value": m.value, "problem": m.problem });
    };
    let m = practice::mark_part(part, &given);
    json!({ "right": m.right, "value": m.value, "problem": m.problem, "note": m.note, "part": at })
}

/// Checks the lines of working `{ template, seed, part, lines: [latex] }`,
/// each on its own: right, wrong, or nothing to say.
pub fn steps(ask: &Value) -> Value {
    let lines: Vec<String> = ask["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str())
        .map(str::to_owned)
        .collect();
    let problem = match (ask["template"].as_str(), ask["seed"].as_u64()) {
        (Some(id), Some(seed)) => practice::remake(id, seed),
        _ => None,
    };
    let Some(problem) = problem else {
        return json!({ "error": "That problem can't be checked in this build." });
    };
    let at = ask["part"].as_u64().unwrap_or(0) as usize;
    let Some(part) = problem.parts.get(at) else {
        return json!({ "error": "That problem has no such part." });
    };
    let marks: Vec<Value> = practice::check_steps(part, &lines)
        .into_iter()
        .map(|m| json!({ "ok": m.ok, "note": m.note }))
        .collect();
    json!({ "part": at, "lines": marks })
}

/// A set of the person's own choosing: `{ kinds: [], levels: [], topics:
/// [], count, seed, weights? }`. Empty lists take everything. Templates
/// don't repeat until every one that fits has come up.
pub fn custom_set(ask: &Value) -> Value {
    let names = |key: &str| -> Vec<String> {
        ask[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    let (kinds, levels, topics) = (names("kinds"), names("levels"), names("topics"));
    let fits = |t: &practice::Template| {
        (kinds.is_empty() || kinds.iter().any(|k| k == t.kind.name()))
            && (levels.is_empty() || levels.iter().any(|l| l == t.level.name()))
            && (topics.is_empty() || topics.iter().any(|p| p == t.topic || p == t.id))
    };
    let count = ask["count"].as_u64().unwrap_or(10).clamp(1, 50) as usize;
    let weights = ask["weights"].clone();
    let weight = |t: &practice::Template| weights[t.id].as_f64().unwrap_or(1.0);
    let mut seed = seed_of(ask);
    let mut used: Vec<&'static str> = Vec::new();
    let mut out = Vec::new();
    let pool = practice::templates().filter(|t| fits(t)).count();
    for _ in 0..count {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        if used.len() >= pool {
            used.clear();
        }
        let Some(p) = practice::generate_in(&fits, seed >> 11, &weight, &used) else {
            break;
        };
        used.push(p.template);
        out.push(problem_json(&p));
    }
    if out.is_empty() {
        return json!({ "error": "No practice problems fit those choices." });
    }
    Value::Array(out)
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
        "practiceSteps" => call("steps", json!({ "token": token, "result": steps(msg) })),
        "practiceCustom" => {
            let set = custom_set(msg);
            if set["error"].is_string() {
                call("status", json!({ "error": set["error"] }))
            } else {
                call("set", json!({ "token": token, "problems": set }))
            }
        }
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
    fn parts_mark_one_at_a_time() {
        for t in practice::templates()
            .filter(|t| t.kind == Kind::Dynamics)
            .take(4)
        {
            let p =
                new_problem(&json!({ "kind": "dynamics", "seed": 5, "weights": { t.id: 1.0 } }));
            let parts = p["parts"].as_array().unwrap();
            assert!(parts.len() >= 2, "{}", p["template"]);
            assert_eq!(parts[0]["kind"], "equations");
            assert!(p["motion"]["t"].as_array().unwrap().len() > 100);
            for (i, part) in parts.iter().enumerate() {
                let given = if part["kind"] == "equations" {
                    part["eqs"].clone()
                } else {
                    part["answer"].clone()
                };
                let m = mark(
                    &json!({ "latex": given, "template": p["template"], "seed": p["seed"], "part": i }),
                );
                assert_eq!(m["right"], true, "{} part {i}: {m}", p["template"]);
            }
            let wrong = mark(
                &json!({ "latex": ["x=1"], "template": p["template"], "seed": p["seed"], "part": 0 }),
            );
            assert_eq!(wrong["right"], false);
        }
    }

    #[test]
    fn json_numbers_stay_numbers() {
        // A problem that ends in setting up equations has no single value.
        let p = new_problem(&json!({ "kind": "pde", "seed": 2 }));
        assert!(p["value"].is_null() || p["value"].is_f64());
        assert!(p["graph"]["rows"].as_array().is_some_and(|r| !r.is_empty()));
    }

    #[test]
    fn custom_sets_take_only_what_fits() {
        let set = custom_set(
            &json!({ "kinds": ["multiple", "transform"], "levels": ["EXPERT"], "count": 6, "seed": 1 }),
        );
        let set = set.as_array().unwrap();
        assert_eq!(set.len(), 6);
        assert!(set.iter().all(
            |p| p["level"] == "EXPERT" && (p["kind"] == "multiple" || p["kind"] == "transform")
        ));
        let ids: std::collections::HashSet<_> = set
            .iter()
            .map(|p| p["template"].as_str().unwrap())
            .collect();
        assert!(ids.len() >= 4, "templates repeat too soon: {ids:?}");
        let none = custom_set(&json!({ "topics": ["no such topic"] }));
        assert!(none["error"].is_string());
    }

    #[test]
    fn working_is_checked_line_by_line() {
        let p =
            new_problem(&json!({ "kind": "dynamics", "seed": 1, "weights": { "dyn-sho": 1.0 } }));
        let eq = p["parts"][0]["eqs"][0].as_str().unwrap().to_owned();
        let r = steps(
            &json!({ "template": p["template"], "seed": p["seed"], "part": 0, "lines": [eq.clone(), format!("{eq}+12345")] }),
        );
        let lines = r["lines"].as_array().unwrap();
        assert_eq!(lines[0]["ok"], true, "{r}");
        assert_eq!(lines[1]["ok"], false, "{r}");
    }

    #[test]
    fn tidy_keeps_the_panels_own_parts() {
        let r = tidy(
            &json!({ "review": { "int-poly": { "box": 2, "due": 5 } }, "sets": [{ "name": "a" }], "settings": { "minutes": 20 } }),
        );
        assert_eq!(r["review"]["int-poly"]["box"], 2);
        assert_eq!(r["sets"][0]["name"], "a");
        assert_eq!(r["settings"]["minutes"], 20);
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
