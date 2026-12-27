//! Physics mode's link to the engine: the panel sends the scene as JSON,
//! and gets back the rows that draw it and, when asked, the solution with
//! its free body diagrams, or a check of a diagram drawn by hand.

use graph_expr::physics::{self, check, draw, scene::*, Solution};
use serde_json::{json, Value};

fn field(v: &Value, key: &str) -> Field {
    match &v[key] {
        Value::String(s) => Field(s.clone()),
        Value::Number(n) => Field(n.to_string()),
        _ => Field::default(),
    }
}

fn point(v: &Value) -> Option<P> {
    Some([v[0].as_f64()?, v[1].as_f64()?])
}

fn pt(v: &Value, key: &str) -> P {
    point(&v[key]).unwrap_or([0.0, 0.0])
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_owned()
}

fn node(v: &Value) -> Option<Node> {
    let id = v["id"].as_str()?.to_owned();
    Some(match v["kind"].as_str()? {
        "body" => Node::Body(id),
        "pulley" => Node::Pulley(id),
        "anchor" => Node::Anchor(id),
        "beam" => Node::Beam(id, field(v, "at")),
        _ => return None,
    })
}

fn node_json(n: &Node) -> Value {
    match n {
        Node::Body(id) => json!({ "kind": "body", "id": id }),
        Node::Pulley(id) => json!({ "kind": "pulley", "id": id }),
        Node::Anchor(id) => json!({ "kind": "anchor", "id": id }),
        Node::Beam(id, at) => json!({ "kind": "beam", "id": id, "at": at.0 }),
    }
}

fn state(s: &str) -> State {
    match s {
        "rest" => State::Rest,
        "steady" => State::Steady,
        "verge" => State::Verge,
        "sliding" => State::Sliding,
        "circle" => State::Circle,
        _ => State::Auto,
    }
}

fn state_name(s: State) -> &'static str {
    match s {
        State::Auto => "auto",
        State::Rest => "rest",
        State::Steady => "steady",
        State::Verge => "verge",
        State::Sliding => "sliding",
        State::Circle => "circle",
    }
}

const BODY_FIELDS: [&str; 14] = [
    "mass", "charge", "v0", "launch", "v", "d", "t", "h", "range", "peak", "u", "uAngle", "w",
    "wAngle",
];

