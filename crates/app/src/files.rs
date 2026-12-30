//! Saving and opening graphs. A graph file is JSON holding the panel's rows
//! (as the panel sends them, minus their ids) and the view. The session is
//! also autosaved, so closing the window never loses work and the next
//! launch picks up where the last one left off.

// Only the calculator window saves and opens outside tests.
#![cfg_attr(not(gui), allow(dead_code))]

use graph_core::{AxisText, GridSettings, NormalText, View3, Viewport};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "gcalc";
const FORMAT: &str = "graphcalc";
const VERSION: u64 = 1;

/// The open graph: where it lives on disk and whether it has changed since.
#[derive(Default)]
pub struct Document {
    pub path: Option<PathBuf>,
    /// The rows as last saved or opened, in comparable form.
    saved: String,
    /// The rows as the panel last sent them, and the mode.
    current: String,
    rows: String,
    three_d: bool,
    geometry: bool,
    physics: bool,
    /// The wrench menu's settings, when not the defaults.
    settings: String,
    /// The next rows to arrive are the freshly loaded graph, not an edit.
    loading: bool,
}

/// Rows in a form that compares equal across loads: ids are dropped, since
/// the panel numbers rows afresh each time.
fn strip_ids(rows: &Value) -> Value {
    Value::Array(
        rows.as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|r| {
                let mut r = r.clone();
                if let Some(o) = r.as_object_mut() {
                    o.remove("id");
                }
                r
            })
            .collect(),
    )
}

impl Document {
    /// The panel sent its rows.
    pub fn rows_changed(&mut self, rows: &Value) {
        self.rows = strip_ids(rows).to_string();
        self.refresh();
        if self.loading {
            self.loading = false;
            self.saved = self.current.clone();
        }
    }

    /// The graph was switched between 2D and 3D, which is a change too.
    pub fn mode_changed(&mut self, three_d: bool) {
        self.three_d = three_d;
        self.refresh();
    }

    /// The graph was switched to geometry or back, which is a change too.
    pub fn geometry_changed(&mut self, geometry: bool) {
        self.geometry = geometry;
        self.refresh();
    }

    /// The graph was switched to Physics mode or back.
    pub fn physics_changed(&mut self, physics: bool) {
        self.physics = physics;
        self.refresh();
    }

    /// The wrench menu's settings changed, which is a change too.
    pub fn settings_changed(&mut self, settings: &GridSettings) {
        self.settings = if *settings == GridSettings::default() {
            String::new()
        } else {
            settings_json(settings).to_string()
        };
        self.refresh();
    }

    fn refresh(&mut self) {
        self.current = format!(
            "{}{}{}{}{}",
            self.rows,
            if self.three_d { " 3d" } else { "" },
            if self.geometry { " geometry" } else { "" },
            if self.physics { " physics" } else { "" },
            self.settings
        );
    }

    pub fn dirty(&self) -> bool {
        self.current != self.saved
    }

    /// The rows now in the panel were just written to `path`.
    pub fn saved_to(&mut self, path: PathBuf) {
        self.path = Some(path);
        self.saved = self.current.clone();
    }

    /// A graph is being loaded into the panel from `path` (None for a new
    /// graph); its first rows count as unchanged.
    pub fn loading(&mut self, path: Option<PathBuf>) {
        self.path = path;
        self.loading = true;
    }

    /// The file's name, or "Untitled graph", as a graph tab shows it.
    pub fn name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or("Untitled graph".into(), |s| {
                s.to_string_lossy().into_owned()
            })
    }

    /// The window title: the file's name, starred when changed, as Windows
    /// editors do.
    pub fn title(&self) -> String {
        let name = self
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map_or("Untitled graph".into(), |s| {
                s.to_string_lossy().into_owned()
            });
        let star = if self.dirty() { "*" } else { "" };
        format!("{star}{name} - Graphing Calculator")
    }
}

/// A graph file's contents.
pub fn to_file(rows: &Value, vp: &Viewport, space: &Space) -> String {
    let mut file = json!({
        "format": FORMAT,
        "version": VERSION,
        "viewport": {
            "center": vp.center,
            "width": vp.units_per_px * vp.width_px,
        },
        "rows": strip_ids(rows),
    });
    // A log axis's view is in powers of ten, and its height is its own.
    if vp.any_log() {
        file["viewport"]["height"] = json!(vp.y_units_per_px() * vp.height_px);
    }
    if space.three_d {
        file["mode"] = json!("3d");
    } else if space.geometry {
        file["mode"] = json!("geometry");
    } else if space.physics {
        file["mode"] = json!("physics");
    }
    if space.settings != GridSettings::default() {
        file["settings"] = settings_json(&space.settings);
    }
    if let Some(b) = &space.view {
        file["box"] = json!({
            "center": b.center,
            "half": b.half,
            "yaw": b.yaw,
            "pitch": b.pitch,
        });
    }
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Whether a graph is 3D, and how its 3D box was last shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    pub three_d: bool,
    /// A flat graph with geometry's tools, as desmos.com/geometry.
    pub geometry: bool,
    /// A flat graph with Physics mode's tools (scenes and free body
    /// diagrams).
    pub physics: bool,
    pub view: Option<BoxView>,
    /// The wrench menu's settings.
    pub settings: GridSettings,
}

/// The wrench menu's settings as JSON, named as Desmos names them in a
/// graph's state (`minorGridlines` is this app's own).
pub fn settings_json(s: &GridSettings) -> Value {
    let mut v = json!({
        "polarMode": s.polar,
        "showGrid": s.grid,
        "minorGridlines": s.minor,
        "showXAxis": s.x_axis,
        "showYAxis": s.y_axis,
        "xAxisNumbers": s.x_numbers,
        "yAxisNumbers": s.y_numbers,
        "degreeMode": s.degrees,
    });
    // A 3D graph's own, written only when changed from the start.
    for (key, on, default) in [
        ("showZAxis", s.z_axis, true),
        ("zAxisNumbers", s.z_numbers, true),
        ("showBox", s.show_box, true),
        ("clipToBox", s.clip_box, true),
        ("translucentSurfaces", s.translucent, false),
    ] {
        if on != default {
            v[key] = json!(on);
        }
    }
    if s.random_seed != 0 {
        v["randomSeed"] = json!(s.random_seed);
    }
    // As Desmos writes them, and only when an axis is logarithmic.
    for (key, log) in [("xAxisScale", s.x_log), ("yAxisScale", s.y_log)] {
        if log {
            v[key] = json!("logarithmic");
        }
    }
    // Solve's complex letters, this app's own.
    if let Some(letters) = &s.complex_letters {
        v["complexLetters"] = json!(letters);
    }
    if s.all_complex {
        v["allComplex"] = json!(true);
    }
    // Desmos's own names, written only when changed from the start.
    for (key, on) in [
        ("projectorMode", s.projector),
        ("lockViewport", s.lock_viewport),
    ] {
        if on {
            v[key] = json!(true);
        }
    }
    for (key, mode) in [
        ("xAxisArrowMode", s.x_arrows),
        ("yAxisArrowMode", s.y_arrows),
    ] {
        if mode > 0 {
            v[key] = json!(if mode == 1 { "POSITIVE" } else { "BOTH" });
        }
    }
    for (key, label) in [("xAxisLabel", &s.x_label), ("yAxisLabel", &s.y_label)] {
        if !label.is_empty() {
            v[key] = json!(label);
        }
    }
    if s.extreme_zoom {
        v["extremeZoom"] = json!(true);
    }
    if s.fractal_quality != GridSettings::default().fractal_quality {
        v["fractalQuality"] = json!(s.fractal_quality);
    }
    if s.round_script_data {
        v["roundScriptData"] = json!(true);
    }
    // The axis steps and the normal helper are this app's own, and only
    // written when used.
    let a = &s.axes;
    for (key, text) in [
        ("xStep", &a.x_step),
        ("yStep", &a.y_step),
        ("xCenter", &a.x_center),
    ] {
        if !text.is_empty() {
            v[key] = json!(text);
        }
    }
    let n = &a.normal;
    if *n != NormalText::default() {
        v["normal"] = json!({
            "on": n.on,
            "mean": n.mean,
            "sd": n.sd,
            "sigmaLabels": n.sigma_labels,
            "yAuto": n.y_auto,
            "shade": n.shade,
            "shadeFrom": n.shade_from,
            "shadeTo": n.shade_to,
        });
    }
    v
}

