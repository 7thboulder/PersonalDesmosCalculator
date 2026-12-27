//! Physics problems drawn in Physics mode: free body diagrams from the
//! scene, Newton's second law along well-chosen axes, torques on beams,
//! motion, energy and collisions, solved step by step with exact answers
//! (then decimals) in the letters of the problem.

pub mod algebra;
pub mod check;
pub mod draw;
mod extra;
pub mod model;
pub mod quantity;
pub mod scene;
#[cfg(test)]
mod tests;

use algebra::{solve_system, Equation};
use model::{build, cross, dot, Choices, Model, Motion};
use quantity::{Given, Quantities, Unit};
pub use scene::*;

use crate::symbolic::latex::{latex, name as latex_name};
use crate::symbolic::nice;
use crate::symbolic::sym::{add, div, mul, n, neg, powi, Sym};

/// One line of working: what is done, in words (math between `$`), and the
/// result.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub note: String,
    pub latex: String,
}

impl Step {
    pub fn new(note: impl Into<String>, latex: impl Into<String>) -> Step {
        Step {
            note: note.into(),
            latex: latex.into(),
        }
    }
}

/// A part of the solution under its own heading.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: String,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The quantity's name, as LaTeX.
    pub name: String,
    pub what: String,
    /// The exact answer in letters.
    pub exact: String,
    /// With the typed values in, when that differs.
    pub value: Option<String>,
    pub approx: Option<f64>,
    pub unit: String,
    /// Asked for with `?`.
    pub asked: bool,
    /// The engine's name, for the diagram's labels.
    pub key: String,
}

