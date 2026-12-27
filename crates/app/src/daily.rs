//! The daily problems archive. dailyintegral.com posts an integral, a
//! derivative and a differential equation at each level every day, each
//! with two hints. The app loads the site's own pages in a hidden browser
//! panel (`daily_capture.js` watches what they load) and keeps every
//! problem it sees in `daily.json` beside the autosave, so old days stay
//! after the site moves on (it charges for its archive).

#![cfg_attr(not(gui), allow(dead_code))]

use serde_json::{json, Value};
use std::path::PathBuf;

pub const SITE: &str = "https://dailyintegral.com";

/// The page script that reports what the site's pages fetch.
pub const CAPTURE_SCRIPT: &str = include_str!("../ui/daily_capture.js");

/// One of the day's problems: its kind, its level as the site names it,
/// and the page that shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub kind: &'static str,
    pub level: &'static str,
    pub path: &'static str,
}

/// Every free problem of the day, in the order the archive lists them.
pub const PAGES: [Page; 10] = [
    Page {
        kind: "integral",
        level: "BEGINNER",
        path: "/play/beginner",
    },
    Page {
        kind: "integral",
        level: "EASY",
        path: "/play/easy",
    },
    Page {
        kind: "integral",
        level: "MEDIUM",
        path: "/play/medium",
    },
    Page {
        kind: "integral",
        level: "HARD",
        path: "/play/hard",
    },
    Page {
        kind: "derivative",
        level: "EASY",
        path: "/play/derivatives/easy",
    },
    Page {
        kind: "derivative",
        level: "MEDIUM",
        path: "/play/derivatives/medium",
    },
    Page {
        kind: "derivative",
        level: "HARD",
        path: "/play/derivatives/hard",
    },
    Page {
        kind: "differential",
        level: "EASY",
        path: "/play/differential/easy",
    },
    Page {
        kind: "differential",
        level: "MEDIUM",
        path: "/play/differential/medium",
    },
    Page {
        kind: "differential",
        level: "HARD",
        path: "/play/differential/hard",
    },
];

/// Whether the hidden panel may go to `url`: only the site's own pages.
pub fn allowed_url(url: &str) -> bool {
    url == SITE || url.starts_with(&format!("{SITE}/")) || url == "about:blank"
}

fn order(kind: &str, level: &str) -> usize {
    PAGES
        .iter()
        .position(|p| p.kind == kind && p.level == level)
        .unwrap_or(PAGES.len())
}

/// Something one of the site's pages loaded.
#[derive(Debug, PartialEq)]
pub enum Captured {
    Puzzle {
        day: u64,
        kind: String,
        level: String,
        title: String,
        slug: String,
        latex: String,
    },
    Hint {
        day: u64,
        kind: String,
        level: String,
        index: usize,
        text: String,
    },
}

/// Reads a message from `daily_capture.js`. Anything else, or anything
/// that doesn't look like the site's answers, is None.
pub fn parse_capture(message: &str) -> Option<Captured> {
    let msg: Value = serde_json::from_str(message).ok()?;
    if msg["type"] != "dailyCaptured" {
        return None;
    }
    let request: Value = serde_json::from_str(msg["request"].as_str()?).ok()?;
    let response: Value = serde_json::from_str(msg["response"].as_str()?).ok()?;
    let kind = request["type"].as_str()?;
    if !matches!(kind, "integral" | "derivative" | "differential") {
        return None;
    }
    let day = request["day"].as_u64().filter(|d| *d >= 1)?;
    let level = request["difficulty"].as_str()?.to_ascii_uppercase();
    match msg["fn"].as_str()? {
        "get-daily-puzzle" => {
            let p = &response["puzzle"];
            let latex = p["latex"].as_str()?.to_owned();
            Some(Captured::Puzzle {
                day: p["day"].as_u64().unwrap_or(day),
                kind: kind.to_owned(),
                level: p["difficulty"]
                    .as_str()
                    .map(str::to_ascii_uppercase)
                    .unwrap_or(level),
                title: p["title"].as_str().unwrap_or_default().to_owned(),
                slug: p["slug"].as_str().unwrap_or_default().to_owned(),
                latex,
            })
        }
        "get-puzzle-hint" => {
            let index = request["index"].as_u64().filter(|i| *i < 2)? as usize;
            let text = response["hint"].as_str()?.trim().to_owned();
            if text.is_empty() {
                return None;
            }
            Some(Captured::Hint {
                day,
                kind: kind.to_owned(),
                level,
                index,
                text,
            })
        }
        _ => None,
    }
}

