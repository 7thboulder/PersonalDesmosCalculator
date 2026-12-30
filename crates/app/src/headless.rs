use crate::engine::Engine;
use crate::interact::Interaction;
use graph_core::scene::DESMOS_COLORS;
use graph_core::{build_scene, build_scene_cached, LineCache, TextAtlas, View3, Viewport};
use graph_expr::Mode;
use graph_render::{
    new_instance, render_offscreen, render_offscreen_3d, Area, Gpu, GraphRenderer, ShadingRenderer,
};
use serde_json::json;
use std::time::{Duration, Instant};

/// Rows as the panel would send them, cycling through Desmos's colors.
fn rows(latex: &[String]) -> serde_json::Value {
    let rows: Vec<_> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let c = DESMOS_COLORS[i % DESMOS_COLORS.len()];
            let hex = format!(
                "#{:02x}{:02x}{:02x}",
                (c[0] * 255.0).round() as u8,
                (c[1] * 255.0).round() as u8,
                (c[2] * 255.0).round() as u8
            );
            json!({"id": i, "latex": l, "color": hex})
        })
        .collect();
    serde_json::Value::Array(rows)
}

/// Graphs the given expressions (y = sin x by default) offscreen and saves a
/// PNG. Proves the GPU path works on a machine without opening a window.
///
/// `--select=N` among the rows selects row N (from 0), so its points of
/// interest show, and `--hover=X,Y` puts the mouse at that world point.
pub(crate) fn write_png(path: &str, width: u32, height: u32, pixels: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(pixels).map_err(|e| e.to_string())
}

/// Rows as a graph block keeps them, ready for the engine: numbered from 1,
/// with Desmos's colors for rows that have none.
pub fn block_rows(rows: &serde_json::Value) -> serde_json::Value {
    let mut out = Vec::new();
    for (i, r) in rows.as_array().into_iter().flatten().enumerate() {
        let mut r = r.clone();
        if !r.is_object() {
            continue;
        }
        if r["id"].as_u64().is_none() {
            r["id"] = json!(i + 1);
        }
        if r["color"].as_str().is_none() {
            let c = DESMOS_COLORS[i % DESMOS_COLORS.len()];
            r["color"] = json!(format!(
                "#{:02x}{:02x}{:02x}",
                (c[0] * 255.0).round() as u8,
                (c[1] * 255.0).round() as u8,
                (c[2] * 255.0).round() as u8
            ));
        }
        out.push(r);
    }
    serde_json::Value::Array(out)
}

/// A document's graph block drawn offscreen as a PNG: `rows` centred on
/// (`x`, `y`), `units` across, `width` x `height` pixels at `scale` (the
/// screen's pixels per CSS pixel, for line widths and labels).
#[allow(clippy::too_many_arguments)]
pub fn block_png(
    gpu: &Gpu,
    text: &mut TextAtlas,
    rows: &serde_json::Value,
    [x, y, units, y_scale]: [f64; 4],
    width: u32,
    height: u32,
    scale: f32,
    settings: graph_core::GridSettings,
) -> Result<Vec<u8>, String> {
    let (width, height) = (width.clamp(16, 4096), height.clamp(16, 4096));
    let mut vp = Viewport::new(width as f64, height as f64);
    vp.center = [x, y];
    if units.is_finite() && units > 0.0 {
        vp.units_per_px = units / width as f64;
    }
    let mut engine = Engine::default();
    engine.grid = settings;
    engine.update(&block_rows(rows));
    vp.log = engine.grid.log_axes();
    vp.y_scale = if vp.any_log() {
        y_scale
    } else {
        engine.axes.steps.y_scale()
    };
    let scene = engine.with_plot(&vp, scale, |plot| build_scene(&vp, scale, plot, text));
    let shadings = engine.shadings(
        vp.screen_to_paper(0.0, 0.0),
        [vp.units_per_px, vp.y_units_per_px()],
        vp.log,
        scale,
    );
    let fractals = engine.fractals(vp.to_world(0.0, 0.0), vp.units_per_px, (width, height));
    let pixels = render_offscreen(gpu, width, height, &scene, text, &shadings, &fractals);
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&pixels)
            .map_err(|e| e.to_string())?;
    }
    Ok(png_bytes)
}

/// A graph block the document asked for, `{rows, view: {x, y, w}, width,
/// height, scale}`, as a PNG data URL for an <img>.
pub fn block_image(
    gpu: &Gpu,
    text: &mut TextAtlas,
    ask: &serde_json::Value,
) -> Result<String, String> {
    let num = |v: &serde_json::Value, d: f64| v.as_f64().filter(|n| n.is_finite()).unwrap_or(d);
    let view = &ask["view"];
    let png = block_png(
        gpu,
        text,
        &ask["rows"],
        [
            num(&view["x"], 0.0),
            num(&view["y"], 0.0),
            num(&view["w"], 20.0),
            num(&view["ys"], 1.0),
        ],
        num(&ask["width"], 600.0) as u32,
        num(&ask["height"], 360.0) as u32,
        num(&ask["scale"], 1.0).clamp(0.5, 4.0) as f32,
        crate::files::settings_from(&ask["settings"]),
    )?;
    Ok(format!("data:image/png;base64,{}", crate::ui::base64(&png)))
}

pub fn render_png(path: &str, width: u32, height: u32, latex: &[String]) -> Result<(), String> {
    let gpu = Gpu::new(&new_instance(), None)?;
    let (pixels, summary) = render_pixels(&gpu, width, height, latex)?;
    write_png(path, width, height, &pixels)?;
    println!(
        "wrote {path} ({width}x{height}) on {}: {summary}",
        gpu.describe()
    );
    Ok(())
}