/// Reads settings written by `settings_json`, or a Desmos state's `graph`;
/// anything missing keeps its default.
pub fn settings_from(v: &Value) -> GridSettings {
    let d = GridSettings::default();
    let flag = |key: &str, default: bool| v[key].as_bool().unwrap_or(default);
    GridSettings {
        polar: flag("polarMode", d.polar),
        grid: flag("showGrid", d.grid),
        // Desmos turns minor lines off with one subdivision.
        minor: flag("minorGridlines", d.minor) && v["xAxisMinorSubdivisions"].as_f64() != Some(1.0),
        x_axis: flag("showXAxis", d.x_axis),
        y_axis: flag("showYAxis", d.y_axis),
        x_numbers: flag("xAxisNumbers", d.x_numbers),
        y_numbers: flag("yAxisNumbers", d.y_numbers),
        z_axis: flag("showZAxis", d.z_axis),
        z_numbers: flag("zAxisNumbers", d.z_numbers),
        show_box: flag("showBox", d.show_box),
        clip_box: flag("clipToBox", d.clip_box),
        translucent: flag("translucentSurfaces", d.translucent),
        degrees: flag("degreeMode", d.degrees),
        x_log: v["xAxisScale"] == "logarithmic",
        y_log: v["yAxisScale"] == "logarithmic",
        axes: axes_from(v),
        // Desmos writes its seed as hex text; any text picks a seed.
        random_seed: match &v["randomSeed"] {
            Value::Number(n) => n.as_u64().unwrap_or(0),
            // Kept under 2^53 so the panel's JavaScript numbers hold it
            // exactly.
            Value::String(s) => {
                s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
                }) & ((1 << 53) - 1)
            }
            _ => 0,
        },
        complex_letters: v["complexLetters"].as_str().map(str::to_owned),
        all_complex: flag("allComplex", false),
        round_script_data: flag("roundScriptData", false),
        extreme_zoom: flag("extremeZoom", false),
        fractal_quality: v["fractalQuality"]
            .as_u64()
            .map_or(d.fractal_quality, |q| q.clamp(1, 4) as u32),
        projector: flag("projectorMode", false),
        lock_viewport: flag("lockViewport", false),
        x_arrows: arrows(&v["xAxisArrowMode"]),
        y_arrows: arrows(&v["yAxisArrowMode"]),
        x_label: v["xAxisLabel"].as_str().unwrap_or("").to_owned(),
        y_label: v["yAxisLabel"].as_str().unwrap_or("").to_owned(),
    }
}

/// Desmos's axis arrow mode as 0 (none), 1 (positive end) or 2 (both).
fn arrows(v: &Value) -> u8 {
    match v.as_str() {
        Some("POSITIVE") => 1,
        Some("BOTH") => 2,
        _ => 0,
    }
}

/// The axis steps and the normal helper from `settings_json`, or a Desmos
/// state's numeric `xAxisStep` and `yAxisStep`.
fn axes_from(v: &Value) -> AxisText {
    let text = |key: &str, desmos: &str| match (&v[key], v[desmos].as_f64()) {
        (Value::String(s), _) => s.clone(),
        (_, Some(n)) if n > 0.0 => n.to_string(),
        _ => String::new(),
    };
    let n = &v["normal"];
    let d = NormalText::default();
    let flag = |key: &str, default: bool| n[key].as_bool().unwrap_or(default);
    let field = |key: &str, default: &str| n[key].as_str().unwrap_or(default).to_owned();
    AxisText {
        x_step: text("xStep", "xAxisStep"),
        y_step: text("yStep", "yAxisStep"),
        x_center: text("xCenter", ""),
        normal: NormalText {
            on: flag("on", d.on),
            mean: field("mean", &d.mean),
            sd: field("sd", &d.sd),
            sigma_labels: flag("sigmaLabels", d.sigma_labels),
            y_auto: flag("yAuto", d.y_auto),
            shade: flag("shade", d.shade),
            shade_from: field("shadeFrom", &d.shade_from),
            shade_to: field("shadeTo", &d.shade_to),
        },
    }
}

/// A saved 3D view: the box's range and the camera's angles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxView {
    pub center: [f64; 3],
    pub half: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
}

impl BoxView {
    pub fn of(v: &View3) -> Self {
        Self {
            center: v.center,
            half: v.half,
            yaw: v.yaw,
            pitch: v.pitch,
        }
    }

    pub fn apply(&self, v: &mut View3) {
        v.center = self.center;
        v.half = self.half;
        v.yaw = self.yaw;
        v.pitch = self.pitch;
    }
}

/// The mode and 3D view of a graph file; a Desmos graph is 2D.
pub fn space_of(text: &str) -> Space {
    if let Some(state) = desmos_state(text) {
        return desmos_space(&state);
    }
    let Ok(file) = serde_json::from_str::<Value>(text) else {
        return Space::default();
    };
    if file["format"] != FORMAT {
        return Space::default();
    }
    let b = &file["box"];
    let three = |v: &Value| -> Option<[f64; 3]> {
        let a = [v[0].as_f64()?, v[1].as_f64()?, v[2].as_f64()?];
        a.iter().all(|x| x.is_finite()).then_some(a)
    };
    let view = match (
        three(&b["center"]),
        three(&b["half"]),
        b["yaw"].as_f64(),
        b["pitch"].as_f64(),
    ) {
        (Some(center), Some(half), Some(yaw), Some(pitch)) if half.iter().all(|h| *h > 0.0) => {
            Some(BoxView {
                center,
                half,
                yaw,
                pitch,
            })
        }
        _ => None,
    };
    Space {
        three_d: file["mode"] == "3d",
        geometry: file["mode"] == "geometry",
        physics: file["mode"] == "physics",
        view,
        settings: settings_from(&file["settings"]),
    }
}

/// Whether a Desmos graph is from Desmos 3D, and its box. Desmos 3D marks
/// its graphs with `threeDMode` and gives the viewport a z range.
fn desmos_space(state: &Value) -> Space {
    let g = &state["graph"];
    let v = &g["viewport"];
    let three_d = g["threeDMode"].as_bool().unwrap_or(false)
        || (v["zmin"].is_number() && v["zmax"].is_number())
        || state["product"].as_str().is_some_and(|p| p.contains("3d"));
    let range = |lo: &str, hi: &str| -> Option<(f64, f64)> {
        let (a, b) = (v[lo].as_f64()?, v[hi].as_f64()?);
        (b > a && (b - a).is_finite()).then_some((a, b))
    };
    let view = match (
        range("xmin", "xmax"),
        range("ymin", "ymax"),
        range("zmin", "zmax"),
    ) {
        (Some(x), Some(y), Some(z)) if three_d => {
            let mut box3 = View3::new(1.0, 1.0);
            box3.center = [(x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0, (z.0 + z.1) / 2.0];
            box3.half = [(x.1 - x.0) / 2.0, (y.1 - y.0) / 2.0, (z.1 - z.0) / 2.0];
            // worldRotation3D is a 3×3 matrix by rows; minus its first
            // column points toward the camera.
            let m: Vec<f64> = g["worldRotation3D"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            if let [m0, _, _, m3, _, _, m6, _, _] = m[..] {
                let toward = [-m0, -m3, -m6];
                let len = toward.iter().map(|c| c * c).sum::<f64>().sqrt();
                if len > 1e-9 && len.is_finite() {
                    box3.yaw = toward[1].atan2(toward[0]);
                    box3.pitch = (toward[2] / len).clamp(-1.0, 1.0).asin();
                }
            }
            Some(BoxView::of(&box3))
        }
        _ => None,
    };
    Space {
        three_d,
        geometry: !three_d
            && state["product"]
                .as_str()
                .is_some_and(|p| p.contains("geometry")),
        physics: false,
        view,
        settings: settings_from(g),
    }
}

/// A saved view: the world point at the centre and the width shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// In paper units: a log axis's are powers of ten.
    pub center: [f64; 2],
    pub width: f64,
    /// How tall the view is, in paper units, when an axis is logarithmic
    /// and the grid need not be square. Otherwise the axis steps say.
    pub height: Option<f64>,
}

impl View {
    /// Shows this view in `vp`, keeping its pixel size.
    pub fn apply(&self, vp: &mut Viewport) {
        vp.center = self.center;
        vp.units_per_px = self.width / vp.width_px;
        if let Some(h) = self.height.filter(|h| h.is_finite() && *h > 0.0) {
            vp.y_scale = h / vp.height_px / vp.units_per_px;
        }
    }
}

/// Reads a graph file: its rows for the panel, and its view.
pub fn from_file(text: &str) -> Result<(Value, Option<View>), String> {
    let file: Value =
        serde_json::from_str(text).map_err(|e| format!("This isn't a graph file ({e})."))?;
    if file["format"] != FORMAT {
        return Err("This isn't a graph file.".into());
    }
    if file["version"].as_u64().is_none_or(|v| v > VERSION) {
        return Err("This graph was saved by a newer version of the calculator.".into());
    }
    let rows = file["rows"].clone();
    if !rows.is_array() {
        return Err("This graph file is damaged: it has no rows.".into());
    }
    let v = &file["viewport"];
    let view = match (
        v["center"][0].as_f64(),
        v["center"][1].as_f64(),
        v["width"].as_f64(),
    ) {
        (Some(x), Some(y), Some(w)) if w.is_finite() && w > 0.0 => Some(View {
            center: [x, y],
            width: w,
            height: v["height"].as_f64(),
        }),
        _ => None,
    };
    Ok((rows, view))
}

/// Reads any graph the app can open: its own files, or a Desmos graph state
/// (what `Calc.getState()` gives, saved as JSON). The flag says the graph
/// was imported, so saving it should ask for a new file rather than
/// overwrite the Desmos one.
pub fn open_any(text: &str) -> Result<(Value, Option<View>, bool), String> {
    if let Some(state) = desmos_state(text) {
        let (rows, view) = from_desmos(&state);
        return Ok((rows, view, true));
    }
    from_file(text).map(|(rows, view)| (rows, view, false))
}

/// The graph state in text from Desmos: what `Calc.getState()` gives, or
/// the `{"state": ...}` reply desmos.com sends for a saved graph.
pub fn desmos_state(text: &str) -> Option<Value> {
    let mut file = serde_json::from_str::<Value>(text.trim()).ok()?;
    if file["expressions"]["list"].is_array() {
        return Some(file);
    }
    let state = file.get_mut("state")?.take();
    state["expressions"]["list"].is_array().then_some(state)
}

/// The URL to ask desmos.com for, when the text is a link to a saved graph
/// such as `https://www.desmos.com/calculator/iotrkvyz1u` or
/// `https://www.desmos.com/3d/abc123`.
pub fn desmos_link(text: &str) -> Option<String> {
    let text = text.trim();
    let (kind, at) = ["calculator", "3d"]
        .into_iter()
        .find_map(|kind| Some((kind, text.find(&format!("desmos.com/{kind}/"))?)))?;
    let rest = &text[at + "desmos.com/".len() + kind.len() + 1..];
    let hash: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let prefix = &text[..text.find("desmos.com").unwrap_or(0)];
    let host = prefix
        .strip_prefix("https://")
        .or_else(|| prefix.strip_prefix("http://"))
        .unwrap_or(prefix);
    let plain = host.is_empty() || host == "www.";
    (!hash.is_empty() && plain && !text.contains(char::is_whitespace))
        .then(|| format!("https://www.desmos.com/{kind}/{hash}"))
}

/// A number written as plain latex, such as `-2.5` (what Desmos stores for
/// most settings).
fn latex_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// The style fields the panel keeps, from a Desmos expression or table
/// column. Settings Desmos left out stay at the panel's defaults.
fn desmos_style(e: &Value) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    if let Some(c) = e["color"].as_str() {
        out.insert("color".into(), json!(c));
    }
    if let Some(h) = e["hidden"].as_bool() {
        out.insert("hidden".into(), json!(h));
    }
    let style = match e["lineStyle"].as_str() {
        Some("DASHED") => Some("dashed"),
        Some("DOTTED") => Some("dotted"),
        Some("SOLID") => Some("solid"),
        _ => None,
    };
    if let Some(s) = style {
        out.insert("style".into(), json!(s));
    }
    let point = match e["pointStyle"].as_str() {
        Some("OPEN") => Some("open"),
        Some("CROSS") => Some("cross"),
        Some("POINT") => Some("filled"),
        Some("SQUARE") => Some("square"),
        Some("PLUS") => Some("plus"),
        Some("TRIANGLE") => Some("triangle"),
        Some("DIAMOND") => Some("diamond"),
        Some("STAR") => Some("star"),
        _ => None,
    };
    if let Some(p) = point {
        out.insert("pointStyle".into(), json!(p));
    }
    for (from, to) in [
        ("lineWidth", "width"),
        ("pointSize", "pointSize"),
        ("lineOpacity", "opacity"),
        ("fillOpacity", "fillOpacity"),
    ] {
        if let Some(x) = latex_number(&e[from]) {
            out.insert(to.into(), json!(x));
        }
    }
    if let Some(b) = e["points"].as_bool() {
        out.insert("dots".into(), json!(b));
    }
    if let Some(b) = e["lines"].as_bool() {
        out.insert("connect".into(), json!(b));
    }
    // A point's label, shown or not, and how it may be dragged.
    if let Some(l) = e["label"].as_str() {
        out.insert("label".into(), json!(l));
    }
    if let Some(b) = e["showLabel"].as_bool() {
        out.insert("showLabel".into(), json!(b));
    }
    if let Some(c) = e["colorLatex"].as_str().filter(|c| !c.is_empty()) {
        out.insert("colorLatex".into(), json!(c));
    }
    if let Some(d) = e["dragMode"]
        .as_str()
        .filter(|d| ["NONE", "X", "Y", "XY"].contains(d))
    {
        out.insert("dragMode".into(), json!(d));
    }
    out
}

