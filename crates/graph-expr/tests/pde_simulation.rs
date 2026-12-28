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
    v[s.u_slot(2, 0).unwrap()] = 3.0;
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
    v[s.u_slot(0, 0).unwrap()] = 2.0; // u
    v[s.u_slot(1, 0).unwrap()] = 3.0; // u_x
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
    v[s.u_slot(2, 0).unwrap()] = 1.0;
    v[s.u_slot(0, 2).unwrap()] = 2.0;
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

#[test]
fn radial_heat_on_a_disk() {
    let (s, out) = sim(&[
        "u_{t}=u_{rr}+\\frac{1}{r}u_{r}",
        "u\\left(r,0\\right)=1-r^{2}",
        "u\\left(1,t\\right)=0",
    ]);
    assert!(s.polar);
    assert_eq!((s.dims, s.order), (1, 1));
    assert_eq!(s.domain[0], [0.0, 1.0]);
    assert!(matches!(s.sides[0], Side::Center));
    assert!(matches!(s.sides[1], Side::Fixed(_)));
    assert!((s.start.eval(0.5) - 0.75).abs() < 1e-12);
    // u_t = u_rr + u_r/r at r = 2 with u_rr = 1, u_r = 4: 3.
    let mut v = PdeSim::values(0.0, 0.0);
    v[s.u_slot(2, 0).unwrap()] = 1.0;
    v[s.u_slot(1, 0).unwrap()] = 4.0;
    assert!((s.top(2.0, &mut v) - 3.0).abs() < 1e-12);
    assert!(out[2].error.as_deref().unwrap().contains("edge"));
}

#[test]
fn polar_laplacian_drum_in_r_and_theta() {
    let (s, _) = sim(&[
        "u_{tt}=\\nabla^{2}u",
        "u\\left(r,\\theta,0\\right)=\\left(1-r^{2}\\right)\\cos\\theta",
        "u\\left(1,\\theta,t\\right)=0",
    ]);
    assert!(s.polar);
    assert_eq!((s.dims, s.order), (2, 2));
    assert_eq!(s.domain[0], [0.0, 1.0]);
    assert!((s.domain[1][1] - std::f64::consts::TAU).abs() < 1e-12);
    assert!(matches!(s.sides[2], Side::Periodic));
    // ∇²u = u_rr + u_r/r + u_θθ/r² at r = 2: 1 + 4/2 + 8/4 = 5.
    let mut v = PdeSim::values(0.3, 0.0);
    v[s.u_slot(2, 0).unwrap()] = 1.0;
    v[s.u_slot(1, 0).unwrap()] = 4.0;
    v[s.u_slot(0, 2).unwrap()] = 8.0;
    assert!((s.top(2.0, &mut v) - 5.0).abs() < 1e-12);
    assert!((s.start.eval2(0.5, 0.0) - 0.75).abs() < 1e-12);
}

#[test]
fn leibniz_polar_and_theta_subscripts() {
    let (s, _) = sim(&[
        "\\frac{\\partial u}{\\partial t}=\\frac{\\partial^{2}u}{\\partial r^{2}}+\\frac{1}{r^{2}}u_{\\theta\\theta}",
        "u\\left(2,\\theta,t\\right)=0",
    ]);
    assert!(s.polar && s.dims == 2);
    assert_eq!(s.domain[0], [0.0, 2.0]);
    assert!(s.u_slot(2, 0).is_some() && s.u_slot(0, 2).is_some());
}

#[test]
fn polar_rotation_reads_x_and_y_as_r_cos_and_r_sin() {
    let (s, _) = sim(&["u_{t}+u_{\\theta}=0", "u\\left(r,\\theta,0\\right)=x+y"]);
    assert!(s.polar && s.dims == 2);
    // At r = 2, θ = π/2: x + y = 2.
    let at = s.start.eval2(2.0, std::f64::consts::FRAC_PI_2);
    assert!((at - 2.0).abs() < 1e-12, "{at}");
    assert_eq!(s.domain[0], [0.0, 10.0]);
}

