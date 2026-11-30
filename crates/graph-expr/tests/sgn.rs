//! sgn(x), typed as MathQuill writes it: −1 left of 0, 0 at 0, 1 right of it.

use graph_expr::{analyze, RowInput, Value};

fn value(latex: &[&str]) -> f64 {
    let rows: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.to_string(),
            ..Default::default()
        })
        .collect();
    let last = analyze(&rows).pop().unwrap();
    match last.value {
        Some(Value::Number(v)) => v,
        _ => panic!("no value for {latex:?}: {last:?}"),
    }
}

fn solve(row: &str) -> String {
    let report = graph_expr::symbolic::run(row, &[], None);
    report
        .result
        .clone()
        .unwrap_or_else(|| panic!("no result for {row}: {report:?}"))
}

#[test]
fn calculator_values() {
    assert_eq!(value(&["\\operatorname{sgn}\\left(-3\\right)"]), -1.0);
    assert_eq!(value(&["\\operatorname{sgn}\\left(0\\right)"]), 0.0);
    assert_eq!(value(&["\\operatorname{sgn}\\left(2.5\\right)"]), 1.0);
    assert_eq!(value(&["\\operatorname{sign}\\left(-0.1\\right)"]), -1.0);
    assert_eq!(
        value(&[
            "f\\left(x\\right)=x\\operatorname{sgn}\\left(x\\right)",
            "f\\left(-4\\right)"
        ]),
        4.0
    );
}

#[test]
fn graphs() {
    let rows = analyze(&[RowInput {
        id: 0,
        latex: "y=\\operatorname{sgn}\\left(x-1\\right)".into(),
        ..Default::default()
    }]);
    let p = &rows[0].curves.first().expect("a curve").program;
    assert_eq!(p.eval(0.0), -1.0);
    assert_eq!(p.eval(1.0), 0.0);
    assert_eq!(p.eval(3.0), 1.0);
}

#[test]
fn solve_works_with_it() {
    assert_eq!(solve("\\operatorname{sgn}\\left(-3\\right)"), "-1");
    assert_eq!(solve("\\operatorname{sgn}\\left(\\pi-3\\right)"), "1");
    assert_eq!(
        solve("\\operatorname{sgn}\\left(2x\\right)"),
        "\\operatorname{sgn}\\left(x\\right)"
    );
    assert_eq!(
        solve("\\frac{d}{dx}\\operatorname{sgn}\\left(x\\right)"),
        "0"
    );
    let anti = solve("\\int_{ }^{ }\\operatorname{sgn}\\left(x\\right)dx");
    assert!(anti.contains("\\left|x\\right|"), "{anti}");
    assert_eq!(
        solve("\\int_{-1}^{2}\\operatorname{sgn}\\left(x\\right)dx"),
        "1"
    );
    let roots = solve("\\operatorname{sgn}\\left(x-2\\right)=0");
    assert!(roots.contains("x=2"), "{roots}");
    let above = solve("\\operatorname{sgn}\\left(x-2\\right)=1");
    assert!(above.contains("x>2"), "{above}");
    let below = solve("\\operatorname{sgn}\\left(x\\right)=-1");
    assert!(below.contains("x<0"), "{below}");
    let report = graph_expr::symbolic::run("\\operatorname{sgn}\\left(x\\right)=5", &[], None);
    assert!(
        !report.result.clone().unwrap_or_default().contains("approx"),
        "{report:?}"
    );
}