/// Converts a Desmos graph state to the panel's rows and view. Expressions,
/// tables, notes, folders, labels and the ticker come across; images, which
/// the calculator has no use for, are left out.
fn from_desmos(state: &Value) -> (Value, Option<View>) {
    let mut rows = Vec::new();
    let ticker = &state["expressions"]["ticker"];
    if let Some(handler) = ticker["handlerLatex"].as_str() {
        rows.push(json!({
            "latex": handler,
            "hidden": true,
            "ticker": {
                "step": ticker["minStepLatex"].as_str().unwrap_or("0"),
                "playing": false,
            },
        }));
    }
    for e in state["expressions"]["list"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let before = rows.len();
        match e["type"].as_str() {
            Some("expression") => {
                let mut row = desmos_style(e);
                row.insert("latex".into(), json!(e["latex"].as_str().unwrap_or("")));
                let s = &e["slider"];
                if s.is_object() {
                    let min = latex_number(&s["min"]).unwrap_or(-10.0);
                    let max = latex_number(&s["max"]).unwrap_or(10.0);
                    let step = latex_number(&s["step"]).filter(|x| *x > 0.0);
                    let mut slider = json!({"min": min, "max": max.max(min), "step": step});
                    let looping = match s["loopMode"].as_str() {
                        Some("LOOP_FORWARD") => Some("forward"),
                        Some("PLAY_ONCE") => Some("once"),
                        Some("PLAY_INDEFINITELY") => Some("forever"),
                        _ => None,
                    };
                    if let Some(l) = looping {
                        slider["loop"] = json!(l);
                    }
                    // Desmos plays at 1x over 4 seconds; its period sets the speed.
                    if let Some(period) = s["animationPeriod"].as_f64().filter(|p| *p > 0.0) {
                        slider["speed"] = json!(4000.0 / period);
                    }
                    row.insert("slider".into(), slider);
                }
                let d = &e["parametricDomain"];
                if let (Some(a), Some(b)) = (d["min"].as_str(), d["max"].as_str()) {
                    row.insert("domain".into(), json!([a, b]));
                }
                if let Some(stats) = desmos_stats(e) {
                    row.insert("stats".into(), stats);
                }
                rows.push(Value::Object(row));
            }
            Some("table") => {
                let columns: Vec<Value> = e["columns"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| {
                        let mut col = desmos_style(c);
                        col.insert("header".into(), json!(c["latex"].as_str().unwrap_or("")));
                        let cells: Vec<Value> = c["values"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|v| json!(v.as_str().unwrap_or("")))
                            .collect();
                        col.insert("cells".into(), Value::Array(cells));
                        Value::Object(col)
                    })
                    .collect();
                rows.push(json!({"latex": "", "table": columns}));
            }
            Some("text") => {
                rows.push(json!({"latex": "", "note": e["text"].as_str().unwrap_or("")}));
            }
            Some("folder") => {
                rows.push(json!({
                    "latex": "",
                    "folder": {
                        "title": e["title"].as_str().unwrap_or(""),
                        "collapsed": e["collapsed"].as_bool().unwrap_or(false),
                    },
                    "hidden": e["hidden"].as_bool().unwrap_or(false),
                }));
            }
            _ => {}
        }
        // A row in a folder: Desmos lists them right after the folder.
        if e["folderId"].as_str().is_some_and(|f| !f.is_empty()) && rows.len() > before {
            if let Some(Value::Object(row)) = rows.last_mut() {
                row.insert("inFolder".into(), json!(true));
            }
        }
    }
    let v = &state["graph"]["viewport"];
    let view = match (
        v["xmin"].as_f64(),
        v["xmax"].as_f64(),
        v["ymin"].as_f64(),
        v["ymax"].as_f64(),
    ) {
        (Some(x0), Some(x1), Some(y0), Some(y1)) if x1 > x0 && (x1 - x0).is_finite() => {
            // A log axis's range becomes powers of ten, and the view is
            // as tall as Desmos showed it.
            let g = &state["graph"];
            let log = |key: &str, lo: f64, hi: f64| {
                if g[key] == "logarithmic" && lo > 0.0 && hi > lo {
                    (lo.log10(), hi.log10(), true)
                } else {
                    (lo, hi, false)
                }
            };
            let (x0, x1, x_log) = log("xAxisScale", x0, x1);
            let (y0, y1, y_log) = log("yAxisScale", y0, y1);
            Some(View {
                center: [(x0 + x1) / 2.0, (y0 + y1) / 2.0],
                width: x1 - x0,
                height: (x_log || y_log).then_some(y1 - y0),
            })
        }
        _ => None,
    };
    (Value::Array(rows), view)
}

/// A statistics row's settings from Desmos's: Find Cumulative Probability
/// (`cdf`) and a plot's `vizProps`.
fn desmos_stats(e: &Value) -> Option<Value> {
    let mut stats = serde_json::Map::new();
    let c = &e["cdf"];
    if c["show"].as_bool() == Some(true) {
        let bound = |k: &str| c[k].as_str().unwrap_or("").to_owned();
        stats.insert("cdf".into(), json!([bound("min"), bound("max")]));
    }
    let v = &e["vizProps"];
    if let Some(a) = v["binAlignment"].as_str() {
        stats.insert(
            "align".into(),
            json!(if a == "center" { "center" } else { "left" }),
        );
    }
    if let Some(m @ ("count" | "relative" | "density")) = v["histogramMode"].as_str() {
        stats.insert("height".into(), json!(m));
    }
    if let Some(o) = v["axisOffset"].as_str() {
        stats.insert("offset".into(), json!(o));
    }
    if let Some(b) = v["breadth"].as_str() {
        stats.insert("boxHeight".into(), json!(b));
    }
    if let Some(show) = v["showBoxplotOutliers"].as_bool() {
        stats.insert("ends".into(), json!(!show));
    }
    (!stats.is_empty()).then_some(Value::Object(stats))
}

/// The row settings `to_desmos` knows how to carry over. A row setting
/// outside this list is an app-only feature: it is left out of the export
/// with a warning, so a new kind of row should be added here only once it
/// has a Desmos form.
const DESMOS_ROW_KEYS: &[&str] = &[
    "id",
    "latex",
    "color",
    "hidden",
    "style",
    "width",
    "opacity",
    "fillOpacity",
    "pointStyle",
    "pointSize",
    "dots",
    "connect",
    "label",
    "showLabel",
    "dragMode",
    "colorLatex",
    "inFolder",
    "folderHidden",
    "domain",
    "slider",
    "ticker",
    "note",
    "table",
    "stats",
];

