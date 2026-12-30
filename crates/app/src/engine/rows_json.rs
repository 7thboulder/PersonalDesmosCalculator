//! Reading row settings from the panel and writing analysed rows back as
//! JSON.

use super::*;

/// Each group of steps checked against the row above it, as check my
/// work does in documents: for each row, its check when it is a step. The
/// other rows are the definitions the steps may use.
pub(super) fn check_rows(inputs: &[RowInput], steps: &[bool]) -> Vec<Option<Value>> {
    let mut out: Vec<Option<Value>> = vec![None; inputs.len()];
    if !steps.iter().any(|s| *s) {
        return out;
    }
    let context: Vec<String> = inputs
        .iter()
        .zip(steps)
        .filter(|(r, s)| !**s && !r.latex.trim().is_empty())
        .map(|(r, _)| r.latex.clone())
        .collect();
    let mut k = 0;
    while k < inputs.len() {
        if !steps[k] {
            k += 1;
            continue;
        }
        // The anchor: the nearest row above that isn't empty.
        let anchor = (0..k)
            .rev()
            .find(|&j| !inputs[j].latex.trim().is_empty() && !steps[j]);
        let mut members: Vec<usize> = anchor.into_iter().collect();
        while k < inputs.len() && (steps[k] || inputs[k].latex.trim().is_empty()) {
            if steps[k] {
                members.push(k);
            }
            k += 1;
        }
        let lines: Vec<String> = members.iter().map(|&j| inputs[j].latex.clone()).collect();
        let results = std::panic::catch_unwind(|| graph_expr::check::check_steps(&lines, &context))
            .unwrap_or_default();
        let mut first_wrong = true;
        for (&j, step) in members.iter().zip(results) {
            if steps[j] {
                out[j] = Some(crate::solve::step_json(&step, &mut first_wrong));
            }
        }
    }
    out
}

/// A calculus tool row's menu settings.
/// A differential equation's Poincaré section, as the panel sends it:
/// `{"every": true, "latex": "2\\pi", "points": "2000"}`, or nothing when off.
pub(super) fn section_input(v: &Value) -> Option<graph_expr::SectionInput> {
    if !v.is_object() {
        return None;
    }
    Some(graph_expr::SectionInput {
        every: v["every"].as_bool().unwrap_or(false),
        latex: v["latex"].as_str().unwrap_or("").to_owned(),
        points: v["points"].as_str().unwrap_or("").to_owned(),
    })
}

pub(super) fn tool_options(tool: &Value) -> graph_expr::ToolOptions {
    graph_expr::ToolOptions {
        method: tool["method"].as_str().map(str::to_owned),
        axis: tool["axis"].as_str().map(str::to_owned),
        at: tool["at"].as_f64().unwrap_or(0.0),
        angle: tool["angle"].as_f64(),
        slices: tool["slices"].as_u64().map(|n| n as usize),
    }
}

/// Seconds since the program started, for animated particles.
pub(super) fn clock() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

/// A vector field row's look, from its `field` settings: `show` is
/// "arrows", "flow" or "both"; `length` is "equal" or "true".
pub(super) fn vector_style(field: &Value) -> VectorStyle {
    let show = field["show"].as_str().unwrap_or("both");
    VectorStyle {
        arrows: show != "flow",
        flow: show != "arrows",
        true_length: field["length"].as_str() == Some("true"),
        magnitude: field["magnitude"].as_bool().unwrap_or(false),
        density: field["density"].as_f64().unwrap_or(1.0).clamp(0.25, 4.0),
        streamlines: field["streamlines"].as_bool().unwrap_or(false),
        particles: field["particles"].as_bool().unwrap_or(false),
    }
}

pub(super) fn style_color(row: &Value) -> [f32; 4] {
    parse_color(
        row["color"].as_str().unwrap_or("#c74440"),
        row["opacity"].as_f64().unwrap_or(1.0),
    )
}

