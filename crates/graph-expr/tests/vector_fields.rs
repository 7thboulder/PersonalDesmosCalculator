//! Vector field rows: a point in x and y, or F(x, y) = (P, Q), draws
//! arrows and flow lines; div(F) and curl(F) give numbers over the plane
//! (heat maps), and in space a field (P, Q, R), its curl, and div on a
//! slice plane.

use graph_expr::{analyze, analyze_mode, Cache, Mode, Ode, RowAnalysis, RowInput};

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

fn rows(latex: &[&str]) -> Vec<RowAnalysis> {
    analyze(&inputs(latex))
}

fn rows3(latex: &[&str]) -> Vec<RowAnalysis> {
    analyze_mode(&inputs(latex), &mut Cache::default(), Mode::ThreeD)
}

fn field_at(row: &RowAnalysis, x: f64, y: f64) -> (f64, f64) {
    match &row.odes[0] {
        Ode::System { f, g } => (f.eval3(x, y, 0.0), g.eval3(x, y, 0.0)),
        other => panic!("not a field: {other:?}"),
    }
}

#[test]
fn a_point_in_x_and_y_is_a_field() {
    let r = &rows(&["\\left(y,-x\\right)"])[0];
    assert!(r.error.is_none(), "{:?}", r.error);
    assert!(r.vector_field);
    assert_eq!(field_at(r, 2.0, 3.0), (3.0, -2.0));
}

#[test]
fn a_named_field_and_its_div_and_curl() {
    let r = rows(&[
        "F\\left(x,y\\right)=\\left(x^2-y,\\ xy\\right)",
        "\\operatorname{div}\\left(F\\right)",
        "\\operatorname{curl}\\left(F\\right)",
    ]);
    assert!(r[0].vector_field, "{:?}", r[0].error);
    assert_eq!(field_at(&r[0], 2.0, 1.0), (3.0, 2.0));
    // div = 2x + x, curl = y + 1.
    let div = &r[1].heat[0];
    assert!(
        (div.eval2(2.0, 5.0) - 6.0).abs() < 1e-6,
        "{}",
        div.eval2(2.0, 5.0)
    );
    let curl = &r[2].heat[0];
    assert!(
        (curl.eval2(7.0, 2.0) - 3.0).abs() < 1e-6,
        "{}",
        curl.eval2(7.0, 2.0)
    );
}

#[test]
fn div_of_a_point_written_in_place() {
    let r = &rows(&["\\operatorname{div}\\left(\\left(xy,\\ y^2\\right)\\right)"])[0];
    assert!((r.heat[0].eval2(1.0, 2.0) - 6.0).abs() < 1e-6);
}

#[test]
fn a_parametric_point_stays_a_curve() {
    let r = &rows(&["\\left(\\cos t,\\sin t\\right)"])[0];
    assert!(!r.vector_field);
    assert!(!r.parametrics.is_empty());
}

#[test]
fn fields_in_space() {
    let r = rows3(&[
        "F\\left(x,y,z\\right)=\\left(-y,x,z^2\\right)",
        "\\operatorname{curl}\\left(F\\right)",
        "\\operatorname{div}\\left(F\\right)",
    ]);
    assert_eq!(r[0].fields3.len(), 1, "{:?}", r[0].error);
    let [p, q, s] = &r[0].fields3[0];
    assert_eq!(
        (
            p.eval3(1.0, 2.0, 3.0),
            q.eval3(1.0, 2.0, 3.0),
            s.eval3(1.0, 2.0, 3.0)
        ),
        (-2.0, 1.0, 9.0)
    );
    // curl (−y, x, z²) = (0, 0, 2).
    let [a, b, c] = &r[1].fields3[0];
    let at = |f: &graph_expr::Program| f.eval3(0.5, -1.0, 2.0);
    assert!(at(a).abs() < 1e-6 && at(b).abs() < 1e-6 && (at(c) - 2.0).abs() < 1e-6);
    // div = 2z, shown on a slice.
    assert!(
        (r[2].slices[0].eval3(0.0, 0.0, 1.5) - 3.0).abs() < 1e-6,
        "{:?}",
        r[2].error
    );
}
