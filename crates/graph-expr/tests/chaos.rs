//! The chaos tools: systems in x, y and z, Poincaré sections, Lyapunov
//! exponents and orbits of maps.

use graph_expr::{
    analyze, analyze_mode, Cache, Mode, Ode, RowAnalysis, RowInput, RowKind, SectionInput, Value,
};

fn inputs(latex: &[&str]) -> Vec<RowInput> {
    latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.to_string(),
            ..Default::default()
        })
        .collect()
}

fn last(latex: &[&str]) -> RowAnalysis {
    analyze(&inputs(latex)).pop().unwrap()
}

fn with_section(latex: &[&str], seeds: &str, every: bool, cut: &str) -> RowAnalysis {
    let mut input = inputs(latex);
    let row = input.last_mut().unwrap();
    row.seeds = Some(seeds.into());
    row.section = Some(SectionInput {
        every,
        latex: cut.into(),
        points: "300".into(),
    });
    analyze(&input).pop().unwrap()
}

const LORENZ: &str = "x'=10\\left(y-x\\right),y'=x\\left(28-z\\right)-y,z'=xy-\\frac{8}{3}z";

#[test]
fn systems_in_three_unknowns() {
    for latex in [
        LORENZ,
        "z'=xy-\\frac{8}{3}z,x'=10\\left(y-x\\right),y'=x\\left(28-z\\right)-y",
        "\\left(x',y',z'\\right)=\\left(10\\left(y-x\\right),x\\left(28-z\\right)-y,xy-\\frac{8}{3}z\\right)",
        "\\frac{dx}{dt}=10\\left(y-x\\right),\\frac{dy}{dt}=x\\left(28-z\\right)-y,\\frac{dz}{dt}=xy-\\frac{8}{3}z",
    ] {
        let r = last(&[latex]);
        assert_eq!(r.error, None, "{latex}");
        assert_eq!(r.ode, Some(1));
        assert_eq!(r.ode_names, ["t", "x", "y", "z"]);
        assert_eq!(r.ode_axes, [1, 2]);
        assert!(r.ode_autonomous);
        let Ode::System3 { f } = &r.odes[0] else {
            panic!("{latex}: {:?}", r.odes)
        };
        // At (1, 2, 3): 10, 23, 2 - 8.
        let at = |p: &graph_expr::Program| p.eval_n(1.0, &[2.0, 3.0, 0.0]);
        assert!((at(&f[0]) - 10.0).abs() < 1e-12);
        assert!((at(&f[1]) - 23.0).abs() < 1e-12);
        assert!((at(&f[2]) + 6.0).abs() < 1e-12);
    }
    // Forced: reads t.
    let r = last(&["x'=y,y'=-x,z'=\\cos t"]);
    assert!(!r.ode_autonomous);
    // Mistakes.
    assert!(last(&["x'=y,y'=-x,y'=1"]).error.is_some());
    assert!(last(&["y'=z'"]).error.is_some());
    // The z of a start that the axes leave off comes from its box.
    let mut input = inputs(&[LORENZ]);
    input[0].seeds = Some("\\left(1,2\\right)".into());
    input[0].derivs = vec!["".into(), "5".into()];
    let r = analyze(&input).pop().unwrap();
    assert_eq!(r.seeds[0].state, [0.0, 1.0, 2.0, 5.0]);
}

#[test]
fn systems_in_space_draw_their_paths() {
    let mut input = inputs(&[LORENZ]);
    input[0].seeds = Some("\\left(1,1,1\\right)".into());
    let r = analyze_mode(&input, &mut Cache::default(), Mode::ThreeD)
        .pop()
        .unwrap();
    assert_eq!(r.error, None);
    assert_eq!(r.seeds[0].state, [0.0, 1.0, 1.0, 1.0]);
    assert_eq!(r.points3, [[1.0, 1.0, 1.0]]);
    assert_eq!(r.parameter.as_ref().unwrap().domain, (0.0, 50.0));
    assert_eq!(r.paths3.len(), 1);
    let path = &r.paths3[0];
    assert!(path.len() > 2000, "{}", path.len());
    assert!(path
        .iter()
        .all(|p| p[0].abs() < 30.0 && p[1].abs() < 35.0 && p[2] > -1.0 && p[2] < 60.0));
    // A start must be a point in space.
    input[0].seeds = Some("\\left(1,1\\right)".into());
    let r = analyze_mode(&input, &mut Cache::default(), Mode::ThreeD)
        .pop()
        .unwrap();
    assert!(r.seeds_error.is_some());
    // Other differential equations stay in 2D graphs.
    let r = analyze_mode(&inputs(&["y'=y"]), &mut Cache::default(), Mode::ThreeD)
        .pop()
        .unwrap();
    assert!(r.error.is_some());
}

