//! Python script rows: Python 3.12 with numpy and scipy, run as a separate
//! process (python/runner.py) that stays running between runs, so the
//! imports happen once. Python ships inside the app as a zip and is
//! unpacked next to the app's other data the first time a script runs.
//!
//! A run sends the script with the graph's values; while it runs, the
//! script can ask for any expression worked out (`calc.eval`), call a
//! row's function on arrays (`calc.function`) or Solve (`calc.solve`). The
//! answer is what it printed, the rows it made, the sliders it set and any
//! error.
//!
//! Stopping: the panel numbers each run; [`cancel`] with that number makes
//! the run's stop file, which Python watches for and answers by raising
//! KeyboardInterrupt in the script at once (a stuck one is killed three
//! seconds later). A file, not a stdin line: a second thread reading
//! Python's stdin hung on Windows. The progress a running
//! script shows is sent to the panel one at a time: the next goes only
//! once the panel says it has shown the last ([`progress_shown`]), so a
//! fast animation can't bury the window (and its Stop button) in updates.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use graph_expr::{RowInput, RowKind, Value as Val};
use serde_json::{json, Value};

/// Significant figures in the numbers a script writes into rows when the
/// wrench menu's "Round Python data" is on.
pub const SCRIPT_DIGITS: u32 = 6;

/// How long one run may take before Python is stopped.
const TIME_LIMIT: Duration = Duration::from_secs(60);

const RUNNER: &str = include_str!("../../../python/runner.py");

#[cfg(python)]
static EMBEDDED: &[u8] = include_bytes!(env!("PYTHON_ZIP_PATH"));

/// How long a stopped script may take to notice before Python is killed.
const STOP_GRACE: Duration = Duration::from_secs(3);
/// How often a held-back progress update is offered to the panel again.
const PROGRESS_POLL: Duration = Duration::from_millis(15);

struct Worker {
    lines: Receiver<String>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
static PROCESS: Mutex<Option<Child>> = Mutex::new(None);
/// Python's stdin.
static STDIN: Mutex<Option<ChildStdin>> = Mutex::new(None);

/// Which run is going, and which runs were asked to stop.
struct Runs {
    current: Option<u64>,
    stopped: BTreeSet<u64>,
}

static RUNS: Mutex<Runs> = Mutex::new(Runs {
    current: None,
    stopped: BTreeSet::new(),
});
/// Whether the panel is ready for the next progress update.
static PROGRESS_FREE: AtomicBool = AtomicBool::new(true);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether scripts can run: Python is built into this app, or
/// `GRAPHCALC_PYTHON` names a python executable.
pub fn available() -> bool {
    std::env::var_os("GRAPHCALC_PYTHON").is_some() || cfg!(python)
}

/// Stops run `run`: at once if it is going (Python gets KeyboardInterrupt,
/// and is killed if that hasn't ended it in three seconds; a Solve it asked
/// for may take two), or as soon as it would start if it is waiting for
/// another script to finish.
pub fn cancel(run: u64) {
    let mut runs = lock(&RUNS);
    runs.stopped.insert(run);
    if runs.current != Some(run) {
        return;
    }
    // Written under the lock, so the run can't end (and tidy up) first.
    let _ = std::fs::write(stop_file(run), b"stop");
    drop(runs);
    std::thread::spawn(move || {
        std::thread::sleep(STOP_GRACE);
        if lock(&RUNS).current == Some(run) {
            kill();
        }
    });
}

/// Starts Python (unpacking it the first time) and its imports in the
/// background, so a graph's first Run doesn't wait for them. Called when a
/// graph has a script row; does nothing once Python is up.
pub fn warm_up() {
    static WARMING: AtomicBool = AtomicBool::new(false);
    if !available() || alive() || WARMING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        // A run that starts meanwhile waits for this lock, then finds
        // Python up.
        let mut slot = lock(&WORKER);
        if slot.is_none() || !alive() {
            if let Ok(worker) = start() {
                *slot = Some(worker);
            }
        }
        drop(slot);
        WARMING.store(false, Ordering::SeqCst);
    });
}