/// One force in a body's free body diagram, ready to draw and list.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramForce {
    pub kind: ForceKind,
    pub name: String,
    /// Its size as LaTeX in letters, and its value once solved.
    pub size: String,
    pub value: Option<f64>,
    /// Which way it points on the page (flipped when a signed force came
    /// out negative).
    pub dir: P,
    pub by: String,
    pub point: P,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagram {
    pub id: String,
    pub words: String,
    pub at: P,
    pub forces: Vec<DiagramForce>,
    /// The axes the equations used, on the page, and their names.
    pub axes: [P; 2],
    pub axis_names: [String; 2],
    /// Its acceleration, when found as a number: along `dir`.
    pub accel: Option<(P, f64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solution {
    pub sections: Vec<Section>,
    pub answers: Vec<Answer>,
    pub diagrams: Vec<Diagram>,
    pub error: Option<String>,
    /// Remarks that are not working (an assumption made).
    pub notes: Vec<String>,
    /// For the animation: each body's motion, when it moves with numbers.
    pub motions: Vec<BodyMotion>,
}

/// How a body moves once solved, in numbers, for the animation.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyMotion {
    pub id: String,
    pub kind: MotionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MotionKind {
    /// Along `dir` from rest or v0: s = v0 t + a t²/2.
    Line { dir: P, v0: f64, a: f64 },
    /// A projectile: start velocity and acceleration.
    Free { v0: P, a: P },
    /// Round a circle: centre, radius, speed (anticlockwise if positive).
    Circle { center: P, r: f64, v: f64 },
}

/// The sum of terms as written, in the order they came, without
/// reordering: T − m g sin θ − μ N.
pub fn join(terms: &[Sym]) -> String {
    let mut out = String::new();
    for t in terms {
        let l = latex(t);
        if out.is_empty() {
            out = l;
        } else if let Some(rest) = l.strip_prefix('-') {
            out.push('-');
            out.push_str(rest);
        } else {
            out.push('+');
            out.push_str(&l);
        }
    }
    if out.is_empty() {
        "0".into()
    } else {
        out
    }
}

/// Newton's second law along each body's axes; Στ and ΣF on each beam.
fn newton(m: &Model, steps: &mut Vec<Step>) -> Vec<Equation> {
    let mut eqs = Vec::new();
    for b in &m.bodies {
        let acc = |e: &model::V| -> Sym {
            match &b.motion {
                Motion::Fixed => n(0),
                Motion::Line { d, a } => mul(vec![a.clone(), dot(d, e)]),
                Motion::Free { ax, ay } => add(vec![
                    mul(vec![ax.clone(), e[0].clone()]),
                    mul(vec![ay.clone(), e[1].clone()]),
                ]),
                Motion::Circle { c, v, r } => {
                    mul(vec![div(powi(v.clone(), 2), r.clone()), dot(c, e)])
                }
            }
        };
        if let Some(why) = &b.axes.why {
            steps.push(Step::new(
                format!("For {}: {}", b.words, lower_first(why)),
                String::new(),
            ));
        }
        for (e, nm) in [(&b.axes.e1, &b.axes.n1), (&b.axes.e2, &b.axes.n2)] {
            let terms: Vec<Sym> = b
                .arrows
                .iter()
                .map(|a| mul(vec![a.mag.clone(), dot(&a.dir, e)]))
                .filter(|t| !t.is_zero())
                .collect();
            let rhs = mul(vec![b.mass.clone(), acc(e)]);
            if terms.is_empty() && rhs.is_zero() {
                continue;
            }
            let label = format!("$\\Sigma F_{{{nm}}}$ for {}", b.words);
            steps.push(Step::new(
                format!(
                    "Newton's second law along ${nm}$ for {}: $\\Sigma F_{{{nm}}}=ma_{{{nm}}}$",
                    b.words
                ),
                format!("{}={}", join(&terms), latex(&rhs)),
            ));
            eqs.push(Equation::new(label, add(terms), rhs));
        }
    }
    for bm in &m.beams {
        if !bm.rotating {
            for (e, nm) in [
                (model::V::from([n(1), n(0)]), "x"),
                (model::V::from([n(0), n(1)]), "y"),
            ] {
                let terms: Vec<Sym> = bm
                    .arrows
                    .iter()
                    .map(|a| mul(vec![a.mag.clone(), dot(&a.dir, &e)]))
                    .filter(|t| !t.is_zero())
                    .collect();
                if terms.is_empty() {
                    continue;
                }
                steps.push(Step::new(
                    format!(
                        "Balance the forces on {} along ${nm}$: $\\Sigma F_{{{nm}}}=0$",
                        bm.words
                    ),
                    format!("{}=0", join(&terms)),
                ));
                eqs.push(Equation::new(
                    format!("$\\Sigma F_{{{nm}}}$ for {}", bm.words),
                    add(terms),
                    n(0),
                ));
            }
        }
        let (sp, pw) = &bm.pivot;
        let terms: Vec<Sym> = bm
            .arrows
            .iter()
            .map(|a| {
                let s = a.at.clone().unwrap_or(n(0));
                let arm = nice(&add(vec![s, neg(sp.clone())]));
                mul(vec![arm, cross(&bm.u, &a.dir), a.mag.clone()])
            })
            .filter(|t| !t.is_zero())
            .collect();
        let rhs = if bm.rotating {
            // A uniform rod: I about its centre is ML²/12, moved to the pivot.
            let arm = add(vec![div(bm.length.clone(), n(2)), neg(sp.clone())]);
            let i = add(vec![
                div(
                    mul(vec![bm.mass.clone(), powi(bm.length.clone(), 2)]),
                    n(12),
                ),
                mul(vec![bm.mass.clone(), powi(arm, 2)]),
            ]);
            let i = nice(&i);
            steps.push(Step::new(
                format!("Moment of inertia of {} about {pw} (a uniform rod, $\\frac{{ML^{{2}}}}{{12}}$ about its centre, moved by the parallel axis theorem)", bm.words),
                format!("I={}", latex(&i)),
            ));
            mul(vec![i, bm.alpha.clone().unwrap_or(n(0))])
        } else {
            n(0)
        };
        steps.push(Step::new(
            format!(
                "Take torques about {pw}, so the forces there drop out (anticlockwise positive): $\\Sigma\\tau={}$",
                if bm.rotating { "I\\alpha" } else { "0" }
            ),
            format!("{}={}", join(&terms), latex(&rhs)),
        ));
        eqs.push(Equation::new(
            format!("$\\Sigma\\tau$ for {}", bm.words),
            add(terms),
            rhs,
        ));
    }
    eqs
}

/// A force in the diagram's list: its name, and its size when that is
/// not just the name.
fn force_line(a: &model::Arrow) -> String {
    let nm = latex_name(&a.name);
    if a.mag == crate::symbolic::sym::var(&a.name) {
        nm
    } else {
        format!("{nm}={}", latex(&a.mag))
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Every quantity's value once solved, numbers put in where typed.
fn final_value(name: &str, solved: &algebra::Solved, q: &Quantities) -> Option<Sym> {
    let s = solved.get(name)?;
    let _ = q;
    Some(algebra::presentable(s))
}

/// Works out which groups of bodies move and which way: static friction
/// holds a group if it can, and kinetic friction opposes the motion.
fn decide(scene: &Scene, notes: &mut Vec<Step>) -> Choices {
    let mut choices = Choices::default();
    let probe = build(scene, &choices);
    for (gi, gr) in probe.groups.iter().enumerate() {
        match gr.state {
            State::Rest | State::Steady | State::Verge => {
                choices.groups.insert(gi, (false, 1.0));
                // Steady and verge still need the way it moves or would.
                if gr.state != State::Rest {
                    let s = drive_sign(scene, gi);
                    choices.groups.insert(gi, (false, s));
                }
            }
            State::Sliding => {
                let s = drive_sign(scene, gi);
                choices.groups.insert(gi, (true, s));
            }
            State::Circle => {
                choices.groups.insert(gi, (false, 1.0));
            }
            State::Auto => {
                if !gr.friction {
                    choices.groups.insert(gi, (true, 1.0));
                    continue;
                }
                let s = drive_sign(scene, gi);
                // Can static friction hold it?
                match holds(scene, gi, &choices) {
                    Some((true, need, can)) => {
                        notes.push(Step::new(
                            format!("Can friction hold it at rest? Holding it needs friction ${}$, and static friction can give up to $\\mu_sN={}$, so it stays at rest", fmt(need), fmt(can)),
                            String::new(),
                        ));
                        choices.groups.insert(gi, (false, s));
                    }
                    Some((false, need, can)) => {
                        notes.push(Step::new(
                            format!("Can friction hold it at rest? Holding it would need friction ${}$, but static friction can give at most $\\mu_sN={}$, so it slides and kinetic friction acts against the motion", fmt(need), fmt(can)),
                            String::new(),
                        ));
                        choices.groups.insert(gi, (true, s));
                    }
                    None => {
                        // Letters only: a kinetic coefficient says it slides.
                        let kinetic = gr.bodies.iter().any(|id| {
                            scene
                                .body(id)
                                .and_then(|b| b.on.as_ref())
                                .and_then(|on| scene.surface(on))
                                .is_some_and(|s| !s.mu_k.is_empty())
                        });
                        choices.groups.insert(gi, (kinetic, s));
                        if kinetic {
                            notes.push(Step::new("Taking it to be sliding, so kinetic friction acts against the motion (set the block to “at rest” if it is held)", String::new()));
                        }
                    }
                }
            }
        }
    }
    choices
}

fn fmt(v: f64) -> String {
    let s = crate::format::value_latex((v * 1e4).round() / 1e4);
    format!("{s}\\ \\text{{N}}")
}

/// Which way a group would move with no friction: +1 along the directions
/// the model picked, −1 against.
fn drive_sign(scene: &Scene, gi: usize) -> f64 {
    let mut smooth = scene.clone();
    for s in &mut smooth.surfaces {
        s.mu_s = Field::empty();
        s.mu_k = Field::empty();
    }
    for b in &mut smooth.bodies {
        if b.state != State::Circle {
            b.state = State::Auto;
        }
    }
    let mut ch = Choices::default();
    let probe = build(&smooth, &ch);
    for g in 0..probe.groups.len() {
        ch.groups.insert(g, (true, 1.0));
    }
    let m = build(&smooth, &ch);
    let mut quiet = Vec::new();
    let eqs = newton(&m, &mut quiet);
    let Ok(solved) = solve_system(&eqs, &m.q.unknowns(), &m.q, &mut quiet) else {
        return 1.0;
    };
    let first = m.bodies.iter().find(|b| b.group == gi);
    if let Some(Motion::Line { a, .. }) = first.map(|b| &b.motion) {
        if let Sym::Var(an) = a {
            if let Some(v) = solved.get(an) {
                let g = m.q.guess(v);
                if g.is_finite() && g < -1e-12 {
                    return -1.0;
                }
            }
        }
    }
    1.0
}

/// Whether static friction holds a group: (holds, friction needed, most
/// available), when the numbers are known (g may stay a letter).
fn holds(scene: &Scene, gi: usize, base: &Choices) -> Option<(bool, f64, f64)> {
    let mut ch = base.clone();
    ch.groups.insert(gi, (false, 1.0));
    let m = build(scene, &ch);
    let mut quiet = Vec::new();
    let eqs = newton(&m, &mut quiet);
    let solved = solve_system(&eqs, &m.q.unknowns(), &m.q, &mut quiet).ok()?;
    let mut need = 0.0;
    let mut can = 0.0;
    for b in m.bodies.iter().filter(|b| b.group == gi) {
        let body = scene.body(&b.id)?;
        let Some(s) = body.on.as_ref().and_then(|on| scene.surface(on)) else {
            continue;
        };
        let mu = if s.mu_s.is_empty() { &s.mu_k } else { &s.mu_s };
        if mu.is_empty() {
            continue;
        }
        let mu = quantity::parse_field(&mu.0)?;
        if !mu.names().is_empty() {
            return None;
        }
        let nn = solved.get(&model::tagged("N", &b.tag))?;
        let f = solved.get(&model::tagged("f_s", &b.tag))?;
        // Only g may be a letter: the comparison scales with it.
        let only_g = |x: &Sym| m.q.put_values(x).names().iter().all(|n| n == "g");
        if !only_g(nn) || !only_g(f) {
            return None;
        }
        need += m.q.guess(f);
        can += mu.value() * m.q.guess(nn);
    }
    let need = need.abs();
    Some((need <= can + 1e-9, need, can))
}

/// Solves a scene: free body diagrams, then the equations of the chosen
/// analysis, then every unknown.
pub fn solve(scene: &Scene) -> Solution {
    let mut sol = Solution::default();
    if scene.bodies.is_empty() && scene.beams.is_empty() {
        sol.error = Some("Add a block, ball, charge or beam first".into());
        return sol;
    }
    let mut decide_steps = Vec::new();
    let choices = if scene.analysis == Analysis::Collision {
        Choices::default()
    } else {
        decide(scene, &mut decide_steps)
    };
    let mut m = build(scene, &choices);
    // The diagrams' list.
    let mut fbd_steps = Vec::new();
    for b in &m.bodies {
        let list = b
            .arrows
            .iter()
            .map(|a| force_line(a))
            .collect::<Vec<_>>()
            .join(",\\quad ");
        fbd_steps.push(Step::new(
            format!(
                "Forces on {}: {}",
                b.words,
                b.arrows
                    .iter()
                    .map(|a| format!("{} from {}", a.kind.words().to_lowercase(), a.by))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            list,
        ));
    }
    for bm in &m.beams {
        let list = bm
            .arrows
            .iter()
            .map(|a| force_line(a))
            .collect::<Vec<_>>()
            .join(",\\quad ");
        fbd_steps.push(Step::new(format!("Forces on {}", bm.words), list));
    }
    if scene.analysis != Analysis::Collision {
        sol.sections.push(Section {
            title: "Free body diagrams".into(),
            steps: fbd_steps,
        });
    }
    let mut eq_steps = decide_steps;
    let mut eqs = if scene.analysis == Analysis::Collision {
        Vec::new()
    } else {
        newton(&m, &mut eq_steps)
    };
    for t in &m.ties {
        eqs.push(t.clone());
    }
    match scene.analysis {
        Analysis::Forces => {}
        Analysis::Motion => extra::motion(scene, &mut m, &mut eqs, &mut eq_steps),
        Analysis::Energy => extra::energy(scene, &mut m, &mut eqs, &mut eq_steps),
        Analysis::Collision => extra::collision(scene, &mut m, &mut eqs, &mut eq_steps),
    }
    if !eq_steps.is_empty() {
        sol.sections.push(Section {
            title: match scene.analysis {
                Analysis::Collision => "Momentum".into(),
                _ => "Equations".into(),
            },
            steps: eq_steps,
        });
    }
    let unknowns = m.q.unknowns();
    let mut solve_steps = Vec::new();
    let solved = match solve_system(&eqs, &unknowns, &m.q, &mut solve_steps) {
        Ok(s) => s,
        Err(e) => {
            sol.error = Some(e);
            sol.sections.push(Section {
                title: "Solving".into(),
                steps: solve_steps,
            });
            sol.diagrams = diagrams(&m, None);
            return sol;
        }
    };
    if !solve_steps.is_empty() {
        sol.sections.push(Section {
            title: "Solving".into(),
            steps: solve_steps,
        });
    }
    // Answers: those asked for first, then the rest.
    let mut put_steps = Vec::new();
    let mut answers = Vec::new();
    for qty in m.q.list.iter().filter(|q| q.given == Given::Unknown) {
        let Some(exact) = final_value(&qty.name, &solved, &m.q) else {
            continue;
        };
        let with = algebra::with_values(&exact, &m.q);
        let mut approx = None;
        let letters = with.names();
        if letters.is_empty() {
            let v = with.value();
            if v.is_finite() {
                approx = Some(if qty.unit == Unit::Angle {
                    v.to_degrees()
                } else {
                    v
                });
            }
        }
        let (exact_l, with_l) = if qty.unit == Unit::Angle {
            (angle_latex(&exact), angle_latex(&with))
        } else {
            (latex(&exact), latex(&with))
        };
        let value = (with_l != exact_l).then_some(with_l);
        if let Some(v) = &value {
            put_steps.push(Step::new(
                format!("Put in the values: ${}={}$", latex_name(&qty.name), exact_l),
                format!("{}={}", latex_name(&qty.name), v),
            ));
        }
        answers.push(Answer {
            name: latex_name(&qty.name),
            what: qty.what.clone(),
            exact: exact_l,
            value,
            approx,
            unit: qty.unit.symbol().into(),
            asked: qty.asked,
            key: qty.name.clone(),
        });
    }
    if !put_steps.is_empty() {
        sol.sections.push(Section {
            title: "Values".into(),
            steps: put_steps,
        });
    }
    if solved.numeric {
        sol.notes.push("Some answers were found numerically".into());
    }
    for f in &solved.free {
        // A collision needs no forces: the contact forces are left alone.
        let force =
            m.q.list
                .iter()
                .any(|q| &q.name == f && q.unit == Unit::Force);
        if force && scene.analysis == Analysis::Collision {
            continue;
        }
        sol.notes.push(format!(
            "${}$ cannot be found from what is given: give another value, or set how the bodies move",
            latex_name(f)
        ));
    }
    // Energy is about speeds and work: forces only when asked (a rope's
    // tension changes all the way down a swing).
    if scene.analysis == Analysis::Energy {
        answers.retain(|a| a.asked || a.unit != Unit::Force.symbol());
    }
    answers.sort_by_key(|a| !a.asked);
    // A negative static friction or hinge part means it points the other way.
    for a in &answers {
        if let Some(v) = a.approx {
            if v < -1e-9
                && (a.key.starts_with("f_s") || a.key.starts_with("H_") || a.key.starts_with('f'))
            {
                sol.notes.push(format!(
                    "${}$ came out negative: it points the other way to the arrow drawn",
                    a.name
                ));
            }
            if v < -1e-9 && a.key.starts_with('N') {
                sol.notes.push(format!(
                    "${}$ came out negative: the body would lose contact, so this set-up cannot happen as drawn",
                    a.name
                ));
            }
        }
    }
    sol.answers = answers;
    sol.diagrams = diagrams(&m, Some(&solved));
    sol.motions = motions(scene, &m, &solved);
    sol
}

/// An angle's answer in degrees where it is an exact multiple of π.
fn has_real(s: &Sym) -> bool {
    match s {
        Sym::Real(_) => true,
        Sym::Add(v) | Sym::Mul(v) => v.iter().any(has_real),
        Sym::Pow(a, b) => has_real(a) || has_real(b),
        Sym::Fn(_, a) => has_real(a),
        _ => false,
    }
}

fn angle_latex(s: &Sym) -> String {
    let deg = nice(&mul(vec![
        s.clone(),
        div(n(180), crate::symbolic::sym::pi()),
    ]));
    if deg.names().is_empty() && deg.as_q().is_some() {
        format!("{}^{{\\circ}}", latex(&deg))
    } else if s.names().iter().all(|n| n == "pi") && s.value().is_finite() && has_real(s) {
        // Found numerically: in degrees too.
        format!(
            "{}^{{\\circ}}",
            crate::format::value_latex((s.value().to_degrees() * 1e4).round() / 1e4)
        )
    } else {
        latex(s)
    }
}

/// Each body's diagram, with numbers where they are known.
pub fn diagrams(m: &Model, solved: Option<&algebra::Solved>) -> Vec<Diagram> {
    let value_of = |s: &Sym| -> Option<f64> {
        let mut s = s.clone();
        if let Some(sv) = solved {
            for (k, v) in &sv.values {
                if s.has(k) {
                    s = s.subs_var(k, v);
                }
            }
        }
        let s = m.q.put_values(&s);
        if s.names().iter().all(|n| n == "g") {
            let v = m.q.guess(&s);
            v.is_finite().then_some(v)
        } else {
            None
        }
    };
    let mut out = Vec::new();
    let mut push = |id: &str,
                    words: &str,
                    at: P,
                    arrows: &[model::Arrow],
                    axes: [P; 2],
                    names: [String; 2],
                    accel: Option<(P, f64)>| {
        let forces = arrows
            .iter()
            .map(|a| {
                let dir = [m.q.guess(&a.dir[0]), m.q.guess(&a.dir[1])];
                let value = value_of(&a.mag);
                let (dir, value) = match value {
                    Some(v) if v < 0.0 => ([-dir[0], -dir[1]], Some(-v)),
                    other => (dir, other),
                };
                DiagramForce {
                    kind: a.kind,
                    name: a.name.clone(),
                    size: latex(&a.mag),
                    value,
                    dir,
                    by: a.by.clone(),
                    point: a.point,
                }
            })
            .collect();
        out.push(Diagram {
            id: id.to_owned(),
            words: words.to_owned(),
            at,
            forces,
            axes,
            axis_names: names,
            accel,
        });
    };
    for b in &m.bodies {
        let at = b.arrows.first().map_or([0.0, 0.0], |a| a.point);
        let e1 = [m.q.guess(&b.axes.e1[0]), m.q.guess(&b.axes.e1[1])];
        let e2 = [m.q.guess(&b.axes.e2[0]), m.q.guess(&b.axes.e2[1])];
        let accel = match &b.motion {
            Motion::Line { d, a } => value_of(a).map(|v| ([m.q.guess(&d[0]), m.q.guess(&d[1])], v)),
            _ => None,
        };
        push(
            &b.id,
            &b.words,
            at,
            &b.arrows,
            [e1, e2],
            [b.axes.n1.clone(), b.axes.n2.clone()],
            accel,
        );
    }
    for bm in &m.beams {
        let at = bm.arrows.first().map_or([0.0, 0.0], |a| a.point);
        push(
            &bm.id,
            &bm.words,
            at,
            &bm.arrows,
            [[1.0, 0.0], [0.0, 1.0]],
            ["x".into(), "y".into()],
            None,
        );
    }
    out
}

fn motions(scene: &Scene, m: &Model, solved: &algebra::Solved) -> Vec<BodyMotion> {
    let num = |s: &Sym| -> Option<f64> {
        let mut s = s.clone();
        for (k, v) in &solved.values {
            if s.has(k) {
                s = s.subs_var(k, v);
            }
        }
        let s = m.q.put_values(&s);
        let v = m.q.guess(&s);
        v.is_finite().then_some(v)
    };
    let mut out = Vec::new();
    for b in &m.bodies {
        let body = scene.body(&b.id);
        let v0 = body.and_then(|x| quantity::number(&x.v0)).unwrap_or(0.0);
        match &b.motion {
            Motion::Line { d, a } => {
                if let Some(av) = num(a) {
                    out.push(BodyMotion {
                        id: b.id.clone(),
                        kind: MotionKind::Line {
                            dir: [m.q.guess(&d[0]), m.q.guess(&d[1])],
                            v0,
                            a: av,
                        },
                    });
                }
            }
            Motion::Free { ax, ay } => {
                let ang = body
                    .and_then(|x| quantity::number(&x.launch))
                    .unwrap_or(0.0)
                    .to_radians();
                if let (Some(x), Some(y)) = (num(ax), num(ay)) {
                    out.push(BodyMotion {
                        id: b.id.clone(),
                        kind: MotionKind::Free {
                            v0: [v0 * ang.cos(), v0 * ang.sin()],
                            a: [x, y],
                        },
                    });
                }
            }
            Motion::Circle { v, r, .. } => {
                let center = body.and_then(|x| x.center).unwrap_or([0.0, 0.0]);
                if let (Some(vv), Some(rr)) = (num(v), num(r)) {
                    out.push(BodyMotion {
                        id: b.id.clone(),
                        kind: MotionKind::Circle {
                            center,
                            r: rr,
                            v: vv,
                        },
                    });
                }
            }
            Motion::Fixed => {}
        }
    }
    out
}