pub(super) fn style_width(row: &Value) -> f32 {
    row["width"]
        .as_f64()
        .map_or(DEFAULT_CURVE_WIDTH, |w| w.clamp(0.0, 20.0) as f32)
}

pub(super) fn style_line(row: &Value) -> LineStyle {
    match row["style"].as_str() {
        Some("dashed") => LineStyle::Dashed,
        Some("dotted") => LineStyle::Dotted,
        _ => LineStyle::Solid,
    }
}

pub(super) fn point_size(row: &Value) -> f32 {
    row["pointSize"]
        .as_f64()
        .map_or(DEFAULT_POINT_SIZE, |s| s.clamp(1.0, 40.0) as f32)
}

pub(super) fn point_style(row: &Value) -> PointStyle {
    match row["pointStyle"].as_str() {
        Some("open") => PointStyle::Open,
        Some("cross") => PointStyle::Cross,
        Some("square") => PointStyle::Square,
        Some("plus") => PointStyle::Plus,
        Some("triangle") => PointStyle::Triangle,
        Some("diamond") => PointStyle::Diamond,
        Some("star") => PointStyle::Star,
        _ => PointStyle::Filled,
    }
}

/// A statistics row's settings, as the panel sends them.
pub(super) fn stat_options(v: &Value) -> graph_expr::StatOptions {
    use graph_expr::stats::{BarHeight, BinAlign, Tail};
    let text = |key: &str| v[key].as_str().unwrap_or("").to_owned();
    graph_expr::StatOptions {
        cdf: match (v["cdf"][0].as_str(), v["cdf"][1].as_str()) {
            (Some(lo), Some(hi)) => Some([lo.to_owned(), hi.to_owned()]),
            _ => None,
        },
        align: match v["align"].as_str() {
            Some("center") => BinAlign::Center,
            _ => BinAlign::Left,
        },
        height: match v["height"].as_str() {
            Some("relative") => BarHeight::Relative,
            Some("density") => BarHeight::Density,
            _ => BarHeight::Count,
        },
        tail: match v["tail"].as_str() {
            Some("less") => Tail::Less,
            Some("greater") => Tail::Greater,
            _ => Tail::NotEqual,
        },
        offset: text("offset"),
        box_height: text("boxHeight"),
        whiskers_to_ends: v["ends"].as_bool().unwrap_or(false),
    }
}

/// What a statistics row shows under it, for the panel.
pub(super) fn stats_json(s: &graph_expr::StatsOut) -> Value {
    use graph_expr::StatKind;
    let (kind, discrete) = match s.kind {
        StatKind::Distribution { discrete } => ("distribution", discrete),
        StatKind::Histogram => ("histogram", false),
        StatKind::Dotplot => ("dotplot", false),
        StatKind::Boxplot => ("boxplot", false),
        StatKind::Table => ("table", false),
    };
    json!({
        "kind": kind,
        "discrete": discrete,
        "rows": s.table.as_ref().map(|t| t
            .rows
            .iter()
            .map(|(name, v)| [name.clone(), value_latex(fitted(*v))])
            .collect::<Vec<_>>()),
        "tails": s.table.as_ref().is_some_and(|t| t.tails),
        "hypotheses": s.table.as_ref().and_then(|t| t.hypotheses.clone()),
        "probability": s.probability.map(|p| value_latex(fitted(p))),
        "cdfError": s.cdf_error,
        "boxError": s.box_error,
    })
}