/// Draws what `--render-png` would, with the same arguments, and returns
/// the RGBA pixels and a line on how long the scene took to build.
pub fn render_pixels(
    gpu: &Gpu,
    width: u32,
    height: u32,
    latex: &[String],
) -> Result<(Vec<u8>, String), String> {
    let mut vp = Viewport::new(width as f64, height as f64);
    let flag = |name: &str| {
        latex
            .iter()
            .find_map(|l| l.strip_prefix(name).map(str::to_owned))
    };
    // --view=X,Y,WIDTH centres the graph on (X, Y), WIDTH units across.
    if let Some(view) = flag("--view=") {
        let parts: Vec<f64> = view.split(',').filter_map(|v| v.parse().ok()).collect();
        if let [x, y, w] = parts[..] {
            vp.center = [x, y];
            vp.units_per_px = w / width as f64;
        }
    }
    let select = flag("--select=").and_then(|n| n.parse::<u64>().ok());
    let hover = flag("--hover=").and_then(|xy| {
        let (x, y) = xy.split_once(',')?;
        Some([x.parse::<f64>().ok()?, y.parse::<f64>().ok()?])
    });
    let latex: Vec<String> = latex
        .iter()
        .filter(|l| !l.starts_with("--"))
        .cloned()
        .collect();
    let latex = &latex[..];
    let default = ["y=\\sin\\left(x\\right)".to_owned()];
    let latex = if latex.is_empty() {
        &default[..]
    } else {
        latex
    };
    // --open=FILE draws a saved graph or a Desmos state instead.
    let opened = match flag("--open=") {
        Some(file) => {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
            let (rows, _, _) = crate::files::open_any(&text)?;
            let mut rows = rows.as_array().cloned().unwrap_or_default();
            for (i, r) in rows.iter_mut().enumerate() {
                r["id"] = json!(i + 1);
            }
            Some((rows, crate::files::space_of(&text)))
        }
        None => None,
    };
    let three_d = flag("--3d").is_some() || opened.as_ref().is_some_and(|(_, s)| s.three_d);
    let mut engine = Engine::default();
    if three_d {
        engine.mode = Mode::ThreeD;
    }
    // --geometry draws as a geometry graph: points named.
    engine.geometry = !three_d
        && (flag("--geometry").is_some() || opened.as_ref().is_some_and(|(_, s)| s.geometry));
    // --polar draws the polar grid, --degrees reads angles in degrees.
    if let Some((_, space)) = &opened {
        engine.grid = space.settings.clone();
    }
    // --settings=JSON takes the wrench menu's settings as a file has them.
    if let Some(json) = flag("--settings=") {
        let value = serde_json::from_str(&json).map_err(|e| format!("--settings: {e}"))?;
        engine.grid = crate::files::settings_from(&value);
    }
    if flag("--polar").is_some() {
        engine.grid.polar = true;
    }
    if flag("--degrees").is_some() {
        engine.grid.degrees = true;
    }
    let (rows, latex): (serde_json::Value, Vec<String>) = match &opened {
        Some((rows, _)) => (
            serde_json::Value::Array(rows.clone()),
            rows.iter()
                .map(|r| r["latex"].as_str().unwrap_or("").to_owned())
                .collect(),
        ),
        None => (rows(latex), latex.to_vec()),
    };
    let latex = &latex[..];
    // --fractal=JSON gives every row those fractal colour settings.
    let mut rows = rows;
    if let Some(json) = flag("--fractal=") {
        let value: serde_json::Value =
            serde_json::from_str(&json).map_err(|e| format!("--fractal: {e}"))?;
        for r in rows.as_array_mut().into_iter().flatten() {
            r["fractal"] = value.clone();
        }
    }
    let results = engine.update(&rows);
    // The axis steps set y's scale; --fit zooms to the normal helper's bell.
    vp.y_scale = engine.axes.steps.y_scale();
    // Log axes start from the same stretch of the world, or from
    // --range=XMIN,XMAX,YMIN,YMAX.
    vp.set_log(engine.grid.log_axes());
    if let Some(range) = flag("--range=") {
        let r: Vec<f64> = range.split(',').filter_map(|v| v.parse().ok()).collect();
        if let [x0, x1, y0, y1] = r[..] {
            vp.show_range((x0, x1), (y0, y1));
        }
    }
    // --sim-time=T runs each PDE simulation T forward before drawing.
    if let Some(t) = flag("--sim-time=").and_then(|t| t.parse::<f64>().ok()) {
        for g in &engine.sims {
            if let Ok(mut sim) = g.sim.lock() {
                sim.run_for(t);
            }
        }
        for g in &engine.orbits {
            if let Ok(mut sim) = g.sim.lock() {
                // A time past the usual end works the run out that far.
                let (spec, end) = (sim.spec.clone(), sim.end.max(t));
                sim.update(&spec, end);
                sim.seek(t);
            }
        }
    }
    if let (Some(_), Some(normal)) = (flag("--fit"), engine.axes.normal) {
        let (center, units) = crate::axes::fit(normal, vp.y_scale, width as f64, height as f64);
        vp.center = center;
        vp.units_per_px = units;
    }
    // --deep-view=X,Y,WIDTH is extreme zoom's view: X and Y keep every
    // digit typed, and WIDTH may be as small as 1e-250.
    if let Some(view) = flag("--deep-view=") {
        let parts: Vec<&str> = view.split(',').collect();
        let [x, y, w] = parts[..] else {
            return Err("--deep-view=X,Y,WIDTH".into());
        };
        let upp = w
            .trim()
            .parse::<f64>()
            .map_err(|e| format!("--deep-view: {e}"))?
            / width as f64;
        engine.grid.extreme_zoom = true;
        engine.anchor = Some(
            crate::deep::Anchor::parse(x, y, crate::deep::bits_for(upp))
                .ok_or("--deep-view: X and Y must be numbers")?,
        );
        vp.extreme = true;
        vp.center = [0.0, 0.0];
        vp.units_per_px = upp;
    }
    for (l, r) in latex.iter().zip(results.as_array().into_iter().flatten()) {
        if let Some(e) = r["error"].as_str() {
            println!("{l}: {e}");
        }
    }
    let mut text = TextAtlas::system();
    if three_d {
        let mut view = View3::new(width as f64, height as f64);
        if let Some(saved) = opened.as_ref().and_then(|(_, s)| s.view) {
            saved.apply(&mut view);
        }
        // --camera=YAW,PITCH (radians) turns the box.
        if let Some((yaw, pitch)) = flag("--camera=").and_then(|c| {
            let (a, b) = c.split_once(',')?;
            Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))
        }) {
            view.yaw = yaw;
            view.pitch = pitch;
        }
        // --facing=top|front|side|default looks from one of the wrench
        // menu's views.
        if let Some(facing) = flag("--facing=").and_then(|f| graph_core::three::Facing::named(&f)) {
            view = view.facing(facing);
        }
        // --bounds=XMIN,XMAX,YMIN,YMAX,ZMIN,ZMAX sets the box's range.
        if let Some(b) = flag("--bounds=") {
            let b: Vec<f64> = b.split(',').filter_map(|v| v.parse().ok()).collect();
            for (axis, pair) in b.as_chunks::<2>().0.iter().take(3).enumerate() {
                view.set_bounds(axis, pair[0], pair[1]);
            }
        }
        // --scroll3d=N,PX,PY scrolls in N notches with the mouse at
        // (PX, PY), as the window does (toward a 3D fractal's surface).
        view.set_clip(engine.grid.clip_box);
        if let Some(s) = flag("--scroll3d=") {
            let v: Vec<f64> = s.split(',').filter_map(|v| v.parse().ok()).collect();
            if let [n, px, py] = v[..] {
                for _ in 0..n as usize {
                    let (at, factor) = engine.zoom_3d_target(&view, [px, py], 1.25);
                    view.zoom_about(at, [factor; 3]);
                }
                println!("scrolled to half {:?} centre {:?}", view.half, view.center);
            }
        }
        // --click=PX,PY clicks the graph there, showing the trace point;
        // --controls draws the corner buttons.
        let mut extra = Vec::new();
        if let Some([px, py]) = flag("--click=").and_then(|c| {
            let (a, b) = c.split_once(',')?;
            Some([a.parse::<f64>().ok()?, b.parse::<f64>().ok()?])
        }) {
            engine.with_frame_3d(&view, 1.0, &mut text, &[], |_, _, _| ());
            match crate::interact3::pick(&engine, &view, [px, py], 1.0) {
                Some(hit) => {
                    engine.selected = Some(hit.row);
                    let label = crate::interact3::trace_text(&view, hit.at);
                    println!("clicked row {} at {label}", hit.row);
                    let at = view.project(view.to_box(hit.at));
                    graph_core::scene::trace_mark_px(
                        [at[0] as f32, at[1] as f32],
                        [width as f32, height as f32],
                        1.0,
                        hit.color,
                        &label,
                        &mut text,
                        &mut extra,
                    );
                }
                None => println!("clicked nothing"),
            }
        }
        if flag("--controls").is_some() {
            graph_core::controls::draw_controls(
                width as f32,
                1.0,
                !view.is_home(),
                None,
                &mut extra,
            );
        }
        let start = Instant::now();
        let mut build = Duration::ZERO;
        let pixels = engine.with_frame_3d(&view, 1.0, &mut text, &extra, |frame, overlay, text| {
            build = start.elapsed();
            render_offscreen_3d(gpu, width, height, frame, overlay, text)
        });
        let summary = format!("surfaces built in {:.2} ms", build.as_secs_f64() * 1000.0);
        return Ok((pixels, summary));
    }

    let start = Instant::now();
    engine.selected = select;
    let mut interact = Interaction::default();
    if let Some([x, y]) = hover {
        interact.moved(&engine, &vp, vp.to_screen(x, y));
    }
    let marks = interact.marks(&engine, &vp);
    // Extreme zoom's deep views show only fractals.
    let scene = if engine.anchor.is_some() {
        graph_core::Scene {
            vertices: Vec::new(),
            grid_after: 0,
            shade_after: 0,
        }
    } else {
        engine.with_plot_marks(&vp, 1.0, &marks, |plot| {
            build_scene(&vp, 1.0, plot, &mut text)
        })
    };
    let build = start.elapsed();
    let shadings = engine.shadings(
        vp.screen_to_paper(0.0, 0.0),
        [vp.units_per_px, vp.y_units_per_px()],
        vp.log,
        1.0,
    );
    let fractals = engine.fractals(vp.to_world(0.0, 0.0), vp.units_per_px, (width, height));
    let pixels = render_offscreen(gpu, width, height, &scene, &text, &shadings, &fractals);
    let summary = format!(
        "{} vertices built in {:.2} ms",
        scene.vertices.len(),
        build.as_secs_f64() * 1000.0
    );
    Ok((pixels, summary))
}