/// The scene the panel sent.
pub fn scene_from(v: &Value) -> Scene {
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let mut s = Scene::default();
    for o in list("objects") {
        let id = text(&o, "id");
        match o["type"].as_str().unwrap_or("") {
            "block" | "ball" | "dot" => {
                let shape = match o["type"].as_str() {
                    Some("ball") => Shape::Ball,
                    Some("dot") => Shape::Dot,
                    _ => Shape::Block,
                };
                s.bodies.push(Body {
                    id,
                    name: text(&o, "name"),
                    shape,
                    at: pt(&o, "at"),
                    size: point(&o["size"]).unwrap_or(match shape {
                        Shape::Block => [1.0, 0.7],
                        Shape::Ball => [0.8, 0.8],
                        Shape::Dot => [0.2, 0.2],
                    }),
                    mass: field(&o, "mass"),
                    charge: field(&o, "charge"),
                    state: state(o["state"].as_str().unwrap_or("auto")),
                    on: o["on"]
                        .as_str()
                        .filter(|x| !x.is_empty())
                        .map(str::to_owned),
                    moves: point(&o["moves"]),
                    v0: field(&o, "v0"),
                    launch: field(&o, "launch"),
                    v: field(&o, "v"),
                    d: field(&o, "d"),
                    t: field(&o, "t"),
                    h: field(&o, "h"),
                    range: field(&o, "range"),
                    peak: field(&o, "peak"),
                    u: field(&o, "u"),
                    u_angle: field(&o, "uAngle"),
                    w: field(&o, "w"),
                    w_angle: field(&o, "wAngle"),
                    center: point(&o["center"]),
                    radius: field(&o, "radius"),
                    at_beam: field(&o, "atBeam"),
                });
            }
            "floor" | "ramp" | "wall" | "ceiling" => s.surfaces.push(Surface {
                id,
                kind: match o["type"].as_str() {
                    Some("ramp") => SurfaceKind::Ramp,
                    Some("wall") => SurfaceKind::Wall,
                    Some("ceiling") => SurfaceKind::Ceiling,
                    _ => SurfaceKind::Floor,
                },
                a: pt(&o, "a"),
                b: pt(&o, "b"),
                angle: field(&o, "angle"),
                mu_s: field(&o, "muS"),
                mu_k: field(&o, "muK"),
                name: text(&o, "name"),
            }),
            "pulley" => s.pulleys.push(Pulley {
                id,
                at: pt(&o, "at"),
                r: o["r"].as_f64().unwrap_or(0.4),
            }),
            "anchor" => s.anchors.push(Anchor {
                id,
                at: pt(&o, "at"),
            }),
            "rope" => s.ropes.push(Rope {
                id,
                name: text(&o, "name"),
                nodes: o["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(node)
                    .collect(),
                angles: o["angles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| Field(a.as_str().unwrap_or("").to_owned()))
                    .collect(),
            }),
            "spring" => {
                let (Some(a), Some(b)) = (node(&o["a"]), node(&o["b"])) else {
                    continue;
                };
                s.springs.push(Spring {
                    id,
                    name: text(&o, "name"),
                    a,
                    b,
                    k: field(&o, "k"),
                    stretch: field(&o, "stretch"),
                });
            }
            "force" => s.forces.push(Force {
                id,
                name: text(&o, "name"),
                on: text(&o, "on"),
                kind: ForceKind::from_name(o["kind"].as_str().unwrap_or("applied"))
                    .unwrap_or_default(),
                magnitude: field(&o, "magnitude"),
                angle: field(&o, "angle"),
                at: field(&o, "at"),
                drawn: o["drawn"] == true,
            }),
            "beam" => s.beams.push(Beam {
                id,
                name: text(&o, "name"),
                a: pt(&o, "a"),
                b: pt(&o, "b"),
                mass: field(&o, "mass"),
                length: field(&o, "length"),
                angle: field(&o, "angle"),
                rotating: o["rotating"] == true,
                verge: o["verge"] == true,
            }),
            "hinge" | "pivot" => s.supports.push(Support {
                id,
                kind: if o["type"] == "pivot" {
                    SupportKind::Pivot
                } else {
                    SupportKind::Hinge
                },
                beam: text(&o, "beam"),
                at: field(&o, "at"),
            }),
            "efield" => s.fields.push(EField {
                id,
                magnitude: field(&o, "magnitude"),
                angle: field(&o, "angle"),
                at: pt(&o, "at"),
            }),
            _ => {}
        }
    }
    s.analysis = Analysis::from_name(v["analysis"].as_str().unwrap_or("forces"));
    s.collision = match v["collision"].as_str() {
        Some("inelastic") => CollisionKind::Inelastic,
        Some("restitution") => CollisionKind::Restitution,
        _ => CollisionKind::Elastic,
    };
    s.restitution = field(v, "restitution");
    s.g = field(v, "g");
    s.ke = field(v, "ke");
    s.drawn = v["drawn"] == true;
    s
}

/// A scene as the panel keeps it (for setups and practice problems made
/// on this side).
pub fn scene_json(s: &Scene) -> Value {
    let mut objects = Vec::new();
    for b in &s.bodies {
        let mut o = json!({
            "id": b.id, "type": match b.shape { Shape::Block => "block", Shape::Ball => "ball", Shape::Dot => "dot" },
            "name": b.name, "at": b.at, "size": b.size, "state": state_name(b.state),
        });
        let vals = [
            &b.mass, &b.charge, &b.v0, &b.launch, &b.v, &b.d, &b.t, &b.h, &b.range, &b.peak, &b.u,
            &b.u_angle, &b.w, &b.w_angle,
        ];
        for (k, f) in BODY_FIELDS.iter().zip(vals) {
            if !f.is_empty() {
                o[*k] = json!(f.0);
            }
        }
        if let Some(on) = &b.on {
            o["on"] = json!(on);
        }
        if let Some(c) = b.center {
            o["center"] = json!(c);
        }
        if !b.radius.is_empty() {
            o["radius"] = json!(b.radius.0);
        }
        if !b.at_beam.is_empty() {
            o["atBeam"] = json!(b.at_beam.0);
        }
        if let Some(m) = b.moves {
            o["moves"] = json!(m);
        }
        objects.push(o);
    }
    for x in &s.surfaces {
        let t = match x.kind {
            SurfaceKind::Floor => "floor",
            SurfaceKind::Ramp => "ramp",
            SurfaceKind::Wall => "wall",
            SurfaceKind::Ceiling => "ceiling",
        };
        objects.push(json!({ "id": x.id, "type": t, "a": x.a, "b": x.b, "angle": x.angle.0, "muS": x.mu_s.0, "muK": x.mu_k.0, "name": x.name }));
    }
    for p in &s.pulleys {
        objects.push(json!({ "id": p.id, "type": "pulley", "at": p.at, "r": p.r }));
    }
    for a in &s.anchors {
        objects.push(json!({ "id": a.id, "type": "anchor", "at": a.at }));
    }
    for r in &s.ropes {
        objects.push(json!({ "id": r.id, "type": "rope", "name": r.name, "nodes": r.nodes.iter().map(node_json).collect::<Vec<_>>(), "angles": r.angles.iter().map(|f| f.0.clone()).collect::<Vec<_>>() }));
    }
    for sp in &s.springs {
        objects.push(json!({ "id": sp.id, "type": "spring", "name": sp.name, "a": node_json(&sp.a), "b": node_json(&sp.b), "k": sp.k.0, "stretch": sp.stretch.0 }));
    }
    for f in &s.forces {
        objects.push(json!({ "id": f.id, "type": "force", "name": f.name, "on": f.on, "kind": f.kind.name(), "magnitude": f.magnitude.0, "angle": f.angle.0, "at": f.at.0, "drawn": f.drawn }));
    }
    for b in &s.beams {
        objects.push(json!({ "id": b.id, "type": "beam", "name": b.name, "a": b.a, "b": b.b, "mass": b.mass.0, "length": b.length.0, "angle": b.angle.0, "rotating": b.rotating, "verge": b.verge }));
    }
    for sp in &s.supports {
        objects.push(json!({ "id": sp.id, "type": if sp.kind == SupportKind::Pivot { "pivot" } else { "hinge" }, "beam": sp.beam, "at": sp.at.0 }));
    }
    for e in &s.fields {
        objects.push(json!({ "id": e.id, "type": "efield", "magnitude": e.magnitude.0, "angle": e.angle.0, "at": e.at }));
    }
    json!({
        "objects": objects,
        "analysis": s.analysis.name(),
        "collision": match s.collision { CollisionKind::Elastic => "elastic", CollisionKind::Inelastic => "inelastic", CollisionKind::Restitution => "restitution" },
        "restitution": s.restitution.0,
        "g": s.g.0,
        "ke": s.ke.0,
        "drawn": s.drawn,
    })
}

/// Rows as the panel adds them (generated, under the physics row).
pub fn rows_json(rows: &[draw::Row]) -> Value {
    Value::Array(
        rows.iter()
            .map(|r| {
                let mut o = json!({ "latex": r.latex, "color": r.color });
                if let Some(fv) = r.fill {
                    o["fillOpacity"] = json!(fv);
                }
                if let Some(w) = r.width {
                    o["width"] = json!(w);
                }
                if r.dashed {
                    o["style"] = json!("dashed");
                }
                if let Some(l) = &r.label {
                    o["label"] = json!(l);
                    o["showLabel"] = json!(true);
                }
                if let Some(s) = r.point_size {
                    o["pointSize"] = json!(s);
                }
                if let Some(d) = &r.domain {
                    o["domain"] = json!(d);
                }
                if let Some((id, part)) = &r.handle {
                    o["handle"] = json!({ "id": id, "part": part });
                }
                if let Some([lo, hi]) = r.slider {
                    o["slider"] = json!({ "min": lo, "max": hi, "step": null });
                }
                if r.hidden {
                    o["hidden"] = json!(true);
                }
                o
            })
            .collect(),
    )
}

pub fn solution_json(s: &Solution) -> Value {
    json!({
        "sections": s.sections.iter().map(|sec| json!({
            "title": sec.title,
            "steps": sec.steps.iter().map(|st| json!({ "note": st.note, "latex": st.latex })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "answers": s.answers.iter().map(|a| json!({
            "name": a.name, "what": a.what, "exact": a.exact, "value": a.value,
            "approx": a.approx, "unit": a.unit, "asked": a.asked, "key": a.key,
        })).collect::<Vec<_>>(),
        "diagrams": s.diagrams.iter().map(|d| json!({
            "id": d.id, "words": d.words, "axes": d.axis_names,
            "forces": d.forces.iter().map(|f| json!({
                "kind": f.kind.name(), "name": draw::label_text(&f.name), "size": f.size,
                "value": f.value, "dir": f.dir, "by": f.by,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "error": s.error,
        "notes": s.notes,
    })
}

fn options(v: &Value, solved: bool) -> draw::Options {
    let o = &v["view"];
    draw::Options {
        forces: o["forces"] != false,
        separate: o["separate"] == true,
        components: o["components"] == true,
        animate: (solved && o["animate"] == true).then(|| "t_{phys}".to_owned()),
        handles: o["handles"] != false,
    }
}

/// Answers a physics message from the panel: `draw` (rows only), `solve`
/// (rows with the forces, and the working), or `check` (a hand-drawn
/// diagram's findings).
pub fn reply(msg: &Value) -> Value {
    let scene = scene_from(&msg["scene"]);
    let id = msg["id"].clone();
    match msg["op"].as_str().unwrap_or("draw") {
        "solve" => {
            let sol = physics::solve(&scene);
            let rows = draw::draw(&scene, Some(&sol), &options(msg, true));
            json!({ "id": id, "op": "solve", "rows": rows_json(&rows), "solution": solution_json(&sol) })
        }
        "check" => {
            let findings = check::check(&scene);
            let rows = draw::draw(&scene, None, &options(msg, false));
            json!({
                "id": id, "op": "check", "rows": rows_json(&rows),
                "findings": findings.iter().map(|f| json!({
                    "body": f.body, "force": f.force, "kind": f.kind.name(),
                    "verdict": match f.verdict { check::Verdict::Right => "right", check::Verdict::Missing => "missing", check::Verdict::Extra => "extra", check::Verdict::WrongWay => "wrong" },
                    "text": f.text,
                })).collect::<Vec<_>>(),
            })
        }
        _ => {
            let rows = draw::draw(&scene, None, &options(msg, false));
            json!({ "id": id, "op": "draw", "rows": rows_json(&rows) })
        }
    }
}

/// `graphcalc --physics SCENE.json [OUT.gcalc]`: prints the solution and
/// writes a graph file of the drawing (to look at with --render-png
/// --open=OUT.gcalc).
pub fn cli(args: &[String]) -> Result<(), String> {
    let path = args.first().ok_or("--physics needs a scene file")?;
    // `--physics -`: answers panel messages, one JSON object a line on
    // stdin, as the app would (for the panel test harness).
    if path == "-" {
        for line in std::io::stdin().lines() {
            let line = line.map_err(|e| e.to_string())?;
            let msg: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            println!("{}", reply(&msg));
        }
        return Ok(());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let msg = if v["scene"].is_object() {
        v
    } else {
        json!({ "scene": v, "op": "solve", "view": { "separate": true } })
    };
    let mut msg = msg;
    if msg["op"].is_null() {
        msg["op"] = json!("solve");
    }
    let reply = reply(&msg);
    if let Some(out) = args.get(1) {
        let rows: Vec<Value> = reply["rows"].as_array().cloned().unwrap_or_default();
        let file = json!({ "format": "graphcalc", "version": 1, "rows": rows });
        std::fs::write(out, serde_json::to_string_pretty(&file).unwrap())
            .map_err(|e| e.to_string())?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&reply["solution"]).unwrap_or_default()
    );
    if reply["findings"].is_array() {
        println!(
            "{}",
            serde_json::to_string_pretty(&reply["findings"]).unwrap_or_default()
        );
    }
    Ok(())
}
