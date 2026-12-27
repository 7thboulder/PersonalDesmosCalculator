//! The equations beyond Newton's second law: where bodies get to
//! (kinematics and projectiles), work and energy, and collisions.

use super::algebra::Equation;
use super::model::{dot, tagged, Arrow, Model, Motion};
use super::quantity::{number, Unit};
use super::scene::*;
use super::{join, Step};
use crate::symbolic::latex::latex;
use crate::symbolic::sym::{add, div, frac, func, mul, n, neg, pi, powi, Func, Sym};

fn half(s: Sym) -> Sym {
    mul(vec![frac(1, 2), s])
}

fn sin(s: &Sym) -> Sym {
    func(Func::Sin, s.clone())
}

fn cos(s: &Sym) -> Sym {
    func(Func::Cos, s.clone())
}

/// A start speed: typed, or 0 when left blank ("starts from rest").
fn start_speed(m: &mut Model, body: &Body, tag: &str, steps: &mut Vec<Step>, words: &str) -> Sym {
    if body.v0.is_empty() {
        steps.push(Step::new(
            format!("{} starts from rest: $v_{{0}}=0$", capital(words)),
            String::new(),
        ));
        n(0)
    } else {
        m.q.field(
            &tagged("v_0", tag),
            &body.v0,
            Unit::Speed,
            &format!("Starting speed of {words}"),
        )
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn time_name(scene: &Scene, tag: &str) -> String {
    if scene.bodies.len() > 1 {
        tagged("t", tag)
    } else {
        "t".into()
    }
}

pub fn motion(scene: &Scene, m: &mut Model, eqs: &mut Vec<Equation>, steps: &mut Vec<Step>) {
    let bodies = m.bodies.clone();
    for b in &bodies {
        let Some(body) = scene.body(&b.id) else {
            continue;
        };
        let tag = b.tag.clone();
        let words = b.words.clone();
        match &b.motion {
            Motion::Line { a, .. } => {
                let has = |f: &Field| !f.is_empty();
                if !has(&body.d) && !has(&body.v) && !has(&body.t) {
                    continue;
                }
                let v0 = start_speed(m, body, &tag, steps, &words);
                let d = has(&body.d).then(|| {
                    m.q.field(
                        &tagged("d", &tag),
                        &body.d,
                        Unit::Length,
                        &format!("Distance {words} travels"),
                    )
                });
                let v = has(&body.v).then(|| {
                    m.q.field(
                        &tagged("v", &tag),
                        &body.v,
                        Unit::Speed,
                        &format!("Speed of {words} at the end"),
                    )
                });
                let t = has(&body.t).then(|| {
                    m.q.field(&time_name(scene, &tag), &body.t, Unit::Time, "Time taken")
                });
                let label = |s: &str| format!("the {s} equation for {words}");
                match (&d, &v, &t) {
                    (Some(d), Some(v), None) => {
                        let lhs = powi(v.clone(), 2);
                        let rhs = add(vec![
                            powi(v0.clone(), 2),
                            mul(vec![n(2), a.clone(), d.clone()]),
                        ]);
                        steps.push(Step::new(format!("Constant acceleration, without the time, for {words}: $v^{{2}}=v_{{0}}^{{2}}+2ad$"), format!("{}={}", latex(&lhs), latex(&rhs))));
                        eqs.push(Equation::new(label("$v^{2}$"), lhs, rhs));
                    }
                    _ => {
                        if let (Some(d), Some(t)) = (&d, &t) {
                            let rhs = add(vec![
                                mul(vec![v0.clone(), t.clone()]),
                                half(mul(vec![a.clone(), powi(t.clone(), 2)])),
                            ]);
                            steps.push(Step::new(format!("Distance with constant acceleration for {words}: $d=v_{{0}}t+\\frac{{1}}{{2}}at^{{2}}$"), format!("{}={}", latex(d), latex(&rhs))));
                            eqs.push(Equation::new(label("distance"), d.clone(), rhs));
                        }
                        if let (Some(v), Some(t)) = (&v, &t) {
                            let rhs = add(vec![v0.clone(), mul(vec![a.clone(), t.clone()])]);
                            steps.push(Step::new(
                                format!(
                                    "Speed with constant acceleration for {words}: $v=v_{{0}}+at$"
                                ),
                                format!("{}={}", latex(v), latex(&rhs)),
                            ));
                            eqs.push(Equation::new(label("speed"), v.clone(), rhs));
                        }
                    }
                }
            }
            Motion::Free { ax, ay } => {
                let v0 = m.q.field(
                    &tagged("v_0", &tag),
                    &body.v0,
                    Unit::Speed,
                    &format!("Launch speed of {words}"),
                );
                let al = m.q.field(
                    &tagged("theta_0", &tag),
                    &if body.launch.is_empty() {
                        Field::new("0")
                    } else {
                        body.launch.clone()
                    },
                    Unit::Angle,
                    "Launch angle above the horizontal",
                );
                let h = if body.h.is_empty() {
                    // Above the floor under it, as drawn.
                    let below = scene
                        .surfaces
                        .iter()
                        .filter(|s| s.kind == SurfaceKind::Floor)
                        .filter(|s| {
                            s.a[0].min(s.b[0]) - 0.5 <= body.at[0]
                                && body.at[0] <= s.a[0].max(s.b[0]) + 50.0
                        })
                        .map(|s| body.at[1] - (s.a[1] + s.b[1]) / 2.0)
                        .filter(|h| *h >= -1e-9)
                        .fold(f64::NAN, f64::min);
                    let hv = if below.is_finite() {
                        (below * 10.0).round() / 10.0
                    } else {
                        0.0
                    };
                    m.q.field(
                        &tagged("h", &tag),
                        &Field(format!("{hv}")),
                        Unit::Length,
                        "Launch height above the ground",
                    )
                } else {
                    m.q.field(
                        &tagged("h", &tag),
                        &body.h,
                        Unit::Length,
                        "Launch height above the ground",
                    )
                };
                let t = m.q.field(
                    &time_name(scene, &tag),
                    &body.t,
                    Unit::Time,
                    "Time of flight",
                );
                if body.t.is_empty() {
                    // The time it lands is found, not left as a letter.
                    if let Some(q) = m.q.list.iter_mut().find(|q| Sym::Var(q.name.clone()) == t) {
                        q.given = super::quantity::Given::Unknown;
                    }
                }
                let vx = mul(vec![v0.clone(), cos(&al)]);
                let vy = mul(vec![v0.clone(), sin(&al)]);
                steps.push(Step::new(
                    format!("Split the launch velocity of {words}"),
                    format!("v_{{0x}}={},\\quad v_{{0y}}={}", latex(&vx), latex(&vy)),
                ));
                let land = add(vec![
                    mul(vec![vy.clone(), t.clone()]),
                    half(mul(vec![ay.clone(), powi(t.clone(), 2)])),
                ]);
                steps.push(Step::new(format!("It lands when its height has changed by $-h$: $\\Delta y=v_{{0y}}t+\\frac{{1}}{{2}}a_{{y}}t^{{2}}$"), format!("-{}={}", latex(&h), latex(&land))));
                eqs.push(Equation::new(
                    format!("the landing equation for {words}"),
                    neg(h.clone()),
                    land,
                ));
                let r = m.q.field(
                    &tagged("R", &tag),
                    &if body.range.is_empty() {
                        Field::new("?")
                    } else {
                        body.range.clone()
                    },
                    Unit::Length,
                    "Range (horizontal distance)",
                );
                let rr = add(vec![
                    mul(vec![vx.clone(), t.clone()]),
                    half(mul(vec![ax.clone(), powi(t.clone(), 2)])),
                ]);
                steps.push(Step::new(
                    "Horizontal distance: $R=v_{0x}t+\\frac{1}{2}a_{x}t^{2}$",
                    format!("{}={}", latex(&r), latex(&rr)),
                ));
                eqs.push(Equation::new(
                    format!("the range equation for {words}"),
                    r,
                    rr,
                ));
                let hh = m.q.field(
                    &tagged("H", &tag),
                    &if body.peak.is_empty() {
                        Field::new("?")
                    } else {
                        body.peak.clone()
                    },
                    Unit::Length,
                    "Greatest height above the ground",
                );
                let peak = add(vec![
                    h.clone(),
                    neg(div(powi(vy.clone(), 2), mul(vec![n(2), ay.clone()]))),
                ]);
                steps.push(Step::new(
                    "Greatest height, where $v_{y}=0$: $H=h-\\frac{v_{0y}^{2}}{2a_{y}}$",
                    format!("{}={}", latex(&hh), latex(&peak)),
                ));
                eqs.push(Equation::new(
                    format!("the height equation for {words}"),
                    hh,
                    peak,
                ));
                let vf = m.q.field(
                    &tagged("v", &tag),
                    &if body.v.is_empty() {
                        Field::new("?")
                    } else {
                        body.v.clone()
                    },
                    Unit::Speed,
                    "Speed when it lands",
                );
                let speed2 = add(vec![
                    powi(add(vec![vx.clone(), mul(vec![ax.clone(), t.clone()])]), 2),
                    powi(add(vec![vy.clone(), mul(vec![ay.clone(), t.clone()])]), 2),
                ]);
                steps.push(Step::new(
                    "Speed when it lands: $v^{2}=v_{x}^{2}+v_{y}^{2}$",
                    format!("{}^{{2}}={}", latex(&vf), latex(&speed2)),
                ));
                eqs.push(Equation::new(
                    format!("the landing speed for {words}"),
                    powi(vf, 2),
                    speed2,
                ));
            }
            Motion::Circle { v, r, .. } => {
                if !body.t.is_empty() {
                    let t = m.q.field(
                        &time_name(scene, &tag),
                        &body.t,
                        Unit::Time,
                        "Time for one lap (period)",
                    );
                    let rhs = div(mul(vec![n(2), pi(), r.clone()]), v.clone());
                    steps.push(Step::new(
                        "One lap is the circumference: $T=\\frac{2\\pi r}{v}$",
                        format!("{}={}", latex(&t), latex(&rhs)),
                    ));
                    eqs.push(Equation::new(format!("the period of {words}"), t, rhs));
                }
            }
            Motion::Fixed => {}
        }
    }
}

/// The work–energy theorem for each group of bodies moving together:
/// ΔK = the work every force does along the path (springs give back
/// ½kx²).
pub fn energy(scene: &Scene, m: &mut Model, eqs: &mut Vec<Equation>, steps: &mut Vec<Step>) {
    let bodies = m.bodies.clone();
    let mut done_groups: Vec<usize> = Vec::new();
    for b in &bodies {
        if done_groups.contains(&b.group) {
            continue;
        }
        done_groups.push(b.group);
        let Some(body) = scene.body(&b.id) else {
            continue;
        };
        let tag = b.tag.clone();
        let words = b.words.clone();
        let group: Vec<_> = bodies
            .iter()
            .filter(|x| x.group == b.group)
            .cloned()
            .collect();
        let v0 = start_speed(m, body, &tag, steps, &words);
        let v = m.q.field(
            &tagged("v", &tag),
            &body.v,
            Unit::Speed,
            &format!("Speed of {words} at the end"),
        );
        let mut k_terms = Vec::new();
        let mut k0_terms = Vec::new();
        for g in &group {
            k_terms.push(half(mul(vec![g.mass.clone(), powi(v.clone(), 2)])));
            k0_terms.push(half(mul(vec![g.mass.clone(), powi(v0.clone(), 2)])));
        }
        let mut work: Vec<Sym> = Vec::new();
        match &b.motion {
            Motion::Line { d: dir, .. } => {
                let d = m.q.field(
                    &tagged("d", &tag),
                    &body.d,
                    Unit::Length,
                    &format!("Distance {words} travels"),
                );
                for g in &group {
                    for a in &g.arrows {
                        if a.kind == ForceKind::Tension && group.len() > 1 {
                            continue;
                        }
                        let along = match &g.motion {
                            Motion::Line { d, .. } => dot(&a.dir, d),
                            _ => dot(&a.dir, dir),
                        };
                        if a.kind == ForceKind::Spring {
                            continue;
                        }
                        let w = mul(vec![a.mag.clone(), along, d.clone()]);
                        if w.is_zero() {
                            continue;
                        }
                        steps.push(Step::new(
                            work_note(a, &g.words),
                            format!("W={}", latex(&w)),
                        ));
                        work.push(w);
                    }
                }
            }
            Motion::Fixed => {
                // A pendulum let go at an angle, or a drop.
                let h = if !body.h.is_empty() {
                    m.q.field(&tagged("h", &tag), &body.h, Unit::Length, "Height it drops")
                } else if !body.launch.is_empty() {
                    let l = m.q.field(
                        &tagged("L", &tag),
                        &body.radius,
                        Unit::Length,
                        "Length of the string",
                    );
                    let th = m.q.field(
                        &tagged("theta_0", &tag),
                        &body.launch,
                        Unit::Angle,
                        "Angle it is let go from",
                    );
                    let drop = mul(vec![l, add(vec![n(1), neg(cos(&th))])]);
                    steps.push(Step::new("Let go at angle $\\theta_{0}$ on a string of length $L$, it drops $h=L(1-\\cos\\theta_{0})$ to the bottom", format!("h={}", latex(&drop))));
                    drop
                } else {
                    m.q.field(&tagged("h", &tag), &body.h, Unit::Length, "Height it drops")
                };
                let w = mul(vec![b.mass.clone(), var_g(m), h]);
                steps.push(Step::new(
                    format!("Work done by gravity on {words} as it drops $h$"),
                    format!("W={}", latex(&w)),
                ));
                work.push(w);
            }
            Motion::Free { .. } => {
                let h =
                    m.q.field(&tagged("h", &tag), &body.h, Unit::Length, "Height it drops");
                let w = mul(vec![b.mass.clone(), var_g(m), h]);
                steps.push(Step::new(
                    format!("Work done by gravity on {words} as it drops $h$"),
                    format!("W={}", latex(&w)),
                ));
                work.push(w);
            }
            Motion::Circle { .. } => continue,
        }
        // Springs let go: their stored energy.
        for (i, s) in scene.springs.iter().enumerate() {
            let touches = group
                .iter()
                .any(|g| s.a == Node::Body(g.id.clone()) || s.b == Node::Body(g.id.clone()));
            if !touches {
                continue;
            }
            let st = if scene.springs.len() == 1 {
                String::new()
            } else if s.name.is_empty() {
                (i + 1).to_string()
            } else {
                s.name.clone()
            };
            let k =
                m.q.field(&tagged("k", &st), &s.k, Unit::Stiffness, "Spring constant");
            let x = m.q.field(
                &tagged("x", &st),
                &s.stretch,
                Unit::Length,
                "How far the spring is compressed",
            );
            let w = half(mul(vec![k, powi(x, 2)]));
            steps.push(Step::new(
                "The spring gives back its stored energy $\\frac{1}{2}kx^{2}$",
                format!("W={}", latex(&w)),
            ));
            work.push(w);
        }
        let lhs = add(vec![add(k_terms.clone()), neg(add(k0_terms.clone()))]);
        steps.push(Step::new(
            format!(
                "Work–energy theorem for {}: $K-K_{{0}}=W_{{\\text{{total}}}}$",
                if group.len() > 1 {
                    "the bodies together".to_owned()
                } else {
                    words.clone()
                }
            ),
            format!(
                "{}-\\left({}\\right)={}",
                join(&k_terms),
                join(&k0_terms),
                join(&work)
            ),
        ));
        eqs.push(Equation::new(
            format!("the energy equation for {words}"),
            lhs,
            add(work),
        ));
    }
}

fn var_g(m: &Model) -> Sym {
    let _ = m;
    crate::symbolic::sym::var("g")
}

fn work_note(a: &Arrow, words: &str) -> String {
    format!(
        "Work done by {} on {words} ($W=Fd\\cos\\theta$)",
        a.kind.words().to_lowercase()
    )
}

/// Momentum before and after a collision, with what the kind of
/// collision adds.
pub fn collision(scene: &Scene, m: &mut Model, eqs: &mut Vec<Equation>, steps: &mut Vec<Step>) {
    let bodies = m.bodies.clone();
    if bodies.len() < 2 {
        steps.push(Step::new("A collision needs two bodies", String::new()));
        return;
    }
    let two_d = scene.bodies.iter().any(|b| {
        let nonzero = |f: &Field| {
            !f.is_empty() && number(f).is_none_or(|v| v.abs() > 1e-12 && (v - 180.0).abs() > 1e-12)
        };
        nonzero(&b.u_angle) || nonzero(&b.w_angle)
    });
    let mut before = Vec::new();
    for b in &bodies {
        let body = scene.body(&b.id).unwrap();
        let u = m.q.field(
            &tagged("u", &b.tag),
            &body.u,
            Unit::Speed,
            &format!("Velocity of {} before", b.words),
        );
        let v = m.q.field(
            &tagged("v", &b.tag),
            &body.w,
            Unit::Speed,
            &format!("Velocity of {} after", b.words),
        );
        let (ua, va) = if two_d {
            (
                Some(m.q.field(
                    &tagged("alpha", &b.tag),
                    &if body.u_angle.is_empty() {
                        Field::new("0")
                    } else {
                        body.u_angle.clone()
                    },
                    Unit::Angle,
                    "Direction before, from the +x axis",
                )),
                Some(m.q.field(
                    &tagged("beta", &b.tag),
                    &if body.w_angle.is_empty() {
                        Field::new("0")
                    } else {
                        body.w_angle.clone()
                    },
                    Unit::Angle,
                    "Direction after, from the +x axis",
                )),
            )
        } else {
            (None, None)
        };
        before.push((b.clone(), u, v, ua, va));
    }
    if !two_d {
        steps.push(Step::new(
            "Velocities are positive to the right",
            String::new(),
        ));
    }
    let comps: Vec<(&str, fn(&Sym) -> Sym)> = if two_d {
        vec![("x", cos), ("y", sin)]
    } else {
        vec![("x", |_| n(1))]
    };
    for (nm, f) in &comps {
        let mut lhs = Vec::new();
        let mut rhs = Vec::new();
        for (b, u, v, ua, va) in &before {
            let cu = ua.as_ref().map_or(n(1), |a| f(a));
            let cv = va.as_ref().map_or(n(1), |a| f(a));
            lhs.push(mul(vec![b.mass.clone(), u.clone(), cu]));
            rhs.push(mul(vec![b.mass.clone(), v.clone(), cv]));
        }
        steps.push(Step::new(
            format!("Momentum is conserved{}: $\\Sigma p_{{\\text{{before}}}}=\\Sigma p_{{\\text{{after}}}}$", if two_d { format!(" along ${nm}$") } else { String::new() }),
            format!("{}={}", join(&lhs), join(&rhs)),
        ));
        eqs.push(Equation::new(
            format!("momentum along ${nm}$"),
            add(lhs),
            add(rhs),
        ));
    }
    let (a, b) = (&before[0], &before[1]);
    match scene.collision {
        CollisionKind::Inelastic => {
            steps.push(Step::new(
                "They stick together, so they move off with the same velocity",
                format!("{}={}", latex(&a.2), latex(&b.2)),
            ));
            eqs.push(Equation::new("sticking together", a.2.clone(), b.2.clone()));
            if let (Some(x), Some(y)) = (&a.4, &b.4) {
                eqs.push(Equation::new("sticking together", x.clone(), y.clone()));
            }
        }
        CollisionKind::Elastic if !two_d => {
            let lhs = add(vec![a.1.clone(), neg(b.1.clone())]);
            let rhs = neg(add(vec![a.2.clone(), neg(b.2.clone())]));
            steps.push(Step::new("Elastic: kinetic energy is kept, which for a head-on collision means the speed they approach at equals the speed they separate at", format!("{}={}", latex(&lhs), latex(&rhs))));
            eqs.push(Equation::new("the elastic condition", lhs, rhs));
        }
        CollisionKind::Elastic => {
            let k0: Vec<Sym> = before
                .iter()
                .map(|(b, u, ..)| half(mul(vec![b.mass.clone(), powi(u.clone(), 2)])))
                .collect();
            let k1: Vec<Sym> = before
                .iter()
                .map(|(b, _, v, ..)| half(mul(vec![b.mass.clone(), powi(v.clone(), 2)])))
                .collect();
            steps.push(Step::new(
                "Elastic: kinetic energy is kept",
                format!("{}={}", join(&k0), join(&k1)),
            ));
            eqs.push(Equation::new("kinetic energy", add(k0), add(k1)));
        }
        CollisionKind::Restitution => {
            let e = m.q.field(
                "e_r",
                &scene.restitution,
                Unit::None,
                "Coefficient of restitution",
            );
            let lhs = add(vec![b.2.clone(), neg(a.2.clone())]);
            let rhs = mul(vec![e, add(vec![a.1.clone(), neg(b.1.clone())])]);
            steps.push(Step::new(
                "Restitution: separating speed $=e\\times$ approaching speed",
                format!("{}={}", latex(&lhs), latex(&rhs)),
            ));
            eqs.push(Equation::new("the restitution equation", lhs, rhs));
        }
    }
    // Kinetic energy lost, always worth knowing.
    let lost = m.q.unknown(
        "K_lost",
        Unit::Energy,
        "Kinetic energy lost in the collision",
    );
    let k0: Vec<Sym> = before
        .iter()
        .map(|(b, u, ..)| half(mul(vec![b.mass.clone(), powi(u.clone(), 2)])))
        .collect();
    let k1: Vec<Sym> = before
        .iter()
        .map(|(b, _, v, ..)| half(mul(vec![b.mass.clone(), powi(v.clone(), 2)])))
        .collect();
    let rhs = add(vec![add(k0.clone()), neg(add(k1.clone()))]);
    steps.push(Step::new(
        "Kinetic energy lost: $K_{\\text{before}}-K_{\\text{after}}$",
        format!("K_{{lost}}={}-\\left({}\\right)", join(&k0), join(&k1)),
    ));
    eqs.push(Equation::new("the energy lost", lost, rhs));
}
