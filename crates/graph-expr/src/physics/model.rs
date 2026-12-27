//! From the scene to free body diagrams: which forces act on each body,
//! which way, how big (in letters), how each body can move, and the axes
//! its equations are written along.

use std::collections::HashMap;

use super::algebra::Equation;
use super::quantity::{exact, Quantities, Unit};
use super::scene::*;
use crate::symbolic::sym::{add, div, func, mul, n, neg, pow, powi, sqrt, var, Func, Sym};

pub type V = [Sym; 2];

fn v(x: Sym, y: Sym) -> V {
    [x, y]
}

pub fn dot(a: &V, b: &V) -> Sym {
    add(vec![
        mul(vec![a[0].clone(), b[0].clone()]),
        mul(vec![a[1].clone(), b[1].clone()]),
    ])
}

pub fn cross(a: &V, b: &V) -> Sym {
    add(vec![
        mul(vec![a[0].clone(), b[1].clone()]),
        neg(mul(vec![a[1].clone(), b[0].clone()])),
    ])
}

pub fn vneg(a: &V) -> V {
    [neg(a[0].clone()), neg(a[1].clone())]
}

fn axis(x: i128, y: i128) -> V {
    [n(x), n(y)]
}

fn sin(s: &Sym) -> Sym {
    func(Func::Sin, s.clone())
}