/// The panel has shown the last progress update; the next may go.
pub fn progress_shown() {
    PROGRESS_FREE.store(true, Ordering::SeqCst);
}

fn kill() {
    if let Some(mut child) = lock(&PROCESS).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// The file whose appearance stops run `run`.
fn stop_file(run: u64) -> PathBuf {
    std::env::temp_dir().join(format!("graphcalc-stop-{}-{run}", std::process::id()))
}

fn was_stopped(run: u64) -> bool {
    lock(&RUNS).stopped.contains(&run)
}

/// Runs a script row's code with the graph's `rows` (as the panel sends
/// them) and answers with what the panel shows: printed output, rows to
/// add, sliders to set and the error, if any.
/// `progress` gets the script so far each time it sleeps or calls
/// calc.update(): {id, output, rows, set}, as the final reply has them.
pub fn run_script(
    rows: &Value,
    id: u64,
    run_number: u64,
    code: &str,
    tick: u64,
    degrees: bool,
    digits: Option<u32>,
    progress: &dyn Fn(Value),
) -> Value {
    let started = Instant::now();
    let reply = match run(
        rows,
        id,
        run_number,
        code,
        tick,
        degrees,
        digits,
        &|mut so_far: Value| {
            so_far["id"] = json!(id);
            progress(so_far)
        },
    ) {
        Ok(reply) => reply,
        Err(_) if was_stopped(run_number) => stopped_reply(),
        Err(e) => json!({"output": "", "rows": [], "set": {}, "error": {"message": e}}),
    };
    {
        let mut runs = lock(&RUNS);
        runs.stopped.remove(&run_number);
        if runs.current == Some(run_number) {
            runs.current = None;
        }
    }
    let _ = std::fs::remove_file(stop_file(run_number));
    let mut reply = reply;
    reply["id"] = json!(id);
    reply["ms"] = json!(started.elapsed().as_millis() as u64);
    reply
}

/// What a script stopped before it began (or killed) answers: nothing to
/// change. `keep` tells the panel to leave its rows and output as they are.
fn stopped_reply() -> Value {
    json!({"output": "", "rows": [], "set": {}, "error": null, "stopped": true, "keep": true})
}

fn run(
    rows: &Value,
    script_id: u64,
    run_number: u64,
    code: &str,
    tick: u64,
    degrees: bool,
    digits: Option<u32>,
    progress: &dyn Fn(Value),
) -> Result<Value, String> {
    if !available() {
        return Err("Python isn't part of this build".into());
    }
    let inputs = inputs_of(rows, script_id);
    // One cache for the whole run: each calc.eval and calc.function call
    // works out only its own expression, not every row again.
    let mut cache = graph_expr::Cache::default();
    let analysis = analyze(&inputs, &mut cache, degrees);
    let mut values = serde_json::Map::new();
    let mut functions = Vec::new();
    for r in &analysis {
        match (&r.kind, &r.value, r.slider) {
            (RowKind::Variable(name), _, Some(v)) => {
                values.insert(name.clone(), value_json(&Val::Number(v)));
            }
            (RowKind::Variable(name), Some(v), _) => {
                values.insert(name.clone(), value_json(v));
            }
            // A list or point written out in full shows no value.
            (RowKind::Variable(name), None, None) if r.error.is_none() => {
                let latex = graph_expr::format::letter_latex(name);
                if let Ok(v) = evaluate(&inputs, &mut cache, &latex, degrees) {
                    values.insert(name.clone(), v);
                }
            }
            (RowKind::Function(name), _, _) => functions.push(name.clone()),
            _ => {}
        }
    }
    let request = json!({
        "type": "run",
        "code": code,
        "values": values,
        "functions": functions,
        "tick": tick,
        "degrees": degrees,
        "digits": digits,
        "run": run_number,
        "stop_file": stop_file(run_number),
    });
    let mut slot = lock(&WORKER);
    {
        // Stopped (or the row deleted) while waiting for another script.
        let mut runs = lock(&RUNS);
        if runs.stopped.contains(&run_number) {
            return Ok(stopped_reply());
        }
        runs.current = Some(run_number);
    }
    PROGRESS_FREE.store(true, Ordering::SeqCst);
    let mut alive_at = Instant::now();
    // Progress Python sent that the panel isn't ready for yet: output and
    // rows are the latest, sliders set gathered since the last one shown.
    let mut held: Option<Value> = None;
    let offer = |held: &mut Option<Value>| {
        if held.is_some() && PROGRESS_FREE.swap(false, Ordering::SeqCst) {
            progress(held.take().expect("checked"));
        }
    };
    let result = (|| {
        if slot.is_none() || !alive() {
            *slot = Some(start()?);
        }
        let worker = slot.as_mut().expect("just started");
        send(&request)?;
        loop {
            // The limit counts from the last sign of life, so an animation
            // that keeps sleeping (and showing its progress) runs on.
            let left = TIME_LIMIT.saturating_sub(alive_at.elapsed());
            let wait = if held.is_some() {
                left.min(PROGRESS_POLL)
            } else {
                left
            };
            let line = match worker.lines.recv_timeout(wait) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) if !left.is_zero() && wait < left => {
                    offer(&mut held);
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {
                    kill();
                    return Err(format!(
                        "The script ran {} seconds without showing anything, so it was stopped",
                        TIME_LIMIT.as_secs()
                    ));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Python stopped (the script may have crashed it)".into())
                }
            };
            if let Some(done) = line.strip_prefix('\x02') {
                let mut done: Value =
                    serde_json::from_str(done).map_err(|e| format!("Python's answer: {e}"))?;
                // Sliders set in progress never shown still move.
                if let Some(Value::Object(mut set)) = held.take().map(|h| h["set"].clone()) {
                    if let Value::Object(last) = done["set"].take() {
                        set.extend(last);
                    }
                    done["set"] = Value::Object(set);
                }
                return Ok(done);
            }
            if let Some(so_far) = line.strip_prefix('\x04') {
                if let Ok(mut so_far) = serde_json::from_str::<Value>(so_far) {
                    if let Some(Value::Object(mut set)) = held.take().map(|h| h["set"].clone()) {
                        if let Value::Object(newer) = so_far["set"].take() {
                            set.extend(newer);
                        }
                        so_far["set"] = Value::Object(set);
                    }
                    held = Some(so_far);
                    offer(&mut held);
                }
                alive_at = Instant::now();
                continue;
            }
            if let Some(ask) = line.strip_prefix('\x01') {
                let ask: Value = serde_json::from_str(ask).unwrap_or(Value::Null);
                let answer = answer(&ask, rows, &inputs, &mut cache, degrees);
                send(&answer)?;
            }
        }
    })();
    if result.is_err() && !alive() {
        *slot = None;
    }
    result
}