/// Expressions for the slider benchmark: a mix of smooth curves, asymptotes,
/// an x = g(y) curve and a function, all depending on the slider `a`.
const BENCH_ROWS: &[&str] = &[
    "a=1",
    "y=a\\sin\\left(x\\right)",
    "y=x^2-a",
    "y=\\frac{1}{x-a}",
    "y=\\tan\\left(ax\\right)",
    "x=\\cos\\left(ay\\right)+a",
    "f\\left(x\\right)=\\sqrt{\\left|x\\right|}\\cdot a",
    "y=f\\left(x\\right)-3",
    "y=\\operatorname{floor}\\left(x+a\\right)",
];

/// Frame budget at 60 frames per second.
const BUDGET: Duration = Duration::from_micros(16_667);

/// Frames a benchmark draws on a software or virtual adapter. Each one
/// costs a few hundred milliseconds of per-pixel shading there that isn't
/// judged, so a few are enough for the app's own times (the slider sweep
/// still times every one of its positions without drawing).
const SOFTWARE_FRAMES: u32 = 10;

/// The implicit benchmark set: the graphs Phase 2 is judged on, from a
/// plain conic to curves that fold across the whole view. Each is timed on
/// its own, then all of them together.
const IMPLICIT_ROWS: &[(&str, &str)] = &[
    ("circle", "x^2+y^2=25"),
    ("rotated ellipse", "x^2+xy+y^2=9"),
    ("hyperbola", "x^2-y^2=4"),
    (
        "lemniscate",
        "\\left(x^2+y^2\\right)^2=50\\left(x^2-y^2\\right)",
    ),
    ("folium", "x^3+y^3=6xy"),
    ("diamond", "\\left|x\\right|+\\left|y\\right|=5"),
    (
        "dense waves",
        "\\sin\\left(xy\\right)=\\cos\\left(x\\right)",
    ),
    (
        "tangent grid",
        "\\tan\\left(x\\right)=\\tan\\left(y\\right)",
    ),
    ("shaded disc", "x^2+y^2<16"),
    ("shaded parabola", "y>x^2-4"),
    ("shaded band", "\\sin\\left(x\\right)>y"),
];

/// Times the implicit benchmark set: each graph on its own, then every one
/// at once, then a slider drag that moves all of them. Every measurement is
/// a whole frame, from re-reading the rows to the GPU finishing its work.
/// Whether the adapter's drawing times say nothing about a real graphics
/// card: a software rasterizer (WARP, llvmpipe) or a virtual machine's GPU
/// (the "Apple Paravirtual device" on GitHub's Mac runners), whose frames
/// the host draws. Benchmarks there judge only the app's own work.
fn emulated_gpu(gpu: &Gpu) -> bool {
    let info = gpu.adapter.get_info();
    matches!(
        info.device_type,
        wgpu::DeviceType::Cpu | wgpu::DeviceType::VirtualGpu
    ) || info.name.contains("Paravirtual")
}

pub fn bench_implicit(width: u32, height: u32, frames: u32) -> Result<(), String> {
    let gpu = Gpu::new(&new_instance(), None)?;
    let mut frame = Frame::new(&gpu, width, height)?;
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    // A software adapter rasterizes every pixel on the CPU, so its times
    // say nothing about a real graphics card; there only the app's own work
    // is judged, and the per-pixel times are printed for information.
    let software = emulated_gpu(&gpu);
    let frames = if software {
        frames.min(SOFTWARE_FRAMES)
    } else {
        frames
    };
    println!(
        "implicit benchmark on {} at {width}x{height}, {frames} frames each{}",
        gpu.describe(),
        if software {
            "\nsoftware or virtual adapter: judging the app's own work, not the per-pixel shading"
        } else {
            ""
        }
    );

    let run = |name: &str, latex: &[String], frame: &mut Frame| -> Result<Duration, String> {
        let mut cpu = Vec::with_capacity(frames as usize);
        let mut total = Vec::with_capacity(frames as usize);
        for i in 0..frames {
            // Nudge the view every frame so nothing can be cached away.
            let nudge = 1.0 + 0.001 * (i % 2) as f64;
            let (c, t) = frame.draw(&gpu, &rows(latex), nudge)?;
            cpu.push(c);
            total.push(t);
        }
        cpu.sort();
        total.sort();
        let (c, t) = (cpu[cpu.len() / 2], total[total.len() / 2]);
        println!(
            "  {name:<16} {:>7.2} ms   (app {:>6.2} ms, drawing {:>7.2} ms)",
            ms(t),
            ms(c),
            ms(t - c)
        );
        Ok(if software { c } else { t })
    };

    // An empty graph first: everything below includes this much.
    run("empty graph", &[], &mut frame)?;
    let mut worst = Duration::ZERO;
    let mut worst_name = String::new();
    for (name, latex) in IMPLICIT_ROWS {
        let judged = run(name, &[latex.to_string()], &mut frame)?;
        if judged > worst {
            worst = judged;
            worst_name = name.to_string();
        }
    }
    let all: Vec<String> = IMPLICIT_ROWS.iter().map(|(_, l)| l.to_string()).collect();
    let together = run("all together", &all, &mut frame)?;

    // A slider every graph depends on, dragged across its range.
    let mut cpu = Vec::with_capacity(frames as usize);
    let mut total = Vec::with_capacity(frames as usize);
    let mut animated: Vec<String> = vec![String::new()];
    animated.extend(IMPLICIT_ROWS.iter().map(|(_, l)| format!("a{l}")));
    for i in 0..frames {
        animated[0] = format!("a={:.3}", 0.5 + 1.5 * i as f64 / frames.max(2) as f64);
        let (c, t) = frame.draw(&gpu, &rows(&animated), 1.0)?;
        cpu.push(c);
        total.push(t);
    }
    cpu.sort();
    total.sort();
    let (drag_cpu, drag_total) = (cpu[cpu.len() / 2], total[total.len() / 2]);
    println!(
        "  {:<16} {:>7.2} ms   (app {:>6.2} ms, drawing {:>7.2} ms)",
        "slider drag",
        ms(drag_total),
        ms(drag_cpu),
        ms(drag_total - drag_cpu)
    );
    let drag = if software { drag_cpu } else { drag_total };

    let slowest = worst.max(together).max(drag);
    let pass = slowest <= BUDGET;
    println!(
        "slowest single graph: {worst_name} at {:.2} ms; all {} at once {:.2} ms; \
         slider drag {:.2} ms; budget {:.2} ms\n{}",
        ms(worst),
        IMPLICIT_ROWS.len(),
        ms(together),
        ms(drag),
        ms(BUDGET),
        if pass {
            "BENCHMARK PASSED"
        } else {
            "BENCHMARK FAILED"
        }
    );
    if pass {
        Ok(())
    } else {
        Err(format!(
            "the implicit set misses 60 fps ({:.2} ms)",
            ms(slowest)
        ))
    }
}

/// An offscreen target that draws one frame of given rows, the way the
/// window does, and waits for the GPU to finish.
struct Frame {
    renderer: GraphRenderer,
    shader: ShadingRenderer,
    view: wgpu::TextureView,
    text: TextAtlas,
    engine: Engine,
    size: (u32, u32),
}

impl Frame {
    fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Frame, String> {
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bench target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Ok(Frame {
            renderer: GraphRenderer::new(gpu, format),
            shader: ShadingRenderer::new(gpu),
            view: texture.create_view(&Default::default()),
            text: TextAtlas::system(),
            engine: Engine::default(),
            size: (width, height),
        })
    }