/// Function names Desmos (2D or 3D) knows, as `\operatorname{...}` writes
/// them. A name outside this list still goes across, with a warning that
/// Desmos may not know it.
#[rustfmt::skip]
const DESMOS_FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "csc", "sec", "cot", "arcsin", "arccos", "arctan", "arccsc",
    "arcsec", "arccot", "sinh", "cosh", "tanh", "csch", "sech", "coth", "arcsinh", "arccosh",
    "arctanh", "arccsch", "arcsech", "arccoth", "arsinh", "arcosh", "artanh", "arcsch",
    "arsech", "arcoth", "ln", "log", "exp", "abs", "floor", "ceil", "round", "sign", "sgn",
    "signum", "mod", "min", "max", "gcd", "gcf", "lcm", "nCr", "nPr", "mean", "median",
    "total", "length", "count", "sort", "shuffle", "join", "unique", "stdev", "stddev",
    "stdevp", "stddevp", "var", "variance", "varp", "cov", "covp", "corr", "spearman",
    "quantile", "quartile", "mad", "random", "histogram", "dotplot", "boxplot", "ttest",
    "tscore", "ittest", "normaldist", "tdist", "poissondist", "binomialdist",
    "uniformdist", "pdf", "cdf", "erf", "real", "imag", "conj", "arg", "polygon",
    "distance", "midpoint", "rgb", "hsv", "okhsv", "oklab", "oklch", "tone", "segment",
    "circle", "arc", "line", "ray", "vector", "point", "angle", "directedangle",
    "perpendicular", "parallel", "intersection", "translate", "rotate", "dilate",
    "reflect", "glider", "start", "end", "center", "radius", "vertices", "width", "height",
    "sphere", "cone", "cylinder", "triangle", "cross", "dot", "nthroot", "factorial",
    "for", "with", "sum", "prod", "repeat",
];

/// Desmos's settings as latex: plain numbers, with no trailing `.0`.
fn desmos_number(x: f64) -> String {
    format!("{x}")
}

/// Desmos's style fields for a row or table column, leaving out what is
/// already the default so the export reads like Desmos's own.
fn desmos_style_of(r: &Value, out: &mut serde_json::Map<String, Value>) {
    if let Some(c) = r["color"].as_str() {
        out.insert("color".into(), json!(c));
    }
    if r["hidden"].as_bool() == Some(true) {
        out.insert("hidden".into(), json!(true));
    }
    let line = match r["style"].as_str() {
        Some("dashed") => Some("DASHED"),
        Some("dotted") => Some("DOTTED"),
        _ => None,
    };
    if let Some(l) = line {
        out.insert("lineStyle".into(), json!(l));
    }
    let point = match r["pointStyle"].as_str() {
        Some("open") => Some("OPEN"),
        Some("cross") => Some("CROSS"),
        Some("square") => Some("SQUARE"),
        Some("plus") => Some("PLUS"),
        Some("triangle") => Some("TRIANGLE"),
        Some("diamond") => Some("DIAMOND"),
        Some("star") => Some("STAR"),
        _ => None,
    };
    if let Some(p) = point {
        out.insert("pointStyle".into(), json!(p));
    }
    for (from, to, default) in [
        ("width", "lineWidth", 2.5),
        ("pointSize", "pointSize", 9.0),
        ("opacity", "lineOpacity", 1.0),
        ("fillOpacity", "fillOpacity", 0.4),
    ] {
        if let Some(x) = r[from].as_f64().filter(|x| x.is_finite() && *x != default) {
            out.insert(to.into(), json!(desmos_number(x)));
        }
    }
    if let Some(l) = r["label"].as_str().filter(|l| !l.is_empty()) {
        out.insert("label".into(), json!(l));
    }
    if r["showLabel"].as_bool() == Some(true) {
        out.insert("showLabel".into(), json!(true));
    }
    if let Some(c) = r["colorLatex"].as_str().filter(|c| !c.is_empty()) {
        out.insert("colorLatex".into(), json!(c));
    }
    if let Some(d) = r["dragMode"].as_str() {
        out.insert("dragMode".into(), json!(d));
    }
}

/// How a row is named in a warning: its number in the list and its latex.
fn row_name(number: usize, r: &Value) -> String {
    match r["latex"].as_str().filter(|l| !l.is_empty()) {
        Some(l) if l.chars().count() > 40 => {
            format!("Row {number} ({}…)", l.chars().take(40).collect::<String>())
        }
        Some(l) => format!("Row {number} ({l})"),
        None => format!("Row {number}"),
    }
}

/// Function names in latex that Desmos may not know.
fn unknown_functions(latex: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = latex;
    while let Some(at) = rest.find("\\operatorname{") {
        rest = &rest[at + "\\operatorname{".len()..];
        let name: String = rest.chars().take_while(|c| *c != '}').collect();
        if !DESMOS_FUNCTIONS.contains(&name.as_str()) && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The graph as Desmos's `Calc.setState` takes it, for pasting into
/// desmos.com (desmos.com/3d for a 3D graph), and a warning for each
/// thing that had to be left out because Desmos has no equivalent.
/// ⌊x⌋ and ⌈x⌉ as Desmos writes them: floor(x) and ceil(x).
fn desmos_brackets(latex: &str) -> String {
    let mut out = latex.to_owned();
    for (from, to) in [
        ("\\left\\lfloor ", "\\operatorname{floor}\\left("),
        ("\\left\\lfloor", "\\operatorname{floor}\\left("),
        ("\\right\\rfloor ", "\\right)"),
        ("\\right\\rfloor", "\\right)"),
        ("\\left\\lceil ", "\\operatorname{ceil}\\left("),
        ("\\left\\lceil", "\\operatorname{ceil}\\left("),
        ("\\right\\rceil ", "\\right)"),
        ("\\right\\rceil", "\\right)"),
    ] {
        out = out.replace(from, to);
    }
    desmos_hats(&desmos_binom(&desmos_complex(&out)))
}

/// Re, Im, Arg, ℜ, ℑ and z̄ as Desmos writes them: real, imag, arg, conj.
fn desmos_complex(latex: &str) -> String {
    let mut out = latex.to_owned();
    for (from, to) in [
        ("\\operatorname{Re}", "\\operatorname{real}"),
        ("\\operatorname{Im}", "\\operatorname{imag}"),
        ("\\operatorname{Arg}", "\\operatorname{arg}"),
        ("\\Re ", "\\operatorname{real}"),
        ("\\Im ", "\\operatorname{imag}"),
    ] {
        out = out.replace(from, to);
    }
    // \overline{…} → conj(…), the braces matched.
    while let Some(at) = out.find("\\overline{") {
        let open = at + "\\overline".len();
        let mut depth = 0;
        let close = out[open..].char_indices().find_map(|(k, c)| {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(open + k);
                    }
                }
                _ => {}
            }
            None
        });
        let Some(close) = close else { break };
        out = format!(
            "{}\\operatorname{{conj}}\\left({}\\right){}",
            &out[..at],
            &out[open + 1..close],
            &out[close + 1..]
        );
    }
    out
}

/// Desmos has no hats, bars or arrows over letters, so `\hat{k}` goes as
/// the name `k_{hat}`, and `\hat{k}_{1}` as `k_{hat1}` (likewise `x_{bar}`
/// and `v_{vec}`), which Desmos reads as names of their own. A bar over a
/// complex letter is the conjugate, conj(z).
fn desmos_hats(latex: &str) -> String {
    let mut out = latex.to_owned();
    for accent in ["hat", "bar", "vec"] {
        out = desmos_accent(&out, accent);
    }
    out
}

fn desmos_accent(latex: &str, accent: &str) -> String {
    let cmd = format!("\\{accent}");
    let mut out = String::new();
    let mut rest = latex;
    while let Some(at) = rest.find(&cmd) {
        if rest[at + cmd.len()..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push_str(&rest[..at + cmd.len()]);
            rest = &rest[at + cmd.len()..];
            continue;
        }
        out.push_str(&rest[..at]);
        rest = rest[at + cmd.len()..].trim_start();
        // The letter: {k}, {\theta }, k or \theta.
        let letter: String = if let Some(inner) = rest.strip_prefix('{') {
            let end = inner.find('}').unwrap_or(inner.len());
            let l = inner[..end].trim().to_owned();
            rest = inner.get(end + 1..).unwrap_or("");
            l
        } else if let Some(cmd) = rest.strip_prefix('\\') {
            let n = cmd
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(cmd.len());
            let l = format!("\\{}", &cmd[..n]);
            rest = &cmd[n..];
            l
        } else {
            let mut chars = rest.chars();
            let l = chars.next().map(String::from).unwrap_or_default();
            rest = chars.as_str();
            l
        };
        if accent == "bar" && graph_expr::lexer::COMPLEX_LETTERS.contains(&letter.as_str()) {
            out.push_str(&format!("\\operatorname{{conj}}\\left({letter}\\right)"));
            continue;
        }
        // Its subscript, if it has one.
        let mut sub = String::new();
        if let Some(s) = rest.strip_prefix("_{") {
            let end = s.find('}').unwrap_or(s.len());
            sub = s[..end].to_owned();
            rest = s.get(end + 1..).unwrap_or("");
        } else if let Some(s) = rest.strip_prefix('_') {
            let mut chars = s.chars();
            sub = chars.next().map(String::from).unwrap_or_default();
            rest = chars.as_str();
        }
        out.push_str(&format!("{}_{{{accent}{sub}}}", letter.trim_end()));
    }
    out.push_str(rest);
    out
}