/// Answers a script's question: an expression worked out, a function
/// called on lists, or Solve.
fn answer(
    ask: &Value,
    rows: &Value,
    inputs: &[RowInput],
    cache: &mut graph_expr::Cache,
    degrees: bool,
) -> Value {
    let reply = |r: Result<Value, String>| match r {
        Ok(v) => json!({ "value": v }),
        Err(e) => json!({ "error": e }),
    };
    match ask["type"].as_str() {
        Some("eval") => reply(evaluate(
            inputs,
            cache,
            ask["latex"].as_str().unwrap_or(""),
            degrees,
        )),
        Some("call") => {
            let name = ask["name"].as_str().unwrap_or("");
            let args: Vec<String> = ask["args"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| {
                    let items: Vec<String> = a
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|x| number_latex(x.as_f64().unwrap_or(f64::NAN)))
                        .collect();
                    format!("\\left[{}\\right]", items.join(","))
                })
                .collect();
            let latex = format!(
                "{}\\left({}\\right)",
                graph_expr::format::letter_latex(name),
                args.join(",")
            );
            reply(evaluate(inputs, cache, &latex, degrees).map(|v| match v {
                // One argument of one number: still a list.
                Value::Array(_) => v,
                other => json!([other]),
            }))
        }
        Some("solve") => {
            let latex = ask["latex"].as_str().unwrap_or("");
            let op = ask["op"].as_str();
            json!({ "value": crate::solve::reply_in(rows, u64::MAX, latex, op, degrees) })
        }
        _ => json!({ "error": "The calculator didn't understand the question" }),
    }
}