    /// Analyses the rows, builds the scene and renders it. Returns the time
    /// the app itself took and the time the whole frame took, GPU included.
    fn draw(
        &mut self,
        gpu: &Gpu,
        rows: &serde_json::Value,
        zoom: f64,
    ) -> Result<(Duration, Duration), String> {
        let (width, height) = self.size;
        let mut vp = Viewport::new(width as f64, height as f64);
        vp.zoom_at(width as f64 / 2.0, height as f64 / 2.0, zoom);
        let start = Instant::now();
        self.engine.update(rows);
        let text = &mut self.text;
        let scene = self
            .engine
            .with_plot(&vp, 1.0, |plot| build_scene(&vp, 1.0, plot, text));
        let shadings = self.engine.shadings(
            vp.screen_to_paper(0.0, 0.0),
            [vp.units_per_px, vp.y_units_per_px()],
            vp.log,
            1.0,
        );
        let fractals = self
            .engine
            .fractals(vp.to_world(0.0, 0.0), vp.units_per_px, self.size);
        let cpu = start.elapsed();
        self.renderer.draw_scene(
            gpu,
            &self.view,
            self.size,
            Area {
                x: 0,
                y: 0,
                width,
                height,
            },
            &scene,
            &self.text,
            &shadings,
            &fractals,
            &mut self.shader,
        );
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        Ok((cpu, start.elapsed()))
    }
}

/// Simulates dragging the slider `a` across its range, one frame per step:
/// each frame re-analyzes every row (as a drag does), rebuilds the scene and
/// renders it on the GPU, waiting for the GPU to finish. Passes when 95% of
/// frames fit in the 60 fps budget.
pub fn bench_sliders(width: u32, height: u32, frames: u32) -> Result<(), String> {
    let gpu = Gpu::new(&new_instance(), None)?;
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let mut renderer = GraphRenderer::new(&gpu, format);
    let mut shader = ShadingRenderer::new(&gpu);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let area = Area {
        x: 0,
        y: 0,
        width,
        height,
    };
    let vp = Viewport::new(width as f64, height as f64);
    let mut text = TextAtlas::system();
    let mut engine = Engine::default();
    let mut latex: Vec<String> = BENCH_ROWS.iter().map(|s| s.to_string()).collect();
    // A software rasterizer (WARP on CI runners, llvmpipe) draws on the
    // CPU, so it draws only a few frames; every slider position is still
    // timed below, without drawing.
    let software = emulated_gpu(&gpu);
    let drawn = if software {
        frames.min(SOFTWARE_FRAMES)
    } else {
        frames
    };

    let mut times = Vec::with_capacity(drawn as usize);
    let (mut cpu, mut gpu_time) = (Duration::ZERO, Duration::ZERO);
    let mut cpu_times = Vec::with_capacity(drawn as usize);
    let mut vertices_seen = 0;
    for i in 0..drawn {
        let a = -10.0 + 20.0 * i as f64 / drawn.max(2) as f64;
        latex[0] = format!("a={a:.2}");
        let start = Instant::now();
        engine.update(&rows(&latex));
        let scene = engine.with_plot(&vp, 1.0, |plot| build_scene(&vp, 1.0, plot, &mut text));
        let built = start.elapsed();
        let shadings = engine.shadings(
            vp.screen_to_paper(0.0, 0.0),
            [vp.units_per_px, vp.y_units_per_px()],
            vp.log,
            1.0,
        );
        let fractals = engine.fractals(vp.to_world(0.0, 0.0), vp.units_per_px, (width, height));
        renderer.draw_scene(
            &gpu,
            &view,
            (width, height),
            area,
            &scene,
            &text,
            &shadings,
            &fractals,
            &mut shader,
        );
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        let total = start.elapsed();
        cpu += built;
        cpu_times.push(built);
        gpu_time += total - built;
        times.push(total);
        vertices_seen = vertices_seen.max(scene.vertices.len());
    }

    times.sort();
    cpu_times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let avg = times.iter().sum::<Duration>() / times.len().max(1) as u32;
    let p95 = times[(times.len() * 95 / 100).min(times.len() - 1)];
    let max = *times.last().unwrap_or(&Duration::ZERO);
    // A software adapter rasterizes on the CPU, so its GPU time says
    // nothing about a real graphics card. There the check is on the app's
    // own work: analysis and scene building.
    if software {
        // The software rasterizer shares the CPU with the app, so analysis
        // and building are timed again on their own, with no frames being
        // drawn alongside them. Shared CI runners stall now and then, so each
        // frame is timed in three fresh passes and keeps its fastest time: a
        // frame that is really slow is slow every time.
        let mut best = vec![Duration::MAX; frames as usize];
        for _ in 0..3 {
            let mut engine = Engine::default();
            for (i, best) in best.iter_mut().enumerate() {
                let a = -10.0 + 20.0 * i as f64 / frames.max(2) as f64;
                latex[0] = format!("a={a:.2}");
                let start = Instant::now();
                engine.update(&rows(&latex));
                let scene =
                    engine.with_plot(&vp, 1.0, |plot| build_scene(&vp, 1.0, plot, &mut text));
                *best = (*best).min(start.elapsed());
                std::hint::black_box(scene);
            }
        }
        cpu_times = best;
        cpu_times.sort();
    }
    let cpu_p95 = cpu_times[(cpu_times.len() * 95 / 100).min(cpu_times.len() - 1)];
    let judged = if software { cpu_p95 } else { p95 };
    let pass = judged <= BUDGET;
    println!(
        "slider benchmark on {}: {drawn} frames drawn at {width}x{height}, {frames} slider positions, {} rows, up to {vertices_seen} vertices\n\
         average {:.2} ms (analyze and build {:.2} ms, GPU {:.2} ms), 95th percentile {:.2} ms, \
         worst {:.2} ms (budget {:.2} ms)\n{}{}",
        gpu.describe(),
        BENCH_ROWS.len(),
        ms(avg),
        ms(cpu / drawn.max(1)),
        ms(gpu_time / drawn.max(1)),
        ms(p95),
        ms(max),
        ms(BUDGET),
        if software {
            format!(
                "software or virtual adapter: judging analyze and build only (95th percentile {:.2} ms)\n",
                ms(cpu_p95)
            )
        } else {
            String::new()
        },
        if pass { "BENCHMARK PASSED" } else { "BENCHMARK FAILED" }
    );
    if pass {
        Ok(())
    } else {
        Err("slider drag misses 60 fps".into())
    }
}

