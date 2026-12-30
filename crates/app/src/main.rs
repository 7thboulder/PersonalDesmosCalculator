// Release builds are a windowed app with no console window behind them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod axes;
mod daily;
mod deep;
mod docs;
mod engine;
mod files;
mod giac;
#[cfg_attr(not(gui), allow(dead_code))]
mod graphs;
#[cfg(gui)]
mod gui;
mod headless;
#[cfg_attr(not(gui), allow(dead_code))]
mod history;
mod interact;
mod interact3;
mod orbits;
mod pdegpu;
mod pdesim;
mod pdespectral;
mod physics;
mod practice;
mod python;
mod record;
mod screenshots;
#[cfg_attr(not(gui), allow(dead_code))]
mod search;
mod solve;
mod ui;
mod update;

const USAGE: &str = "\
graphcalc (Phase 1 preview)

USAGE:
    graphcalc [FILE]                   open the calculator window, with a
                                       saved graph if one is given
    graphcalc --render-png FILE [WxH] [LATEX...] [--select=N] [--hover=X,Y] [--3d]
                                       graph the LaTeX rows (default y=sin x)
                                       offscreen to a PNG and exit
    graphcalc --screenshot-test DIR OUT [--update]
                                       draw the graphs in DIR/cases.json and
                                       compare them with the saved pictures in
                                       DIR/<platform>/ (see screenshots/README.md)
    graphcalc --record OUT.gif|OUT.mp4 [WxH] [LATEX...] [--open=FILE] [--motion=JSON]
              [--seconds=N] [--fps=N] [--3d] [--view=X,Y,W] [--deep-view=X,Y,W]
                                       export an animation offscreen: a slider
                                       sweep, a 3D spin or a zoom (see record.rs)
    graphcalc --bench [WxH] [FRAMES]   time a simulated slider drag (analyze,
                                       build and GPU render per frame) against
                                       the 60 fps budget
    graphcalc --bench-implicit [WxH] [FRAMES]
                                       time the implicit benchmark set: conics,
                                       dense curves and shaded inequalities
    graphcalc --bench-ticker FILE [TICKS]
                                       run a graph's ticker (default 100 times)
                                       and time each run against its step
    graphcalc --bench-suite [FRAMES]   time the Desmos comparison graphs in bench/
                                       (open, slider drag, pan, zoom) and print a
                                       table to set beside bench/desmos-bench.js
                                       (GRAPHCALC_SIZE=260x540 sets the graph size)
    graphcalc --bench-typing [FILE]    time each key of typing a new row into the
                                       bench/ graphs (and FILE): analysis + scene
    graphcalc --bench-suite-3d [FRAMES]
                                       the same for the 3D graphs in bench/3d/
                                       (open, slider, turn, zoom), to set beside
                                       bench/desmos-3d-bench.js
    graphcalc --smoke-test SECS FILE   open the window, check the editor panel and
                                       graph both start, write the result to FILE
    graphcalc --opaque-window          open the window without transparency
                                       (try this if the editor panel looks wrong)
    graphcalc --dump-panel-html FILE [--mac]
                                       save the expression panel page, for testing
                                       it in a browser (--mac: as the Mac build has it)
    graphcalc --physics SCENE.json [OUT.gcalc]
                                       solve a Physics mode scene, print the working
                                       and write the drawing as a graph file
    graphcalc --practice               answer practice messages (JSON lines on stdin)
    graphcalc --export-desmos FILE     print a graph as Desmos's Calc.setState
                                       takes it (warnings go to stderr)
    graphcalc --check                  check a document's steps, read as JSON on
                                       stdin, and print the verdicts
    graphcalc --analyze                read the panel's rows as JSON on stdin and
                                       print the engine's reply, for testing
    graphcalc --graph-block            draw a document's graph block, read as JSON
                                       on stdin, and print it as a PNG data URL
    graphcalc --solve LATEX [OP [SEEDS [DERIVS...]]]
    graphcalc --solve-degrees LATEX [OP]   (as in degree mode)
                                       run the Solve button on one row and print
                                       the working as JSON (OP as in its choices,
                                       such as factor or solve:x)
    graphcalc --solve-doc              run a document line's Solve, read as JSON
                                       {latex, lines} on stdin (lines: the live
                                       lines it may use), and print the working";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("error: {message}");
            1
        }
    };
    std::process::exit(code);
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            Ok(())
        }
        Some("--render-png") => {
            let path = args.get(1).ok_or("--render-png needs a file name")?;
            let mut rest = &args[2..];
            let (w, h) = match rest.first().map(|s| parse_size(s)) {
                Some(Ok(size)) => {
                    rest = &rest[1..];
                    size
                }
                _ => (1200, 800),
            };
            headless::render_png(path, w, h, rest)
        }
        Some("--record") => {
            let path = args.get(1).ok_or("--record needs a file name")?;
            let mut rest = &args[2..];
            let (w, h) = match rest.first().map(|s| parse_size(s)) {
                Some(Ok(size)) => {
                    rest = &rest[1..];
                    size
                }
                _ => (800, 600),
            };
            record::record_cli(path, w, h, rest)
        }
        Some("--analyze") => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
                .map_err(|e| e.to_string())?;
            let rows: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("bad JSON: {e}"))?;
            // --3d analyzes the rows as a 3D graph's.
            let mut engine = engine::Engine::default();
            if std::env::args().any(|a| a == "--3d") {
                engine.mode = graph_expr::Mode::ThreeD;
            }
            println!("{}", engine.update(&rows));
            Ok(())
        }
        Some("--check") => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
                .map_err(|e| e.to_string())?;
            let request: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("bad JSON: {e}"))?;
            println!("{}", solve::check_reply(&request));
            Ok(())
        }
        Some("--screenshot-test") => {
            let dir = args
                .get(1)
                .ok_or("--screenshot-test needs the cases folder")?;
            let out = args
                .get(2)
                .ok_or("--screenshot-test needs an output folder")?;
            let update = args.iter().any(|a| a == "--update");
            screenshots::run(dir, out, update)
        }
        Some("--graph-block") => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
                .map_err(|e| e.to_string())?;
            let ask: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("bad JSON: {e}"))?;
            let gpu = graph_render::Gpu::new(&graph_render::new_instance(), None)?;
            let mut text = graph_core::TextAtlas::system();
            println!("{}", headless::block_image(&gpu, &mut text, &ask)?);
            Ok(())
        }
        Some(flag @ ("--solve" | "--solve-degrees")) => {
            let degrees = flag == "--solve-degrees";
            let latex = args.get(1).ok_or("--solve needs a row's LaTeX")?;
            // A differential equation's initial point and derivatives may follow.
            let row = serde_json::json!([{
                "id": 0,
                "latex": latex,
                "seeds": args.get(3),
                "derivs": args.get(4..).unwrap_or_default(),
            }]);
            let op = args.get(2).map(String::as_str).filter(|o| !o.is_empty());
            let reply = solve::reply_in(&row, 0, latex, op, degrees);
            println!("{reply:#}");
            Ok(())
        }
        // As a document's (or the daily archive's) Solve: the line and the
        // other lines it may use, as {"latex": ..., "lines": [...]} on stdin.
        Some("--solve-doc") => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
                .map_err(|e| e.to_string())?;
            let request: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("bad JSON: {e}"))?;
            let latex = request["latex"].as_str().unwrap_or_default();
            let rows = solve::doc_rows(&request["lines"]);
            let reply = solve::reply(&rows, 0, latex, request["op"].as_str());
            println!("{reply:#}");
            Ok(())
        }
        Some("--run-python") => {
            // Runs a script row as the panel does: stdin is
            // {"rows": [...], "code": "...", "tick"?, "degrees"?}, or that
            // JSON in the file named next (the Windows exe has no console
            // stdin). Prints the reply, to the file after that if named.
            let input = match args.get(1) {
                Some(path) => std::fs::read_to_string(path).map_err(|e| e.to_string())?,
                None => {
                    let mut input = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
                        .map_err(|e| e.to_string())?;
                    input
                }
            };
            let ask: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("bad JSON: {e}"))?;
            let reply = python::run_script(
                &ask["rows"],
                0,
                0,
                ask["code"].as_str().unwrap_or(""),
                ask["tick"].as_u64().unwrap_or(0),
                ask["degrees"].as_bool().unwrap_or(false),
                ask["digits"].as_u64().map(|d| d as u32),
                &|so_far| {
                    eprintln!("{so_far}");
                    python::progress_shown();
                },
            );
            match args.get(2) {
                Some(out) => {
                    std::fs::write(out, format!("{reply:#}")).map_err(|e| e.to_string())?
                }
                None => println!("{reply:#}"),
            }
            Ok(())
        }
        Some("--solve-rows") => {
            // Solve one row with other rows in scope, as the panel does:
            // stdin is {"rows": [{"id", "latex", "seeds"?, "derivs"?}], "id", "op"?, "degrees"?}.
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)
                .map_err(|e| e.to_string())?;
            let ask: serde_json::Value =
                serde_json::from_str(&input).map_err(|e| format!("bad JSON: {e}"))?;
            let id = ask["id"].as_u64().ok_or("--solve-rows needs an id")?;
            let latex = ask["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["id"].as_u64() == Some(id))
                .and_then(|r| r["latex"].as_str())
                .ok_or("no row with that id")?
                .to_owned();
            let op = ask["op"].as_str().filter(|o| !o.is_empty());
            let degrees = ask["degrees"].as_bool().unwrap_or(false);
            let op = op.map(str::to_owned);
            let reply = std::thread::Builder::new()
                .stack_size(solve::STACK)
                .spawn(move || solve::reply_in(&ask["rows"], id, &latex, op.as_deref(), degrees))
                .map_err(|e| e.to_string())?
                .join()
                .map_err(|_| "Solve stopped with an internal error".to_owned())?;
            println!("{reply:#}");
            Ok(())
        }
        Some("--bench" | "--bench-implicit") => {
            let implicit = args[0] == "--bench-implicit";
            let (w, h) = match args.get(1) {
                Some(size) => parse_size(size)?,
                None => (1600, 1000),
            };
            let frames = match args.get(2) {
                Some(n) => n.parse().map_err(|_| format!("bad frame count: {n}"))?,
                None => 600,
            };
            if implicit {
                headless::bench_implicit(w, h, frames)
            } else {
                headless::bench_sliders(w, h, frames)
            }
        }
        Some("--bench-ticker") => {
            let path = args.get(1).ok_or("--bench-ticker needs a file name")?;
            let ticks = match args.get(2) {
                Some(n) => n.parse().map_err(|_| format!("bad tick count: {n}"))?,
                None => 100,
            };
            headless::bench_ticker(path, ticks)
        }
        Some("--bench-typing") => headless::bench_typing(args.get(1).map(String::as_str)),
        Some("--bench-suite") => {
            let frames = match args.get(1) {
                Some(n) => n.parse().map_err(|_| format!("bad frame count: {n}"))?,
                None => 120,
            };
            headless::bench_suite(frames)
        }
        Some("--bench-fractal") => {
            // --bench-fractal [FRAMES] [LATEX...]
            let frames = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(10);
            let skip = if args.get(1).is_some_and(|n| n.parse::<u32>().is_ok()) {
                2
            } else {
                1
            };
            headless::bench_fractal(&args[skip.min(args.len())..], frames)
        }
        Some("--bench-suite-3d") => {
            let frames = match args.get(1) {
                Some(n) => n.parse().map_err(|_| format!("bad frame count: {n}"))?,
                None => 60,
            };
            headless::bench_suite_3d(frames)
        }
        Some("--desmos-script-3d") => {
            let path = args.get(1).ok_or("--desmos-script-3d needs a file name")?;
            std::fs::write(path, headless::desmos_script_3d()).map_err(|e| format!("{path}: {e}"))
        }
        Some("--desmos-script") => {
            let path = args.get(1).ok_or("--desmos-script needs a file name")?;
            std::fs::write(path, headless::desmos_script()).map_err(|e| format!("{path}: {e}"))
        }
        Some("--export-desmos") => {
            let path = args.get(1).ok_or("--export-desmos needs a file name")?;
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let (rows, view, _) = files::open_any(&text)?;
            let mut vp = graph_core::Viewport::new(1200.0, 800.0);
            if let Some(view) = view {
                view.apply(&mut vp);
            }
            let (state, warnings) = files::to_desmos(&rows, &vp, &files::space_of(&text));
            for w in warnings {
                eprintln!("warning: {w}");
            }
            println!("{state}");
            Ok(())
        }
        Some("--physics") => physics::cli(&args[1..]),
        Some("--practice") => {
            // Answers practice messages as the panel sends them, one JSON
            // object a line on stdin, with the scripts the app would run.
            let mut record = practice::empty();
            for line in std::io::stdin().lines() {
                let line = line.map_err(|e| e.to_string())?;
                if line.trim().is_empty() {
                    continue;
                }
                let msg: serde_json::Value =
                    serde_json::from_str(&line).map_err(|e| format!("bad JSON: {e}"))?;
                let script = match msg["type"].as_str() {
                    Some("practiceSave") => {
                        record = practice::tidy(&msg["record"]);
                        None
                    }
                    _ => practice::reply(&msg, &mut record),
                };
                println!("{}", script.unwrap_or_default());
            }
            Ok(())
        }
        Some("--dump-panel-html") => {
            let path = args.get(1).ok_or("--dump-panel-html needs a file name")?;
            // --mac: the page as the Mac build shows it.
            let html = if args.get(2).is_some_and(|a| a == "--mac") {
                ui::panel_html_for(true)
            } else {
                ui::panel_html()
            };
            std::fs::write(path, html).map_err(|e| format!("{path}: {e}"))
        }
        _ => run_gui(args),
    }
}