#[test]
fn poincare_sections() {
    // Lorenz, crossing z = 27 upward.
    let r = with_section(&[LORENZ], "\\left(1,1\\right)", false, "z=27");
    let s = r.section.as_ref().unwrap();
    assert_eq!(s.error, None);
    assert_eq!(s.points.len(), 300);
    assert!(s.points.iter().all(|q| (q[3] - 27.0).abs() < 1e-7));
    // A forced Duffing oscillator every period of its forcing, in x.
    let r = with_section(
        &["y''=-0.3y'+y-y^3+0.5\\cos\\left(1.2x\\right)"],
        "\\left(0,1\\right)",
        true,
        "\\frac{2\\pi}{1.2}",
    );
    let s = r.section.as_ref().unwrap();
    assert_eq!(s.error, None);
    assert_eq!(s.points.len(), 300);
    let period = std::f64::consts::TAU / 1.2;
    assert!((s.points[9][0] - 10.0 * period).abs() < 1e-9);
    assert!(s
        .points
        .iter()
        .all(|q| q[1].abs() < 3.0 && q[2].abs() < 3.0));
    // A pendulum's θ' = 0 crossings, named as typed.
    let r = with_section(
        &["\\theta''=-\\sin\\theta"],
        "\\left(0,1\\right)",
        false,
        "\\theta'=0",
    );
    let s = r.section.as_ref().unwrap();
    assert_eq!(s.error, None, "{:?}", r.ode_names);
    assert!(!s.points.is_empty());
    // Mistakes are the section's own, and the row still draws.
    let r = with_section(&[LORENZ], "\\left(1,1\\right)", false, "w=1");
    assert!(r.section.as_ref().unwrap().error.is_some());
    assert_eq!(r.error, None);
    let r = with_section(&[LORENZ], "\\left(1,1\\right)", true, "-1");
    assert!(r.section.as_ref().unwrap().error.is_some());
    let r = with_section(&[LORENZ], "\\left(1,1\\right)", true, "");
    assert!(r.section.as_ref().unwrap().error.is_some());
    // A slider in the period is fine once it is defined.
    let r = with_section(&["T=6", "y''=-y"], "\\left(0,1\\right)", true, "T");
    assert_eq!(r.section.as_ref().unwrap().points.len(), 300);
}

#[test]
fn lyapunov_rows() {
    let r = last(&[
        "f\\left(r,x\\right)=rx\\left(1-x\\right)",
        "\\operatorname{lyapunov}\\left(f\\right)",
    ]);
    assert_eq!(r.error, None);
    let l = r.lyapunov.as_ref().unwrap();
    assert!((l.start - 0.314159).abs() < 1e-5);
    assert!((l.program.eval2(4.0, 0.3) - 0.84).abs() < 1e-12);
    // One number for a map without a parameter.
    let r = last(&[
        "g\\left(x\\right)=4x\\left(1-x\\right)",
        "\\operatorname{lyapunov}\\left(g,0.3\\right)",
    ]);
    assert_eq!(r.kind, RowKind::Value);
    let Some(Value::Number(v)) = r.value else {
        panic!("{:?}", r.value)
    };
    assert!((v - 2f64.ln()).abs() < 0.01, "{v}");
    assert!(last(&["\\operatorname{lyapunov}\\left(h\\right)"])
        .error
        .is_some());
    assert!(last(&["\\operatorname{lyapunov}\\left(1\\right)+1"])
        .error
        .is_some());
}

#[test]
fn orbit_rows() {
    let r = last(&[
        "F\\left(x,y\\right)=\\left(1-1.4x^{2}+y,0.3x\\right)",
        "\\operatorname{orbit}\\left(F,\\left(0,0\\right),5000\\right)",
    ]);
    assert_eq!(r.error, None);
    assert_eq!(r.cloud.len(), 5001);
    assert!(r.cloud.iter().all(|p| p[0].abs() < 1.5 && p[1].abs() < 0.5));
    // Several starts.
    let r = last(&[
        "F\\left(x,y\\right)=\\left(1-1.4x^{2}+y,0.3x\\right)",
        "\\operatorname{orbit}\\left(F,\\left[\\left(0,0\\right),\\left(0.1,0\\right)\\right],10\\right)",
    ]);
    assert_eq!(r.cloud.len(), 22);
    // A map of the line gives its values in turn.
    let r = last(&[
        "g\\left(x\\right)=0.5x",
        "\\operatorname{orbit}\\left(g,8,3\\right)",
    ]);
    assert_eq!(r.points, [[0.0, 8.0], [1.0, 4.0], [2.0, 2.0], [3.0, 1.0]]);
    assert_eq!(r.paths.len(), 1);
    // A map that gives a number, not a point.
    let r = last(&[
        "F\\left(x,y\\right)=x+y",
        "\\operatorname{orbit}\\left(F,\\left(0,0\\right)\\right)",
    ]);
    assert!(r.error.is_some());
    // A slider for the start.
    let r = last(&[
        "g\\left(x\\right)=0.5x",
        "\\operatorname{orbit}\\left(g,a\\right)",
    ]);
    assert_eq!(r.missing, ["a"]);
}