/// Opens a graph (a saved graph or a Desmos graph state), then runs its
/// ticker `ticks` times as the panel would: each run's updates rewrite their
/// rows, and the next run sees the new values. Times the app's own work per
/// tick (analysis and scene building) against the ticker's step.
pub fn bench_ticker(path: &str, ticks: u32) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let (rows, view, _) = crate::files::open_any(&text)?;
    let mut rows = rows.as_array().cloned().unwrap_or_default();
    for (i, r) in rows.iter_mut().enumerate() {
        r["id"] = json!(i + 1);
    }
    let ticker = rows
        .iter()
        .position(|r| r.get("ticker").is_some())
        .ok_or("this graph has no ticker")?;
    let step: f64 = rows[ticker]["ticker"]["step"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let mut vp = Viewport::new(1600.0, 1000.0);
    if let Some(view) = view {
        view.apply(&mut vp);
    }
    let mut text = TextAtlas::system();
    let mut engine = Engine::default();
    let mut times = Vec::with_capacity(ticks as usize);
    let mut analysis = Duration::ZERO;
    for _ in 0..ticks {
        let start = Instant::now();
        let reply = engine.update(&serde_json::Value::Array(rows.clone()));
        analysis += start.elapsed();
        engine.with_plot(&vp, 1.0, |plot| build_scene(&vp, 1.0, plot, &mut text));
        times.push(start.elapsed());
        if let Some(e) = reply[ticker]["error"].as_str() {
            return Err(format!("the ticker failed: {e}"));
        }
        for u in reply[ticker]["updates"].as_array().into_iter().flatten() {
            let Some(r) = rows.iter_mut().find(|r| r["id"] == u["row"]) else {
                continue;
            };
            if r.get("matrix").is_some() && u.get("cells").is_some() {
                r["matrix"] = u["cells"].clone();
                continue;
            }
            let latex = r["latex"].as_str().unwrap_or("");
            if let Some(eq) = latex.find('=') {
                r["latex"] = json!(format!(
                    "{}={}",
                    &latex[..eq],
                    u["latex"].as_str().unwrap_or("")
                ));
            }
        }
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let first = times.first().copied().unwrap_or_default();
    let mut rest: Vec<Duration> = times.iter().skip(1).copied().collect();
    rest.sort();
    let avg = rest.iter().sum::<Duration>() / rest.len().max(1) as u32;
    let max = rest.last().copied().unwrap_or_default();
    println!(
        "{ticks} ticks: first {:.1} ms, then average {:.1} ms, worst {:.1} ms (step {step} ms); \
         analysis {:.1} ms a tick on average",
        ms(first),
        ms(avg),
        ms(max),
        ms(analysis) / f64::from(ticks.max(1)),
    );
    Ok(())
}

/// Graphs for comparing with Desmos, kept as Desmos states so the same file
/// opens in both. Each has a slider `a` (id "a") from 0 to 3.
pub const SUITE: &[(&str, &str)] = &[
    ("curves", include_str!("../../../bench/curves.json")),
    ("sums", include_str!("../../../bench/sums.json")),
    ("implicit", include_str!("../../../bench/implicit.json")),
    ("shading", include_str!("../../../bench/shading.json")),
    ("points", include_str!("../../../bench/points.json")),
    ("parametric", include_str!("../../../bench/parametric.json")),
    ("polar", include_str!("../../../bench/polar.json")),
];

/// Times zooming into a fractal: at each depth, `frames` frames each 5%
/// deeper than the last toward a point of the Mandelbrot set's seahorse
/// valley, drawn as the window draws a view that keeps changing (one
/// sample a pixel). Below 1e-14 a pixel goes by extreme zoom's anchor.
/// `rows` are the graph's rows (LaTeX); none means mandelbrot().
pub fn bench_fractal(rows: &[String], frames: u32) -> Result<(), String> {
    // A point on the set's edge to 60 digits, in the seahorse valley, or
    // GRAPHCALC_FRACTAL_AT=X,Y.
    let at = std::env::var("GRAPHCALC_FRACTAL_AT").unwrap_or_else(|_| {
        "-0.7436438870371587047521915061146980611600132784582211524365859,0.131825904205311970493132056385139".into()
    });
    let (x_text, y_text) = at.split_once(',').ok_or("GRAPHCALC_FRACTAL_AT=X,Y")?;
    let (x_at, y_at) = (x_text.trim(), y_text.trim());
    let size = std::env::var("GRAPHCALC_SIZE").unwrap_or_default();
    let (width, height) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
        .filter(|&(w, h): &(u32, u32)| w > 0 && h > 0)
        .unwrap_or((800, 500));
    let gpu = Gpu::new(&new_instance(), None)?;
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let mut renderer = GraphRenderer::new(&gpu, format);
    let mut shader = ShadingRenderer::new(&gpu);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("fractal bench target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let area = Area {
        x: 0,
        y: 0,
        width,
        height,
    };
    let text = TextAtlas::system();
    let latex: Vec<String> = if rows.is_empty() {
        vec!["\\operatorname{mandelbrot}\\left(\\right)".into()]
    } else {
        rows.to_vec()
    };
    let rows: Vec<serde_json::Value> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| json!({ "id": i + 1, "latex": l }))
        .collect();
    let mut engine = Engine::default();
    engine.update(&serde_json::Value::Array(rows));
    engine.grid.extreme_zoom = true;
    // GRAPHCALC_DRAFT=0 draws every sample, as once the view stops.
    engine.fractal_draft = std::env::var("GRAPHCALC_DRAFT").map_or(true, |v| v != "0");
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    println!(
        "fractal zoom on {} at {width}x{height}, {frames} frames a depth (ms a frame)",
        gpu.describe()
    );
    println!("{:>8} {:>8} {:>8} {:>8}", "width", "cpu", "frame", "worst");
    let empty = graph_core::Scene {
        vertices: Vec::new(),
        grid_after: 0,
        shade_after: 0,
    };
    let [x, y] = [
        x_at.parse::<f64>().unwrap_or(0.0),
        y_at.parse::<f64>().unwrap_or(0.0),
    ];
    // GRAPHCALC_DEPTHS=4,1e-6 picks the depths.
    let depths: Vec<f64> = std::env::var("GRAPHCALC_DEPTHS")
        .ok()
        .map(|d| d.split(',').filter_map(|v| v.trim().parse().ok()).collect())
        .filter(|d: &Vec<f64>| !d.is_empty())
        .unwrap_or_else(|| vec![4.0, 1e-2, 1e-4, 1e-6, 1e-9, 1e-13, 1e-20, 1e-30]);
    let first = depths[0];
    for depth in depths.iter().copied() {
        let (mut cpu, mut total, mut worst) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
        for i in 0..frames {
            let w = depth * 0.95f64.powi(i as i32);
            let mut vp = Viewport::new(width as f64, height as f64);
            vp.units_per_px = w / width as f64;
            if vp.units_per_px < crate::deep::ANCHOR_BELOW {
                // The anchor stays put while the view zooms, as in the window.
                let keep = engine
                    .anchor
                    .as_ref()
                    .is_some_and(|a| a.bits() >= crate::deep::bits_for(vp.units_per_px));
                if !keep {
                    engine.anchor = crate::deep::Anchor::parse(
                        x_at,
                        y_at,
                        crate::deep::bits_for(vp.units_per_px),
                    );
                }
                vp.extreme = true;
                vp.center = [0.0, 0.0];
            } else {
                engine.anchor = None;
                vp.center = [x, y];
            }
            let start = Instant::now();
            let fractals = engine.fractals(vp.to_world(0.0, 0.0), vp.units_per_px, (width, height));
            let c = start.elapsed();
            renderer.draw_scene(
                &gpu,
                &target,
                (width, height),
                area,
                &empty,
                &text,
                &[],
                &fractals,
                &mut shader,
            );
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| e.to_string())?;
            let t = start.elapsed();
            // The first frame builds the shaders.
            if depth == first && i == 0 {
                continue;
            }
            cpu += c;
            total += t;
            worst = worst.max(t);
        }
        let n = if depth == first { frames - 1 } else { frames }.max(1);
        println!(
            "{:>8.0e} {:>8.2} {:>8.1} {:>8.1}",
            depth,
            ms(cpu / n),
            ms(total / n),
            ms(worst)
        );
    }
    Ok(())
}

