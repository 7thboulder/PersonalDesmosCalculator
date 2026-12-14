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

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use graph_expr::{RowInput, RowKind, Value as Val};
use serde_json::{json, Value};

/// How long one run may take before Python is stopped.
const TIME_LIMIT: Duration = Duration::from_secs(60);

const RUNNER: &str = include_str!("../../../python/runner.py");

#[cfg(python)]
static EMBEDDED: &[u8] = include_bytes!(env!("PYTHON_ZIP_PATH"));

struct Worker {
    stdin: ChildStdin,
    lines: Receiver<String>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
static PROCESS: Mutex<Option<Child>> = Mutex::new(None);

/// Whether scripts can run: Python is built into this app, or
/// `GRAPHCALC_PYTHON` names a python executable.
pub fn available() -> bool {
    std::env::var_os("GRAPHCALC_PYTHON").is_some() || cfg!(python)
}

/// Stops the script running now, if any.
pub fn cancel() {
    if let Some(mut child) = PROCESS.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Runs a script row's code with the graph's `rows` (as the panel sends
/// them) and answers with what the panel shows: printed output, rows to
/// add, sliders to set and the error, if any.
/// `progress` gets the script so far each time it sleeps or calls
/// calc.update(): {id, output, rows, set}, as the final reply has them.
pub fn run_script(
    rows: &Value,
    id: u64,
    code: &str,
    tick: u64,
    degrees: bool,
    progress: &dyn Fn(Value),
) -> Value {
    let started = Instant::now();
    let reply = match run(rows, id, code, tick, degrees, progress) {
        Ok(mut reply) => {
            reply["id"] = json!(id);
            reply
        }
        Err(e) => json!({"id": id, "output": "", "rows": [], "set": {}, "error": {"message": e}}),
    };
    let mut reply = reply;
    reply["ms"] = json!(started.elapsed().as_millis() as u64);
    reply
}

fn run(
    rows: &Value,
    id: u64,
    code: &str,
    tick: u64,
    degrees: bool,
    progress: &dyn Fn(Value),
) -> Result<Value, String> {
    if !available() {
        return Err("Python isn't part of this build".into());
    }
    let inputs = inputs_of(rows);
    let analysis = analyze(&inputs, degrees);
    let mut values = serde_json::Map::new();
    let mut functions = Vec::new();
    for r in &analysis {
        match (&r.kind, &r.value, r.slider) {
            (RowKind::Variable(name), _, Some(v)) => {
                values.insert(name.clone(), json!(v));
            }
            (RowKind::Variable(name), Some(v), _) => {
                values.insert(name.clone(), value_json(v));
            }
            // A list or point written out in full shows no value.
            (RowKind::Variable(name), None, None) if r.error.is_none() => {
                let latex = graph_expr::format::letter_latex(name);
                if let Ok(v) = evaluate(&inputs, &latex, degrees) {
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
    });
    let mut slot = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    let mut alive_at = Instant::now();
    let result = (|| {
        if slot.is_none() || !alive() {
            *slot = Some(start()?);
        }
        let worker = slot.as_mut().expect("just started");
        send(worker, &request)?;
        loop {
            // The limit counts from the last sign of life, so an animation
            // that keeps sleeping (and showing its progress) runs on.
            let left = TIME_LIMIT.saturating_sub(alive_at.elapsed());
            let line = match worker.lines.recv_timeout(left) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => {
                    cancel();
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
                return serde_json::from_str(done).map_err(|e| format!("Python's answer: {e}"));
            }
            if let Some(so_far) = line.strip_prefix('\x04') {
                if let Ok(mut so_far) = serde_json::from_str::<Value>(so_far) {
                    so_far["id"] = json!(id);
                    progress(so_far);
                }
                alive_at = Instant::now();
                continue;
            }
            if let Some(ask) = line.strip_prefix('\x01') {
                let ask: Value = serde_json::from_str(ask).unwrap_or(Value::Null);
                let answer = answer(&ask, rows, &inputs, degrees);
                send(worker, &answer)?;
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
fn answer(ask: &Value, rows: &Value, inputs: &[RowInput], degrees: bool) -> Value {
    let reply = |r: Result<Value, String>| match r {
        Ok(v) => json!({ "value": v }),
        Err(e) => json!({ "error": e }),
    };
    match ask["type"].as_str() {
        Some("eval") => reply(evaluate(
            inputs,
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
            reply(evaluate(inputs, &latex, degrees).map(|v| match v {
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
fn evaluate(inputs: &[RowInput], latex: &str, degrees: bool) -> Result<Value, String> {
    let mut all = inputs.to_vec();
    all.push(RowInput {
        id: u64::MAX,
        latex: latex.to_owned(),
        ..Default::default()
    });
    let out = analyze(&all, degrees).pop().ok_or("Nothing to work out")?;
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

fn analyze(inputs: &[RowInput], degrees: bool) -> Vec<graph_expr::RowAnalysis> {
    graph_expr::analyze_angles(
        inputs,
        &mut graph_expr::Cache::default(),
        graph_expr::Mode::Flat,
        degrees,
    )
}

/// The rows as the engine reads them, from what the panel sent: their
/// LaTeX (script rows and notes have none).
fn inputs_of(rows: &Value) -> Vec<RowInput> {
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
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

fn send(worker: &mut Worker, message: &Value) -> Result<(), String> {
    writeln!(worker.stdin, "{message}")
        .and_then(|_| worker.stdin.flush())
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
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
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
    *PROCESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    Ok(Worker { stdin, lines })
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
        let reply = run_script(&rows, 9, code, 0, false, &|_| {});
        assert_eq!(reply["error"], Value::Null, "{reply}");
        assert_eq!(reply["output"], "6.0\n[1.0, 4.0]\n10.0\n6.0\n", "{reply}");
        assert_eq!(reply["set"]["a"], "5");
        assert_eq!(reply["rows"][1]["latex"], "y=2x");
        assert_eq!(reply["rows"][0]["connect"], true);
        // Errors name their line.
        let reply = run_script(&rows, 9, "x = 1\ny = 1/0", 0, false, &|_| {});
        assert_eq!(reply["error"]["line"], 2, "{reply}");
        assert!(reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ZeroDivisionError"));
    }
}
