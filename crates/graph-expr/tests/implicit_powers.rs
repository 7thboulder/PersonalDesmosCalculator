//! A power or factorial after a bracket binds to the bracket alone when the
//! letter before it isn't a function, as in Desmos: x(12-2x)^2 is
//! x·(12-2x)², not (x(12-2x))². Calls to real functions keep the power
//! outside: f(x)^2 is (f(x))².

use graph_expr::{analyze, RowInput, Value};

fn input(latex: &[&str]) -> Vec<RowInput> {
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

fn value(latex: &[&str]) -> f64 {
    let last = analyze(&input(latex)).pop().unwrap();
    match last.value {
        Some(Value::Number(v)) => v,
        _ => panic!("no value for {latex:?}: {last:?}"),
    }
}

fn check(latex: &[&str], want: f64) {
    let v = value(latex);
    assert!(
        (v - want).abs() <= 1e-9 * (1.0 + want.abs()),
        "{latex:?} = {v}, want {want}"
    );
}

const BOX: &str = "V\\left(x\\right)=x\\left(12-2x\\right)^2";

#[test]
fn box_volume() {
    check(&[BOX, "V\\left(2\\right)"], 128.0);
    check(&[BOX, "V\\left(3\\right)"], 108.0);
    check(
        &[
            "V\\left(x\\right)=x\\cdot\\left(12-2x\\right)^2",
            "V\\left(2\\right)",
        ],
        128.0,
    );
}

#[test]
fn variables_before_brackets() {
    check(&["a=3", "a\\left(2\\right)^2"], 12.0);
    check(&["a=3", "a\\left(2\\right)^{3}"], 24.0);
    check(&["a=3", "a\\left(1+1\\right)^2+1"], 13.0);
    check(&["a=3", "a\\left(3\\right)!"], 18.0);
    check(&["a=3", "a\\left(2\\right)^2!"], 72.0);
    check(&["a=3", "b=2", "a\\left(b\\right)^2"], 12.0);
    check(&["2\\left(3+1\\right)^2"], 32.0);
    // Inside a sum, the index is a variable too.
    check(&["\\sum_{n=1}^{3}n\\left(n\\right)^2"], 36.0);
}

#[test]
fn function_calls_keep_the_power_outside() {
    check(&["f\\left(x\\right)=x+1", "f\\left(2\\right)^2"], 9.0);
    check(&["f\\left(x\\right)=x+1", "f\\left(2\\right)!"], 6.0);
    check(&["\\sin\\left(2\\right)^2"], 2f64.sin().powi(2));
    check(&["\\Gamma\\left(4\\right)^2"], 36.0);
    check(&["\\ln\\left(3\\right)^2"], 3f64.ln().powi(2));
}

#[test]
fn graphs_the_right_curve() {
    // The curve's program must agree with the evaluated value.
    let rows = analyze(&input(&["y=x\\left(12-2x\\right)^2"]));
    let curve = rows[0].curves.first().expect("a curve");
    let v = curve.program.eval(2.0);
    assert!((v - 128.0).abs() < 1e-9, "y(2) = {v}");
}

fn solve(row: &str, others: &[&str]) -> String {
    let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
    let report = graph_expr::symbolic::run(row, &others, None);
    report
        .result
        .clone()
        .unwrap_or_else(|| panic!("no result for {row}: {report:?}"))
}

#[test]
fn solve_reads_it_the_same_way() {
    assert_eq!(solve("V\\left(2\\right)", &[BOX]), "128");
    assert_eq!(solve("a\\left(2\\right)^2", &[]), "4a");
    assert_eq!(
        solve("f\\left(2\\right)^2", &["f\\left(x\\right)=x+1"]),
        "9"
    );
}

#[test]
fn giac_gets_the_product() {
    let plan = graph_expr::cas::plan("x\\left(12-2x\\right)^2=0", &[], None).unwrap();
    // x times (12-2x)^2: the power wraps the bracket alone.
    assert!(
        plan.command.contains("(QQx*((12-(2*QQx))^2))"),
        "{}",
        plan.command
    );
}