/// Times each suite graph as bench/desmos-bench.js times it in Desmos:
/// opening it, then `frames` frames each of moving slider `a`, panning and
/// zooming. A frame is the app's own work (analysis and scene building)
/// plus drawing on the GPU and waiting for it.
pub fn bench_suite(frames: u32) -> Result<(), String> {
    // GRAPHCALC_SIZE=260x540 matches the graph size Desmos printed.
    let size = std::env::var("GRAPHCALC_SIZE").unwrap_or_default();
    let (width, height) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
        .filter(|&(w, h): &(u32, u32)| w > 0 && h > 0)
        .unwrap_or((1600, 1000));
    let gpu = Gpu::new(&new_instance(), None)?;
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let mut renderer = GraphRenderer::new(&gpu, format);
    let mut shader = ShadingRenderer::new(&gpu);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("suite target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let area = Area {
        x: 0,
        y: 0,
        width,
        height,
    };
    let mut text = TextAtlas::system();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let software = emulated_gpu(&gpu);
    println!(
        "suite on {} at {width}x{height}, {frames} frames each (ms; cpu = analysis and scene building)",
        gpu.describe()
    );
    println!(
        "{:<11} {:>8} {:>13} {:>13} {:>13}",
        "graph", "open", "slider", "pan", "zoom"
    );
    // GRAPHCALC_SUITE=curves,points runs only those graphs.
    let only = std::env::var("GRAPHCALC_SUITE").unwrap_or_default();
    let mut like_desmos = Vec::new();
    for (name, state) in SUITE {
        if !only.is_empty() && !only.split(',').any(|o| o.trim() == *name) {
            continue;
        }
        let (rows, view, _) = crate::files::open_any(state)?;
        let mut rows = rows.as_array().cloned().unwrap_or_default();
        for (i, r) in rows.iter_mut().enumerate() {
            r["id"] = json!(i + 1);
        }
        let slider = rows
            .iter()
            .position(|r| r["latex"].as_str().is_some_and(|l| l.starts_with("a=")))
            .ok_or(format!("{name} has no slider a"))?;
        let fresh_view = || {
            let mut vp = Viewport::new(width as f64, height as f64);
            if let Some(v) = &view {
                v.apply(&mut vp);
            }
            vp
        };

        // Opening: a fresh engine analyzes every row and builds the scene.
        let mut open = Duration::MAX;
        for _ in 0..3 {
            let vp = fresh_view();
            let start = Instant::now();
            let mut engine = Engine::default();
            engine.update(&serde_json::Value::Array(rows.clone()));
            std::hint::black_box(
                engine.with_plot(&vp, 1.0, |plot| build_scene(&vp, 1.0, plot, &mut text)),
            );
            open = open.min(start.elapsed());
        }

        let mut engine = Engine::default();
        engine.update(&serde_json::Value::Array(rows.clone()));
        // As in the app, lines carry over from frame to frame.
        let mut lines = LineCache::default();
        let mut frame = |engine: &mut Engine,
                         vp: &Viewport,
                         update: Option<&[serde_json::Value]>| {
            let start = Instant::now();
            if let Some(rows) = update {
                engine.update(&serde_json::Value::Array(rows.to_vec()));
            }
            let scene = engine.with_plot(vp, 1.0, |plot| {
                build_scene_cached(vp, 1.0, plot, &mut text, &mut lines)
            });
            let shadings = engine.shadings(
                vp.screen_to_paper(0.0, 0.0),
                [vp.units_per_px, vp.y_units_per_px()],
                vp.log,
                1.0,
            );
            let fractals = engine.fractals(vp.to_world(0.0, 0.0), vp.units_per_px, (width, height));
            let cpu = start.elapsed();
            renderer.draw_scene(
                &gpu,
                &target,
                (width, height),
                area,
                &scene,
                &text,
                &shadings,
                &fractals,
                &mut shader,
            );
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| e.to_string())?;
            Ok::<_, String>((cpu, start.elapsed()))
        };
        let mut run = |engine: &mut Engine,
                       each: &mut dyn FnMut(
            u32,
            &mut Viewport,
            &mut Vec<serde_json::Value>,
        ) -> bool| {
            let mut vp = fresh_view();
            let mut rows = rows.clone();
            let (mut cpu, mut total) = (Duration::ZERO, Duration::ZERO);
            for i in 0..frames {
                let changed = each(i, &mut vp, &mut rows);
                let (c, t) = frame(engine, &vp, changed.then_some(&rows[..]))?;
                cpu += c;
                total += t;
            }
            let n = frames.max(1);
            Ok::<_, String>((cpu / n, total / n))
        };
        // An unchanged frame, which bench/desmos-bench.js takes off every
        // Desmos time (as the cost of a screenshot of an unchanged graph).
        let still_t = run(&mut engine, &mut |_, _, _| false)?;
        let slider_t = run(&mut engine, &mut |i, _, rows| {
            let a = 0.5 + 2.0 * f64::from(i) / f64::from(frames.max(1));
            rows[slider]["latex"] = json!(format!("a={a:.4}"));
            true
        })?;
        engine.update(&serde_json::Value::Array(rows.clone()));
        let pan_t = run(&mut engine, &mut |_, vp, _| {
            vp.pan_px(-4.0, 0.0);
            false
        })?;
        let zoom_t = run(&mut engine, &mut |_, vp, _| {
            vp.zoom_at(width as f64 / 2.0, height as f64 / 2.0, 1.0 / 1.01);
            false
        })?;
        let cell = |(cpu, total): (Duration, Duration)| {
            if software {
                format!("{:.1} cpu", ms(cpu))
            } else {
                format!("{:.1} ({:.1})", ms(total), ms(cpu))
            }
        };
        println!(
            "{:<11} {:>8.1} {:>13} {:>13} {:>13}",
            name,
            ms(open),
            cell(slider_t),
            cell(pan_t),
            cell(zoom_t)
        );
        let less = |(_, total): (Duration, Duration)| ms(total.saturating_sub(still_t.1));
        like_desmos.push(format!(
            "{:<11} {:>8.1} {:>13.1} {:>13.1} {:>13.1}   (unchanged frame {:.1})",
            name,
            ms(open),
            less(slider_t),
            less(pan_t),
            less(zoom_t),
            ms(still_t.1)
        ));
    }
    if !software {
        println!("\nless an unchanged frame, as bench/desmos-bench.js measures Desmos:");
        for line in &like_desmos {
            println!("{line}");
        }
    }
    if software {
        println!("software adapter: only the app's own (cpu) time is shown");
    } else {
        println!("frame times are total (cpu in brackets)");
    }
    Ok(())
}

/// The 3D graphs for comparing with Desmos 3D, kept as its states. Each
/// has a slider `a` (id "a") from 0 to 3.
pub const SUITE_3D: &[(&str, &str)] = &[
    ("surface", include_str!("../../../bench/3d/surface.json")),
    ("implicit", include_str!("../../../bench/3d/implicit.json")),
    (
        "uvsurface",
        include_str!("../../../bench/3d/uvsurface.json"),
    ),
    ("solids", include_str!("../../../bench/3d/solids.json")),
    ("curves3d", include_str!("../../../bench/3d/curves3d.json")),
];