/// Works out `latex` with every row's definitions.
fn evaluate(
    inputs: &[RowInput],
    cache: &mut graph_expr::Cache,
    latex: &str,
    degrees: bool,
) -> Result<Value, String> {
    let mut all = inputs.to_vec();
    all.push(RowInput {
        id: u64::MAX,
        latex: latex.to_owned(),
        ..Default::default()
    });
    let out = analyze(&all, cache, degrees)
        .pop()
        .ok_or("Nothing to work out")?;
    if let Some(e) = out.error {
        return Err(e);
    }
    if let Some(v) = out.slider {
        return Ok(json!(v));
    }
    match &out.value {
        Some(v) => Ok(value_json(v)),
        // Points are drawn rather than shown as a value.
        None if out.points.len() == 1 => Ok(json!(out.points[0])),
        None if !out.points.is_empty() => Ok(json!(out.points)),
        None => Err(format!("{latex} has no value to give")),
    }
}

fn analyze(
    inputs: &[RowInput],
    cache: &mut graph_expr::Cache,
    degrees: bool,
) -> Vec<graph_expr::RowAnalysis> {
    graph_expr::analyze_angles(inputs, cache, graph_expr::Mode::Flat, degrees)
}

/// The rows as the engine reads them, from what the panel sent: their
/// LaTeX (script rows and notes have none). The rows script `script_id`
/// made last time are left out: this run replaces them, and they can be
/// thousands of points long.
fn inputs_of(rows: &Value, script_id: u64) -> Vec<RowInput> {
    let mut own = false;
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            if r.get("script").is_some() {
                own = r["id"].as_u64() == Some(script_id);
                return None;
            }
            if r["generated"].as_bool() != Some(true) {
                own = false;
            } else if own {
                return None;
            }
            let latex = r["latex"].as_str()?;
            (!latex.is_empty()).then(|| RowInput {
                id: r["id"].as_u64().unwrap_or(0),
                latex: latex.to_owned(),
                ..Default::default()
            })
        })
        .collect()
}

/// A value for Python: numbers, [x, y] points, lists, {re, im}.
fn value_json(v: &Val) -> Value {
    let n = |x: f64| if x.is_finite() { json!(x) } else { Value::Null };
    match v {
        // A whole number comes across as a Python int, so a = 2 gives
        // a * 3 == 6, not 6.0.
        Val::Number(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => json!(*x as i64),
        Val::Number(x) => n(*x),
        Val::Point(a, b) => json!([n(*a), n(*b)]),
        Val::Numbers(xs) => Value::Array(xs.iter().map(|x| n(*x)).collect()),
        Val::Points(ps) => Value::Array(ps.iter().map(|p| json!([n(p[0]), n(p[1])])).collect()),
        Val::Point3(p) => json!([n(p[0]), n(p[1]), n(p[2])]),
        Val::Points3(ps) => Value::Array(
            ps.iter()
                .map(|p| json!([n(p[0]), n(p[1]), n(p[2])]))
                .collect(),
        ),
        Val::Complex(a, b) => json!({"re": n(*a), "im": n(*b)}),
        Val::Complexes(zs) => Value::Array(
            zs.iter()
                .map(|z| json!({"re": n(z[0]), "im": n(z[1])}))
                .collect(),
        ),
        Val::Polygon(p) => json!(p),
        Val::Polygons(ps) => json!(ps),
        Val::Polygon3(p) => json!(p),
        Val::Polygons3(ps) => json!(ps),
        other => json!(graph_expr::format::result_latex(other)),
    }
}

/// A number as LaTeX the engine reads back exactly.
fn number_latex(x: f64) -> String {
    if x.is_nan() {
        return "\\frac{0}{0}".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "\\infty" } else { "-\\infty" }.into();
    }
    let s = format!("{x:?}");
    match s.split_once('e') {
        Some((m, e)) => format!("{m}\\cdot10^{{{e}}}"),
        None => s,
    }
}