/// `\binom{n}{k}` as Desmos writes it: nCr(n, k).
fn desmos_binom(latex: &str) -> String {
    // The group in braces starting at `at` (just past its `{`), and where it ends.
    fn group(s: &str, at: usize) -> Option<(&str, usize)> {
        let mut depth = 1;
        for (i, c) in s[at..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((&s[at..at + i], at + i + 1));
                    }
                }
                _ => {}
            }
        }
        None
    }
    let mut out = String::new();
    let mut rest = latex;
    while let Some(at) = rest.find("\\binom{") {
        let Some((n, end)) = group(rest, at + "\\binom{".len()) else {
            break;
        };
        let Some((k, end)) = rest[end..]
            .strip_prefix('{')
            .and_then(|_| group(rest, end + 1))
        else {
            break;
        };
        out.push_str(&rest[..at]);
        out.push_str(&format!(
            "\\operatorname{{nCr}}\\left({},{}\\right)",
            desmos_binom(n),
            desmos_binom(k)
        ));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Whether a row uses the logic and set symbols only this app reads.
fn uses_proof_symbols(latex: &str) -> bool {
    const PROOF: &[&str] = &[
        "forall",
        "exists",
        "nexists",
        "in",
        "notin",
        "ni",
        "mathbb",
        "Bbb",
        "cup",
        "cap",
        "setminus",
        "subset",
        "subseteq",
        "subsetneq",
        "supset",
        "supseteq",
        "nsubset",
        "nsubseteq",
        "varnothing",
        "emptyset",
        "neg",
        "lnot",
        "wedge",
        "land",
        "vee",
        "lor",
        "oplus",
        "Rightarrow",
        "Leftarrow",
        "Leftrightarrow",
        "implies",
        "iff",
        "mid",
        "nmid",
    ];
    let mut rest = latex;
    while let Some(at) = rest.find('\\') {
        rest = &rest[at + 1..];
        let word: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
        if PROOF.contains(&word.as_str()) {
            return true;
        }
        rest = &rest[word.len()..];
    }
    latex.chars().any(|c| "∀∃∄∈∉ℕℤℚℝℙ∪∩∖∅¬∧∨⇒⇔".contains(c))
}

pub fn to_desmos(rows: &Value, vp: &Viewport, space: &Space) -> (Value, Vec<String>) {
    let mut list = Vec::new();
    let mut warnings = Vec::new();
    let mut ticker = None;
    let mut next_id = 0u64;
    let mut id = || {
        next_id += 1;
        json!(next_id.to_string())
    };
    let mut number = 0;
    // The folder being filled, and where its rows start in the list.
    let mut folder: Option<Value> = None;
    let mut filled_from = 0;
    let mark_folder = |list: &mut Vec<Value>, folder: &Option<Value>, from: usize| {
        if let Some(f) = folder {
            for e in &mut list[from..] {
                e["folderId"] = f.clone();
            }
        }
    };
    for r in rows.as_array().map_or(&[][..], Vec::as_slice) {
        // The previous row's entries join its folder.
        mark_folder(&mut list, &folder, filled_from);
        filled_from = list.len();
        if let Some(f) = r.get("folder").filter(|f| f.is_object()) {
            number += 1;
            let fid = id();
            let mut out = json!({
                "type": "folder",
                "id": fid.clone(),
                "title": f["title"].as_str().unwrap_or(""),
            });
            if f["collapsed"].as_bool() == Some(true) {
                out["collapsed"] = json!(true);
            }
            if r["hidden"].as_bool() == Some(true) {
                out["hidden"] = json!(true);
            }
            list.push(out);
            filled_from = list.len();
            folder = Some(fid);
            continue;
        }
        if r["inFolder"].as_bool() != Some(true) {
            folder = None;
        }
        if let Some(t) = r.get("ticker").filter(|t| t.is_object()) {
            let mut out = json!({
                "handlerLatex": r["latex"].as_str().unwrap_or(""),
                "minStepLatex": t["step"].as_str().unwrap_or("0"),
                "open": true,
            });
            if t["playing"].as_bool() == Some(true) {
                out["playing"] = json!(true);
            }
            ticker = Some(out);
            continue;
        }
        number += 1;
        let name = row_name(number, r);
        if r["matrix"].is_array() {
            warnings.push(format!(
                "{name} is a matrix, and Desmos's graphing calculator has no matrices, so it was left out."
            ));
            continue;
        }
        let extra: Vec<&str> = r
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, v)| !DESMOS_ROW_KEYS.contains(&k.as_str()) && !v.is_null())
            .map(|(k, _)| k.as_str())
            .collect();
        let Some(latex) = r["latex"].as_str() else {
            warnings.push(format!(
                "{name} has no Desmos equivalent, so it was left out."
            ));
            continue;
        };
        for k in &extra {
            warnings.push(format!(
                "{name}: its \"{k}\" setting has no Desmos equivalent, so it was left out."
            ));
        }
        if uses_proof_symbols(latex) {
            warnings.push(format!(
                "{name} uses proof symbols (∀, ∃, ∈, ℕ, ∪, …) that Desmos doesn't read, so it will show an error there."
            ));
        }
        if let Some(note) = r["note"].as_str() {
            list.push(json!({"type": "text", "id": id(), "text": note}));
            continue;
        }
        if let Some(columns) = r["table"].as_array() {
            let table_id = id();
            let columns: Vec<Value> = columns
                .iter()
                .map(|c| {
                    let mut col = serde_json::Map::new();
                    col.insert("id".into(), id());
                    col.insert("latex".into(), json!(c["header"].as_str().unwrap_or("")));
                    let cells: Vec<Value> = c["cells"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|v| json!(v.as_str().unwrap_or("")))
                        .collect();
                    col.insert("values".into(), Value::Array(cells));
                    desmos_style_of(c, &mut col);
                    col.insert("points".into(), json!(c["dots"].as_bool().unwrap_or(true)));
                    col.insert(
                        "lines".into(),
                        json!(c["connect"].as_bool().unwrap_or(false)),
                    );
                    Value::Object(col)
                })
                .collect();
            list.push(json!({"type": "table", "id": table_id, "columns": columns}));
            continue;
        }
        // Desmos keeps no empty rows worth sending.
        if latex.trim().is_empty() {
            continue;
        }
        // Desmos writes floor(x) and ceil(x) by name.
        let latex = &desmos_brackets(latex);
        for f in unknown_functions(latex) {
            warnings.push(format!(
                "{name} uses {f}, which Desmos may not know; Desmos will show an error there."
            ));
        }
        let mut out = serde_json::Map::new();
        out.insert("type".into(), json!("expression"));
        out.insert("id".into(), id());
        out.insert("latex".into(), json!(latex));
        desmos_style_of(r, &mut out);
        // Curves always draw their line in the app, and "connect" only
        // joins points, so only its "on" means anything to Desmos; Desmos's
        // `lines: false` would hide a curve.
        if r["connect"].as_bool() == Some(true) {
            out.insert("lines".into(), json!(true));
        }
        if r["dots"].as_bool() == Some(false) {
            out.insert("points".into(), json!(false));
        }
        let s = &r["slider"];
        if s.is_object() {
            let mut slider = json!({"hardMin": true, "hardMax": true});
            for k in ["min", "max", "step"] {
                if let Some(x) = s[k].as_f64().filter(|x| x.is_finite()) {
                    slider[k] = json!(desmos_number(x));
                }
            }
            slider["loopMode"] = json!(match s["loop"].as_str() {
                Some("forward") => "LOOP_FORWARD",
                Some("once") => "PLAY_ONCE",
                Some("forever") => "PLAY_INDEFINITELY",
                _ => "LOOP_FORWARD_REVERSE",
            });
            if let Some(speed) = s["speed"].as_f64().filter(|x| *x > 0.0 && x.is_finite()) {
                slider["animationPeriod"] = json!((4000.0 / speed).round() as u64);
            }
            out.insert("slider".into(), slider);
        }
        if let Some([a, b]) = r["domain"].as_array().map(Vec::as_slice) {
            if let (Some(a), Some(b)) = (a.as_str(), b.as_str()) {
                out.insert("parametricDomain".into(), json!({"min": a, "max": b}));
            }
        }
        // Find Cumulative Probability and a plot's settings.
        let st = &r["stats"];
        if let Some([a, b]) = st["cdf"].as_array().map(Vec::as_slice) {
            out.insert(
                "cdf".into(),
                json!({"show": true, "min": a.as_str().unwrap_or(""), "max": b.as_str().unwrap_or("")}),
            );
        }
        let mut viz = serde_json::Map::new();
        if let Some(a) = st["align"].as_str() {
            viz.insert("binAlignment".into(), json!(a));
        }
        if let Some(h) = st["height"].as_str() {
            viz.insert("histogramMode".into(), json!(h));
        }
        if let Some(o) = st["offset"].as_str().filter(|o| !o.is_empty()) {
            viz.insert("axisOffset".into(), json!(o));
        }
        if let Some(b) = st["boxHeight"].as_str().filter(|b| !b.is_empty()) {
            viz.insert("breadth".into(), json!(b));
        }
        if let Some(ends) = st["ends"].as_bool() {
            viz.insert("showBoxplotOutliers".into(), json!(!ends));
        }
        if !viz.is_empty() {
            out.insert("vizProps".into(), Value::Object(viz));
        }
        list.push(Value::Object(out));
    }
    mark_folder(&mut list, &folder, filled_from);

    let mut expressions = json!({ "list": list });
    if let Some(t) = ticker {
        expressions["ticker"] = t;
    }
    let graph = if space.three_d {
        let b = space
            .view
            .unwrap_or_else(|| BoxView::of(&View3::new(1.0, 1.0)));
        let (sy, cy) = b.yaw.sin_cos();
        let (sp, cp) = b.pitch.sin_cos();
        // The inverse of `desmos_space`: minus the first column points
        // toward the camera, the second runs level across the screen and
        // the third is the screen's up.
        json!({
            "viewport": {
                "xmin": b.center[0] - b.half[0], "xmax": b.center[0] + b.half[0],
                "ymin": b.center[1] - b.half[1], "ymax": b.center[1] + b.half[1],
                "zmin": b.center[2] - b.half[2], "zmax": b.center[2] + b.half[2],
            },
            "worldRotation3D": [
                -cp * cy, sy, -sp * cy,
                -cp * sy, -cy, -sp * sy,
                -sp, 0.0, cp,
            ],
            "product": "graphing-3d",
            "threeDMode": true,
        })
    } else {
        let ((xmin, xmax), (ymin, ymax)) = (vp.x_range(), vp.y_range());
        let mut graph = json!({
            "viewport": { "xmin": xmin, "xmax": xmax, "ymin": ymin, "ymax": ymax },
        });
        let st = &space.settings;
        if *st != GridSettings::default() {
            for (key, value) in [
                ("polarMode", st.polar),
                ("showGrid", st.grid),
                ("showXAxis", st.x_axis),
                ("showYAxis", st.y_axis),
                ("xAxisNumbers", st.x_numbers),
                ("yAxisNumbers", st.y_numbers),
                ("degreeMode", st.degrees),
                ("projectorMode", st.projector),
                ("lockViewport", st.lock_viewport),
            ] {
                graph[key] = json!(value);
            }
            for (key, mode) in [
                ("xAxisArrowMode", st.x_arrows),
                ("yAxisArrowMode", st.y_arrows),
            ] {
                graph[key] = json!(["NONE", "POSITIVE", "BOTH"][mode.min(2) as usize]);
            }
            for (key, label) in [("xAxisLabel", &st.x_label), ("yAxisLabel", &st.y_label)] {
                if !label.is_empty() {
                    graph[key] = json!(label);
                }
            }
            if !st.minor {
                graph["xAxisMinorSubdivisions"] = json!(1);
                graph["yAxisMinorSubdivisions"] = json!(1);
            }
            // Desmos takes a step as a plain number, and stretched axes
            // only when told they need not be square.
            for (key, text) in [
                ("xAxisStep", &st.axes.x_step),
                ("yAxisStep", &st.axes.y_step),
            ] {
                if let Ok(step) = text.trim().parse::<f64>() {
                    graph[key] = json!(step);
                }
            }
            if vp.y_scale != 1.0 || vp.any_log() {
                graph["squareAxes"] = json!(false);
            }
            for (key, log) in [("xAxisScale", st.x_log), ("yAxisScale", st.y_log)] {
                if log && !st.polar {
                    graph[key] = json!("logarithmic");
                }
            }
        }
        graph
    };
    let state = json!({
        "version": 11,
        "graph": graph,
        "expressions": expressions,
    });
    (state, warnings)
}