#[test]
fn polar_ring_between_two_circles() {
    let (s, _) = sim(&[
        "u_{t}=\\nabla^{2}u",
        "u\\left(r,0\\right)=0",
        "u\\left(1,t\\right)=1",
        "u\\left(2,t\\right)=0",
    ]);
    assert!(s.polar, "{s:?}");
    assert_eq!(s.dims, 1);
    assert_eq!(s.domain[0], [1.0, 2.0]);
    assert!(matches!(s.sides[0], Side::Fixed(_)));
}

#[test]
fn polar_center_takes_no_condition() {
    let out = rows(&["u_{t}=u_{rr}", "u\\left(0,t\\right)=0"]);
    assert!(out[0].pde.is_none());
    assert!(out[0].error.as_deref().unwrap().contains("center"));
}

#[test]
fn mixed_space_derivatives_are_read() {
    let (s, _) = sim(&[
        "u_{t}=-u_{xxyy}+u_{xy}",
        "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
    ]);
    assert_eq!(s.dims, 2);
    assert!(!s.implicit());
    let mut v = PdeSim::values(0.0, 0.0);
    v[s.u_slot(2, 2).unwrap()] = 3.0;
    v[s.u_slot(1, 1).unwrap()] = 5.0;
    assert!((s.top(0.0, &mut v) - 2.0).abs() < 1e-12);
}

#[test]
fn time_mixed_derivatives_make_it_implicit() {
    // BBM: u_t + u_x + u u_x - u_{xxt} = 0.
    let (s, _) = sim(&[
        "u_{t}+u_{x}+uu_{x}-u_{xxt}=0",
        "u\\left(x,0\\right)=e^{-x^{2}}",
    ]);
    assert!(s.implicit());
    let tops = s.top_slots();
    assert_eq!(tops.len(), 2);
    let mut v = PdeSim::values(0.0, 0.0);
    v[s.u_slot(0, 0).unwrap()] = 2.0;
    v[s.u_slot(1, 0).unwrap()] = 1.0;
    let ks: Vec<usize> = tops.iter().map(|t| t.0).collect();
    let mut c = [0.0; 2];
    let c0 = s.affine(0.0, &mut v, &ks, &mut c);
    // c0 = u_x + u u_x = 3; u_t's coefficient 1, u_xxt's -1.
    assert!((c0 - 3.0).abs() < 1e-12);
    assert!(
        (c[0] - 1.0).abs() < 1e-12 && (c[1] + 1.0).abs() < 1e-12,
        "{c:?}"
    );
}

#[test]
fn mixed_time_and_space_in_a_wave_equation() {
    // Kelvin–Voigt damping u_{xxt} beside u_tt, and u_{xyt} in the plane.
    let (s, _) = sim(&[
        "u_{tt}=u_{xx}+0.1u_{xxt}+u_{xyt}",
        "u\\left(x,y,0\\right)=e^{-x^{2}-y^{2}}",
    ]);
    assert_eq!((s.dims, s.order), (2, 2));
    assert!(!s.implicit());
    use graph_expr::pdesim::{Deriv, Field};
    let ut = |x, y| {
        s.slot(Deriv {
            field: Field::Ut,
            x,
            y,
        })
    };
    assert!(ut(2, 0).is_some() && ut(1, 1).is_some());
}

#[test]
fn polar_mixed_derivative_is_read() {
    let (s, _) = sim(&["u_{t}=u_{rr}+u_{r\\theta}", "u\\left(1,\\theta,t\\right)=0"]);
    assert!(s.polar && s.dims == 2);
    assert!(s.u_slot(1, 1).is_some());
}

#[test]
fn too_many_space_derivatives_say_so() {
    let out = rows(&["u_{t}=u_{xxxyy}", "u\\left(x,y,0\\right)=0"]);
    assert!(
        out[0].error.as_deref().unwrap().contains("4 times"),
        "{:?}",
        out[0].error
    );
}