fn cos(s: &Sym) -> Sym {
    func(Func::Cos, s.clone())
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn len(a: P) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

fn unit(a: P) -> P {
    let l = len(a);
    if l < 1e-12 {
        [0.0, 0.0]
    } else {
        [a[0] / l, a[1] / l]
    }
}

/// A name with a subscript when there is one: m with A is m_A.
pub fn tagged(base: &str, tag: &str) -> String {
    if tag.is_empty() {
        base.to_owned()
    } else if let Some((b, s)) = base.split_once('_') {
        format!("{b}_{s}{tag}")
    } else {
        format!("{base}_{tag}")
    }
}

/// One force on a body: what pushes or pulls, how hard and which way.
#[derive(Clone, Debug)]
pub struct Arrow {
    pub kind: ForceKind,
    /// The name of the force (an engine name, as F_g, N_A, T_1, f_k).
    pub name: String,
    /// Its size in letters. Signed forces (static friction, a hinge's
    /// components, a compressed spring) may come out negative, meaning the
    /// other way.
    pub mag: Sym,
    /// The way it points, as an exact unit vector in letters.
    pub dir: V,
    /// What exerts it, in words.
    pub by: String,
    /// Where on a beam it acts (a distance from the first end).
    pub at: Option<Sym>,
    /// Where it is drawn from.
    pub point: P,
}

/// How a body may move.
#[derive(Clone, Debug)]
pub enum Motion {
    /// At rest (or steady): no acceleration.
    Fixed,
    /// Along a line `d`, with acceleration `a` along it.
    Line { d: V, a: Sym },
    /// Any way: both components to be found.
    Free { ax: Sym, ay: Sym },
    /// In a circle: acceleration v²/r towards the centre `c`.
    Circle { c: V, v: Sym, r: Sym },
}

#[derive(Clone, Debug)]
pub struct Axes {
    pub e1: V,
    pub e2: V,
    /// The subscripts the sums are written with: x and y, ∥ and ⊥, r and y.
    pub n1: String,
    pub n2: String,
    /// Why these axes, when they are not x and y.
    pub why: Option<String>,
}

impl Axes {
    fn xy() -> Axes {
        Axes {
            e1: axis(1, 0),
            e2: axis(0, 1),
            n1: "x".into(),
            n2: "y".into(),
            why: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BodyModel {
    pub id: String,
    pub tag: String,
    /// "block A", "the ball".
    pub words: String,
    pub mass: Sym,
    pub motion: Motion,
    pub axes: Axes,
    pub arrows: Vec<Arrow>,
    /// The surface it touches, if any: the up-slope tangent and normal.
    pub surface: Option<(V, V)>,
    /// Which group of roped-together bodies it is in.
    pub group: usize,
}

#[derive(Clone, Debug)]
pub struct BeamModel {
    pub id: String,
    pub tag: String,
    pub words: String,
    pub mass: Sym,
    pub length: Sym,
    /// Its direction from the first end, as letters.
    pub u: V,
    pub arrows: Vec<Arrow>,
    /// The point torques are taken about (a distance along it) and its name.
    pub pivot: (Sym, String),
    pub rotating: bool,
    /// The angular acceleration, when it turns.
    pub alpha: Option<Sym>,
}

/// How friction acts at one contact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Friction {
    None,
    /// As large as needed, either way: an unknown.
    Static,
    /// μ_s N against `sign` (the way it would move along the contact's
    /// up-slope direction).
    Verge(f64),
    /// μ_k N against the motion, which is `sign` along up-slope.
    Kinetic(f64),
}

/// What the solver decided for each group of bodies.
#[derive(Clone, Debug, Default)]
pub struct Choices {
    /// Group → (moving, direction sign along the group's line).
    pub groups: HashMap<usize, (bool, f64)>,
}

pub struct Model {
    pub q: Quantities,
    pub bodies: Vec<BodyModel>,
    pub beams: Vec<BeamModel>,
    /// Equations that tie bodies together (ropes, bodies moving together).
    pub ties: Vec<Equation>,
    pub notes: Vec<String>,
    /// Each group's bodies and whether it has friction to decide on.
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, Default)]
pub struct Group {
    pub bodies: Vec<String>,
    /// Any contact with a coefficient of friction typed or left as a letter.
    pub friction: bool,
    /// The state the problem gives (the first body's that isn't Auto).
    pub state: State,
}

/// A surface's up-slope tangent and outward normal, in letters, and its
/// direction on the page.
fn surface_frame(s: &Surface, q: &mut Quantities, ramp_tag: &str) -> (V, V, P, P) {
    match s.kind {
        SurfaceKind::Floor => (axis(1, 0), axis(0, 1), [1.0, 0.0], [0.0, 1.0]),
        SurfaceKind::Ceiling => (axis(1, 0), axis(0, -1), [1.0, 0.0], [0.0, -1.0]),
        SurfaceKind::Wall => {
            // The normal points away from the wall, toward where bodies are;
            // a wall drawn with its foot `a` and the room to the right of a→b
            // going up... decided by the caller through `wall_side`.
            (axis(0, 1), axis(1, 0), [0.0, 1.0], [1.0, 0.0])
        }
        SurfaceKind::Ramp => {
            let drawn = sub(s.b, s.a);
            let right = if drawn[0] >= 0.0 { 1 } else { -1 };
            let deg = drawn[1].abs().atan2(drawn[0].abs()).to_degrees().round();
            let field = if s.angle.is_empty() {
                Field(format!("{deg}"))
            } else {
                s.angle.clone()
            };
            let th = q.field(
                &tagged("theta", ramp_tag),
                &field,
                Unit::Angle,
                "Angle of the ramp",
            );
            let t = v(mul(vec![n(right), cos(&th)]), sin(&th));
            let nn = v(mul(vec![n(-right), sin(&th)]), cos(&th));
            let g = q.guess(&th);
            let tn = [right as f64 * g.cos(), g.sin()];
            let nnum = [-(right as f64) * g.sin(), g.cos()];
            (t, nn, tn, nnum)
        }
    }
}

/// Which side of a wall a point is on: +1 right of it, −1 left.
fn wall_side(s: &Surface, p: P) -> f64 {
    if p[0] >= (s.a[0] + s.b[0]) / 2.0 {
        1.0
    } else {
        -1.0
    }
}

/// A direction on the page as exact letters: an axis or a surface's
/// direction when it is close to one, else an angle from the horizontal
/// (`name`, with the drawn angle as its value unless typed).
fn direction(
    d: P,
    near: &[(V, P)],
    q: &mut Quantities,
    name: &str,
    typed: Option<&Field>,
    what: &str,
    snap: f64,
) -> (V, P) {
    let d = unit(d);
    if typed.is_none_or(|f| f.is_empty()) {
        for (s, sn) in near {
            let c = d[0] * sn[0] + d[1] * sn[1];
            if c > 0.97 {
                return (s.clone(), *sn);
            }
            if c < -0.97 {
                return (vneg(s), [-sn[0], -sn[1]]);
            }
        }
        for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if d[0] * x as f64 + d[1] * y as f64 > snap {
                return (axis(x, y), [x as f64, y as f64]);
            }
        }
    }
    let sx: i128 = if d[0] < 0.0 { -1 } else { 1 };
    let sy: i128 = if d[1] < 0.0 { -1 } else { 1 };
    let deg = d[1].abs().atan2(d[0].abs()).to_degrees().round();
    let field = match typed {
        Some(f) if !f.is_empty() => f.clone(),
        _ => Field(format!("{deg}")),
    };
    let a = q.field(name, &field, Unit::Angle, what);
    let g = q.guess(&a);
    (
        v(mul(vec![n(sx), cos(&a)]), mul(vec![n(sy), sin(&a)])),
        [sx as f64 * g.cos(), sy as f64 * g.sin()],
    )
}

/// The letters for the scene's directions and lengths, reused as the
/// scene is built.
struct Builder {
    q: Quantities,
    /// Body id → its tag (A, B …), empty with one body.
    tags: HashMap<String, String>,
    /// Body id → (up-slope tangent, normal) letters and on-page, for the
    /// surface it is on.
    frames: HashMap<String, (V, V, P, P)>,
    angle_names: Vec<&'static str>,
    next_angle: usize,
    notes: Vec<String>,
}

const ANGLE_LETTERS: [&str; 8] = [
    "alpha", "beta", "gamma", "phi", "psi", "delta", "epsilon", "omega",
];

impl Builder {
    fn angle_name(&mut self) -> String {
        let i = self.next_angle;
        self.next_angle += 1;
        if i < self.angle_names.len() {
            self.angle_names[i].to_owned()
        } else {
            format!("alpha_{}", i - self.angle_names.len() + 2)
        }
    }

    fn tag(&self, body: &str) -> String {
        self.tags.get(body).cloned().unwrap_or_default()
    }
}

/// Builds every body's free body diagram, given what has been decided
/// about which groups move.
pub fn build(scene: &Scene, choices: &Choices) -> Model {
    let mut b = Builder {
        q: Quantities::default(),
        tags: HashMap::new(),
        frames: HashMap::new(),
        angle_names: ANGLE_LETTERS.to_vec(),
        next_angle: 0,
        notes: Vec::new(),
    };
    let g =
        b.q.field("g", &scene.g, Unit::Accel, "Acceleration due to gravity");
    let several = scene.bodies.len() + scene.beams.len() > 1;
    for (i, body) in scene.bodies.iter().enumerate() {
        let tag = if several {
            if body.name.trim().is_empty() {
                ((b'A' + i as u8) as char).to_string()
            } else {
                body.name.trim().to_owned()
            }
        } else {
            String::new()
        };
        b.tags.insert(body.id.clone(), tag);
    }
    let ramps: Vec<&Surface> = scene
        .surfaces
        .iter()
        .filter(|s| s.kind == SurfaceKind::Ramp)
        .collect();
    let rough: Vec<&Surface> = scene
        .surfaces
        .iter()
        .filter(|s| !s.mu_s.is_empty() || !s.mu_k.is_empty())
        .collect();
    // The surface frames, once each.
    let mut surface_frames: HashMap<String, (V, V, P, P)> = HashMap::new();
    for s in &scene.surfaces {
        let tag = if ramps.len() > 1 {
            ramps
                .iter()
                .position(|r| r.id == s.id)
                .map(|i| (i + 1).to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        surface_frames.insert(s.id.clone(), surface_frame(s, &mut b.q, &tag));
    }
    for body in &scene.bodies {
        let Some(on) = &body.on else { continue };
        if let Some(s) = scene.surface(on) {
            let mut f = surface_frames[&s.id].clone();
            if s.kind == SurfaceKind::Wall {
                let side = wall_side(s, body.at);
                f.1 = axis(side as i128, 0);
                f.3 = [side, 0.0];
            }
            b.frames.insert(body.id.clone(), f);
        } else if scene.body(on).is_some() {
            b.frames.insert(
                body.id.clone(),
                (axis(1, 0), axis(0, 1), [1.0, 0.0], [0.0, 1.0]),
            );
        }
    }

    // Groups: bodies tied by ropes over pulleys, or resting on each other.
    let mut group: HashMap<String, usize> = HashMap::new();
    for (i, body) in scene.bodies.iter().enumerate() {
        group.insert(body.id.clone(), i);
    }
    let find = |g: &HashMap<String, usize>, id: &str| g.get(id).copied().unwrap_or(0);
    let mut merges: Vec<(String, String)> = Vec::new();
    for r in &scene.ropes {
        let ends: Vec<&String> = r
            .nodes
            .iter()
            .filter_map(|n| match n {
                Node::Body(id) => Some(id),
                _ => None,
            })
            .collect();
        if ends.len() == 2 {
            merges.push((ends[0].clone(), ends[1].clone()));
        }
    }
    for body in &scene.bodies {
        if let Some(on) = &body.on {
            if scene.body(on).is_some() && body.state != State::Sliding {
                merges.push((body.id.clone(), on.clone()));
            }
        }
    }
    for _ in 0..scene.bodies.len() {
        for (x, y) in &merges {
            let (gx, gy) = (find(&group, x), find(&group, y));
            if gx != gy {
                let (lo, hi) = (gx.min(gy), gx.max(gy));
                for v in group.values_mut() {
                    if *v == hi {
                        *v = lo;
                    }
                }
            }
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut group_index: HashMap<usize, usize> = HashMap::new();
    for body in &scene.bodies {
        let gid = find(&group, &body.id);
        let gi = *group_index.entry(gid).or_insert_with(|| {
            groups.push(Group::default());
            groups.len() - 1
        });
        let gr = &mut groups[gi];
        gr.bodies.push(body.id.clone());
        if gr.state == State::Auto {
            gr.state = body.state;
        }
        if let Some(on) = &body.on {
            if let Some(s) = scene.surface(on) {
                if !s.mu_s.is_empty() || !s.mu_k.is_empty() {
                    gr.friction = true;
                }
            }
        }
    }
    let group_of = |id: &str| -> usize { group_index[&find(&group, id)] };

    // Rope pieces: from each body end, the way the rope leaves it.
    let mut tension_names: HashMap<String, String> = HashMap::new();
    for (i, r) in scene.ropes.iter().enumerate() {
        let nm = if scene.ropes.len() == 1 {
            "T".to_owned()
        } else if r.name.trim().is_empty() {
            format!("T_{}", i + 1)
        } else {
            tagged("T", r.name.trim())
        };
        tension_names.insert(r.id.clone(), nm);
    }

    // Each body's line of motion (before ropes set the sense).
    let mut lines: HashMap<String, (V, P)> = HashMap::new();
    let mut tied_to_fixed: HashMap<String, bool> = HashMap::new();
    for body in &scene.bodies {
        let mut ropes_here = 0;
        let mut fixed = false;
        for r in &scene.ropes {
            for (k, nd) in r.nodes.iter().enumerate() {
                if *nd != Node::Body(body.id.clone()) {
                    continue;
                }
                ropes_here += 1;
                let other = if k == 0 {
                    r.nodes.get(1)
                } else {
                    r.nodes.get(k - 1)
                };
                if matches!(other, Some(Node::Anchor(_)) | Some(Node::Beam(..))) {
                    fixed = true;
                }
            }
        }
        for s in &scene.springs {
            let ends = [&s.a, &s.b];
            if ends.iter().any(|e| **e == Node::Body(body.id.clone())) {
                ropes_here += 1;
            }
        }
        if let Some(f) = b.frames.get(&body.id) {
            lines.insert(body.id.clone(), (f.0.clone(), f.2));
        } else if ropes_here > 0 && !fixed {
            lines.insert(body.id.clone(), (axis(0, -1), [0.0, -1.0]));
        }
        tied_to_fixed.insert(body.id.clone(), fixed);
    }

    // Directions of motion: along each group's ropes, so one acceleration
    // describes them all.
    let mut sense: HashMap<String, (V, P)> = HashMap::new();
    let rope_dir_at = rope_leaves;
    for gr in &groups {
        let Some(first) = gr.bodies.first() else {
            continue;
        };
        let Some((l, ln)) = lines.get(first).cloned() else {
            continue;
        };
        // Downhill on a slope, down when hanging, as the problem says when
        // it says.
        let body = scene.body(first).unwrap();
        let (mut d, mut dn) = (l.clone(), ln);
        let downhill = ln[1] > 1e-9;
        if downhill {
            d = vneg(&d);
            dn = [-dn[0], -dn[1]];
        }
        if let Some(m) = body.moves {
            if m[0] * dn[0] + m[1] * dn[1] < 0.0 {
                d = vneg(&d);
                dn = [-dn[0], -dn[1]];
            }
        }
        sense.insert(first.clone(), (d, dn));
        // Spread along the ropes.
        for _ in 0..gr.bodies.len() {
            for r in &scene.ropes {
                let ends: Vec<(usize, String)> = r
                    .nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(k, n)| match n {
                        Node::Body(id) => Some((k, id.clone())),
                        _ => None,
                    })
                    .collect();
                if ends.len() != 2 {
                    continue;
                }
                for (x, y) in [(0, 1), (1, 0)] {
                    let (kx, idx) = &ends[x];
                    let (ky, idy) = &ends[y];
                    if sense.contains_key(idy) || !sense.contains_key(idx) {
                        continue;
                    }
                    let (Some(ux), Some(uy)) =
                        (rope_dir_at(scene, r, *kx), rope_dir_at(scene, r, *ky))
                    else {
                        continue;
                    };
                    let dx = sense[idx].1;
                    let along = dx[0] * ux[0] + dx[1] * ux[1];
                    let Some((ly, lyn)) = lines.get(idy).cloned() else {
                        continue;
                    };
                    // y moves so the rope keeps its length.
                    let want = -along.signum();
                    let c = lyn[0] * uy[0] + lyn[1] * uy[1];
                    let (dy, dyn_) = if c * want >= 0.0 {
                        (ly, lyn)
                    } else {
                        (vneg(&ly), [-lyn[0], -lyn[1]])
                    };
                    sense.insert(idy.clone(), (dy, dyn_));
                }
            }
            // Stacked bodies move the same way as what they are on.
            for body in &scene.bodies {
                if let Some(on) = &body.on {
                    if sense.contains_key(on) && !sense.contains_key(&body.id) {
                        if let Some((l, ln)) = lines.get(&body.id).cloned() {
                            let (_, on_n) = sense[on].clone();
                            let s = if ln[0] * on_n[0] + ln[1] * on_n[1] >= 0.0 {
                                1
                            } else {
                                -1
                            };
                            let d = if s > 0 { l } else { vneg(&l) };
                            sense
                                .insert(body.id.clone(), (d, [ln[0] * s as f64, ln[1] * s as f64]));
                        }
                    }
                }
            }
        }
    }

    // Accelerations: one letter per group.
    let moving_groups: Vec<usize> = (0..groups.len())
        .filter(|g| choices.groups.get(g).is_some_and(|c| c.0))
        .collect();
    let mut models: Vec<BodyModel> = Vec::new();
    let multi_groups = moving_groups.len() > 1;
    for body in &scene.bodies {
        let tag = b.tag(&body.id);
        let gi = group_of(&body.id);
        let mass = b.q.field(
            &tagged("m", &tag),
            &body.mass,
            Unit::Mass,
            &format!("Mass of {}", words_of(body, &tag)),
        );
        let choice = choices.groups.get(&gi).copied().unwrap_or((false, 1.0));
        let flip = choice.1 < 0.0;
        let a_name = if multi_groups {
            let first = &groups[gi].bodies[0];
            tagged("a", &b.tag(first))
        } else {
            "a".to_owned()
        };
        let motion = if body.state == State::Circle {
            let c = body.center.unwrap_or([body.at[0] - 1.0, body.at[1]]);
            let cd = unit(sub(c, body.at));
            let cv = if cd[0].abs() >= cd[1].abs() {
                axis(cd[0].signum() as i128, 0)
            } else {
                axis(0, cd[1].signum() as i128)
            };
            let r = b.q.field(
                &tagged("r", &tag),
                &body.radius,
                Unit::Length,
                "Radius of the circle",
            );
            let sp = b.q.field(
                &tagged("v", &tag),
                &body.v,
                Unit::Speed,
                &format!("Speed of {}", words_of(body, &tag)),
            );
            Motion::Circle { c: cv, v: sp, r }
        } else if !choice.0 {
            Motion::Fixed
        } else if let Some((d, _)) = sense.get(&body.id) {
            let d = if flip { vneg(d) } else { d.clone() };
            let a = b.q.unknown(&a_name, Unit::Accel, "Acceleration");
            Motion::Line { d, a }
        } else if tied_to_fixed.get(&body.id) == Some(&true) {
            Motion::Fixed
        } else {
            let ax =
                b.q.unknown(&tagged("a_x", &tag), Unit::Accel, "Acceleration, x part");
            let ay =
                b.q.unknown(&tagged("a_y", &tag), Unit::Accel, "Acceleration, y part");
            Motion::Free { ax, ay }
        };
        let frame = b.frames.get(&body.id).cloned();
        let axes = match (&motion, &frame) {
            (Motion::Circle { c, .. }, _) => {
                let e2 = if matches!(c[1], Sym::Num(q) if q.is_zero()) {
                    axis(0, 1)
                } else {
                    axis(1, 0)
                };
                Axes {
                    e1: c.clone(),
                    e2,
                    n1: "r".into(),
                    n2: if matches!(c[1], Sym::Num(q) if q.is_zero()) { "y".into() } else { "x".into() },
                    why: Some("Take one axis toward the centre of the circle (r), since the acceleration $\\frac{v^{2}}{r}$ points there".into()),
                }
            }
            (_, Some((t, nn, tn, _))) if tn[1].abs() > 1e-9 && tn[0].abs() > 1e-9 => {
                let e1 = match &motion {
                    Motion::Line { d, .. } => d.clone(),
                    _ => t.clone(),
                };
                Axes {
                    e1,
                    e2: nn.clone(),
                    n1: "\\parallel".into(),
                    n2: "\\perp".into(),
                    why: Some("Tilt the axes along the slope (∥) and across it (⊥), so the acceleration has only one part".into()),
                }
            }
            (Motion::Line { d, .. }, _) => {
                if matches!(&d[0], Sym::Num(q) if q.is_zero()) {
                    Axes {
                        e1: axis(1, 0),
                        e2: d.clone(),
                        n1: "x".into(),
                        n2: "y".into(),
                        why: None,
                    }
                } else {
                    Axes {
                        e1: d.clone(),
                        e2: axis(0, 1),
                        n1: "x".into(),
                        n2: "y".into(),
                        why: None,
                    }
                }
            }
            _ => Axes::xy(),
        };
        models.push(BodyModel {
            id: body.id.clone(),
            tag: tag.clone(),
            words: words_of(body, &tag),
            mass,
            motion,
            axes,
            arrows: Vec::new(),
            surface: frame.map(|f| (f.0, f.1)),
            group: gi,
        });
        // Gravity.
        let m = models.last().unwrap().mass.clone();
        models.last_mut().unwrap().arrows.push(Arrow {
            kind: ForceKind::Gravity,
            name: tagged("F_g", &tag),
            mag: mul(vec![m, g.clone()]),
            dir: axis(0, -1),
            by: "Earth".into(),
            at: None,
            point: body.at,
        });
    }

    // Contacts: normal force and friction.
    for body in &scene.bodies {
        let Some(on) = &body.on else { continue };
        let tag = b.tag(&body.id);
        let gi = group_of(&body.id);
        let Some((t, nn, tn, _nnum)) = b.frames.get(&body.id).cloned() else {
            continue;
        };
        let (mu_s_f, mu_k_f, what, lower) = if let Some(s) = scene.surface(on) {
            let sw = match s.kind {
                SurfaceKind::Floor => "the floor",
                SurfaceKind::Ramp => "the ramp",
                SurfaceKind::Wall => "the wall",
                SurfaceKind::Ceiling => "the ceiling",
            };
            (s.mu_s.clone(), s.mu_k.clone(), sw.to_owned(), None)
        } else if let Some(o) = scene.body(on) {
            // The lower body's top: its friction is the upper body's
            // (typed on the upper body's surface boxes, as μ between them).
            let lower_surface = o.on.as_ref().and_then(|x| scene.surface(x));
            let _ = lower_surface;
            (
                Field::empty(),
                Field::empty(),
                format!("block {}", b.tag(on)),
                Some(on.clone()),
            )
        } else {
            continue;
        };
        let surf_tag = if rough.len() > 1 {
            scene
                .surfaces
                .iter()
                .find(|s| &s.id == on)
                .map(|s| {
                    if s.name.is_empty() {
                        tag.clone()
                    } else {
                        s.name.clone()
                    }
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let normal = b.q.unknown(
            &tagged("N", &tag),
            Unit::Force,
            &format!("Normal force on {}", words_of(body, &tag)),
        );
        let point = body.at;
        let mi = models.iter().position(|m| m.id == body.id).unwrap();
        models[mi].arrows.push(Arrow {
            kind: ForceKind::Normal,
            name: tagged("N", &tag),
            mag: normal.clone(),
            dir: nn.clone(),
            by: what.clone(),
            at: None,
            point,
        });
        if let Some(lo) = &lower {
            let li = models.iter().position(|m| &m.id == lo).unwrap();
            models[li].arrows.push(Arrow {
                kind: ForceKind::Normal,
                name: tagged("N", &tag),
                mag: normal.clone(),
                dir: vneg(&nn),
                by: format!("block {}", tag),
                at: None,
                point: scene.body(lo).map_or(point, |x| x.at),
            });
        }
        let has_friction = !mu_s_f.is_empty() || !mu_k_f.is_empty() || lower.is_some();
        if !has_friction {
            continue;
        }
        let gch = choices.groups.get(&gi).copied().unwrap_or((false, 1.0));
        let state = body.state;
        // The way it moves (or would) along the up-slope tangent.
        let along = sense
            .get(&body.id)
            .map(|(_, dn)| (dn[0] * tn[0] + dn[1] * tn[1]).signum())
            .unwrap_or(-1.0)
            * gch.1;
        let mode = if lower.is_some() {
            if state == State::Sliding {
                Friction::Kinetic(along)
            } else {
                Friction::Static
            }
        } else {
            match state {
                State::Verge => Friction::Verge(along),
                State::Steady | State::Sliding => Friction::Kinetic(along),
                State::Rest => Friction::Static,
                State::Circle => Friction::Static,
                State::Auto if gch.0 => Friction::Kinetic(along),
                State::Auto => Friction::Static,
            }
        };
        let (mag, dir, nm) = match mode {
            Friction::None => continue,
            Friction::Static => {
                let f = b.q.unknown(
                    &tagged("f_s", &tag),
                    Unit::Force,
                    &format!("Static friction on {}", words_of(body, &tag)),
                );
                (f, t.clone(), tagged("f_s", &tag))
            }
            Friction::Verge(s) => {
                let mu = b.q.field(
                    &tagged("mu_s", &surf_tag),
                    &mu_s_f,
                    Unit::None,
                    "Coefficient of static friction",
                );
                let d = if s > 0.0 { vneg(&t) } else { t.clone() };
                (mul(vec![mu, normal.clone()]), d, tagged("f_s", &tag))
            }
            Friction::Kinetic(s) => {
                let field = if mu_k_f.is_empty() { &mu_s_f } else { &mu_k_f };
                let mu = b.q.field(
                    &tagged("mu_k", &surf_tag),
                    field,
                    Unit::None,
                    "Coefficient of kinetic friction",
                );
                let d = if s > 0.0 { vneg(&t) } else { t.clone() };
                (mul(vec![mu, normal.clone()]), d, tagged("f_k", &tag))
            }
        };
        models[mi].arrows.push(Arrow {
            kind: ForceKind::Friction,
            name: nm.clone(),
            mag: mag.clone(),
            dir: dir.clone(),
            by: what.clone(),
            at: None,
            point,
        });
        if let Some(lo) = &lower {
            let li = models.iter().position(|m| &m.id == lo).unwrap();
            models[li].arrows.push(Arrow {
                kind: ForceKind::Friction,
                name: nm,
                mag,
                dir: vneg(&dir),
                by: format!("block {}", tag),
                at: None,
                point: scene.body(lo).map_or(point, |x| x.at),
            });
        }
    }

    // Ropes.
    let mut beam_arrows: HashMap<String, Vec<Arrow>> = HashMap::new();
    let mut ties: Vec<Equation> = Vec::new();
    for r in &scene.ropes {
        let tn = tension_names[&r.id].clone();
        let t = b.q.unknown(
            &tn,
            Unit::Force,
            if scene.ropes.len() == 1 {
                "Tension in the rope"
            } else {
                "Tension"
            },
        );
        let last = r.nodes.len().saturating_sub(1);
        for (k, nd) in r.nodes.iter().enumerate() {
            let next = if k == 0 {
                r.nodes.get(1)
            } else if k == last {
                r.nodes.get(k - 1)
            } else {
                None
            };
            let Some(next) = next else { continue };
            let (Some(here), Some(_)) = (scene.node_at(nd), scene.node_at(next)) else {
                continue;
            };
            let Some(leaves) = rope_leaves(scene, r, k) else {
                continue;
            };
            let there = [here[0] + leaves[0], here[1] + leaves[1]];
            let piece = if k == 0 { 0 } else { last.saturating_sub(1) };
            let typed = r.angles.get(piece).filter(|f| !f.is_empty()).cloned();
            match nd {
                Node::Body(id) => {
                    let near: Vec<(V, P)> = b
                        .frames
                        .get(id)
                        .map(|f| vec![(f.0.clone(), f.2)])
                        .unwrap_or_default();
                    let nm = b.angle_name();
                    let snap = if matches!(next, Node::Pulley(_)) {
                        0.96
                    } else {
                        0.995
                    };
                    let (dir, _) = direction(
                        sub(there, here),
                        &near,
                        &mut b.q,
                        &nm,
                        typed.as_ref(),
                        "Angle of the rope above or below the horizontal",
                        snap,
                    );
                    let Some(mi) = models.iter().position(|m| &m.id == id) else {
                        continue;
                    };
                    models[mi].arrows.push(Arrow {
                        kind: ForceKind::Tension,
                        name: tn.clone(),
                        mag: t.clone(),
                        dir,
                        by: "the rope".into(),
                        at: None,
                        point: here,
                    });
                }
                Node::Beam(id, at) => {
                    let nm = b.angle_name();
                    let (dir, _) = direction(
                        sub(there, here),
                        &[],
                        &mut b.q,
                        &nm,
                        typed.as_ref(),
                        "Angle of the rope above or below the horizontal",
                        0.995,
                    );
                    let s = beam_position(scene, id, at, &mut b.q, "s_T");
                    beam_arrows.entry(id.clone()).or_default().push(Arrow {
                        kind: ForceKind::Tension,
                        name: tn.clone(),
                        mag: t.clone(),
                        dir,
                        by: "the rope".into(),
                        at: Some(s),
                        point: here,
                    });
                }
                _ => {}
            }
        }
        let _ = &mut ties;
    }

    // Springs.
    for (i, s) in scene.springs.iter().enumerate() {
        let st = if scene.springs.len() == 1 {
            String::new()
        } else if s.name.is_empty() {
            (i + 1).to_string()
        } else {
            s.name.clone()
        };
        let k =
            b.q.field(&tagged("k", &st), &s.k, Unit::Stiffness, "Spring constant");
        let x = b.q.field(
            &tagged("x", &st),
            &s.stretch,
            Unit::Length,
            "How far the spring is stretched",
        );
        for (here_n, there_n) in [(&s.a, &s.b), (&s.b, &s.a)] {
            let Node::Body(id) = here_n else { continue };
            let (Some(here), Some(there)) = (scene.node_at(here_n), scene.node_at(there_n)) else {
                continue;
            };
            let near: Vec<(V, P)> = b
                .frames
                .get(id)
                .map(|f| vec![(f.0.clone(), f.2)])
                .unwrap_or_default();
            let nm = b.angle_name();
            let (dir, _) = direction(
                sub(there, here),
                &near,
                &mut b.q,
                &nm,
                None,
                "Angle of the spring",
                0.995,
            );
            let Some(mi) = models.iter().position(|m| &m.id == id) else {
                continue;
            };
            models[mi].arrows.push(Arrow {
                kind: ForceKind::Spring,
                name: tagged("F_s", &st),
                mag: mul(vec![k.clone(), x.clone()]),
                dir,
                by: "the spring".into(),
                at: None,
                point: here,
            });
        }
    }

    // Applied forces.
    let applied: Vec<&Force> = scene.forces.iter().filter(|f| !f.drawn).collect();
    for (i, f) in applied.iter().enumerate() {
        let nm = if f.name.trim().is_empty() {
            if applied.len() == 1 {
                "F".to_owned()
            } else {
                format!("F_{}", i + 1)
            }
        } else {
            f.name.trim().to_owned()
        };
        let mag = b.q.field(&nm, &f.magnitude, Unit::Force, "Applied force");
        let ang_name = if applied.len() == 1 {
            "phi".to_owned()
        } else {
            format!("phi_{}", i + 1)
        };
        let ang = b.q.field(
            &ang_name,
            &f.angle,
            Unit::Angle,
            "Direction of the applied force, from the +x axis",
        );
        let dir = v(cos(&ang), sin(&ang));
        let arrow = Arrow {
            kind: ForceKind::Applied,
            name: nm.clone(),
            mag,
            dir,
            by: "the push or pull".into(),
            at: None,
            point: scene.body(&f.on).map_or([0.0, 0.0], |x| x.at),
        };
        if let Some(mi) = models.iter().position(|m| m.id == f.on) {
            models[mi].arrows.push(arrow);
        } else if scene.beam(&f.on).is_some() {
            let s = beam_position(scene, &f.on, &f.at, &mut b.q, &tagged("s", &nm));
            let point = scene
                .node_at(&Node::Beam(f.on.clone(), f.at.clone()))
                .unwrap_or([0.0, 0.0]);
            beam_arrows.entry(f.on.clone()).or_default().push(Arrow {
                at: Some(s),
                point,
                ..arrow
            });
        }
    }

    // Electric forces: between charges, and from uniform fields.
    let charged: Vec<&Body> = scene
        .bodies
        .iter()
        .filter(|x| !x.charge.is_empty())
        .collect();
    if !charged.is_empty() {
        let mut qs: HashMap<String, Sym> = HashMap::new();
        for c in &charged {
            let tag = b.tag(&c.id);
            let qq = b.q.field(
                &tagged("q", &tag),
                &c.charge,
                Unit::Charge,
                &format!("Charge of {}", words_of(c, &tag)),
            );
            qs.insert(c.id.clone(), qq);
        }
        if charged.len() > 1 {
            let ke =
                b.q.field("k_e", &scene.ke, Unit::Coulomb, "Coulomb's constant");
            for c in &charged {
                for o in &charged {
                    if c.id == o.id {
                        continue;
                    }
                    let d = sub(c.at, o.at);
                    let (dx, dy) = (exact(d[0]), exact(d[1]));
                    let r2 = add(vec![powi(dx.clone(), 2), powi(dy.clone(), 2)]);
                    let r = sqrt(r2.clone());
                    let dir = v(div(dx, r.clone()), div(dy, r));
                    let mag = div(
                        mul(vec![ke.clone(), qs[&c.id].clone(), qs[&o.id].clone()]),
                        r2,
                    );
                    let mi = models.iter().position(|m| m.id == c.id).unwrap();
                    let (tc, to) = (b.tag(&c.id), b.tag(&o.id));
                    models[mi].arrows.push(Arrow {
                        kind: ForceKind::Electric,
                        name: format!("F_{to}{tc}"),
                        mag,
                        dir,
                        by: format!("charge {}", to),
                        at: None,
                        point: c.at,
                    });
                }
            }
        }
        for (i, fe) in scene.fields.iter().enumerate() {
            let ft = if scene.fields.len() == 1 {
                String::new()
            } else {
                (i + 1).to_string()
            };
            let e = b.q.field(
                &tagged("E", &ft),
                &fe.magnitude,
                Unit::FieldStrength,
                "Electric field strength",
            );
            let ang = b.q.field(
                &tagged("phi_E", &ft),
                &fe.angle,
                Unit::Angle,
                "Direction of the electric field",
            );
            for c in &charged {
                let mi = models.iter().position(|m| m.id == c.id).unwrap();
                let tag = b.tag(&c.id);
                models[mi].arrows.push(Arrow {
                    kind: ForceKind::Electric,
                    name: tagged("F_E", &tag),
                    mag: mul(vec![qs[&c.id].clone(), e.clone()]),
                    dir: v(cos(&ang), sin(&ang)),
                    by: "the electric field".into(),
                    at: None,
                    point: c.at,
                });
            }
        }
    }

    // Beams.
    let mut beams = Vec::new();
    for (i, bm) in scene.beams.iter().enumerate() {
        let tag = if scene.beams.len() > 1 {
            if bm.name.is_empty() {
                (i + 1).to_string()
            } else {
                bm.name.clone()
            }
        } else {
            String::new()
        };
        let drawn = sub(bm.b, bm.a);
        let lfield = if bm.length.is_empty() {
            Field(format!("{}", (len(drawn) * 10.0).round() / 10.0))
        } else {
            bm.length.clone()
        };
        let big_l = b.q.field(
            &tagged("L", &tag),
            &lfield,
            Unit::Length,
            "Length of the beam",
        );
        let mass =
            b.q.field(&tagged("M", &tag), &bm.mass, Unit::Mass, "Mass of the beam");
        let ud = unit(drawn);
        let th_name = if ramps.is_empty() {
            tagged("theta", &tag)
        } else {
            tagged("theta_b", &tag)
        };
        let (u, _) = direction(
            ud,
            &[],
            &mut b.q,
            &th_name,
            Some(&bm.angle).filter(|f| !f.is_empty()),
            "Angle of the beam above the horizontal",
            0.995,
        );
        let mut arrows: Vec<Arrow> = Vec::new();
        let mid = [(bm.a[0] + bm.b[0]) / 2.0, (bm.a[1] + bm.b[1]) / 2.0];
        arrows.push(Arrow {
            kind: ForceKind::Gravity,
            name: tagged(
                "F_g",
                &if tag.is_empty() && !scene.bodies.is_empty() {
                    "beam".to_owned()
                } else {
                    tag.clone()
                },
            ),
            mag: mul(vec![mass.clone(), g.clone()]),
            dir: axis(0, -1),
            by: "Earth".into(),
            at: Some(div(big_l.clone(), n(2))),
            point: mid,
        });
        // Supports.
        let mut pivot: Option<(Sym, String)> = None;
        for (si, sp) in scene
            .supports
            .iter()
            .filter(|s| s.beam == bm.id)
            .enumerate()
        {
            let st = if scene.supports.len() > 1 {
                (si + 1).to_string()
            } else {
                String::new()
            };
            let s = beam_position(
                scene,
                &bm.id,
                &sp.at,
                &mut b.q,
                &tagged("s", &format!("P{st}")),
            );
            let point = scene
                .node_at(&Node::Beam(bm.id.clone(), sp.at.clone()))
                .unwrap_or(bm.a);
            match sp.kind {
                SupportKind::Hinge => {
                    let hx =
                        b.q.unknown(&tagged("H_x", &st), Unit::Force, "Hinge force, x part");
                    let hy =
                        b.q.unknown(&tagged("H_y", &st), Unit::Force, "Hinge force, y part");
                    arrows.push(Arrow {
                        kind: ForceKind::Reaction,
                        name: tagged("H_x", &st),
                        mag: hx,
                        dir: axis(1, 0),
                        by: "the hinge".into(),
                        at: Some(s.clone()),
                        point,
                    });
                    arrows.push(Arrow {
                        kind: ForceKind::Reaction,
                        name: tagged("H_y", &st),
                        mag: hy,
                        dir: axis(0, 1),
                        by: "the hinge".into(),
                        at: Some(s.clone()),
                        point,
                    });
                    if pivot.is_none() {
                        pivot = Some((s, "the hinge".into()));
                    }
                }
                SupportKind::Pivot => {
                    let nn = b.q.unknown(&tagged("R", &st), Unit::Force, "Support force");
                    arrows.push(Arrow {
                        kind: ForceKind::Reaction,
                        name: tagged("R", &st),
                        mag: nn,
                        dir: axis(0, 1),
                        by: "the support".into(),
                        at: Some(s.clone()),
                        point,
                    });
                    if pivot.is_none() {
                        pivot = Some((s, "the support".into()));
                    }
                }
            }
        }
        // Ends touching surfaces: a ladder on the floor and against a wall.
        let mut contact_count = 0;
        // A hinged or pivoted end is held by its support, not by what it touches.
        let drawn_len = ((bm.b[0] - bm.a[0]).powi(2) + (bm.b[1] - bm.a[1]).powi(2)).sqrt();
        let len_num = super::quantity::number(&bm.length).unwrap_or(drawn_len);
        let held = |end_at: f64| {
            scene
                .supports
                .iter()
                .filter(|sp| sp.beam == bm.id)
                .any(|sp| {
                    super::quantity::number(&sp.at)
                        .is_some_and(|x| (x - end_at).abs() <= 0.05 * len_num.max(1e-9))
                })
        };
        for (end, at_s, p) in [("first", n(0), bm.a), ("second", big_l.clone(), bm.b)] {
            if held(if end == "first" { 0.0 } else { len_num }) {
                continue;
            }
            let Some(s) = touching(scene, p) else {
                continue;
            };
            contact_count += 1;
            let ct = (contact_count).to_string();
            let (t, mut nn, _, _) = surface_frames[&s.id].clone();
            if s.kind == SurfaceKind::Wall {
                let other = if end == "first" { bm.b } else { bm.a };
                nn = axis(wall_side(s, other) as i128, 0);
            }
            let sw = match s.kind {
                SurfaceKind::Wall => "the wall",
                SurfaceKind::Ceiling => "the ceiling",
                _ => "the floor",
            };
            let normal_name = tagged("N", &ct);
            let normal = b.q.unknown(
                &normal_name,
                Unit::Force,
                &format!("Normal force from {sw}"),
            );
            arrows.push(Arrow {
                kind: ForceKind::Normal,
                name: normal_name,
                mag: normal.clone(),
                dir: nn.clone(),
                by: sw.into(),
                at: Some(at_s.clone()),
                point: p,
            });
            if !s.mu_s.is_empty() || !s.mu_k.is_empty() {
                let fname = tagged("f", &ct);
                if bm.verge {
                    let mu = b.q.field(
                        &tagged("mu_s", if contact_count > 1 { &ct } else { "" }),
                        if s.mu_s.is_empty() { &s.mu_k } else { &s.mu_s },
                        Unit::None,
                        "Coefficient of static friction",
                    );
                    // Against slipping: a ladder's foot slides away from the wall.
                    let other = if end == "first" { bm.b } else { bm.a };
                    let away = if s.kind == SurfaceKind::Wall {
                        -1.0
                    } else if other[0] > p[0] {
                        -1.0
                    } else {
                        1.0
                    };
                    let d = if s.kind == SurfaceKind::Wall {
                        axis(0, 1)
                    } else if away < 0.0 {
                        axis(1, 0)
                    } else {
                        axis(-1, 0)
                    };
                    let _ = &t;
                    arrows.push(Arrow {
                        kind: ForceKind::Friction,
                        name: fname,
                        mag: mul(vec![mu, normal]),
                        dir: d,
                        by: sw.into(),
                        at: Some(at_s.clone()),
                        point: p,
                    });
                } else {
                    let f =
                        b.q.unknown(&fname, Unit::Force, &format!("Friction from {sw}"));
                    arrows.push(Arrow {
                        kind: ForceKind::Friction,
                        name: fname,
                        mag: f,
                        dir: t.clone(),
                        by: sw.into(),
                        at: Some(at_s.clone()),
                        point: p,
                    });
                }
            }
            if pivot.is_none()
                || contact_count == 1 && !scene.supports.iter().any(|x| x.beam == bm.id)
            {
                pivot = Some((at_s.clone(), format!("where it touches {sw}")));
            }
        }
        // Bodies resting on it.
        for body in &scene.bodies {
            if body.on.as_deref() != Some(bm.id.as_str()) {
                continue;
            }
            let tagb = b.tag(&body.id);
            let s = beam_position(scene, &bm.id, &body.at_beam, &mut b.q, &tagged("s", &tagb));
            let m =
                b.q.field(&tagged("m", &tagb), &body.mass, Unit::Mass, "Mass");
            let point = body.at;
            arrows.push(Arrow {
                kind: ForceKind::Normal,
                name: tagged("F_g", &tagb),
                mag: mul(vec![m, g.clone()]),
                dir: axis(0, -1),
                by: format!("{} resting on it", words_of(body, &tagb)),
                at: Some(s),
                point,
            });
        }
        arrows.extend(beam_arrows.remove(&bm.id).unwrap_or_default());
        let pivot = pivot.unwrap_or((n(0), "its first end".into()));
        let alpha = bm.rotating.then(|| {
            b.q.unknown(
                &tagged("alpha_b", &tag),
                Unit::AngularAccel,
                "Angular acceleration of the beam",
            )
        });
        beams.push(BeamModel {
            id: bm.id.clone(),
            tag: tag.clone(),
            words: if tag.is_empty() {
                "the beam".into()
            } else {
                format!("beam {tag}")
            },
            mass,
            length: big_l,
            u,
            arrows,
            pivot,
            rotating: bm.rotating,
            alpha,
        });
    }
    // A body resting on a beam is held: its normal force is its weight.
    for body in &scene.bodies {
        if body.on.as_ref().is_some_and(|on| scene.beam(on).is_some()) {
            if let Some(m) = models.iter_mut().find(|m| m.id == body.id) {
                m.motion = Motion::Fixed;
                let nn =
                    b.q.unknown(&tagged("N", &m.tag), Unit::Force, "Normal force");
                m.arrows.push(Arrow {
                    kind: ForceKind::Normal,
                    name: tagged("N", &m.tag),
                    mag: nn,
                    dir: axis(0, 1),
                    by: "the beam".into(),
                    at: None,
                    point: body.at,
                });
            }
        }
    }

    // Ties: bodies that move together share the acceleration's letter
    // already; nothing more to add.
    let _ = pow;
    Model {
        q: b.q,
        bodies: models,
        beams,
        ties,
        notes: b.notes,
        groups,
    }
}

/// The way a rope leaves its `k`th node toward its neighbour: toward the
/// side of a pulley it wraps round (where it touches, on the side away from
/// the rope's far end), else straight.
pub fn rope_leaves(scene: &Scene, r: &Rope, k: usize) -> Option<P> {
    let here = scene.node_at(r.nodes.get(k)?)?;
    let (nk, beyond) = if k == 0 {
        (1, 2)
    } else {
        (k - 1, k.wrapping_sub(2))
    };
    let next = r.nodes.get(nk)?;
    let there = scene.node_at(next)?;
    if let Node::Pulley(id) = next {
        let p = scene.pulley(id)?;
        let far = r.nodes.get(beyond).and_then(|n| scene.node_at(n));
        if let Some(t) = tangent_point(here, p.at, p.r, far) {
            return Some(unit(sub(t, here)));
        }
    }
    Some(unit(sub(there, here)))
}

/// Where a rope from `from` touches a pulley (centre `c`, radius `r`) as it
/// wraps over it toward `far`.
pub fn tangent_point(from: P, c: P, r: f64, far: Option<P>) -> Option<P> {
    let d = sub(from, c);
    let dl = len(d);
    if dl <= r + 1e-9 || r <= 0.0 {
        return None;
    }
    let base = d[1].atan2(d[0]);
    let off = (r / dl).acos();
    let t1 = [c[0] + r * (base + off).cos(), c[1] + r * (base + off).sin()];
    let t2 = [c[0] + r * (base - off).cos(), c[1] + r * (base - off).sin()];
    let Some(f) = far else { return Some(t1) };
    Some(if len(sub(t1, f)) >= len(sub(t2, f)) {
        t1
    } else {
        t2
    })
}

/// A surface one of a beam's ends rests on.
fn touching<'a>(scene: &'a Scene, p: P) -> Option<&'a Surface> {
    scene.surfaces.iter().find(|s| {
        let ab = sub(s.b, s.a);
        let l2 = ab[0] * ab[0] + ab[1] * ab[1];
        if l2 < 1e-12 {
            return false;
        }
        let t = (((p[0] - s.a[0]) * ab[0] + (p[1] - s.a[1]) * ab[1]) / l2).clamp(0.0, 1.0);
        let c = [s.a[0] + ab[0] * t, s.a[1] + ab[1] * t];
        len(sub(p, c)) < 0.25
    })
}

/// A distance along a beam: typed, or from the drawing (0, L, L/2 and
/// simple fractions of L kept as such).
fn beam_position(scene: &Scene, beam: &str, at: &Field, q: &mut Quantities, name: &str) -> Sym {
    let Some(bm) = scene.beam(beam) else {
        return n(0);
    };
    let tag = if scene.beams.len() > 1 {
        if bm.name.is_empty() {
            (scene.beams.iter().position(|x| x.id == beam).unwrap_or(0) + 1).to_string()
        } else {
            bm.name.clone()
        }
    } else {
        String::new()
    };
    let big_l = var(&tagged("L", &tag));
    // ? asks where along the beam it is (where to sit to balance).
    if at.is_unknown() {
        return q.field(
            name,
            at,
            Unit::Length,
            "Distance along the beam from its first end",
        );
    }
    if !at.is_empty() {
        if let Some(s) = super::quantity::parse_field(&at.0) {
            return s;
        }
    }
    // Typed positions are distances; a blank box means the end.
    big_l
}

pub fn words_of(body: &Body, tag: &str) -> String {
    let what = match body.shape {
        Shape::Block => "block",
        Shape::Ball => "ball",
        Shape::Dot => {
            if body.charge.is_empty() {
                "mass"
            } else {
                "charge"
            }
        }
    };
    if tag.is_empty() {
        format!("the {what}")
    } else {
        format!("{what} {tag}")
    }
}
