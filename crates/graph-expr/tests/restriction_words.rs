//! Restrictions joined by the words and / or, as in Desmos. A comma in one
//! set of braces is a piecewise fall-through (either condition, like or);
//! separate braces or `and` need every condition.

use graph_expr::{analyze, RowInput, Value};

fn value(latex: &[&str]) -> Option<f64> {
    let rows: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.to_string(),
            ..Default::default()
        })
        .collect();
    match analyze(&rows).pop().unwrap().value {
        Some(Value::Number(v)) if v.is_finite() => Some(v),
        _ => None,
    }
}

const R: &str = "\\left(x,y\\right)=\\left\\{";

fn holds(cond: &str, x: f64, y: f64) -> bool {
    let f = format!("f{R}{cond}\\right\\}}");
    value(&[&f, &format!("f\\left({x},{y}\\right)")]).is_some()
}

#[test]
fn and_needs_both() {
    let c = "0\\le x\\le 2\\pi\\ \\operatorname{and}\\ y\\ge 0";
    assert!(holds(c, 1.0, 1.0));
    assert!(!holds(c, -1.0, 1.0));
    assert!(!holds(c, 1.0, -1.0));
    assert!(!holds(c, 7.0, 1.0));
}

#[test]
fn or_needs_either() {
    let c = "x<0\\ \\operatorname{or}\\ y\\ge 0";
    assert!(holds(c, -1.0, -1.0));
    assert!(holds(c, 1.0, 1.0));
    assert!(!holds(c, 1.0, -1.0));
}

#[test]
fn comma_falls_through_like_desmos() {
    let c = "0\\le x\\le 2\\pi ,\\ y\\ge 0";
    assert!(holds(c, -1.0, 1.0));
    assert!(holds(c, 1.0, -1.0));
    assert!(!holds(c, -1.0, -1.0));
}
