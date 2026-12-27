use super::*;

fn block(id: &str, at: P, mass: &str, on: Option<&str>) -> Body {
    Body {
        id: id.into(),
        at,
        size: [1.0, 0.6],
        mass: Field::new(mass),
        on: on.map(str::to_owned),
        ..Body::default()
    }
}

fn ramp(id: &str, angle: &str, mu_s: &str, mu_k: &str) -> Surface {
    Surface {
        id: id.into(),
        kind: SurfaceKind::Ramp,
        a: [0.0, 0.0],
        b: [4.0, 2.3],
        angle: Field::new(angle),
        mu_s: Field::new(mu_s),
        mu_k: Field::new(mu_k),
        ..Surface::default()
    }
}

fn floor(id: &str) -> Surface {
    Surface {
        id: id.into(),
        kind: SurfaceKind::Floor,
        a: [-10.0, 0.0],
        b: [10.0, 0.0],
        ..Surface::default()
    }
}

fn answer<'a>(s: &'a Solution, name: &str) -> &'a Answer {
    s.answers
        .iter()
        .find(|a| a.key == name)
        .unwrap_or_else(|| panic!("no answer {name}: {:#?}", s))
}

fn approx(s: &Solution, name: &str) -> f64 {
    answer(s, name).approx.unwrap_or_else(|| panic!("{name} has no number: {:#?}", answer(s, name)))
}

