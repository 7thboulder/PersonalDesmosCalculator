//! PDE rows read for live simulation: the equation, its start and edges.

use graph_expr::pdesim::{Side, VALUES};
use graph_expr::{analyze, PdeSim, RowAnalysis, RowInput, RowKind};

fn rows(latex: &[&str]) -> Vec<RowAnalysis> {
    let inputs: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64 + 1,
            latex: (*l).to_owned(),
            ..Default::default()
        })
        .collect();
    analyze(&inputs)
}

fn sim(latex: &[&str]) -> (PdeSim, Vec<RowAnalysis>) {
    let out = rows(latex);
    let sim = out[0]
        .pde
        .clone()
        .unwrap_or_else(|| panic!("not a simulation: {:?}", out[0].error));
    (sim, out)
}

#[test]
fn heat_equation_with_ends_and_start() {
    let (s, out) = sim(&[
        "u_{t}=k u_{xx}",
        "u\\left(x,0\\right)=\\sin\\left(x\\right)",
        "u\\left(0,t\\right)=0",
        "u\\left(\\pi,t\\right)=0",
        "k=2",
    ]);
    assert_eq!((s.dims, s.order), (1, 1));
    assert!((s.domain[0][1] - std::f64::consts::PI).abs() < 1e-12);
    assert!(matches!(s.sides[0], Side::Fixed(_)));
    assert!(matches!(s.sides[1], Side::Fixed(_)));
    assert!(!s.no_start);
    assert!((s.start.eval(1.0) - 1f64.sin()).abs() < 1e-12);
    // u_t = 2 u_xx: with u_xx = 3, u_t = 6.
    let mut v = PdeSim::values(0.0, 0.0);
    v[2 + 3] = 3.0;
    assert!((s.top(0.5, &mut v) - 6.0).abs() < 1e-12);
    assert!(out[1].kind == RowKind::NotYet && out[1].error.is_some());
    assert!(out[2].error.as_deref().unwrap().contains("edge"));
}

#[test]
fn leibniz_wave_equation_with_velocity() {
    let (s, _) = sim(&[
        "\\frac{\\partial^{2}u}{\\partial t^{2}}=4\\frac{\\partial^{2}u}{\\partial x^{2}}",
        "u\\left(x,0\\right)=e^{-x^{2}}",
        "u_{t}\\left(x,0\\right)=0",
    ]);
    assert_eq!((s.dims, s.order), (1, 2));
    assert!(s.velocity.is_some());
    assert_eq!(s.domain[0], [-10.0, 10.0]);
    assert!(matches!(s.sides[0], Side::Free));
}

#[test]
fn burgers_is_nonlinear_but_simulated() {
    let (s, _) = sim(&[
        "u_{t}+uu_{x}=0.1u_{xx}",
        "u\\left(x,0\\right)=\\sin\\left(x\\right)",
    ]);
    let mut v = PdeSim::values(0.0, 0.0);
    v[2] = 2.0; // u
    v[2 + 2] = 3.0; // u_x
    assert!((s.top(0.0, &mut v) + 6.0).abs() < 1e-12);
}

#[test]
fn plane_heat_with_laplacian_and_periodic_ends() {
    let (s, _) = sim(&[
        "u_{t}=\\nabla^{2}u",
        "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
        "u\\left(-5,y,t\\right)=u\\left(5,y,t\\right)",
    ]);
    assert_eq!(s.dims, 2);
    assert_eq!(s.domain[0], [-5.0, 5.0]);
    assert!(matches!(s.sides[0], Side::Periodic));
    let mut v = PdeSim::values(0.0, 0.0);
    v[2 + 3] = 1.0;
    v[2 + 5] = 2.0;
    assert!((s.top(0.0, &mut v) - 3.0).abs() < 1e-12);
    assert_eq!(VALUES, 14);
}

#[test]
fn undefined_constant_offers_a_slider() {
    let out = rows(&["u_{t}=au_{xx}", "u\\left(x,0\\right)=x"]);
    assert!(out[0].missing.contains(&"a".to_owned()), "{:?}", out[0]);
}

#[test]
fn squared_time_derivative_is_refused() {
    let out = rows(&["u_{t}^{2}=u_{xx}"]);
    assert!(out[0].pde.is_none());
    assert!(
        out[0].error.as_deref().unwrap_or("").contains("on its own"),
        "{:?}",
        out[0].error
    );
}

#[test]
fn a_plain_subscripted_variable_is_not_a_pde() {
    let out = rows(&["a_{t}=3", "a_{t}+1"]);
    assert!(out[0].pde.is_none());
}

#[test]
fn a_second_row_for_the_same_thing_says_it_is_not_used() {
    let out = rows(&[
        "u_{t}=u_{xx}",
        "u\\left(0,t\\right)=0",
        "u\\left(0,t\\right)=1",
        "u\\left(x,0\\right)=1",
        "u\\left(x,0\\right)=2",
    ]);
    let s = out[0].pde.as_ref().expect("simulated");
    assert!((s.start.eval(0.3) - 1.0).abs() < 1e-12);
    assert!(out[2]
        .error
        .as_deref()
        .unwrap()
        .contains("already sets this end"));
    assert!(out[4]
        .error
        .as_deref()
        .unwrap()
        .contains("already gives the starting shape"));
}

#[test]
fn degree_mode_and_special_functions_reach_the_simulation() {
    let inputs: Vec<RowInput> = ["u_{t}=u_{xx}", "u\\left(x,0\\right)=\\sin\\left(x\\right)"]
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64 + 1,
            latex: (*l).to_owned(),
            ..Default::default()
        })
        .collect();
    let out = graph_expr::analyze_angles(
        &inputs,
        &mut graph_expr::Cache::default(),
        graph_expr::Mode::Flat,
        true,
    );
    let s = out[0].pde.clone().expect("a simulation");
    // sin 90° = 1, as every other row reads it in degree mode.
    assert!(
        (s.start.eval(90.0) - 1.0).abs() < 1e-12,
        "{}",
        s.start.eval(90.0)
    );
    // Γ written as a letter is the gamma function here too.
    let (s, _) = sim(&[
        "u_{t}=u_{xx}",
        "u\\left(x,0\\right)=\\Gamma\\left(x\\right)",
    ]);
    assert!(
        (s.start.eval(5.0) - 24.0).abs() < 1e-9,
        "{}",
        s.start.eval(5.0)
    );
}