fn send(message: &Value) -> Result<(), String> {
    let mut stdin = lock(&STDIN);
    let stdin = stdin.as_mut().ok_or("Python stopped")?;
    writeln!(stdin, "{message}")
        .and_then(|_| stdin.flush())
        .map_err(|_| "Python stopped".to_owned())
}

fn alive() -> bool {
    let mut process = PROCESS.lock().unwrap_or_else(|e| e.into_inner());
    match process.as_mut().map(|c| c.try_wait()) {
        Some(Ok(None)) => true,
        _ => {
            *process = None;
            false
        }
    }
}

fn start() -> Result<Worker, String> {
    let python = python_path()?;
    let dir = python
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let runner = write_runner(&dir)?;
    let mut command = Command::new(&python);
    command
        .arg("-u")
        .arg(&runner)
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // GRAPHCALC_PYTHON_LOG: Python's own errors go to that file (testing).
    if let Some(log) = std::env::var_os("GRAPHCALC_PYTHON_LOG") {
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
        {
            command.stderr(file);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Couldn't start Python ({}): {e}", python.display()))?;
    let stdin = child.stdin.take().ok_or("Python has no input")?;
    let stdout = child.stdout.take().ok_or("Python has no output")?;
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if send.send(line).is_err() {
                break;
            }
        }
    });
    *lock(&PROCESS) = Some(child);
    *lock(&STDIN) = Some(stdin);
    Ok(Worker { lines })
}

/// runner.py beside Python (or in the temp folder when that can't be
/// written), rewritten when this build's copy differs.
fn write_runner(dir: &Path) -> Result<PathBuf, String> {
    let mut last = String::new();
    for dir in [dir.to_path_buf(), std::env::temp_dir()] {
        let path = dir.join("graphcalc_runner.py");
        if std::fs::read_to_string(&path).ok().as_deref() == Some(RUNNER) {
            return Ok(path);
        }
        match std::fs::write(&path, RUNNER) {
            Ok(()) => return Ok(path),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("Couldn't set up Python: {last}"))
}

fn python_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("GRAPHCALC_PYTHON") {
        return Ok(path.into());
    }
    embedded_python()
}