#[test]
fn frictionless_ramp_in_letters() {
    let scene = Scene {
        bodies: vec![block("b", [2.0, 1.4], "", Some("r"))],
        surfaces: vec![ramp("r", "", "", "")],
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!(s.error.is_none(), "{s:#?}");
    assert_eq!(answer(&s, "a").exact, "g\\sin\\left(\\theta \\right)");
    assert_eq!(answer(&s, "N").exact, "gm\\cos\\left(\\theta \\right)");
}

#[test]
fn ramp_with_numbers() {
    let scene = Scene {
        bodies: vec![block("b", [2.0, 1.4], "5", Some("r"))],
        surfaces: vec![ramp("r", "30", "", "")],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!((approx(&s, "a") - 4.9).abs() < 1e-9, "{s:#?}");
    assert!((approx(&s, "N") - 5.0 * 9.8 * 3f64.sqrt() / 2.0).abs() < 1e-9);
}

#[test]
fn friction_holds_or_slides() {
    // tan 30° ≈ 0.577: μs = 0.7 holds it, μs = 0.4 doesn't.
    let held = Scene {
        bodies: vec![block("b", [2.0, 1.4], "2", Some("r"))],
        surfaces: vec![ramp("r", "30", "0.7", "0.5")],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let s = solve(&held);
    assert!((approx(&s, "f_s") - 2.0 * 9.8 * 0.5).abs() < 1e-9, "{s:#?}");
    let slides = Scene {
        surfaces: vec![ramp("r", "30", "0.4", "0.3")],
        ..held
    };
    let s = solve(&slides);
    let want = 9.8 * (0.5 - 0.3 * 3f64.sqrt() / 2.0);
    assert!((approx(&s, "a") - want).abs() < 1e-9, "{s:#?}");
}

#[test]
fn atwood_machine() {
    let scene = Scene {
        bodies: vec![
            Body { name: "A".into(), ..block("a", [-1.0, 2.0], "", None) },
            Body { name: "B".into(), ..block("b", [1.0, 2.0], "", None) },
        ],
        pulleys: vec![Pulley { id: "p".into(), at: [0.0, 5.0], r: 1.0 }],
        ropes: vec![Rope {
            id: "r".into(),
            name: String::new(),
            nodes: vec![Node::Body("a".into()), Node::Pulley("p".into()), Node::Body("b".into())],
            angles: Vec::new(),
        }],
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!(s.error.is_none(), "{s:#?}");
    for a in &s.answers { println!("{} = {}", a.name, a.exact); }
    let t = &answer(&s, "T").exact;
    assert!(t.contains("m_{A}") && t.contains("m_{B}"), "{t}");
    // a = (m_A − m_B) g / (m_A + m_B), up to which way is positive.
    let a = &answer(&s, "a").exact;
    assert!(a.contains("m_{A}+m_{B}"), "{a}");
}

#[test]
fn table_and_hanging_mass() {
    let scene = Scene {
        bodies: vec![
            Body { name: "A".into(), ..block("a", [0.0, 0.3], "4", Some("f")) },
            Body { name: "B".into(), ..block("b", [3.0, -2.0], "2", None) },
        ],
        surfaces: vec![Surface { mu_k: Field::new("0.2"), a: [-5.0, 0.0], b: [3.0, 0.0], ..floor("f") }],
        pulleys: vec![Pulley { id: "p".into(), at: [3.0, 0.3], r: 0.3 }],
        ropes: vec![Rope {
            id: "r".into(),
            name: String::new(),
            nodes: vec![Node::Body("a".into()), Node::Pulley("p".into()), Node::Body("b".into())],
            angles: Vec::new(),
        }],
        g: Field::new("10"),
        ..Scene::default()
    };
    let s = solve(&scene);
    // a = (2·10 − 0.2·4·10)/6 = 2.
    assert!((approx(&s, "a") - 2.0).abs() < 1e-9, "{s:#?}");
    assert!((approx(&s, "T") - 16.0).abs() < 1e-9);
}

#[test]
fn sign_held_by_two_ropes() {
    let scene = Scene {
        bodies: vec![block("b", [0.0, 0.0], "10", None)],
        anchors: vec![
            Anchor { id: "l".into(), at: [-3.0, 3.0f64.sqrt()] },
            Anchor { id: "r".into(), at: [3.0, 3.0f64.sqrt()] },
        ],
        ropes: vec![
            Rope { id: "1".into(), name: "1".into(), nodes: vec![Node::Body("b".into()), Node::Anchor("l".into())], angles: Vec::new() },
            Rope { id: "2".into(), name: "2".into(), nodes: vec![Node::Body("b".into()), Node::Anchor("r".into())], angles: Vec::new() },
        ],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let s = solve(&scene);
    // 30° each: 2T sin 30° = mg, T = 98.
    assert!((approx(&s, "T_1") - 98.0).abs() < 1e-6, "{s:#?}");
    assert!((approx(&s, "T_2") - 98.0).abs() < 1e-6);
}

#[test]
fn projectile_from_a_cliff() {
    let scene = Scene {
        bodies: vec![Body {
            shape: Shape::Ball,
            v0: Field::new("20"),
            launch: Field::new("30"),
            h: Field::new("0"),
            ..block("b", [0.0, 0.0], "1", None)
        }],
        analysis: Analysis::Motion,
        g: Field::new("10"),
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!(s.error.is_none(), "{s:#?}");
    assert!((approx(&s, "t") - 2.0).abs() < 1e-9, "{s:#?}");
    assert!((approx(&s, "R") - 20.0 * 3f64.sqrt()).abs() < 1e-9);
    assert!((approx(&s, "H") - 5.0).abs() < 1e-9);
}

#[test]
fn elastic_collision() {
    let scene = Scene {
        bodies: vec![
            Body { name: "A".into(), u: Field::new("4"), w: Field::new("?"), ..block("a", [0.0, 0.3], "2", Some("f")) },
            Body { name: "B".into(), u: Field::new("0"), w: Field::new("?"), ..block("b", [3.0, 0.3], "2", Some("f")) },
        ],
        surfaces: vec![floor("f")],
        analysis: Analysis::Collision,
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!(approx(&s, "v_A").abs() < 1e-9, "{s:#?}");
    assert!((approx(&s, "v_B") - 4.0).abs() < 1e-9);
    assert!(approx(&s, "K_lost").abs() < 1e-9);
}

#[test]
fn ladder_against_a_wall() {
    // A 5 m ladder of 10 kg at 60° on a rough floor, smooth wall.
    let scene = Scene {
        beams: vec![Beam {
            id: "l".into(),
            a: [0.0, 0.0],
            b: [2.5, 2.5 * 3f64.sqrt()],
            mass: Field::new("10"),
            length: Field::new("5"),
            angle: Field::new("60"),
            ..Beam::default()
        }],
        surfaces: vec![
            Surface { mu_s: Field::new("0.5"), ..floor("f") },
            Surface { id: "w".into(), kind: SurfaceKind::Wall, a: [2.5, 0.0], b: [2.5, 10.0], ..Surface::default() },
        ],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!(s.error.is_none(), "{s:#?}");
    // Floor normal = weight; wall normal = mg/(2 tan 60°).
    assert!((approx(&s, "N_1") - 98.0).abs() < 1e-6, "{s:#?}");
    assert!((approx(&s, "N_2") - 98.0 / (2.0 * 3f64.sqrt())).abs() < 1e-6);
}

#[test]
fn coulomb_pair_equilibrium() {
    // A third charge between two equal charges feels no net force.
    let scene = Scene {
        bodies: vec![
            Body { shape: Shape::Dot, charge: Field::new("2"), state: State::Rest, ..block("a", [0.0, 0.0], "1", None) },
            Body { shape: Shape::Dot, charge: Field::new("2"), state: State::Rest, ..block("b", [2.0, 0.0], "1", None) },
            Body { shape: Shape::Dot, charge: Field::new("1"), ..block("c", [1.0, 0.0], "1", None) },
        ],
        g: Field::new("0"),
        ke: Field::new("1"),
        ..Scene::default()
    };
    let s = solve(&scene);
    assert!(approx(&s, "a_xC").abs() < 1e-9, "{s:#?}");
}

#[test]
fn hand_drawn_diagram() {
    let scene = Scene {
        bodies: vec![block("b", [2.0, 1.4], "5", Some("r"))],
        surfaces: vec![ramp("r", "30", "", "")],
        forces: vec![
            Force { id: "1".into(), on: "b".into(), kind: ForceKind::Gravity, angle: Field::new("-90"), drawn: true, ..Force::default() },
            Force { id: "2".into(), on: "b".into(), kind: ForceKind::Friction, angle: Field::new("30"), drawn: true, ..Force::default() },
        ],
        drawn: true,
        ..Scene::default()
    };
    let f = check::check(&scene);
    assert!(f.iter().any(|x| x.verdict == check::Verdict::Right && x.kind == ForceKind::Gravity), "{f:#?}");
    assert!(f.iter().any(|x| x.verdict == check::Verdict::Missing && x.kind == ForceKind::Normal));
    assert!(f.iter().any(|x| x.verdict == check::Verdict::Extra && x.kind == ForceKind::Friction));
}

#[test]
fn zz_debug_table() {
    let scene = Scene {
        bodies: vec![
            Body { name: "A".into(), ..block("a", [0.0, 0.3], "4", Some("f")) },
            Body { name: "B".into(), ..block("b", [3.0, -2.0], "2", None) },
        ],
        surfaces: vec![Surface { mu_k: Field::new("0.2"), a: [-5.0, 0.0], b: [3.0, 0.0], ..floor("f") }],
        pulleys: vec![Pulley { id: "p".into(), at: [3.0, 0.3], r: 0.3 }],
        ropes: vec![Rope {
            id: "r".into(),
            name: String::new(),
            nodes: vec![Node::Body("a".into()), Node::Pulley("p".into()), Node::Body("b".into())],
            angles: Vec::new(),
        }],
        g: Field::new("10"),
        ..Scene::default()
    };
    let s = solve(&scene);
    for sec in &s.sections { println!("## {}", sec.title); for st in &sec.steps { println!("  {} | {}", st.note, st.latex); } }
    for a in &s.answers { println!("{} = {} ; {:?} ; {:?}", a.name, a.exact, a.value, a.approx); }
    println!("{:?} {:?}", s.error, s.notes);
}

#[test]
fn zz_present() {
    use crate::symbolic::sym::*;
    use crate::symbolic::latex::latex;
    let (g, ma, mb, mu) = (var("g"), var("m_A"), var("m_B"), var("mu_k"));
    let t = div(add(vec![neg(mul(vec![g.clone(), ma.clone(), mb.clone(), mu.clone()])), neg(mul(vec![g.clone(), ma.clone(), mb.clone()]))]), add(vec![neg(ma.clone()), neg(mb.clone())]));
    println!("t {}", latex(&t));
    let (nn, dd) = num_den(&together(&t));
    println!("num {} den {}", latex(&nn), latex(&dd));
    let cf = crate::symbolic::solve::common_factor(&expand(&neg(nn.clone())));
    println!("cf {}", latex(&cf));
    let p = mul(vec![cf.clone(), expand(&div(expand(&neg(nn.clone())), cf.clone()))]);
    println!("p {}", latex(&p));
    println!("pres {}", latex(&algebra::presentable(&t)));
    let a = add(vec![div(mul(vec![n(2), g.clone(), ma.clone()]), add(vec![ma.clone(), mb.clone()])), neg(g.clone())]);
    println!("a pres {}", latex(&algebra::presentable(&a)));
    let (nn, dd) = num_den(&together(&a));
    println!("a num {} den {}", latex(&nn), latex(&dd));
}