/// Times each 3D suite graph as bench/desmos-3d-bench.js times it in
/// Desmos 3D: opening it, then `frames` frames each of moving slider `a`,
/// turning the box and zooming. Moving the slider rebuilds every mesh;
/// turning and zooming in only reuses them.
pub fn bench_suite_3d(frames: u32) -> Result<(), String> {
    let (width, height) = (1600u32, 1000u32);
    let gpu = Gpu::new(&new_instance(), None)?;
    let format = wgpu::TextureFormat::Bgra8UnormSrgb;
    let mut renderer = GraphRenderer::new(&gpu, format);
    let mut three = renderer.renderer_3d(&gpu);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("3d suite target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let area = Area {
        x: 0,
        y: 0,
        width,
        height,
    };
    let mut text = TextAtlas::system();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let software = emulated_gpu(&gpu);
    println!(
        "3d suite on {} at {width}x{height}, {frames} frames each (ms; cpu = analysis and meshes)",
        gpu.describe()
    );
    println!(
        "{:<11} {:>8} {:>13} {:>13} {:>13} {:>13}",
        "graph", "open", "slider", "settle", "turn", "zoom"
    );
    let only = std::env::var("GRAPHCALC_SUITE").unwrap_or_default();
    for (name, state) in SUITE_3D {
        if !only.is_empty() && !only.split(',').any(|o| o.trim() == *name) {
            continue;
        }
        let (rows, _, _) = crate::files::open_any(state)?;
        let mut rows = rows.as_array().cloned().unwrap_or_default();
        for (i, r) in rows.iter_mut().enumerate() {
            r["id"] = json!(i + 1);
        }
        let slider = rows
            .iter()
            .position(|r| r["latex"].as_str().is_some_and(|l| l.starts_with("a=")))
            .ok_or(format!("{name} has no slider a"))?;
        let fresh_view = || View3::new(width as f64, height as f64);
        let new_engine = || {
            let mut engine = Engine::default();
            engine.mode = Mode::ThreeD;
            engine
        };
        let mut frame =
            |engine: &mut Engine, view: &View3, update: Option<&[serde_json::Value]>| {
                let start = Instant::now();
                if let Some(rows) = update {
                    engine.update(&serde_json::Value::Array(rows.to_vec()));
                }
                let mut cpu = Duration::ZERO;
                engine.with_frame_3d(view, 1.0, &mut text, &[], |frame, overlay, text| {
                    cpu = start.elapsed();
                    renderer.draw_3d(
                        &gpu,
                        &target,
                        (width, height),
                        area,
                        frame,
                        overlay,
                        text,
                        &mut three,
                    );
                });
                gpu.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|e| e.to_string())?;
                Ok::<_, String>((cpu, start.elapsed()))
            };
        // Opening: a fresh engine analyzes every row and builds every mesh.
        let mut open = Duration::MAX;
        for _ in 0..3 {
            let mut engine = new_engine();
            let rows = rows.clone();
            open = open.min(frame(&mut engine, &fresh_view(), Some(&rows))?.1);
        }
        let mut engine = new_engine();
        engine.update(&serde_json::Value::Array(rows.clone()));
        let mut run = |engine: &mut Engine,
                       each: &mut dyn FnMut(
            u32,
            &mut View3,
            &mut Vec<serde_json::Value>,
        ) -> bool| {
            let mut view = fresh_view();
            let mut rows = rows.clone();
            let (mut cpu, mut total) = (Duration::ZERO, Duration::ZERO);
            for i in 0..frames {
                let changed = each(i, &mut view, &mut rows);
                let (c, t) = frame(engine, &view, changed.then_some(&rows[..]))?;
                cpu += c;
                total += t;
            }
            let n = frames.max(1);
            Ok::<_, String>((cpu / n, total / n))
        };
        // Dragging a slider or zooming changes the graph frame after
        // frame, so the app drafts surfaces then (Engine::mesh_draft), and
        // meshes them in full once it stops: "settle" is that last frame.
        engine.mesh_draft = true;
        let slider_t = run(&mut engine, &mut |i, _, rows| {
            let a = 0.5 + 2.0 * f64::from(i) / f64::from(frames.max(1));
            rows[slider]["latex"] = json!(format!("a={a:.4}"));
            true
        })?;
        engine.mesh_draft = false;
        engine.update(&serde_json::Value::Array(rows.clone()));
        let turn_t = run(&mut engine, &mut |_, view, _| {
            view.turn_px(4.0, 0.0);
            false
        })?;
        engine.mesh_draft = true;
        let zoom_t = run(&mut engine, &mut |_, view, _| {
            view.zoom(1.0 / 1.01);
            false
        })?;
        engine.mesh_draft = false;
        // Let go of the slider: its last value, meshed in full.
        let mut last = rows.clone();
        last[slider]["latex"] = json!("a=2.5");
        let settle_t = frame(&mut engine, &fresh_view(), Some(&last))?;
        let cell = |(cpu, total): (Duration, Duration)| {
            if software {
                format!("{:.1} cpu", ms(cpu))
            } else {
                format!("{:.1} ({:.1})", ms(total), ms(cpu))
            }
        };
        println!(
            "{:<11} {:>8.1} {:>13} {:>13} {:>13} {:>13}",
            name,
            ms(open),
            cell(slider_t),
            cell(settle_t),
            cell(turn_t),
            cell(zoom_t)
        );
    }
    if software {
        println!("software adapter: only the app's own (cpu) time is shown");
    } else {
        println!("frame times are total (cpu in brackets)");
    }
    Ok(())
}

/// The console script that times the 3D suite graphs in Desmos 3D, for
/// [`bench_suite_3d`]. Kept in the repository as bench/desmos-3d-bench.js.
pub fn desmos_script_3d() -> String {
    let graphs: Vec<String> = SUITE_3D
        .iter()
        .map(|(name, state)| {
            // Just the expressions: Desmos 3D refuses states it didn't write.
            let state: serde_json::Value = serde_json::from_str(state).expect("suite JSON");
            let rows: Vec<serde_json::Value> = state["expressions"]["list"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| {
                    let mut row = json!({"id": e["id"], "latex": e["latex"], "color": e["color"]});
                    if let (Some(lo), Some(hi)) =
                        (e["slider"]["min"].as_str(), e["slider"]["max"].as_str())
                    {
                        row["sliderBounds"] = json!({"min": lo, "max": hi, "step": ""});
                    }
                    row
                })
                .collect();
            format!("    {name}: {},", serde_json::Value::Array(rows))
        })
        .collect();
    format!(
        r#"// Times the graphcalc 3D comparison graphs in Desmos 3D. Open
// https://www.desmos.com/3d in Chrome, press F12, paste all of this into the
// Console and press Enter. It replaces the graph on screen, takes about a
// minute, and prints a line to compare with `graphcalc --bench-suite-3d`.
//
// Desmos 3D can't tell a script when it has finished drawing, so each step
// takes small screenshots every animation frame until the picture has
// changed and then held still for two frames (or 1.5 s pass), less what
// that watching costs on an unchanged graph. Desmos 3D has no API for
// turning the box, so only opening and the slider are timed.
// Generated by graphcalc (headless.rs, desmos_script_3d); do not edit by hand.
(async () => {{
  const FRAMES = 60;
  const GRAPHS = {{
{}
  }};
  const frame = () => new Promise((done) => requestAnimationFrame(() => done()));
  const shot = () => Calc.screenshot({{ width: 320, height: 240, targetPixelRatio: 1 }});
  let stuck = 0;
  // Waits until the picture differs from `before` and then holds still.
  const settle = async (before) => {{
    const t0 = performance.now();
    let last = shot(), still = 0, moved = last !== before;
    while (performance.now() - t0 < 1500) {{
      await frame();
      const now = shot();
      moved = moved || now !== before;
      still = now === last ? still + 1 : 0;
      last = now;
      if (moved && still >= 2) return last;
    }}
    stuck++;
    return last;
  }};
  const results = [];
  let picture = shot();
  for (const [graph, state] of Object.entries(GRAPHS)) {{
    let t = performance.now();
    Calc.setBlank();
    for (const e of state) Calc.setExpression(e);
    picture = await settle(picture);
    const open = performance.now() - t;
    // Watching an unchanged graph: three frames with a screenshot each.
    t = performance.now();
    for (let i = 0; i < 10; i++) {{
      for (let k = 0; k < 3; k++) {{
        await frame();
        shot();
      }}
    }}
    const base = (performance.now() - t) / 10;
    stuck = 0;
    t = performance.now();
    for (let i = 0; i < FRAMES; i++) {{
      Calc.setExpression({{ id: 'a', latex: 'a=' + (0.5 + (2 * i) / FRAMES).toFixed(4) }});
      picture = await settle(picture);
    }}
    const slider = Math.max(0, (performance.now() - t) / FRAMES - base);
    results.push({{ graph, open: +open.toFixed(1), slider: +slider.toFixed(1), stuck }});
  }}
  console.table(results);
  console.log('Desmos 3D times in ms. Copy this line into the chat:\n' + JSON.stringify(results));
}})();
"#,
        graphs.join("\n")
    )
}