/// Where Python is unpacked: the app's data folder (on Windows,
/// %LOCALAPPDATA%\graphcalc), named by a hash of the zip.
#[cfg(python)]
fn embedded_python() -> Result<PathBuf, String> {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    // The zip's own directory at its end changes with any file in it.
    for &b in &EMBEDDED[EMBEDDED.len().saturating_sub(1 << 16)..] {
        hash = (hash ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= EMBEDDED.len() as u64;
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(|b| PathBuf::from(b).join("graphcalc"))
            .unwrap_or_else(|| std::env::temp_dir().join("graphcalc"))
    } else {
        crate::files::data_dir().unwrap_or_else(|| std::env::temp_dir().join("graphcalc"))
    };
    let dir = base.join(format!("python-{hash:016x}"));
    let exe = if cfg!(windows) {
        dir.join("python").join("python.exe")
    } else {
        dir.join("python").join("bin").join("python3")
    };
    if dir.join("unpacked").is_file() && exe.is_file() {
        return Ok(exe);
    }
    // Unpacked into a folder of its own first, so a half-unpacked copy is
    // never used.
    let partial = base.join(format!("python-{hash:016x}.{}.part", std::process::id()));
    let _ = std::fs::remove_dir_all(&partial);
    unzip(EMBEDDED, &partial).map_err(|e| format!("Couldn't set up Python: {e}"))?;
    std::fs::write(partial.join("unpacked"), b"").map_err(|e| e.to_string())?;
    if std::fs::rename(&partial, &dir).is_err() {
        // Another copy of the app got there first.
        let _ = std::fs::remove_dir_all(&partial);
    }
    Ok(exe)
}

#[cfg(not(python))]
fn embedded_python() -> Result<PathBuf, String> {
    Err("Python isn't part of this build".into())
}

/// Unpacks a zip into `to`, keeping files executable where they were.
#[cfg_attr(not(python), allow(dead_code))]
fn unzip(bytes: &[u8], to: &Path) -> Result<(), String> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = file.enclosed_name() else {
            continue;
        };
        let path = to.join(rel);
        if file.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        std::io::copy(&mut file, &mut out).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = file.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode & 0o777));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs GRAPHCALC_PYTHON (a python with numpy); skipped without it.
    #[test]
    fn scripts_read_the_graph_and_write_rows() {
        if std::env::var_os("GRAPHCALC_PYTHON").is_none() {
            return;
        }
        let rows = json!([
            {"id": 1, "latex": "a=3"},
            {"id": 2, "latex": "f\\left(x\\right)=x^2"},
            {"id": 3, "latex": "L=\\left[1,2,3\\right]"},
        ]);
        let code = "print(a * 2)\n\
                    print(f(np.array([1.0, 2.0])).tolist())\n\
                    print(calc.eval('f(a)+1'))\n\
                    print(L.sum())\n\
                    calc.set('a', 5)\n\
                    calc.curve([0, 1, 2], [0, 1, 4])\n\
                    calc.row('y=2x')";
        let reply = run_script(&rows, 9, 1, code, 0, false, None, &|_| {});
        assert_eq!(reply["error"], Value::Null, "{reply}");
        assert_eq!(reply["output"], "6\n[1.0, 4.0]\n10\n6.0\n", "{reply}");
        assert_eq!(reply["set"]["a"], "5");
        assert_eq!(reply["rows"][1]["latex"], "y=2x");
        assert_eq!(reply["rows"][0]["connect"], true);
        // Errors name their line.
        let reply = run_script(&rows, 9, 2, "x = 1\ny = 1/0", 0, false, None, &|_| {});
        assert_eq!(reply["error"]["line"], 2, "{reply}");
        assert!(reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ZeroDivisionError"));
    }

    /// Rounding (the wrench menu's "Round script data") writes rows with
    /// SCRIPT_DIGITS significant figures; a run doesn't read the rows its
    /// own last run made, but reads other rows. Needs GRAPHCALC_PYTHON.
    #[test]
    fn rounded_rows_and_own_rows_left_out() {
        if std::env::var_os("GRAPHCALC_PYTHON").is_none() {
            return;
        }
        let rows = json!([
            {"id": 1, "latex": "a=3"},
            {"id": 2, "latex": "", "script": {"code": ""}},
            {"id": 3, "latex": "P=\\left[1,2\\right]", "generated": true},
            {"id": 4, "latex": "b=5"},
        ]);
        let code = "print('P' in calc.values, calc.get('b'))\n\
                    calc.row([(1/3, 2.0, 1e-7)])\n\
                    print(calc.eval('a+b'))";
        let reply = run_script(&rows, 2, 1, code, 0, false, Some(SCRIPT_DIGITS), &|_| {});
        assert_eq!(reply["error"], Value::Null, "{reply}");
        assert_eq!(reply["output"], "False 5\n8\n", "{reply}");
        assert_eq!(
            reply["rows"][0]["latex"],
            "\\left[\\left(0.333333,2,1\\cdot10^{-7}\\right)\\right]"
        );
        let reply = run_script(&rows, 2, 2, "calc.row([(1/3, 2)])", 0, false, None, &|_| {});
        assert_eq!(
            reply["rows"][0]["latex"],
            "\\left[\\left(0.3333333333333333,2\\right)\\right]"
        );
    }

    /// Stop ends a script at once, whether it sleeps, computes or asks the
    /// calculator, keeps what it printed, and Python stays up for the next
    /// run. Needs GRAPHCALC_PYTHON; skipped without it.
    #[test]
    fn stop_interrupts_a_running_script() {
        if std::env::var_os("GRAPHCALC_PYTHON").is_none() {
            return;
        }
        let rows = json!([{"id": 1, "latex": "a=3"}]);
        let stop_after = |run: u64, ms: u64| {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                cancel(run);
            })
        };
        // Warm up, so the timings below don't count starting Python.
        run_script(&rows, 1, 100, "pass", 0, false, None, &|_| {});
        let shown = std::sync::atomic::AtomicUsize::new(0);
        let cases = [
            // An animation: sleeps and sets a slider each frame.
            "import time\nprint('start')\nfor i in range(100000):\n    calc.set('a', i)\n    time.sleep(0.02)",
            // Busy without sleeping.
            "print('start')\nwhile True:\n    x = 1 + 1",
            // Asking the calculator over and over.
            "print('start')\nwhile True:\n    calc.eval('a+1')",
        ];
        for (i, code) in cases.iter().enumerate() {
            let run = 101 + i as u64;
            let t = stop_after(run, 700);
            let started = Instant::now();
            let reply = run_script(&rows, 1, run, code, 0, false, None, &|_| {
                shown.fetch_add(1, Ordering::SeqCst);
                progress_shown();
            });
            t.join().unwrap();
            let took = started.elapsed();
            assert_eq!(reply["stopped"], true, "{code}: {reply}");
            assert_eq!(reply["error"], Value::Null, "{code}: {reply}");
            assert_eq!(reply["output"], "start\n", "{code}: {reply}");
            assert!(took < Duration::from_millis(1500), "{code}: took {took:?}");
            assert!(alive(), "Python should still be running after a stop");
        }
        assert!(shown.load(Ordering::SeqCst) > 5);
        // A script that swallows KeyboardInterrupt is ended anyway.
        let t = stop_after(110, 300);
        let code = "import time\nwhile True:\n    try:\n        time.sleep(1)\n    except BaseException:\n        pass";
        let reply = run_script(&rows, 1, 110, code, 0, false, None, &|_| progress_shown());
        t.join().unwrap();
        assert_eq!(reply["stopped"], true, "{reply}");
        // Python starts again for the next run.
        let reply = run_script(&rows, 1, 111, "print(a)", 0, false, None, &|_| {});
        assert_eq!(reply["output"], "3\n", "{reply}");
        // A run stopped while it waited to start never runs.
        cancel(112);
        let reply = run_script(&rows, 1, 112, "print('no')", 0, false, None, &|_| {});
        assert_eq!(reply["stopped"], true);
        assert_eq!(reply["output"], "");
        // Progress the panel hasn't caught up with is held back, not queued.
        let count = std::sync::atomic::AtomicUsize::new(0);
        let code = "import time\nfor i in range(200):\n    calc.set('a', i)\n    time.sleep(0.001)";
        let reply = run_script(&rows, 1, 113, code, 0, false, None, &|_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "only one update until the panel says it's shown"
        );
        assert_eq!(reply["set"]["a"], "199", "{reply}");
    }
}
