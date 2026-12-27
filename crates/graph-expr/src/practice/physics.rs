//! Physics templates: a scene for Physics mode with new numbers each time.
//! Physics mode's own solver works the problem out (so the steps are the
//! ones Solve shows there), and each problem also checks that answer
//! against the textbook formula, worked out here independently.

use super::{template, Build, Done, Kind, Level, Rng, Template};
use crate::physics::{self, scene::*};

const PH: Kind = Kind::Physics;
const G: f64 = 9.8;

pub(super) static TEMPLATES: [Template; 15] = [
    template("phys-ramp-smooth", PH, Level::Easy, "Inclines", ramp_smooth),
    template(
        "phys-push-floor",
        PH,
        Level::Easy,
        "Newton's second law",
        push_floor,
    ),
    template(
        "phys-projectile",
        PH,
        Level::Easy,
        "Projectiles",
        projectile,
    ),
    template("phys-spring", PH, Level::Easy, "Springs", spring),
    template("phys-inelastic", PH, Level::Easy, "Momentum", inelastic),
    template(
        "phys-ramp-friction",
        PH,
        Level::Medium,
        "Friction",
        ramp_friction,
    ),
    template("phys-atwood", PH, Level::Medium, "Pulleys", atwood),
    template(
        "phys-table-hanging",
        PH,
        Level::Medium,
        "Connected bodies",
        table_hanging,
    ),
    template(
        "phys-two-ropes",
        PH,
        Level::Medium,
        "Equilibrium",
        two_ropes,
    ),
    template("phys-elastic", PH, Level::Medium, "Momentum", elastic),
    template(
        "phys-energy-ramp",
        PH,
        Level::Medium,
        "Work and energy",
        energy_ramp,
    ),
    template("phys-seesaw", PH, Level::Medium, "Torque", seesaw),
    template("phys-banked", PH, Level::Hard, "Circular motion", banked),
    template("phys-ladder", PH, Level::Hard, "Torque", ladder),
    template("phys-coulomb", PH, Level::Hard, "Electric forces", coulomb),
];

fn num(v: f64) -> String {
    crate::format::value_latex((v * 1e6).round() / 1e6)
}

pub(super) fn f(v: f64) -> Field {
    Field::new(&num(v))
}

fn rad(deg: f64) -> f64 {
    deg.to_radians()
}