/// The console script that times the suite graphs in Desmos, the same way
/// [`bench_suite`] times them here. Kept in the repository as
/// bench/desmos-bench.js; a test checks the two agree.
pub fn desmos_script() -> String {
    let graphs: Vec<String> = SUITE
        .iter()
        .map(|(name, state)| {
            let compact: serde_json::Value = serde_json::from_str(state).expect("suite JSON");
            format!("    {name}: {compact},")
        })
        .collect();
    format!(
        r#"// Times the graphcalc comparison graphs in Desmos. Open
// https://www.desmos.com/calculator in Chrome, press F12, paste all of this
// into the Console and press Enter. It replaces the graph on screen, takes
// about a minute, and prints a table to compare with `graphcalc --bench-suite`.
//
// Each step waits until Desmos has finished computing and drawing (through
// asyncScreenshot), less what a screenshot of an unchanged graph costs.
// Generated by graphcalc (headless.rs, desmos_script); do not edit by hand.
(async () => {{
  const FRAMES = 60;
  const GRAPHS = {{
{}
  }};
  const size = () => Calc.graphpaperBounds.pixelCoordinates;
  const settle = () => new Promise((done) => {{
    const px = size();
    Calc.asyncScreenshot({{ width: px.width, height: px.height, targetPixelRatio: 1 }}, () => done());
  }});
  const results = [];
  for (const [graph, state] of Object.entries(GRAPHS)) {{
    let t = performance.now();
    Calc.setState(state);
    await settle();
    const open = performance.now() - t;
    t = performance.now();
    for (let i = 0; i < 10; i++) await settle();
    const base = (performance.now() - t) / 10;
    const steps = async (change) => {{
      const t0 = performance.now();
      for (let i = 0; i < FRAMES; i++) {{
        change(i);
        await settle();
      }}
      return Math.max(0, (performance.now() - t0) / FRAMES - base);
    }};
    const b = Calc.graphpaperBounds.mathCoordinates;
    const bounds = (dx, k) => {{
      const cx = (b.left + b.right) / 2 + dx, cy = (b.bottom + b.top) / 2;
      const hw = (b.right - b.left) / 2 / k, hh = (b.top - b.bottom) / 2 / k;
      Calc.setMathBounds({{ left: cx - hw, right: cx + hw, bottom: cy - hh, top: cy + hh }});
    }};
    const slider = await steps((i) =>
      Calc.setExpression({{ id: 'a', latex: 'a=' + (0.5 + (2 * i) / FRAMES).toFixed(4) }}));
    Calc.setExpression({{ id: 'a', latex: 'a=1' }});
    const pan = await steps((i) => bounds((b.right - b.left) * 0.0025 * (i + 1), 1));
    const zoom = await steps((i) => bounds(0, Math.pow(1.01, i + 1)));
    const px = size();
    results.push({{
      graph,
      open: +open.toFixed(1),
      slider: +slider.toFixed(1),
      pan: +pan.toFixed(1),
      zoom: +zoom.toFixed(1),
      size: px.width + 'x' + px.height,
    }});
  }}
  console.table(results);
  console.log('Desmos times in ms. Copy this line into the chat:\n' + JSON.stringify(results));
}})();
"#,
        graphs.join("\n")
    )
}

/// Times typing into each suite graph (and FILE, if given): a new row
/// typed one character at a time, as the panel sends it on each key. Each
/// key is the window's own work before it can draw: analysis, then the
/// scene. Prints the mean and worst key.
pub fn bench_typing(file: Option<&str>) -> Result<(), String> {
    let (width, height) = (1600.0, 1000.0);
    let mut text = TextAtlas::system();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let typed = [
        "y",
        "y=",
        "y=x",
        "y=x^2",
        "y=x^2+",
        "y=x^2+\\sin",
        "y=x^2+\\sin\\left(\\right)",
        "y=x^2+\\sin\\left(a\\right)",
        "y=x^2+\\sin\\left(ax\\right)",
    ];
    let mut graphs: Vec<(String, String)> = SUITE
        .iter()
        .map(|(n, s)| ((*n).to_owned(), (*s).to_owned()))
        .collect();
    if let Some(path) = file {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        graphs.push((path.to_owned(), s));
    }
    println!(
        "{:<11} {:>10} {:>10} {:>10} {:>10}",
        "graph", "mean key", "worst key", "analysis", "scene"
    );
    for (name, state) in graphs {
        let (rows, view, _) = crate::files::open_any(&state)?;
        let mut rows = rows.as_array().cloned().unwrap_or_default();
        for (i, r) in rows.iter_mut().enumerate() {
            r["id"] = json!(i + 1);
        }
        let mut vp = Viewport::new(width, height);
        if let Some(v) = &view {
            v.apply(&mut vp);
        }
        let mut engine = Engine::default();
        engine.update(&serde_json::Value::Array(rows.clone()));
        let mut lines = LineCache::default();
        engine.with_plot(&vp, 1.0, |plot| {
            build_scene_cached(&vp, 1.0, plot, &mut text, &mut lines)
        });
        rows.push(json!({ "id": rows.len() + 1, "latex": "" }));
        let last = rows.len() - 1;
        let (mut total, mut worst, mut analysis, mut scene) = (
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
        );
        for latex in typed {
            rows[last]["latex"] = json!(latex);
            let start = Instant::now();
            engine.update(&serde_json::Value::Array(rows.clone()));
            let analyzed = start.elapsed();
            std::hint::black_box(engine.with_plot(&vp, 1.0, |plot| {
                build_scene_cached(&vp, 1.0, plot, &mut text, &mut lines)
            }));
            let key = start.elapsed();
            analysis += analyzed;
            scene += key - analyzed;
            total += key;
            worst = worst.max(key);
        }
        let n = typed.len() as u32;
        println!(
            "{:<11} {:>10.1} {:>10.1} {:>10.1} {:>10.1}",
            name,
            ms(total / n),
            ms(worst),
            ms(analysis / n),
            ms(scene / n)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn graph_blocks_draw_their_rows_in_their_view() {
        let rows = serde_json::json!([{ "latex": "y=1" }, { "latex": "a=2", "color": "#2d70b3" }]);
        let rows = super::block_rows(&rows);
        assert_eq!(rows[0]["id"], 1);
        assert_eq!(rows[1]["color"], "#2d70b3");
        assert!(rows[0]["color"].as_str().unwrap().starts_with('#'));
        let Ok(gpu) = graph_render::Gpu::new(&graph_render::new_instance(), None) else {
            return;
        };
        let mut text = graph_core::TextAtlas::system();
        let (w, h) = (200u32, 100u32);
        // y = 1 crosses the middle of a view centred on (0, 1).
        let png = super::block_png(
            &gpu,
            &mut text,
            &rows,
            [0.0, 1.0, 10.0, 1.0],
            w,
            h,
            1.0,
            Default::default(),
        )
        .unwrap();
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let mut reader = decoder.read_info().unwrap();
        let mut px = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut px).unwrap();
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [px[i], px[i + 1], px[i + 2]]
        };
        let red = |c: [u8; 3]| c[0] > 150 && c[1] < 120 && c[2] < 120;
        assert!((h / 2 - 2..=h / 2 + 2).any(|y| red(at(w / 3, y))));
        assert!(!red(at(w / 3, 10)));
        let url = super::block_image(
            &gpu,
            &mut text,
            &serde_json::json!({ "rows": [{ "latex": "y=x" }], "width": 50, "height": 40 }),
        )
        .unwrap();
        assert!(url.starts_with("data:image/png;base64,iVBOR"));
    }

    #[test]
    fn suite_3d_graphs_open_in_3d_and_the_desmos_script_is_current() {
        for (name, state) in super::SUITE_3D {
            assert!(crate::files::space_of(state).three_d, "{name}");
            let (rows, _, _) = crate::files::open_any(state).unwrap();
            let mut engine = crate::engine::Engine::default();
            engine.mode = graph_expr::Mode::ThreeD;
            let reply = engine.update(&rows);
            for r in reply.as_array().unwrap() {
                assert!(r["error"].is_null(), "{name}: {r}");
            }
        }
        let script = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../bench/desmos-3d-bench.js"
        ))
        .unwrap_or_default()
        .replace("\r\n", "\n");
        assert!(
            script == super::desmos_script_3d().replace("\r\n", "\n"),
            "bench/desmos-3d-bench.js is out of date: run `graphcalc --desmos-script-3d bench/desmos-3d-bench.js`"
        );
    }

    #[test]
    fn suite_graphs_open_and_the_desmos_script_is_current() {
        for (name, state) in super::SUITE {
            let (rows, _, imported) = crate::files::open_any(state).unwrap();
            assert!(imported, "{name}");
            let reply = crate::engine::Engine::default().update(&rows);
            for r in reply.as_array().unwrap() {
                assert!(r["error"].is_null(), "{name}: {r}");
            }
        }
        let script = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../bench/desmos-bench.js"
        ))
        .unwrap_or_default()
        // A Windows checkout may turn line endings into CRLF.
        .replace("\r\n", "\n");
        assert!(
            script == super::desmos_script().replace("\r\n", "\n"),
            "bench/desmos-bench.js is out of date: run `graphcalc --desmos-script bench/desmos-bench.js`"
        );
    }
}
