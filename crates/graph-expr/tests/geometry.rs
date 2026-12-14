//! Geometry functions, as in desmos.com/geometry: objects built from
//! points are drawn, and what they measure is shown under the row.

use graph_expr::geometry::Geo;
use graph_expr::{analyze, RowAnalysis, RowInput, Value};

fn rows(latex: &[&str]) -> Vec<RowAnalysis> {
    let input: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.to_string(),
            ..Default::default()
        })
        .collect();
    analyze(&input)
}

fn last(latex: &[&str]) -> RowAnalysis {
    let r = rows(latex).pop().unwrap();
    assert!(r.error.is_none(), "{latex:?}: {:?}", r.error);
    r
}

fn number(latex: &[&str]) -> f64 {
    match last(latex).value {
        Some(Value::Number(v)) => v,
        other => panic!("no number for {latex:?}: {other:?}"),
    }
}

const ABC: [&str; 3] = ["A=(0,0)", "B=(4,0)", "C=(0,3)"];

fn with(extra: &[&'static str]) -> Vec<&'static str> {
    ABC.iter().copied().chain(extra.iter().copied()).collect()
}

#[test]
fn objects_are_drawn_and_measured() {
    let r = last(&with(&["s=\\operatorname{segment}\\left(B,C\\right)"]));
    assert_eq!(r.geo, vec![Geo::Segment([4.0, 0.0], [0.0, 3.0])]);
    assert_eq!(r.value, Some(Value::Number(5.0)));
    let r = last(&with(&["\\operatorname{circle}\\left(A,B\\right)"]));
    assert_eq!(r.geo, vec![Geo::Circle([0.0, 0.0], 4.0)]);
    let a = number(&with(&["\\operatorname{angle}\\left(B,A,C\\right)"]));
    assert!((a - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    // Angles are numbers in arithmetic.
    let a = number(&with(&[
        "t=\\operatorname{angle}\\left(B,A,C\\right)",
        "2t",
    ]));
    assert!((a - std::f64::consts::PI).abs() < 1e-12);
    let l = number(&with(&[
        "s=\\operatorname{segment}\\left(B,C\\right)",
        "\\operatorname{length}\\left(s\\right)",
    ]));
    assert_eq!(l, 5.0);
}

#[test]
fn constructions() {
    // The perpendicular from C to AB meets it at A.
    let r = last(&with(&[
        "p=\\operatorname{perpendicular}\\left(\\operatorname{line}\\left(A,B\\right),C\\right)",
        "\\operatorname{intersection}\\left(p,\\operatorname{line}\\left(A,B\\right)\\right)",
    ]));
    assert_eq!(r.points.len(), 1);
    assert!(r.points[0][0].abs() < 1e-12 && r.points[0][1].abs() < 1e-12);
    // A line through a circle's centre meets it twice.
    let r = last(&with(&[
        "\\operatorname{intersection}\\left(\\operatorname{line}\\left(A,B\\right),\\operatorname{circle}\\left(A,2\\right)\\right)",
    ]));
    assert_eq!(r.points.len(), 2);
    let area = number(&with(&[
        "\\operatorname{area}\\left(\\operatorname{polygon}\\left(A,B,C\\right)\\right)",
    ]));
    assert_eq!(area, 6.0);
    let r = last(&with(&[
        "\\operatorname{rotate}\\left(B,A,\\frac{\\pi}{2}\\right)",
    ]));
    assert!((r.points[0][0]).abs() < 1e-12 && (r.points[0][1] - 4.0).abs() < 1e-12);
    let r = last(&with(&[
        "\\operatorname{reflect}\\left(\\operatorname{polygon}\\left(A,B,C\\right),\\operatorname{line}\\left(A,B\\right)\\right)",
    ]));
    assert_eq!(r.polygons[0][2], [0.0, -3.0]);
    let r = last(&with(&[
        "\\operatorname{anglebisector}\\left(\\operatorname{angle}\\left(B,A,C\\right)\\right)",
    ]));
    match &r.geo[0] {
        Geo::Ray(a, b) => assert!((b[0] - b[1]).abs() < 1e-12 && a == &[0.0, 0.0]),
        g => panic!("{g:?}"),
    }
    let r = last(&with(&[
        "\\operatorname{glider}\\left(\\operatorname{segment}\\left(A,B\\right),0.25\\right)",
    ]));
    assert_eq!(r.points, vec![[1.0, 0.0]]);
    // Polygon parts.
    let r = last(&with(&[
        "\\operatorname{segments}\\left(\\operatorname{polygon}\\left(A,B,C\\right)\\right)",
    ]));
    assert_eq!(r.geo.len(), 3);
    assert_eq!(r.value, Some(Value::Numbers(vec![4.0, 5.0, 3.0])));
}

#[test]
fn lists_and_errors() {
    let r = last(&["\\operatorname{segment}\\left((0,0),[(1,0),(0,1),(1,1)]\\right)"]);
    assert_eq!(r.geo.len(), 3);
    let r = rows(&["\\operatorname{segment}\\left((0,0),3\\right)"])
        .pop()
        .unwrap();
    assert!(r.error.unwrap().contains("two points"));
    let r = rows(&["\\operatorname{segment}\\left((0,0),(1,1)\\right)+1"])
        .pop()
        .unwrap();
    assert!(r.error.is_some());
}

#[test]
fn midpoint_of_a_segment() {
    let r = last(&with(&[
        "\\operatorname{midpoint}\\left(\\operatorname{segment}\\left(B,C\\right)\\right)",
    ]));
    assert_eq!(r.points, vec![[2.0, 1.5]]);
}

/// Rows that only draw segments, circles, lines… are graphed, so they get
/// the color circle (and its style menu) like any other curve.
#[test]
fn objects_are_graphed_for_the_color_circle() {
    for obj in [
        "\\operatorname{segment}(A,B)",
        "\\operatorname{segment}((0,0),A)",
        "\\operatorname{circle}(A,2)",
        "\\operatorname{line}(A,B)",
        "\\operatorname{ray}(A,B)",
        "\\operatorname{polygon}(A,B,C)",
        "\\operatorname{angle}(B,A,C)",
        "\\operatorname{arc}(A,B,C)",
        "\\operatorname{perpendicular}(\\operatorname{line}(A,B),C)",
        "\\operatorname{parallel}(\\operatorname{line}(A,B),C)",
    ] {
        let r = rows(&with(&[obj])).pop().unwrap();
        assert!(r.error.is_none(), "{obj}: {:?}", r.error);
        assert!(r.graphed(), "{obj} should be graphed");
    }
}