pub(super) fn row_json(r: &RowAnalysis, defined: &HashMap<&str, u64>, degrees: bool) -> Value {
    let (kind, name) = match &r.kind {
        RowKind::Empty => ("empty", None),
        RowKind::Variable(n) => ("variable", Some(n)),
        RowKind::Function(n) => ("function", Some(n)),
        RowKind::Curve => ("curve", None),
        RowKind::Table => ("table", None),
        RowKind::Value => ("value", None),
        RowKind::Action => ("action", None),
        RowKind::Regression => ("regression", None),
        RowKind::NotYet => ("notyet", None),
        RowKind::Error => ("error", None),
    };
    json!({
        "id": r.id,
        "kind": kind,
        "name": name,
        "error": r.error,
        // A statement shows true or false, with what decided it.
        "value": r.verdict.clone().or_else(|| r.value.as_ref().map(|v| match (&r.undefined_as, &r.unit) {
            // Shown as Desmos would, but with what made it undefined:
            // tan(π/2) = 1/0 = undefined.
            (Some(form), _) => format!("{form}=\\operatorname{{undefined}}"),
            (None, Some(unit)) => format!("{}\\ {unit}", result_latex(v)),
            (None, None) => result_latex(v),
        })),
        // A regression's parameters and R², as Desmos lists them under it.
        "fit": r.fit.as_ref().map(|f| {
            let mut parts: Vec<String> = f
                .params
                .iter()
                .map(|(n, v)| format!("{}={}", name_latex(n), value_latex(fitted(*v))))
                .collect();
            if let Some(r2) = f.r2 {
                parts.push(format!("R^{{2}}={}", value_latex(fitted(r2))));
            }
            parts.join("\\quad ")
        }),
        "slider": r.slider.filter(|v| v.is_finite()),
        // rgb(…) and hsv(…) rows: their colors, for swatches.
        "colors": r.colors.iter().map(|c| graph_expr::colors::hex(*c)).collect::<Vec<_>>(),
        "missing": r.missing.iter().map(|n| json!({"name": n, "latex": name_latex(n)})).collect::<Vec<_>>(),
        "graphed": r.graphed(),
        "points": !(r.points.is_empty() && r.points3.is_empty()),
        // Whether the row has a fill, for the Fill slider.
        "polygons": !(r.polygons.is_empty()
            && r.polygons3.is_empty()
            && r.boxes3.is_empty()
            && r.implicits3.iter().all(|s| s.shade.is_none())),
        // A new matrix also comes cell by cell, for a matrix row's grid.
        "updates": r.updates.iter().filter_map(|(name, v)| Some(match v {
            NewValue::Value(v) => json!({
                "row": defined.get(name.as_str())?,
                "latex": exact_latex(v),
            }),
            NewValue::Matrix(m) => {
                let cells: Vec<Vec<String>> = (0..m.rows)
                    .map(|i| (0..m.cols).map(|j| exact_latex(&graph_expr::Value::Number(m.get(i, j)))).collect())
                    .collect();
                json!({
                    "row": defined.get(name.as_str())?,
                    "latex": format!(
                        "\\begin{{bmatrix}}{}\\end{{bmatrix}}",
                        cells.iter().map(|r| r.join("&")).collect::<Vec<_>>().join("\\\\")
                    ),
                    "cells": cells,
                })
            }
        })).collect::<Vec<_>>(),
        // What geometry objects the row draws, for the geometry tools.
        "geo": r.geo.iter().map(|g| g.kind())
            .chain(r.polygons.iter().map(|_| "polygon"))
            .chain(r.points.iter().take(1).map(|_| "point"))
            .collect::<Vec<_>>(),
        // A PDE simulated live: the panel shows its play bar.
        "pde": r.pde.as_ref().map(|p| json!({
            "dims": p.dims,
            "polar": p.polar,
            "order": p.order,
            "unknown": p.unknown,
            "noStart": p.no_start,
            "t0": p.t0,
        })),
        // A complex plot's style menu offers Colors or Grid.
        "complex": !r.complex.is_empty(),
        // An escape-time fractal's style menu offers a gradient; one typed
        // as a recurrence also settling, and says which it guessed.
        "fractal": r.fractals.iter().find_map(|f| match f {
            Fractal::Recurrence(_) => Some("formula"),
            Fractal::Recurrence3(_) => Some("formula3"),
            Fractal::Mandelbrot { .. } | Fractal::Julia { .. } => Some("escape"),
            Fractal::Bifurcation { .. } => None,
        }),
        "settles": r.fractals.iter().any(|f| matches!(f, Fractal::Recurrence(rec) if mostly_settles(rec))),
        "lines": !(r.curves.is_empty()
            && r.paths.is_empty()
            && r.geo.is_empty()
            && r.odes.is_empty()
            && r.parametrics.is_empty()
            && r.regions.is_empty()
            && r.curves3.is_empty()
            && r.fields3.is_empty()),
        "columns": r.columns.iter().map(|c| json!({
            "error": c.error,
            "missing": c.missing,
            "computed": c.computed.as_ref().map(|vs| vs
                .iter()
                .map(|v| if v.is_finite() { value_latex(*v) } else { String::new() })
                .collect::<Vec<_>>()),
            "cellErrors": c.cell_errors,
            "points": !c.points.is_empty(),
        })).collect::<Vec<_>>(),
        // A matrix value, cell by cell, and whether it can show its
        // transformation of the plane.
        "matrix": r.matrix.as_ref().map(|m| json!({
            "cells": (0..m.rows)
                .map(|i| (0..m.cols).map(|j| matrix_entry_latex(m.get(i, j))).collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            "transforms": m.rows == 2 && m.cols == 2 && r.steps.is_empty()
                && !r.picture.iter().any(|s| s.ink == Ink::Row),
            // rref(A): its row operations, shown one at a time on the
            // same slider, and the step shown.
            "steps": (r.steps.len() > 1).then(|| json!({"ops": r.steps, "at": r.step})),
        })),
        // A distribution, statistics plot, test or summary shows its
        // settings and results under it.
        "stats": r.stats.as_ref().map(stats_json),
        // A differential equation shows its initial points under it.
        // A vector field row's style menu offers arrows, flow lines and
        // their settings.
        "field": r.vector_field,
        // A calculus tool's style menu shows its settings.
        "tool": r.tool,
        // A number over space, shown on a plane the row moves.
        "slice": !r.slices.is_empty(),
        "ode": r.ode.map(|order| json!({
            "order": order,
            "field": r.vector_field,
            "names": r.ode_names,
            "axes": r.ode_axes,
            "autonomous": r.ode_autonomous,
            // A system drawn in space: its starts are 3D points and there
            // are no axes to choose.
            "space": r.parameter.is_some(),
            // Where each start is, so changing the axes can keep it.
            "states": r.seeds_fixed.then(|| r.seeds.iter().map(|s| &s.state).collect::<Vec<_>>()),
            "error": r.seeds_error,
            "derivsError": r.derivs_error,
        })),
        "section": r.section.as_ref().map(|s| json!({
            "error": s.error,
            "count": s.points.len(),
        })),
        "parameter": r.parameter.as_ref().map(|p| json!({
            "name": p.name,
            "latex": name_latex(p.name),
            "default": match p.name {
                _ if r.ode.is_some() => ["0", "50"],
                "theta" if degrees => ["0", "2160"],
                "theta" => ["0", "12\\pi"],
                _ => ["0", "1"],
            },
            "error": p.error,
        })),
    })
}

/// How the panel types a name: `a_1` is `a_{1}`, `alpha` is `\alpha`.
/// Fitted values carry least-squares noise in the last few digits, so they
/// are shown to 10 significant figures, as Desmos rounds them.
pub(super) fn fitted(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    format!("{v:.9e}").parse().unwrap_or(v)
}

pub fn name_latex(name: &str) -> String {
    graph_expr::format::name_latex(name)
}

/// `#rrggbb` to RGBA floats in 0..1; anything unreadable is Desmos red.
pub fn parse_color(hex: &str, opacity: f64) -> [f32; 4] {
    let hex = hex.trim_start_matches('#');
    let channel = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .map(|v| v as f32 / 255.0)
    };
    let alpha = opacity.clamp(0.0, 1.0) as f32;
    match (hex.len(), channel(0), channel(2), channel(4)) {
        (6, Some(r), Some(g), Some(b)) => [r, g, b, alpha],
        _ => [
            0xc7 as f32 / 255.0,
            0x44 as f32 / 255.0,
            0x40 as f32 / 255.0,
            alpha,
        ],
    }
}