#[cfg(gui)]
fn run_gui(args: &[String]) -> Result<(), String> {
    let mut options = gui::Options::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--opaque-window" => options.opaque_window = true,
            "--smoke-test" => {
                let secs = rest.next().ok_or("--smoke-test needs seconds")?;
                let secs: f64 = secs.parse().map_err(|_| format!("bad seconds: {secs}"))?;
                let out = rest.next().ok_or("--smoke-test needs an output file")?;
                options.smoke_test = Some((std::time::Duration::from_secs_f64(secs), out.into()));
            }
            // A graph file, as when one is double-clicked.
            other if !other.starts_with("--") => options.open = Some(other.into()),
            other => return Err(format!("unknown argument: {other}\n\n{USAGE}")),
        }
    }
    gui::run(options)
}

#[cfg(not(gui))]
fn run_gui(_args: &[String]) -> Result<(), String> {
    Err(format!(
        "the calculator window runs on Windows and macOS only\n\n{USAGE}"
    ))
}

pub(crate) fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let (w, h) = s
        .split_once('x')
        .ok_or_else(|| format!("size must look like 1200x800, got {s}"))?;
    let parse = |v: &str| v.parse::<u32>().ok().filter(|v| (16..=8192).contains(v));
    match (parse(w), parse(h)) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err(format!("size must look like 1200x800, got {s}")),
    }
}