/// Where the session is autosaved: the user's app data folder on Windows,
/// Application Support on a Mac.
pub fn autosave_path() -> Option<PathBuf> {
    Some(data_dir()?.join("autosave.json"))
}

/// The folder for the app's own data (autosave, settings, the archive).
pub fn data_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        return Some(home.join("Library/Application Support/graphcalc"));
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("graphcalc"))
}

/// The autosave: the graph as a file would hold it, plus which file it
/// belongs to and what that file last held.
pub fn autosave_contents(doc: &Document, rows: &Value, vp: &Viewport, space: &Space) -> String {
    let graph: Value = serde_json::from_str(&to_file(rows, vp, space)).unwrap_or(Value::Null);
    json!({
        "path": doc.path,
        "saved": doc.saved,
        "graph": graph,
    })
    .to_string()
}

pub fn write_autosave(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Write then rename, so a crash mid-write cannot leave half a file.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Writes autosave number `seq`, unless a later one is already written.
/// Autosaves are written on threads of their own, so two can overlap.
pub fn write_autosave_numbered(path: &Path, contents: &str, seq: u64) -> Result<(), String> {
    static WRITTEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    if *written > seq {
        return Ok(());
    }
    *written = seq;
    write_autosave(path, contents)
}

/// A restored session: rows for the panel, the view, and the document
/// state to carry on with.
pub struct Restored {
    pub rows: Value,
    pub view: Option<View>,
    pub space: Space,
    pub path: Option<PathBuf>,
    saved: String,
}

impl Restored {
    /// Puts the document back as it was, including unsaved changes.
    pub fn resume(&self, doc: &mut Document) {
        doc.path = self.path.clone();
        doc.saved = self.saved.clone();
        doc.loading = false;
    }
}

pub fn read_autosave(text: &str) -> Option<Restored> {
    let a: Value = serde_json::from_str(text).ok()?;
    let graph = a["graph"].to_string();
    let (rows, view) = from_file(&graph).ok()?;
    Some(Restored {
        rows,
        view,
        space: space_of(&graph),
        path: a["path"].as_str().map(PathBuf::from),
        saved: a["saved"].as_str().unwrap_or("").to_owned(),
    })
}

/// Adds the graph extension when a typed name has none.
pub fn with_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(EXTENSION)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractal_smoothing_is_saved_only_when_changed() {
        let d = GridSettings::default();
        assert_eq!(d.fractal_quality, 2);
        assert!(settings_json(&d).get("fractalQuality").is_none());
        let s = GridSettings {
            fractal_quality: 4,
            ..d
        };
        assert_eq!(settings_json(&s)["fractalQuality"], 4);
        assert_eq!(settings_from(&settings_json(&s)).fractal_quality, 4);
        assert_eq!(
            settings_from(&json!({"fractalQuality": 9})).fractal_quality,
            4
        );
    }

    #[test]
    fn proof_symbols_warn_on_desmos_export() {
        assert!(uses_proof_symbols("\\forall n\\in \\mathbb{N}:n>0"));
        assert!(uses_proof_symbols(
            "y=x^2\\left\\{x\\in \\left[0,2\\right]\\right\\}"
        ));
        assert!(!uses_proof_symbols("y=\\int_0^{\\infty }e^{-t}dt+\\sin x"));
    }

    fn rows() -> Value {
        json!([
            {"id": 4, "latex": "a=2", "color": "#2d70b3", "slider": {"min": -10, "max": 10, "step": null}},
            {"id": 5, "latex": "", "table": [{"header": "x_1", "cells": ["1", ""]}]},
        ])
    }

    #[test]
    fn files_round_trip_rows_and_view() {
        let mut vp = Viewport::new(1000.0, 600.0);
        vp.center = [3.0, -1.0];
        vp.units_per_px = 0.05;
        let text = to_file(&rows(), &vp, &Space::default());
        let (back, view) = from_file(&text).unwrap();
        assert_eq!(space_of(&text), Space::default());
        assert_eq!(back, strip_ids(&rows()));
        assert!(back[0].get("id").is_none());

        // Opened in a wider window the same width of paper shows.
        let mut other = Viewport::new(2000.0, 900.0);
        view.unwrap().apply(&mut other);
        assert_eq!(other.center, [3.0, -1.0]);
        assert!((other.units_per_px - 0.025).abs() < 1e-15);
    }

    #[test]
    fn bad_files_say_why() {
        assert!(from_file("not json")
            .unwrap_err()
            .contains("isn't a graph file"));
        assert!(from_file(r#"{"format":"other"}"#).is_err());
        let newer = r#"{"format":"graphcalc","version":99,"rows":[]}"#;
        assert!(from_file(newer).unwrap_err().contains("newer version"));
        let no_view = r#"{"format":"graphcalc","version":1,"rows":[]}"#;
        assert_eq!(from_file(no_view).unwrap(), (json!([]), None));
    }

    #[test]
    fn documents_track_changes_and_titles() {
        let mut doc = Document::default();
        doc.loading(Some(PathBuf::from("C:/graphs/parabola.gcalc")));
        doc.rows_changed(&rows());
        assert!(!doc.dirty(), "a freshly opened graph is unchanged");
        assert_eq!(doc.title(), "parabola - Graphing Calculator");

        // New ids alone are not a change.
        let mut renumbered = rows();
        renumbered[0]["id"] = json!(40);
        doc.rows_changed(&renumbered);
        assert!(!doc.dirty());

        let mut edited = rows();
        edited[0]["latex"] = json!("a=3");
        doc.rows_changed(&edited);
        assert!(doc.dirty());
        assert_eq!(doc.title(), "*parabola - Graphing Calculator");
        doc.saved_to(PathBuf::from("C:/graphs/parabola2.gcalc"));
        assert!(!doc.dirty());
    }

    #[test]
    fn autosave_brings_back_unsaved_work() {
        let vp = Viewport::new(800.0, 600.0);
        let mut doc = Document::default();
        doc.loading(Some(PathBuf::from("g.gcalc")));
        doc.rows_changed(&rows());
        let mut edited = rows();
        edited[0]["latex"] = json!("a=7");
        doc.rows_changed(&edited);
        let mut view3 = View3::new(800.0, 600.0);
        view3.turn_px(50.0, 20.0);
        view3.zoom(2.0);
        let space = Space {
            three_d: true,
            view: Some(BoxView::of(&view3)),
            ..Default::default()
        };
        let text = autosave_contents(&doc, &edited, &vp, &space);

        let restored = read_autosave(&text).unwrap();
        assert_eq!(restored.rows[0]["latex"], "a=7");
        assert_eq!(restored.space, space, "the mode and the box come back");
        assert_eq!(restored.path.as_deref(), Some(Path::new("g.gcalc")));
        let mut again = Document::default();
        restored.resume(&mut again);
        again.rows_changed(&restored.rows);
        assert!(again.dirty(), "the unsaved edit is still unsaved");

        // Switching to 3D and back is a change, then not one.
        let mut doc = Document::default();
        doc.loading(None);
        doc.rows_changed(&rows());
        doc.mode_changed(true);
        assert!(doc.dirty());
        doc.mode_changed(false);
        assert!(!doc.dirty());
        assert_eq!(with_extension(PathBuf::from("a")), PathBuf::from("a.gcalc"));
    }

    #[test]
    fn desmos_links_and_pastes_are_recognised() {
        let url = Some("https://www.desmos.com/calculator/iotrkvyz1u".to_string());
        assert_eq!(
            desmos_link("https://www.desmos.com/calculator/iotrkvyz1u"),
            url
        );
        assert_eq!(
            desmos_link(" desmos.com/calculator/iotrkvyz1u?lang=en\n"),
            url
        );
        assert_eq!(desmos_link("www.desmos.com/calculator/iotrkvyz1u"), url);
        assert_eq!(desmos_link("https://www.desmos.com/calculator"), None);
        assert_eq!(desmos_link("y=x see desmos.com/calculator/abc"), None);
        assert_eq!(
            desmos_link("https://evil.example/desmos.com/calculator/abc"),
            None
        );
        assert_eq!(
            desmos_link("https://www.desmos.com/3d/abc123"),
            Some("https://www.desmos.com/3d/abc123".to_string())
        );
        let state = r#"{"version":11,"expressions":{"list":[{"type":"expression","id":"1","latex":"y=x"}]}}"#;
        assert!(desmos_state(state).is_some());
        let reply = format!(r#"{{"title":"t","hash":"abc","state":{state}}}"#);
        let (rows, _, imported) = open_any(&reply).unwrap();
        assert!(imported);
        assert_eq!(rows[0]["latex"], "y=x");
        assert!(desmos_state("y=x").is_none());
    }

    #[test]
    fn desmos_3d_states_open_in_3d() {
        let state = json!({
            "version": 11,
            "graph": {
                "threeDMode": true,
                "viewport": {"xmin": -5, "xmax": 5, "ymin": -5, "ymax": 5, "zmin": 0, "zmax": 20},
                "worldRotation3D": [0.1423, -0.9852, 0.0956, 0.8177, 0.1715, 0.5496, -0.5578, 0.0, 0.83],
            },
            "expressions": {"list": [{"type": "expression", "id": "1", "latex": "z=x^2+y^2"}]}
        })
        .to_string();
        let space = space_of(&state);
        assert!(space.three_d);
        let view = space.view.unwrap();
        assert_eq!(
            (view.center, view.half),
            ([0.0, 0.0, 10.0], [5.0, 5.0, 10.0])
        );
        // The camera Desmos saved: from the -y side, about 34° up.
        assert!((view.pitch - 0.5917).abs() < 1e-3, "{}", view.pitch);
        assert!((view.yaw + 1.7431).abs() < 1e-3, "{}", view.yaw);
        assert_eq!(open_any(&state).unwrap().0[0]["latex"], "z=x^2+y^2");
        // A 2D graph stays 2D.
        let flat = r#"{"graph":{"viewport":{"xmin":-1,"xmax":1,"ymin":-1,"ymax":1}},"expressions":{"list":[]}}"#;
        assert!(!space_of(flat).three_d);
    }

    #[test]
    fn desmos_states_open_as_graphs() {
        let state = json!({
            "version": 11,
            "graph": {"viewport": {"xmin": -10, "xmax": 30, "ymin": -5, "ymax": 15}},
            "expressions": {
                "list": [
                    {"type": "folder", "id": "1", "title": "stuff"},
                    {"type": "expression", "id": "2", "color": "#c74440", "latex": "a=1",
                     "slider": {"hardMin": true, "min": "0", "step": "0.01",
                                "loopMode": "PLAY_ONCE", "animationPeriod": 40000}},
                    {"type": "expression", "id": "3", "color": "#2d70b3", "latex": "(t,t^2)",
                     "lineStyle": "DASHED", "lineWidth": "5", "parametricDomain": {"min": "-1", "max": "\\pi"}},
                    {"type": "text", "id": "4", "text": "a note"},
                    {"type": "table", "id": "5", "columns": [
                        {"latex": "x_1", "values": ["1", "2"], "color": "#000000"},
                        {"latex": "y_1", "values": ["3", ""], "points": false, "lines": true}
                    ]}
                ],
                "ticker": {"handlerLatex": "a\\to a+1", "minStepLatex": "50", "open": true}
            }
        });
        let (rows, view, imported) = open_any(&state.to_string()).unwrap();
        assert!(imported);
        assert_eq!(
            view,
            Some(View {
                center: [10.0, 5.0],
                width: 40.0,
                height: None,
            })
        );
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 6, "the folder comes across as a row");
        assert_eq!(rows[1]["folder"]["title"], "stuff");
        assert_eq!(rows[4], json!({"latex": "", "note": "a note"}));
        assert_eq!(rows[0]["ticker"]["step"], "50");
        assert_eq!(rows[0]["latex"], "a\\to a+1");
        assert_eq!(
            rows[2]["slider"],
            json!({"min": 0.0, "max": 10.0, "step": 0.01, "loop": "once", "speed": 0.1})
        );
        assert_eq!(rows[2]["color"], "#c74440");
        assert_eq!(rows[3]["style"], "dashed");
        assert_eq!(rows[3]["width"], 5.0);
        assert_eq!(rows[3]["domain"], json!(["-1", "\\pi"]));
        assert_eq!(rows[5]["table"][1]["cells"], json!(["3", ""]));
        assert_eq!(rows[5]["table"][1]["connect"], true);

        // The app's own files open as before.
        let own = r#"{"format":"graphcalc","version":1,"rows":[]}"#;
        assert_eq!(open_any(own).unwrap(), (json!([]), None, false));
    }

    #[test]
    fn folders_labels_and_drag_modes_go_both_ways() {
        let state = json!({
            "expressions": {"list": [
                {"type": "folder", "id": "f", "title": "Points", "collapsed": true},
                {"type": "expression", "id": "1", "folderId": "f", "latex": "(1,2)",
                 "label": "P ${a}", "showLabel": true, "dragMode": "X"},
                {"type": "expression", "id": "2", "latex": "y=x", "colorLatex": "c"}
            ]}
        });
        let (rows, _, _) = open_any(&state.to_string()).unwrap();
        let list = rows.as_array().unwrap();
        assert_eq!(list[2]["colorLatex"], "c");
        assert_eq!(list[0]["folder"]["collapsed"], true);
        assert_eq!(list[1]["inFolder"], true);
        assert_eq!(list[1]["label"], "P ${a}");
        assert_eq!(list[1]["dragMode"], "X");
        assert!(list[2].get("inFolder").is_none());
        let vp = Viewport::new(800.0, 600.0);
        let (back, warnings) = to_desmos(&rows, &vp, &Space::default());
        assert!(warnings.is_empty(), "{warnings:?}");
        let out = back["expressions"]["list"].as_array().unwrap();
        assert_eq!(out[0]["type"], "folder");
        assert_eq!(out[0]["collapsed"], true);
        assert_eq!(out[1]["folderId"], out[0]["id"]);
        assert_eq!(out[1]["showLabel"], true);
        assert_eq!(out[1]["dragMode"], "X");
        assert!(out[2].get("folderId").is_none());
    }

    #[test]
    fn binomials_export_as_ncr() {
        assert_eq!(
            desmos_brackets("y=\\binom{n}{2}x+\\binom{\\binom{4}{2}}{k}"),
            "y=\\operatorname{nCr}\\left(n,2\\right)x+\\operatorname{nCr}\\left(\\operatorname{nCr}\\left(4,2\\right),k\\right)"
        );
    }

    #[test]
    fn hats_export_as_subscripts() {
        assert_eq!(
            desmos_brackets("y=\\hat{k}x+\\hat{\\theta }_{1}+\\hat j_2"),
            "y=k_{hat}x+\\theta_{hat1}+j_{hat2}"
        );
        assert_eq!(
            desmos_brackets("y=\\bar{x}+\\vec{v}_{1}+\\bar{z}"),
            "y=x_{bar}+v_{vec1}+\\operatorname{conj}\\left(z\\right)"
        );
    }

    #[test]
    fn complex_names_export_as_desmos_writes_them() {
        assert_eq!(
            desmos_brackets("y=\\operatorname{Re}\\left(z\\right)+\\Im \\left(z\\right)+\\overline{\\frac{1}{z}}"),
            "y=\\operatorname{real}\\left(z\\right)+\\operatorname{imag}\\left(z\\right)+\\operatorname{conj}\\left(\\frac{1}{z}\\right)"
        );
    }

    #[test]
    fn floor_and_ceiling_export_by_name() {
        assert_eq!(
            desmos_brackets("y=\\left\\lfloor x\\right\\rfloor +\\left\\lceil 2x\\right\\rceil "),
            "y=\\operatorname{floor}\\left(x\\right)+\\operatorname{ceil}\\left(2x\\right)"
        );
    }

    #[test]
    fn graphs_export_to_desmos_and_back() {
        let rows = json!([
            {"id": 9, "latex": "a\\to a+1", "hidden": true, "ticker": {"step": "50", "playing": false}},
            {"id": 1, "latex": "a=1", "color": "#c74440", "hidden": false, "style": "solid",
             "width": 2.5, "opacity": 1, "fillOpacity": 0.4, "pointStyle": "filled", "pointSize": 9,
             "dots": true, "connect": false, "domain": null,
             "slider": {"min": 0.0, "max": 10.0, "step": 0.01, "loop": "once", "speed": 0.1}},
            {"id": 2, "latex": "(t,t^2)", "color": "#2d70b3", "style": "dashed", "width": 5,
             "connect": false, "domain": ["-1", "\\pi"]},
            {"id": 3, "latex": "", "note": "a note"},
            {"id": 4, "latex": "", "table": [
                {"header": "x_1", "cells": ["1", "2"], "color": "#000000", "dots": true, "connect": false},
                {"header": "y_1", "cells": ["3", ""], "dots": false, "connect": true}
            ]},
            {"id": 5, "latex": ""},
            {"id": 6, "latex": "y=\\operatorname{zeta}(x)"},
            {"id": 7, "latex": "y'=y", "slopeField": true},
            {"id": 8, "matrix": [[1, 2], [3, 4]]}
        ]);
        let mut vp = Viewport::new(400.0, 200.0);
        View {
            center: [10.0, 5.0],
            width: 40.0,
            height: None,
        }
        .apply(&mut vp);
        let (state, warnings) = to_desmos(&rows, &vp, &Space::default());
        assert_eq!(
            state["graph"]["viewport"],
            json!({"xmin": -10.0, "xmax": 30.0, "ymin": -5.0, "ymax": 15.0})
        );
        let list = state["expressions"]["list"].as_array().unwrap();
        assert_eq!(list.len(), 6, "the empty row and the matrix are left out");
        // Defaults are left for Desmos to fill in, and a curve's lines stay on.
        assert_eq!(
            list[0],
            json!({"type": "expression", "id": "1", "latex": "a=1", "color": "#c74440",
                   "slider": {"hardMin": true, "hardMax": true, "min": "0", "max": "10",
                              "step": "0.01", "loopMode": "PLAY_ONCE", "animationPeriod": 40000}})
        );
        assert_eq!(list[1]["lineWidth"], "5");
        assert_eq!(list[5]["latex"], "y'=y");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(warnings[0].contains("zeta"));
        assert!(warnings[1].contains("slopeField"));
        assert!(warnings[2].starts_with("Row 8 is a matrix"));

        // Importing the export gives the graph back.
        let (back, view, _) = open_any(&state.to_string()).unwrap();
        assert_eq!(
            view,
            Some(View {
                center: [10.0, 5.0],
                width: 40.0,
                height: None,
            })
        );
        assert_eq!(back[0]["ticker"]["step"], "50");
        assert_eq!(back[0]["latex"], "a\\to a+1");
        assert_eq!(back[1]["slider"], rows[1]["slider"]);
        assert_eq!(back[2]["style"], "dashed");
        assert_eq!(back[2]["domain"], json!(["-1", "\\pi"]));
        assert_eq!(back[3]["note"], "a note");
        assert_eq!(back[4]["table"][1]["cells"], json!(["3", ""]));
        assert_eq!(back[4]["table"][1]["connect"], true);
        assert_eq!(back[4]["table"][1]["dots"], false);
        assert!(!space_of(&state.to_string()).three_d);
    }

    #[test]
    fn graphs_export_to_desmos_3d_at_their_camera() {
        let view = BoxView {
            center: [1.0, 2.0, 3.0],
            half: [4.0, 5.0, 6.0],
            yaw: -1.7431,
            pitch: 0.5917,
        };
        let space = Space {
            three_d: true,
            view: Some(view),
            ..Default::default()
        };
        let rows = json!([{"latex": "z=x^2+y^2"}]);
        let (state, warnings) = to_desmos(&rows, &Viewport::new(100.0, 100.0), &space);
        assert!(warnings.is_empty());
        assert_eq!(state["graph"]["threeDMode"], true);
        assert_eq!(state["graph"]["viewport"]["zmax"], 9.0);
        // Close to the rotation Desmos saved for Ezra's Riemann sum.
        let m: Vec<f64> = state["graph"]["worldRotation3D"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        let desmos = [
            0.1423, -0.9852, 0.0956, 0.8177, 0.1715, 0.5496, -0.5578, 0.0, 0.83,
        ];
        for (a, b) in m.iter().zip(desmos) {
            assert!((a - b).abs() < 1e-3, "{m:?}");
        }
        let back = space_of(&state.to_string());
        assert!(back.three_d);
        let b = back.view.unwrap();
        assert_eq!((b.center, b.half), (view.center, view.half));
        assert!((b.yaw - view.yaw).abs() < 1e-9 && (b.pitch - view.pitch).abs() < 1e-9);
    }

    #[test]
    fn graph_settings_save_open_and_cross_to_desmos() {
        let settings = GridSettings {
            polar: true,
            minor: false,
            y_numbers: false,
            degrees: true,
            z_numbers: false,
            show_box: false,
            clip_box: false,
            translucent: true,
            ..Default::default()
        };
        let space = Space {
            settings: settings.clone(),
            ..Default::default()
        };
        let rows = json!([{"latex": "r=\\theta"}]);
        let vp = Viewport::new(100.0, 100.0);
        let text = to_file(&rows, &vp, &space);
        assert_eq!(space_of(&text).settings, settings);
        // A geometry graph says so, and opens as one.
        let geo = Space {
            geometry: true,
            ..Default::default()
        };
        let text = to_file(&rows, &vp, &geo);
        assert!(text.contains("\"mode\": \"geometry\""));
        assert!(space_of(&text).geometry && !space_of(&text).three_d);
        // A graph with the default settings writes none.
        let plain = to_file(&rows, &vp, &Space::default());
        assert!(!plain.contains("settings"));
        assert_eq!(space_of(&plain).settings, GridSettings::default());

        let (state, _) = to_desmos(&rows, &vp, &space);
        assert_eq!(state["graph"]["polarMode"], true);
        assert_eq!(state["graph"]["degreeMode"], true);
        // The 3D box's settings are this app's own and stay behind.
        let flat = GridSettings {
            z_numbers: true,
            show_box: true,
            clip_box: true,
            translucent: false,
            ..settings
        };
        assert_eq!(space_of(&state.to_string()).settings, flat);
    }

    #[test]
    fn axis_steps_and_the_normal_helper_save_and_open() {
        let mut settings = GridSettings::default();
        settings.axes.x_step = "\\pi".into();
        settings.axes.y_step = "0.5".into();
        settings.axes.normal = NormalText {
            on: true,
            mean: "m".into(),
            sd: "s".into(),
            shade: true,
            shade_to: "\\infty".into(),
            ..Default::default()
        };
        let space = Space {
            settings: settings.clone(),
            ..Default::default()
        };
        let rows = json!([{"latex": "m=70"}]);
        let mut vp = Viewport::new(100.0, 100.0);
        let text = to_file(&rows, &vp, &space);
        assert_eq!(space_of(&text).settings, settings);
        // Desmos gets the plain-number step, and unsquare axes.
        vp.y_scale = 0.01;
        let (state, _) = to_desmos(&rows, &vp, &space);
        assert_eq!(state["graph"]["yAxisStep"], 0.5);
        assert!(state["graph"]["xAxisStep"].is_null());
        assert_eq!(state["graph"]["squareAxes"], false);
        let back = space_of(&state.to_string()).settings.axes;
        assert_eq!((back.x_step.as_str(), back.y_step.as_str()), ("", "0.5"));
    }

    #[test]
    fn log_axes_save_open_and_cross_to_desmos() {
        let settings = GridSettings {
            x_log: true,
            y_log: true,
            ..Default::default()
        };
        let space = Space {
            settings: settings.clone(),
            ..Default::default()
        };
        let rows = json!([{"latex": "y=x^2"}]);
        let mut vp = Viewport::new(400.0, 200.0);
        vp.log = [true, true];
        vp.show_range((0.01, 100.0), (1.0, 1e6));
        let text = to_file(&rows, &vp, &space);
        assert_eq!(space_of(&text).settings, settings);
        // The view comes back with its own height.
        let (_, view) = from_file(&text).unwrap();
        let mut back = Viewport::new(400.0, 200.0);
        back.log = [true, true];
        view.unwrap().apply(&mut back);
        let (y0, y1) = back.y_range();
        assert!(
            (y0 - 1.0).abs() < 1e-9 && (y1 / 1e6 - 1.0).abs() < 1e-9,
            "{y0} {y1}"
        );

        // Desmos gets the world range and the axis scales, and back.
        let (state, _) = to_desmos(&rows, &vp, &space);
        let g = &state["graph"];
        assert_eq!(g["xAxisScale"], "logarithmic");
        assert_eq!(g["yAxisScale"], "logarithmic");
        assert!((g["viewport"]["xmin"].as_f64().unwrap() - 0.01).abs() < 1e-12);
        assert_eq!(space_of(&state.to_string()).settings, settings);
        let (_, view, _) = open_any(&state.to_string()).unwrap();
        let view = view.unwrap();
        assert!((view.width - 4.0).abs() < 1e-9 && (view.height.unwrap() - 6.0).abs() < 1e-9);
    }
}