/// The site's day number as its own (Sydney) date: day 1 was 16 September
/// 2025. The Daily view shows each day by the local date instead (daily.js).
pub fn day_date(day: u64) -> String {
    // Days since 1970-01-01 for 2025-09-16, then back to a civil date.
    let start = days_from_civil(2025, 9, 16);
    let (y, m, d) = civil_from_days(start + day as i64 - 1);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Sydney's offset from UTC, in seconds, at `utc` (seconds since 1970):
/// UTC+11 on daylight time (first Sunday of October, 2 am standard time,
/// to first Sunday of April, 3 am daylight time), else UTC+10.
pub fn sydney_offset(utc: i64) -> i64 {
    const STD: i64 = 10 * 3600;
    const DST: i64 = 11 * 3600;
    let local_std = utc + STD;
    let (y, _, _) = civil_from_days(local_std.div_euclid(86_400));
    // Both changes happen at 2 am standard time (3 am daylight = 2 am std).
    let first_sunday = |m: i64| {
        let first = days_from_civil(y, m, 1);
        // 1970-01-01 was a Thursday; Sunday is (days + 4) % 7 == 0.
        first + (7 - (first + 4).rem_euclid(7)) % 7
    };
    let ends = first_sunday(4) * 86_400 + 2 * 3600;
    let starts = first_sunday(10) * 86_400 + 2 * 3600;
    if local_std < ends || local_std >= starts {
        DST
    } else {
        STD
    }
}

/// The site's day number at `utc` (seconds since 1970): its days start at
/// midnight in Sydney.
pub fn site_day(utc: i64) -> u64 {
    let local = utc + sydney_offset(utc);
    let days = local.div_euclid(86_400) - days_from_civil(2025, 9, 16) + 1;
    days.max(1) as u64
}

/// When day `day` comes out, as UTC seconds since 1970: midnight at the
/// start of it in Sydney.
pub fn release_time(day: u64) -> i64 {
    let midnight = (days_from_civil(2025, 9, 16) + day as i64 - 1) * 86_400;
    // The offset just before midnight is the one in force at midnight
    // (Sydney never changes its clocks at midnight).
    midnight - sydney_offset(midnight - 11 * 3600)
}

/// Whether the archive holds every one of the day's problems.
pub fn has_day(archive: &Value, day: u64) -> bool {
    archive["days"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["day"].as_u64() == Some(day))
        .and_then(|d| d["problems"].as_array())
        .is_some_and(|ps| {
            PAGES.iter().all(|page| {
                ps.iter().any(|p| {
                    p["kind"] == page.kind
                        && p["level"] == page.level
                        && p["latex"].as_str().is_some_and(|l| !l.is_empty())
                })
            })
        })
}

/// How long to wait before trying again after the `tries`th automatic
/// fetch of a day came back without all of it (the site can be slow to put
/// a day up, or the computer offline), in seconds. None once it is time to
/// give up until the next day.
pub fn retry_after(tries: u32) -> Option<i64> {
    const WAITS: [i64; 8] = [120, 300, 600, 1800, 3600, 3600, 7200, 7200];
    WAITS.get(tries.saturating_sub(1) as usize).copied()
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The archive: `{ autoFetch, lastFetch, days: [{ day, date, problems }] }`,
/// newest day first. With `autoFetch` on (the default) the app saves each
/// day's problems as soon as the site puts them up.
pub fn empty() -> Value {
    json!({ "autoFetch": true, "days": [] })
}

pub fn path() -> Option<PathBuf> {
    crate::files::autosave_path().map(|p| p.with_file_name("daily.json"))
}

pub fn read() -> Value {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| tidy(&v))
        .unwrap_or_else(empty)
}

pub fn write(archive: &Value) -> Result<(), String> {
    let path = path().ok_or("no settings folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(archive).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// A file's archive with anything malformed left out.
fn tidy(v: &Value) -> Value {
    let mut out = empty();
    // Archives from before automatic fetching had "fetch when the app
    // opens", off by default: they get automatic fetching on.
    out["autoFetch"] = Value::Bool(v["autoFetch"].as_bool().unwrap_or(true));
    if let Some(t) = v["lastFetch"].as_str() {
        out["lastFetch"] = Value::String(t.to_owned());
    }
    let days: Vec<Value> = v["days"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["day"].as_u64().is_some() && d["problems"].is_array())
        .cloned()
        .collect();
    out["days"] = Value::Array(days);
    out
}

/// The day's entry, made if it isn't there yet, keeping days newest first.
fn day_mut(archive: &mut Value, day: u64) -> &mut Value {
    if !archive["days"].is_array() {
        archive["days"] = json!([]);
    }
    let days = archive["days"].as_array_mut().expect("days is a list");
    let at = match days.iter().position(|d| d["day"].as_u64() == Some(day)) {
        Some(at) => at,
        None => {
            let at = days
                .iter()
                .position(|d| d["day"].as_u64().unwrap_or(0) < day)
                .unwrap_or(days.len());
            days.insert(
                at,
                json!({ "day": day, "date": day_date(day), "problems": [] }),
            );
            at
        }
    };
    &mut days[at]
}

/// The problem's entry within its day, made if it isn't there yet, keeping
/// the day's problems in the order of `PAGES`.
fn problem_mut<'a>(archive: &'a mut Value, day: u64, kind: &str, level: &str) -> &'a mut Value {
    let entry = day_mut(archive, day);
    let problems = entry["problems"]
        .as_array_mut()
        .expect("problems is a list");
    let at = match problems
        .iter()
        .position(|p| p["kind"] == kind && p["level"] == level)
    {
        Some(at) => at,
        None => {
            let rank = order(kind, level);
            let at = problems
                .iter()
                .position(|p| {
                    order(
                        p["kind"].as_str().unwrap_or_default(),
                        p["level"].as_str().unwrap_or_default(),
                    ) > rank
                })
                .unwrap_or(problems.len());
            problems.insert(
                at,
                json!({ "kind": kind, "level": level, "title": "", "latex": "", "hints": [null, null] }),
            );
            at
        }
    };
    &mut problems[at]
}

/// Keeps what a page loaded. Returns whether the archive changed.
pub fn add(archive: &mut Value, captured: &Captured) -> bool {
    match captured {
        Captured::Puzzle {
            day,
            kind,
            level,
            title,
            slug,
            latex,
        } => {
            let p = problem_mut(archive, *day, kind, level);
            let before = p.clone();
            p["title"] = Value::String(title.clone());
            p["slug"] = Value::String(slug.clone());
            p["latex"] = Value::String(latex.clone());
            *p != before
        }
        Captured::Hint {
            day,
            kind,
            level,
            index,
            text,
        } => {
            let p = problem_mut(archive, *day, kind, level);
            if !p["hints"].is_array() {
                p["hints"] = json!([null, null]);
            }
            let hints = p["hints"].as_array_mut().expect("hints is a list");
            while hints.len() <= *index {
                hints.push(Value::Null);
            }
            if hints[*index].as_str() == Some(text) {
                return false;
            }
            hints[*index] = Value::String(text.clone());
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(f: &str, request: Value, response: Value) -> String {
        json!({
            "type": "dailyCaptured",
            "fn": f,
            "request": request.to_string(),
            "response": response.to_string(),
        })
        .to_string()
    }

    #[test]
    fn days_count_from_the_sites_first_day() {
        assert_eq!(day_date(1), "2025-09-16");
        assert_eq!(day_date(436), "2026-11-25");
        assert_eq!(day_date(107), "2025-12-31");
        assert_eq!(day_date(108), "2026-01-01");
    }

    #[test]
    fn reads_a_puzzle_and_its_hints() {
        let puzzle = message(
            "get-daily-puzzle",
            json!({"type": "derivative", "day": 436, "difficulty": "EASY"}),
            json!({"puzzle": {"day": 436, "difficulty": "EASY", "slug": "s", "title": "T",
                "latex": "\\text{Find } f'(1).", "answerSalt": "x", "answerHashesV2": ["a"]}}),
        );
        let hint = message(
            "get-puzzle-hint",
            json!({"type": "derivative", "day": 436, "difficulty": "EASY", "index": 1}),
            json!({"hint": "Use the quotient rule."}),
        );
        let mut archive = empty();
        assert!(add(&mut archive, &parse_capture(&hint).unwrap()));
        assert!(add(&mut archive, &parse_capture(&puzzle).unwrap()));
        assert!(!add(&mut archive, &parse_capture(&puzzle).unwrap()));
        let day = &archive["days"][0];
        assert_eq!(day["date"], "2026-11-25");
        let p = &day["problems"][0];
        assert_eq!(p["title"], "T");
        assert_eq!(p["latex"], "\\text{Find } f'(1).");
        assert_eq!(p["hints"], json!([null, "Use the quotient rule."]));
        // The answer checks are not kept.
        assert!(p.get("answerHashesV2").is_none());
    }

    #[test]
    fn ignores_other_messages() {
        assert_eq!(parse_capture("{}"), None);
        assert_eq!(parse_capture("not json"), None);
        let logic = message(
            "get-daily-puzzle",
            json!({"type": "logic", "day": 4}),
            json!({"puzzle": {"latex": "x"}}),
        );
        assert_eq!(parse_capture(&logic), None);
        let empty_hint = message(
            "get-puzzle-hint",
            json!({"type": "integral", "day": 4, "difficulty": "EASY", "index": 0}),
            json!({"hint": ""}),
        );
        assert_eq!(parse_capture(&empty_hint), None);
    }

    #[test]
    fn keeps_days_newest_first_and_problems_in_page_order() {
        let mut archive = empty();
        let puzzle = |day, kind: &str, level: &str| Captured::Puzzle {
            day,
            kind: kind.into(),
            level: level.into(),
            title: String::new(),
            slug: String::new(),
            latex: "x".into(),
        };
        add(&mut archive, &puzzle(5, "differential", "HARD"));
        add(&mut archive, &puzzle(5, "integral", "BEGINNER"));
        add(&mut archive, &puzzle(6, "integral", "EASY"));
        add(&mut archive, &puzzle(4, "integral", "EASY"));
        add(&mut archive, &puzzle(5, "derivative", "MEDIUM"));
        let days: Vec<u64> = archive["days"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["day"].as_u64().unwrap())
            .collect();
        assert_eq!(days, [6, 5, 4]);
        let kinds: Vec<String> = archive["days"][1]["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                format!(
                    "{} {}",
                    p["kind"].as_str().unwrap(),
                    p["level"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "integral BEGINNER",
                "derivative MEDIUM",
                "differential HARD"
            ]
        );
    }

    #[test]
    fn automatic_fetching_starts_on() {
        assert_eq!(empty()["autoFetch"], true);
        assert_eq!(tidy(&json!({}))["autoFetch"], true);
        assert_eq!(tidy(&json!({"fetchOnOpen": false}))["autoFetch"], true);
        assert_eq!(tidy(&json!({"autoFetch": false}))["autoFetch"], false);
    }

    fn utc(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
        days_from_civil(y, m, d) * 86_400 + h * 3600 + min * 60
    }

    #[test]
    fn sydney_clock_changes() {
        // 2026: daylight time ends Sun 5 April 3 am, starts Sun 4 October 2 am.
        assert_eq!(sydney_offset(utc(2026, 1, 10, 0, 0)), 11 * 3600);
        assert_eq!(sydney_offset(utc(2026, 4, 4, 15, 59)), 11 * 3600);
        assert_eq!(sydney_offset(utc(2026, 4, 4, 16, 0)), 10 * 3600);
        assert_eq!(sydney_offset(utc(2026, 7, 1, 0, 0)), 10 * 3600);
        assert_eq!(sydney_offset(utc(2026, 10, 3, 15, 59)), 10 * 3600);
        assert_eq!(sydney_offset(utc(2026, 10, 3, 16, 0)), 11 * 3600);
        assert_eq!(sydney_offset(utc(2026, 12, 27, 1, 0)), 11 * 3600);
    }

    #[test]
    fn days_start_at_sydney_midnight() {
        // 27 December 2026 in Sydney is day 468; it starts 26 Dec 13:00 UTC.
        assert_eq!(day_date(468), "2026-12-27");
        assert_eq!(site_day(utc(2026, 12, 26, 12, 59)), 467);
        assert_eq!(site_day(utc(2026, 12, 26, 13, 0)), 468);
        assert_eq!(release_time(468), utc(2026, 12, 26, 13, 0));
        // In winter Sydney is UTC+10: 1 July 2026 starts 30 June 14:00 UTC.
        let july = (days_from_civil(2026, 7, 1) - days_from_civil(2025, 9, 16) + 1) as u64;
        assert_eq!(release_time(july), utc(2026, 6, 30, 14, 0));
        assert_eq!(site_day(utc(2026, 6, 30, 13, 59)), july - 1);
        assert_eq!(site_day(utc(2026, 6, 30, 14, 0)), july);
        // Each release is the start of its own day.
        for day in 400..800 {
            assert_eq!(site_day(release_time(day)), day);
            assert_eq!(site_day(release_time(day) - 1), day - 1);
        }
    }

    #[test]
    fn a_day_is_had_once_all_its_problems_are() {
        let mut archive = empty();
        for (i, page) in PAGES.iter().enumerate() {
            assert!(!has_day(&archive, 9));
            add(
                &mut archive,
                &Captured::Puzzle {
                    day: 9,
                    kind: page.kind.into(),
                    level: page.level.into(),
                    title: String::new(),
                    slug: String::new(),
                    latex: format!("x^{i}"),
                },
            );
        }
        assert!(has_day(&archive, 9));
        assert!(!has_day(&archive, 10));
        assert_eq!(retry_after(1), Some(120));
        assert_eq!(retry_after(99), None);
    }

    #[test]
    fn stays_on_the_site() {
        assert!(allowed_url("https://dailyintegral.com/play/easy"));
        assert!(!allowed_url("https://dailyintegral.com.evil.example/"));
        assert!(!allowed_url("https://example.com/"));
    }
}