/// A number as the problem's text writes it.
pub(super) fn txt(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

pub(super) fn body(id: &str, name: &str, at: P, mass: f64, on: Option<&str>) -> Body {
    Body {
        id: id.into(),
        name: name.into(),
        at,
        size: [1.0, 0.7],
        mass: f(mass),
        on: on.map(str::to_owned),
        ..Body::default()
    }
}

pub(super) fn floor(id: &str, a: P, b: P) -> Surface {
    Surface {
        id: id.into(),
        kind: SurfaceKind::Floor,
        a,
        b,
        ..Surface::default()
    }
}

/// A ramp rising to the right from `foot`, `len` long, with a block's
/// place on it at `t` (0 to 1) along it.
fn ramp(id: &str, foot: P, len: f64, deg: f64) -> Surface {
    let (s, c) = rad(deg).sin_cos();
    Surface {
        id: id.into(),
        kind: SurfaceKind::Ramp,
        a: foot,
        b: [foot[0] + len * c, foot[1] + len * s],
        angle: Field::new(&txt(deg)),
        ..Surface::default()
    }
}

fn on_ramp(r: &Surface, t: f64, h: f64) -> P {
    let d = [r.b[0] - r.a[0], r.b[1] - r.a[1]];
    let l = d[0].hypot(d[1]);
    let n = [-d[1] / l, d[0] / l];
    [
        r.a[0] + t * d[0] + n[0] * h / 2.0,
        r.a[1] + t * d[1] + n[1] * h / 2.0,
    ]
}

pub(super) fn rope(id: &str, name: &str, nodes: Vec<Node>) -> Rope {
    Rope {
        id: id.into(),
        name: name.into(),
        nodes,
        angles: Vec::new(),
    }
}

/// Solves the scene and finishes the problem with the answer named `key`
/// (its size, when the solver's positive way is the other one), checked
/// against `want` from the textbook formula `formula`.
fn finish(b: &mut Build, scene: Scene, key: &str, formula: String, want: f64) -> Done {
    let sol = physics::solve(&scene);
    let found = sol.answers.iter().find(|a| a.key == key);
    let (mut latex, mut value) = match found {
        Some(a) => (
            a.value.clone().unwrap_or_else(|| a.exact.clone()),
            a.approx.unwrap_or(f64::NAN),
        ),
        // Fails the template's checks, which the tests run.
        None => (num(f64::NAN), f64::NAN),
    };
    if value < 0.0 {
        latex = format!("-\\left({latex}\\right)");
        value = -value;
    }
    for sec in &sol.sections {
        b.step(
            format!(
                "{}: {}",
                sec.title,
                sec.steps.first().map(|s| s.note.as_str()).unwrap_or("")
            ),
            String::new(),
        );
        for st in sec.steps.iter().skip(1) {
            b.step(st.note.clone(), st.latex.clone());
        }
        if let Some(st) = sec.steps.first() {
            if !st.latex.is_empty() {
                b.step(String::new(), st.latex.clone());
            }
        }
    }
    b.text("Open it in Physics mode to draw it and work it out there; type the answer here.");
    b.check(&[formula.as_str()], want);
    b.scene = Some(scene);
    b.done_with(latex, value)
}

fn sin_l(deg: f64) -> String {
    format!("\\sin\\left(\\frac{{{}\\pi}}{{180}}\\right)", txt(deg))
}

fn cos_l(deg: f64) -> String {
    format!("\\cos\\left(\\frac{{{}\\pi}}{{180}}\\right)", txt(deg))
}

fn tan_l(deg: f64) -> String {
    format!("\\tan\\left(\\frac{{{}\\pi}}{{180}}\\right)", txt(deg))
}

// ---- Easy ----------------------------------------------------------------

fn ramp_smooth(r: &mut Rng) -> Done {
    let m = r.int(2, 12) as f64;
    let deg = r.pick(&[15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 60.0]);
    let s = ramp("s1", [-4.0, 0.0], 7.0, deg);
    let at = on_ramp(&s, 0.6, 0.7);
    let scene = Scene {
        bodies: vec![body("b1", "", at, m, Some("s1"))],
        surfaces: vec![s, floor("s2", [-7.0, 0.0], [6.0, 0.0])],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Block on a smooth ramp");
    b.text(format!(
        "A {} kg block slides down a smooth ramp at ${}^\\circ$ to the horizontal. Find its acceleration in m/s² (take $g=9.8$ m/s²).",
        txt(m),
        txt(deg)
    ));
    b.hint("Tilt the axes along the slope: only gravity has a part along it.");
    b.hint("Along the slope, $mg\\sin\\theta=ma$, so the mass cancels.");
    finish(
        &mut b,
        scene,
        "a",
        format!("9.8{}", sin_l(deg)),
        G * rad(deg).sin(),
    )
}

fn push_floor(r: &mut Rng) -> Done {
    loop {
        let m = r.int(2, 12) as f64;
        let force = (r.int(4, 16) * 5) as f64;
        let deg = r.pick(&[0.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0]);
        let mu = r.pick(&[0.1, 0.15, 0.2, 0.25, 0.3]);
        let n = m * G - force * rad(deg).sin();
        let a = (force * rad(deg).cos() - mu * n) / m;
        if n <= 0.5 || a <= 0.2 {
            continue;
        }
        let scene = Scene {
            bodies: vec![Body {
                size: [1.2, 0.8],
                ..body("b1", "", [0.0, 0.4], m, Some("s1"))
            }],
            surfaces: vec![Surface {
                mu_k: f(mu),
                ..floor("s1", [-6.0, 0.0], [6.0, 0.0])
            }],
            forces: vec![Force {
                id: "f1".into(),
                on: "b1".into(),
                magnitude: f(force),
                angle: Field::new(&txt(deg)),
                ..Force::default()
            }],
            g: Field::new("9.8"),
            ..Scene::default()
        };
        let mut b = Build::new("Pulling a block across a floor");
        let way = if deg == 0.0 {
            "horizontally".to_owned()
        } else {
            format!("at ${}^\\circ$ above the horizontal", txt(deg))
        };
        b.text(format!(
            "A {} kg block is pulled across a floor by a {} N force {way}. The coefficient of kinetic friction is ${}$. Find the acceleration in m/s² ($g=9.8$ m/s²).",
            txt(m),
            txt(force),
            txt(mu)
        ));
        b.hint("Find the normal force first: the pull's upward part takes some of the weight.");
        b.hint("$N=mg-F\\sin\\phi$, then $F\\cos\\phi-\\mu_kN=ma$.");
        let formula = format!(
            "\\frac{{{F}{c}-{mu}\\left({m}\\cdot9.8-{F}{s}\\right)}}{{{m}}}",
            F = txt(force),
            c = cos_l(deg),
            s = sin_l(deg),
            mu = txt(mu),
            m = txt(m)
        );
        return finish(&mut b, scene, "a", formula, a);
    }
}

fn projectile(r: &mut Rng) -> Done {
    let v0 = (r.int(2, 6) * 5) as f64;
    let deg = (r.int(4, 12) * 5) as f64;
    let h = (r.int(0, 8) * 5) as f64;
    let (s, c) = rad(deg).sin_cos();
    let t = (v0 * s + ((v0 * s).powi(2) + 2.0 * G * h).sqrt()) / G;
    let range = v0 * c * t;
    let scene = Scene {
        bodies: vec![Body {
            shape: Shape::Ball,
            size: [0.4, 0.4],
            v0: f(v0),
            launch: Field::new(&txt(deg)),
            h: f(h),
            range: Field::new("?"),
            ..body("b1", "", [0.0, h + 0.2], 1.0, None)
        }],
        surfaces: vec![floor("s1", [-2.0, 0.0], [range.max(10.0) + 3.0, 0.0])],
        analysis: Analysis::Motion,
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Projectile");
    let from = if h == 0.0 {
        "from level ground".to_owned()
    } else {
        format!("from the top of a {} m cliff", txt(h))
    };
    b.text(format!(
        "A ball is thrown at {} m/s, ${}^\\circ$ above the horizontal, {from}. How far from the launch point (horizontally) does it land, in m? ($g=9.8$ m/s², no air resistance.)",
        txt(v0),
        txt(deg)
    ));
    b.hint("Split the launch velocity: $v_0\\cos\\theta_0$ across, $v_0\\sin\\theta_0$ up. Only the up part changes.");
    b.hint("Find the time it lands from $y=h+v_{0y}t-\\frac12gt^2=0$, then $R=v_{0x}t$.");
    let formula = format!(
        "{v}{c}\\cdot\\frac{{{v}{s}+\\sqrt{{\\left({v}{s}\\right)^2+2\\cdot9.8\\cdot{h}}}}}{{9.8}}",
        v = txt(v0),
        c = cos_l(deg),
        s = sin_l(deg),
        h = txt(h)
    );
    finish(&mut b, scene, "R", formula, range)
}

fn spring(r: &mut Rng) -> Done {
    let m = r.pick(&[0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0]);
    let k = (r.int(5, 50) * 10) as f64;
    let scene = Scene {
        bodies: vec![Body {
            state: State::Rest,
            size: [1.0, 0.8],
            ..body("b1", "", [0.0, 1.0], m, None)
        }],
        surfaces: vec![Surface {
            id: "s1".into(),
            kind: SurfaceKind::Ceiling,
            a: [-2.0, 4.0],
            b: [2.0, 4.0],
            ..Surface::default()
        }],
        anchors: vec![Anchor {
            id: "k1".into(),
            at: [0.0, 4.0],
        }],
        springs: vec![Spring {
            id: "q1".into(),
            name: String::new(),
            a: Node::Body("b1".into()),
            b: Node::Anchor("k1".into()),
            k: f(k),
            stretch: Field::new("?"),
        }],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Mass on a spring");
    b.text(format!(
        "A {} kg mass hangs at rest from a spring with spring constant {} N/m. How far is the spring stretched, in m? ($g=9.8$ m/s²)",
        txt(m),
        txt(k)
    ));
    b.hint("At rest, the spring's pull balances the weight.");
    b.hint("$kx=mg$.");
    let key = spring_key(&scene);
    finish(
        &mut b,
        scene,
        &key,
        format!("\\frac{{{}\\cdot9.8}}{{{}}}", txt(m), txt(k)),
        m * G / k,
    )
}

/// The name the solver gives a spring's stretch.
fn spring_key(scene: &Scene) -> String {
    let sol = physics::solve(scene);
    sol.answers
        .iter()
        .find(|a| a.key.starts_with('x'))
        .map(|a| a.key.clone())
        .unwrap_or_else(|| "x".into())
}

fn inelastic(r: &mut Rng) -> Done {
    let ma = r.int(1, 8) as f64;
    let mb = r.int(1, 8) as f64;
    let ua = r.int(2, 10) as f64;
    let ub = r.pick(&[0.0, 0.0, -1.0, -2.0, 1.0]);
    let scene = collision_scene(ma, mb, ua, ub, CollisionKind::Inelastic);
    let v = (ma * ua + mb * ub) / (ma + mb);
    let mut b = Build::new("Carts that stick together");
    b.text(format!(
        "Cart A ({} kg) moving at {} m/s hits cart B ({} kg) {}. They stick together. Find their speed just after, in m/s.",
        txt(ma),
        txt(ua),
        txt(mb),
        if ub == 0.0 { "at rest".to_owned() } else if ub > 0.0 { format!("moving the same way at {} m/s", txt(ub)) } else { format!("coming the other way at {} m/s", txt(-ub)) }
    ));
    b.hint("Momentum before = momentum after; afterwards they move as one body.");
    b.hint("$m_Au_A+m_Bu_B=(m_A+m_B)v$, with velocities the other way negative.");
    let formula = format!(
        "\\left|\\frac{{{}\\cdot{}+{}\\cdot\\left({}\\right)}}{{{}+{}}}\\right|",
        txt(ma),
        txt(ua),
        txt(mb),
        txt(ub),
        txt(ma),
        txt(mb)
    );
    finish(&mut b, scene, "v_A", formula, v.abs())
}

fn collision_scene(ma: f64, mb: f64, ua: f64, ub: f64, kind: CollisionKind) -> Scene {
    Scene {
        bodies: vec![
            Body {
                u: f(ua),
                w: Field::new("?"),
                size: [1.0, 0.6],
                ..body("b1", "A", [-2.0, 0.3], ma, Some("s1"))
            },
            Body {
                u: f(ub),
                w: Field::new("?"),
                size: [1.0, 0.6],
                ..body("b2", "B", [1.0, 0.3], mb, Some("s1"))
            },
        ],
        surfaces: vec![floor("s1", [-6.0, 0.0], [6.0, 0.0])],
        analysis: Analysis::Collision,
        collision: kind,
        ..Scene::default()
    }
}

// ---- Medium --------------------------------------------------------------

fn ramp_friction(r: &mut Rng) -> Done {
    let m = r.int(2, 10) as f64;
    let deg = r.pick(&[30.0, 35.0, 40.0, 45.0, 50.0]);
    let mu = r.pick(&[0.1, 0.15, 0.2, 0.25, 0.3]);
    let s = Surface {
        mu_s: f(mu + 0.1),
        mu_k: f(mu),
        ..ramp("s1", [-4.0, 0.0], 7.0, deg)
    };
    let at = on_ramp(&s, 0.6, 0.7);
    let scene = Scene {
        bodies: vec![body("b1", "", at, m, Some("s1"))],
        surfaces: vec![s, floor("s2", [-7.0, 0.0], [6.0, 0.0])],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Block sliding down a rough ramp");
    b.text(format!(
        "A {} kg block slides down a ramp at ${}^\\circ$. The coefficients of friction are $\\mu_s={}$ and $\\mu_k={}$. Find its acceleration in m/s² ($g=9.8$ m/s²).",
        txt(m),
        txt(deg),
        txt(mu + 0.1),
        txt(mu)
    ));
    b.hint("It slides, so kinetic friction acts up the slope, $f_k=\\mu_kN$.");
    b.hint("$N=mg\\cos\\theta$ and $mg\\sin\\theta-\\mu_kmg\\cos\\theta=ma$.");
    let formula = format!("9.8\\left({}-{}{}\\right)", sin_l(deg), txt(mu), cos_l(deg));
    finish(
        &mut b,
        scene,
        "a",
        formula,
        G * (rad(deg).sin() - mu * rad(deg).cos()),
    )
}

fn atwood(r: &mut Rng) -> Done {
    let ma = r.int(1, 10) as f64;
    let mut mb = r.int(1, 10) as f64;
    if mb == ma {
        mb += 1.0;
    }
    let scene = Scene {
        bodies: vec![
            Body {
                size: [0.8, 0.8],
                ..body("b1", "A", [-0.6, 2.0], ma, None)
            },
            Body {
                size: [0.8, 0.8],
                ..body("b2", "B", [0.6, 3.0], mb, None)
            },
        ],
        surfaces: vec![Surface {
            id: "s1".into(),
            kind: SurfaceKind::Ceiling,
            a: [-3.0, 6.0],
            b: [3.0, 6.0],
            ..Surface::default()
        }],
        pulleys: vec![Pulley {
            id: "p1".into(),
            at: [0.0, 5.0],
            r: 0.6,
        }],
        ropes: vec![rope(
            "r1",
            "",
            vec![
                Node::Body("b1".into()),
                Node::Pulley("p1".into()),
                Node::Body("b2".into()),
            ],
        )],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Atwood machine");
    b.text(format!(
        "Masses of {} kg and {} kg hang on either side of a light, smooth pulley. Find the tension in the rope, in N ($g=9.8$ m/s²).",
        txt(ma),
        txt(mb)
    ));
    b.hint("Both masses have the same size of acceleration: one goes up as the other goes down.");
    b.hint("$T-m_Ag=m_Aa$ and $m_Bg-T=m_Ba$; add them to find $a$ first.");
    let formula = format!(
        "\\frac{{2\\cdot{}\\cdot{}\\cdot9.8}}{{{}+{}}}",
        txt(ma),
        txt(mb),
        txt(ma),
        txt(mb)
    );
    finish(&mut b, scene, "T", formula, 2.0 * ma * mb * G / (ma + mb))
}

fn table_hanging(r: &mut Rng) -> Done {
    loop {
        let ma = r.int(2, 10) as f64;
        let mb = r.int(1, 6) as f64;
        let mu = r.pick(&[0.0, 0.1, 0.2, 0.25, 0.3]);
        if mb <= (mu + 0.1) * ma {
            continue;
        }
        let mut table = floor("s1", [-6.0, 0.0], [2.0, 0.0]);
        if mu > 0.0 {
            table.mu_k = f(mu);
            table.mu_s = f(mu + 0.1);
        }
        let scene = Scene {
            bodies: vec![
                body("b1", "A", [-2.0, 0.35], ma, Some("s1")),
                Body {
                    size: [0.7, 0.7],
                    ..body("b2", "B", [2.6, -2.5], mb, None)
                },
            ],
            surfaces: vec![table],
            pulleys: vec![Pulley {
                id: "p1".into(),
                at: [2.3, 0.05],
                r: 0.3,
            }],
            ropes: vec![rope(
                "r1",
                "",
                vec![
                    Node::Body("b1".into()),
                    Node::Pulley("p1".into()),
                    Node::Body("b2".into()),
                ],
            )],
            g: Field::new("9.8"),
            ..Scene::default()
        };
        let a = G * (mb - mu * ma) / (ma + mb);
        let mut b = Build::new("Block on a table, pulled by a hanging mass");
        let rough = if mu > 0.0 {
            format!(
                "The table's coefficient of kinetic friction is ${}$ (static ${}$).",
                txt(mu),
                txt(mu + 0.1)
            )
        } else {
            "The table is smooth.".to_owned()
        };
        b.text(format!(
            "A {} kg block on a table is tied by a rope over a pulley at the edge to a hanging {} kg mass. {rough} Find the acceleration in m/s² ($g=9.8$ m/s²).",
            txt(ma),
            txt(mb)
        ));
        b.hint("Draw a diagram for each body. The rope's tension pulls the block along and holds the mass up.");
        b.hint("$T-\\mu_km_Ag=m_Aa$ and $m_Bg-T=m_Ba$.");
        let formula = format!(
            "\\frac{{9.8\\left({}-{}\\cdot{}\\right)}}{{{}+{}}}",
            txt(mb),
            txt(mu),
            txt(ma),
            txt(ma),
            txt(mb)
        );
        return finish(&mut b, scene, "a", formula, a);
    }
}

fn two_ropes(r: &mut Rng) -> Done {
    let al = r.pick(&[30.0, 37.0, 45.0, 53.0, 60.0]);
    let mut be = r.pick(&[30.0, 37.0, 45.0, 53.0, 60.0]);
    if be == al {
        be = if al == 60.0 { 30.0 } else { 60.0 };
    }
    let m = r.int(2, 20) as f64;
    let top = 3.0;
    let left = [-top / rad(al).tan(), top];
    let right = [top / rad(be).tan(), top];
    let scene = Scene {
        bodies: vec![Body {
            state: State::Rest,
            ..body("b1", "", [0.0, 0.0], m, None)
        }],
        surfaces: vec![Surface {
            id: "s1".into(),
            kind: SurfaceKind::Ceiling,
            a: [left[0] - 1.0, top],
            b: [right[0] + 1.0, top],
            ..Surface::default()
        }],
        anchors: vec![
            Anchor {
                id: "k1".into(),
                at: left,
            },
            Anchor {
                id: "k2".into(),
                at: right,
            },
        ],
        ropes: vec![
            Rope {
                angles: vec![Field::new(&txt(al))],
                ..rope(
                    "r1",
                    "1",
                    vec![Node::Body("b1".into()), Node::Anchor("k1".into())],
                )
            },
            Rope {
                angles: vec![Field::new(&txt(be))],
                ..rope(
                    "r2",
                    "2",
                    vec![Node::Body("b1".into()), Node::Anchor("k2".into())],
                )
            },
        ],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Sign held by two ropes");
    b.text(format!(
        "A {} kg sign hangs from two ropes: rope 1 goes up to the left at ${}^\\circ$ above the horizontal, rope 2 up to the right at ${}^\\circ$. Find the tension in rope 1, in N ($g=9.8$ m/s²).",
        txt(m),
        txt(al),
        txt(be)
    ));
    b.hint("At rest: the across parts of the tensions cancel, and the up parts hold the weight.");
    b.hint("$T_1\\cos\\alpha=T_2\\cos\\beta$ and $T_1\\sin\\alpha+T_2\\sin\\beta=mg$.");
    let formula = format!(
        "\\frac{{{m}\\cdot9.8{cb}}}{{\\sin\\left(\\frac{{{s}\\pi}}{{180}}\\right)}}",
        m = txt(m),
        cb = cos_l(be),
        s = txt(al + be)
    );
    finish(
        &mut b,
        scene,
        "T_1",
        formula,
        m * G * rad(be).cos() / rad(al + be).sin(),
    )
}

fn elastic(r: &mut Rng) -> Done {
    let ma = r.int(1, 8) as f64;
    let mb = r.int(1, 8) as f64;
    let ua = r.int(2, 10) as f64;
    let scene = collision_scene(ma, mb, ua, 0.0, CollisionKind::Elastic);
    let mut b = Build::new("Elastic collision");
    b.text(format!(
        "Cart A ({} kg) moving at {} m/s hits cart B ({} kg) at rest, head-on and elastically. Find cart B's speed afterwards, in m/s.",
        txt(ma),
        txt(ua),
        txt(mb)
    ));
    b.hint("Elastic: both momentum and kinetic energy are the same before and after.");
    b.hint("In one dimension that means the relative speed reverses: $v_B-v_A=u_A-u_B$.");
    let formula = format!(
        "\\frac{{2\\cdot{}\\cdot{}}}{{{}+{}}}",
        txt(ma),
        txt(ua),
        txt(ma),
        txt(mb)
    );
    finish(&mut b, scene, "v_B", formula, 2.0 * ma * ua / (ma + mb))
}

fn energy_ramp(r: &mut Rng) -> Done {
    let m = r.int(1, 8) as f64;
    let deg = r.pick(&[30.0, 35.0, 40.0, 45.0]);
    let mu = r.pick(&[0.0, 0.1, 0.15, 0.2, 0.25]);
    let d = r.int(2, 10) as f64;
    let mut s = ramp("s1", [-4.0, 0.0], 7.0, deg);
    if mu > 0.0 {
        s.mu_k = f(mu);
    }
    let at = on_ramp(&s, 0.85, 0.7);
    let scene = Scene {
        bodies: vec![Body {
            state: State::Sliding,
            d: f(d),
            v: Field::new("?"),
            ..body("b1", "", at, m, Some("s1"))
        }],
        surfaces: vec![s],
        analysis: Analysis::Energy,
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let v = (2.0 * G * d * (rad(deg).sin() - mu * rad(deg).cos())).sqrt();
    let mut b = Build::new("Speed at the bottom of a ramp (energy)");
    let rough = if mu > 0.0 {
        format!("with $\\mu_k={}$", txt(mu))
    } else {
        "with no friction".to_owned()
    };
    b.text(format!(
        "A {} kg block starts from rest and slides {} m down a ${}^\\circ$ ramp {rough}. Use work and energy to find its speed, in m/s ($g=9.8$ m/s²).",
        txt(m),
        txt(d),
        txt(deg)
    ));
    b.hint("Gravity does work $mgd\\sin\\theta$; friction takes away $\\mu_kmg\\cos\\theta\\,d$.");
    b.hint("The net work is the kinetic energy at the end, $\\frac12mv^2$.");
    let formula = format!(
        "\\sqrt{{2\\cdot9.8\\cdot{}\\left({}-{}{}\\right)}}",
        txt(d),
        sin_l(deg),
        txt(mu),
        cos_l(deg)
    );
    let key = speed_key(&scene);
    finish(&mut b, scene, &key, formula, v)
}

/// The name the solver gives the speed asked for.
fn speed_key(scene: &Scene) -> String {
    let sol = physics::solve(scene);
    sol.answers
        .iter()
        .find(|a| a.asked && a.key.starts_with('v'))
        .map(|a| a.key.clone())
        .unwrap_or_else(|| "v".into())
}

fn seesaw(r: &mut Rng) -> Done {
    loop {
        let ma = r.int(20, 50) as f64;
        let mb = r.int(15, 50) as f64;
        let da = r.pick(&[1.0, 1.5, 2.0, 2.5]);
        let db = ma * da / mb;
        if db > 2.9 || db < 0.3 {
            continue;
        }
        let scene = Scene {
            bodies: vec![
                Body {
                    state: State::Rest,
                    size: [0.7, 0.7],
                    at_beam: f(3.0 - da),
                    ..body("b1", "A", [-da, 1.47], ma, Some("m1"))
                },
                Body {
                    state: State::Rest,
                    size: [0.7, 0.7],
                    at_beam: Field::new("?"),
                    ..body("b2", "B", [db, 1.47], mb, Some("m1"))
                },
            ],
            beams: vec![Beam {
                id: "m1".into(),
                a: [-3.0, 1.0],
                b: [3.0, 1.0],
                mass: Field::new("0"),
                length: Field::new("6"),
                angle: Field::new("0"),
                ..Beam::default()
            }],
            supports: vec![Support {
                id: "h1".into(),
                kind: SupportKind::Pivot,
                beam: "m1".into(),
                at: Field::new("3"),
            }],
            g: Field::new("9.8"),
            ..Scene::default()
        };
        let mut b = Build::new("Balancing a seesaw");
        b.text(format!(
            "A light 6 m seesaw is pivoted at its middle. A {} kg child sits {} m from the pivot on one side. How far from the pivot must a {} kg child sit on the other side to balance it, in m?",
            txt(ma),
            txt(da),
            txt(mb)
        ));
        b.hint("Take torques about the pivot: its own force then has no torque.");
        b.hint("$m_Agd_A=m_Bgd_B$.");
        let sol = physics::solve(&scene);
        let key = sol
            .answers
            .iter()
            .find(|a| a.asked)
            .map(|a| a.key.clone())
            .unwrap_or_default();
        // The solver finds where B sits along the beam; the answer is its
        // distance from the pivot, 3 m along.
        let mut b2 = b;
        let found = sol.answers.iter().find(|a| a.key == key);
        // The numbers are whole and halves, so the distance is a fraction.
        let exact = super::exact::Q::new((ma * da * 2.0) as i128, (mb * 2.0) as i128);
        let (latex, value) = match found {
            Some(a) => (exact.latex(), a.approx.unwrap_or(f64::NAN) - 3.0),
            None => (num(f64::NAN), f64::NAN),
        };
        for sec in &sol.sections {
            for st in &sec.steps {
                b2.step(st.note.clone(), st.latex.clone());
            }
        }
        b2.step(
            "Its distance from the pivot, 3 m along the plank",
            format!("d_B={latex}"),
        );
        b2.text("Open it in Physics mode to draw it and work it out there; type the answer here.");
        b2.check(
            &[format!("\\frac{{{}\\cdot{}}}{{{}}}", txt(ma), txt(da), txt(mb)).as_str()],
            db,
        );
        b2.scene = Some(scene);
        return b2.done_with(latex, value);
    }
}

// ---- Hard ----------------------------------------------------------------

fn banked(r: &mut Rng) -> Done {
    let deg = r.pick(&[10.0, 12.0, 15.0, 18.0, 20.0, 25.0, 30.0]);
    let radius = (r.int(4, 20) * 10) as f64;
    let m = (r.int(8, 20) * 100) as f64;
    let s = ramp("s1", [-3.0, 0.0], 6.0, deg);
    let at = on_ramp(&s, 0.5, 0.6);
    let scene = Scene {
        bodies: vec![Body {
            state: State::Circle,
            size: [1.0, 0.6],
            center: Some([at[0] - 5.0, at[1]]),
            radius: f(radius),
            v: Field::new("?"),
            ..body("b1", "", at, m, Some("s1"))
        }],
        surfaces: vec![s],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Car on a banked curve");
    b.text(format!(
        "A {} kg car goes round a bend of radius {} m banked at ${}^\\circ$, with no friction needed. How fast is it going, in m/s? ($g=9.8$ m/s²)",
        txt(m),
        txt(radius),
        txt(deg)
    ));
    b.hint("Use horizontal and vertical axes: the acceleration $v^2/r$ points horizontally to the centre.");
    b.hint("$N\\cos\\theta=mg$ and $N\\sin\\theta=mv^2/r$; divide them.");
    let formula = format!("\\sqrt{{9.8\\cdot{}{}}}", txt(radius), tan_l(deg));
    let key = speed_key(&scene);
    finish(
        &mut b,
        scene,
        &key,
        formula,
        (G * radius * rad(deg).tan()).sqrt(),
    )
}

fn ladder(r: &mut Rng) -> Done {
    let len = r.int(3, 8) as f64;
    let m = (r.int(2, 8) * 5) as f64;
    let deg = r.pick(&[50.0, 55.0, 60.0, 65.0, 70.0, 75.0]);
    let (s, c) = rad(deg).sin_cos();
    let top = [len * c, len * s];
    let scene = Scene {
        beams: vec![Beam {
            id: "m1".into(),
            a: [0.0, 0.0],
            b: top,
            mass: f(m),
            length: f(len),
            angle: Field::new(&txt(deg)),
            ..Beam::default()
        }],
        surfaces: vec![
            Surface {
                mu_s: Field::new("0.6"),
                ..floor("s1", [-3.0, 0.0], [top[0] + 1.0, 0.0])
            },
            Surface {
                id: "s2".into(),
                kind: SurfaceKind::Wall,
                a: [top[0], 0.0],
                b: [top[0], top[1] + 1.0],
                ..Surface::default()
            },
        ],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let mut b = Build::new("Ladder against a smooth wall");
    b.text(format!(
        "A uniform {} m ladder of mass {} kg leans against a smooth wall at ${}^\\circ$ to the floor, and the floor's friction holds it. Find the force of the wall on the ladder, in N ($g=9.8$ m/s²).",
        txt(len),
        txt(m),
        txt(deg)
    ));
    b.hint("Take torques about the foot of the ladder: the floor's forces then drop out.");
    b.hint("$N_{wall}L\\sin\\theta=mg\\frac{L}{2}\\cos\\theta$.");
    let formula = format!("\\frac{{{}\\cdot9.8}}{{2{}}}", txt(m), tan_l(deg));
    finish(
        &mut b,
        scene,
        "N_2",
        formula,
        m * G / (2.0 * rad(deg).tan()),
    )
}

fn coulomb(r: &mut Rng) -> Done {
    // Three charges in a line; the net force on the middle one.
    let qa = r.int(1, 5) as f64;
    let qb = -(r.int(1, 5) as f64);
    let qc = r.int(1, 4) as f64;
    let da = r.int(1, 4) as f64;
    let db = r.int(1, 4) as f64;
    let ke = 8.99e9;
    let micro = 1e-6;
    // A pushes C right (both positive); B (negative) pulls C right too.
    let net = ke * qc * micro * (qa * micro / (da * da) + (-qb) * micro / (db * db));
    let scene = Scene {
        bodies: vec![
            Body {
                shape: Shape::Dot,
                size: [0.2, 0.2],
                state: State::Rest,
                charge: Field::new(&format!("{}\\times10^{{-6}}", txt(qa))),
                ..body("b1", "A", [-da, 0.0], 1.0, None)
            },
            Body {
                shape: Shape::Dot,
                size: [0.2, 0.2],
                state: State::Rest,
                charge: Field::new(&format!("{}\\times10^{{-6}}", txt(qb))),
                ..body("b2", "B", [db, 0.0], 1.0, None)
            },
            Body {
                shape: Shape::Dot,
                size: [0.2, 0.2],
                state: State::Auto,
                charge: Field::new(&format!("{}\\times10^{{-6}}", txt(qc))),
                ..body("b3", "C", [0.0, 0.0], 1.0, None)
            },
        ],
        g: Field::new("0"),
        ke: Field::new("8.99\\times10^{9}"),
        ..Scene::default()
    };
    let mut b = Build::new("Net electric force on a charge");
    b.text(format!(
        "Charges $q_A={}\\ \\mu C$ and $q_B={}\\ \\mu C$ are {} m apart, with $q_C={}\\ \\mu C$ between them, {} m from A. Find the size of the net electric force on $q_C$, in N ($k_e=8.99\\times10^9$ N·m²/C²).",
        txt(qa),
        txt(qb),
        txt(da + db),
        txt(qc),
        txt(da)
    ));
    b.hint("Find each force with Coulomb's law, $F=k_e|q_1q_2|/r^2$, and its direction: like charges push apart.");
    b.hint("Here both forces on $q_C$ point the same way (towards B), so they add.");
    let formula = format!(
        "8.99\\cdot10^{{9}}\\cdot{qc}\\cdot10^{{-6}}\\left(\\frac{{{qa}\\cdot10^{{-6}}}}{{{da}^2}}+\\frac{{{nb}\\cdot10^{{-6}}}}{{{db}^2}}\\right)",
        qc = txt(qc),
        qa = txt(qa),
        nb = txt(-qb),
        da = txt(da),
        db = txt(db)
    );
    // The solver gives the acceleration of C (mass 1 kg): its size is the force.
    finish(&mut b, scene, "a_xC", formula, net)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every template's answer is found by the solver (the shared test
    /// checks its value against the textbook formula).
    #[test]
    fn solver_finds_every_answer() {
        for t in TEMPLATES.iter() {
            let p = t.make(1);
            let sol = physics::solve(p.scene.as_ref().unwrap());
            assert!(sol.error.is_none(), "{}: {:?}", t.id, sol.error);
            assert!(
                p.value.is_finite() && p.value > 0.0,
                "{}: {} = {}",
                t.id,
                p.answer,
                p.value
            );
        }
    }
}
