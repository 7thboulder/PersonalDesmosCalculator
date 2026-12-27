//! The Dirac delta, Heaviside step and the other special functions added
//! with them: their values, integrals and graphs in the calculator, and
//! what Solve makes of them.

use graph_expr::{analyze, RowInput, Value};

fn rows(latex: &[&str]) -> Vec<RowInput> {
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
    let last = analyze(&rows(latex)).pop().unwrap();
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

fn solve(row: &str) -> String {
    let report = graph_expr::symbolic::run(row, &[], None);
    report
        .result
        .clone()
        .unwrap_or_else(|| panic!("no result for {row}: {report:?}"))
}

#[test]
fn delta_integrals_sift() {
    check(&["\\int_{-1}^{1}\\delta\\left(x\\right)dx"], 1.0);
    check(
        &["\\int_{-\\infty}^{\\infty}\\delta\\left(x-2\\right)x^{2}dx"],
        4.0,
    );
    check(
        &["\\int_{0}^{\\infty}e^{-3t}\\delta\\left(t-1\\right)dt"],
        (-3.0f64).exp(),
    );
    // δ(2x) = δ(x)/2, and an impulse at a bound counts half.
    check(&["\\int_{-1}^{1}\\delta\\left(2x\\right)dx"], 0.5);
    check(&["\\int_{0}^{1}\\delta\\left(x\\right)dx"], 0.5);
    // Zeros at 0, π and 2π, the ends counting half.
    check(&["\\int_{0}^{2\\pi}\\delta\\left(\\sin x\\right)dx"], 2.0);
    // δ(x² − 1) has impulses of weight ½ at ±1.
    check(&["\\int_{-3}^{3}\\delta\\left(x^{2}-1\\right)dx"], 1.0);
    // ∫ δ'(x) f(x) dx = −f'(0).
    check(
        &["\\int_{-2}^{2}\\delta '\\left(x\\right)\\left(x^{3}+x\\right)dx"],
        -1.0,
    );
    // Backwards bounds change the sign; a function holding δ inlines.
    check(&["\\int_{1}^{-1}\\delta\\left(x\\right)dx"], -1.0);
    check(
        &[
            "f\\left(x\\right)=\\cos\\left(x\\right)\\delta\\left(x-\\pi\\right)",
            "\\int_{0}^{4}f\\left(x\\right)dx",
        ],
        -1.0,
    );
}

#[test]
fn steps_boxes_and_values() {
    check(&["H\\left(2\\right)"], 1.0);
    check(&["H\\left(0\\right)"], 0.5);
    check(&["H\\left(-1\\right)"], 0.0);
    check(&["u\\left(3-5\\right)"], 0.0);
    check(&["\\int_{0}^{5}H\\left(x-2\\right)xdx"], 10.5);
    check(&["\\operatorname{rect}\\left(0.2\\right)"], 1.0);
    check(&["\\operatorname{tri}\\left(0.25\\right)"], 0.75);
    check(&["\\operatorname{sinc}\\left(0\\right)"], 1.0);
    check(&["\\delta_{12}"], 0.0);
    check(&["\\delta_{33}"], 1.0);
    check(&["\\delta\\left(2,2\\right)"], 1.0);
    check(&["S\\left(1\\right)"], 0.438_259_147_390_354_8);
    check(&["C\\left(1\\right)"], 0.779_893_400_376_822_8);
    check(&["\\Gamma\\left(1,2\\right)"], (-2.0f64).exp());
    check(&["\\gamma\\left(1,2\\right)"], 1.0 - (-2.0f64).exp());
    check(&["P_{3}\\left(0.5\\right)"], -0.4375);
    check(&["T_{4}\\left(0.3\\right)"], 0.3448);
    check(&["U_{2}\\left(0.5\\right)"], 0.0);
    check(&["\\operatorname{hermite}\\left(3,1\\right)"], -4.0);
    check(&["\\operatorname{laguerre}\\left(2,1\\right)"], -0.5);
    check(&["n=2", "T_{n+1}\\left(0.5\\right)"], -1.0);
}

#[test]
fn delta_as_a_variable_still_works() {
    // A row setting δ keeps it a number, as before.
    check(&["\\delta=0.5", "\\delta\\left(4\\right)"], 2.0);
    check(&["\\delta=3", "\\delta+1"], 4.0);
    check(
        &["f\\left(\\delta\\right)=\\delta^{2}", "f\\left(3\\right)"],
        9.0,
    );
    // So do H, S and C when rows define them.
    check(&["H=2", "H\\left(3\\right)"], 6.0);
    check(&["C\\left(x\\right)=5x+100", "C\\left(2\\right)"], 110.0);
    // u is the step only while nothing uses u otherwise.
    check(&["u=4", "u\\left(2\\right)"], 8.0);
}

#[test]
fn deltas_draw_as_spikes() {
    let out = analyze(&rows(&[
        "y=\\sin x+2\\delta\\left(x-2\\right)",
        "y=\\frac{d}{dx}H\\left(x\\right)",
    ]));
    for row in &out {
        assert!(row.error.is_none(), "{row:?}");
        assert_eq!(row.curves.len(), 1);
        assert_eq!(row.curves[0].spikes.len(), 1, "{row:?}");
    }
    let c = &out[0].curves[0];
    // The curve itself has the delta set to 0.
    assert!((c.program.eval(2.0) - 2f64.sin()).abs() < 1e-12);
    let spike = &c.spikes[0];
    let found = graph_expr::compile::impulses(
        &mut |w, t| {
            if w == 0 {
                spike.at.eval(t)
            } else {
                spike.weight.eval(t)
            }
        },
        -10.0,
        10.0,
        0,
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    assert!((found[0].0 - 2.0).abs() < 1e-9 && (found[0].1 - 2.0).abs() < 1e-9);
}

#[test]
fn solve_sifts_and_cuts() {
    assert_eq!(
        solve("\\int_{-\\infty}^{\\infty}\\delta\\left(x-2\\right)x^{2}dx"),
        "4"
    );
    assert_eq!(
        solve("\\int_{0}^{\\infty}e^{-st}\\delta\\left(t-a\\right)dt"),
        "e^{-as}"
    );
    assert_eq!(
        solve("\\int_{0}^{5}H\\left(x-2\\right)xdx"),
        "\\frac{21}{2}"
    );
    assert_eq!(
        solve("\\int_{0}^{4}\\left(H\\left(x-1\\right)-H\\left(x-3\\right)\\right)x^{2}dx"),
        "\\frac{26}{3}"
    );
    assert_eq!(
        solve("\\int_{0}^{2\\pi}\\delta\\left(\\sin x\\right)dx"),
        "2"
    );
    assert_eq!(
        solve("\\int\\delta\\left(x-1\\right)x^{2}dx"),
        "H\\left(x-1\\right)+C"
    );
    assert_eq!(
        solve("\\frac{d}{dx}H\\left(x^{2}-1\\right)"),
        "2x\\delta\\left(x^{2}-1\\right)"
    );
}

#[test]
fn solve_writes_out_special_functions() {
    assert_eq!(
        solve("P_{4}\\left(x\\right)"),
        "\\frac{35x^{4}-30x^{2}+3}{8}"
    );
    assert_eq!(solve("T_{5}\\left(x\\right)"), "16x^{5}-20x^{3}+5x");
    assert_eq!(
        solve("\\operatorname{hermite}\\left(4,x\\right)"),
        "16x^{4}-48x^{2}+12"
    );
    assert_eq!(
        solve("\\Gamma\\left(3,x\\right)"),
        "\\frac{x^{2}+2x+2}{e^{x}}"
    );
    assert_eq!(
        solve("\\Gamma\\left(\\frac{1}{2},x\\right)"),
        "\\sqrt{\\pi }\\operatorname{erfc}\\left(\\sqrt{x}\\right)"
    );
    assert_eq!(
        solve("\\frac{d}{dx}S\\left(x\\right)"),
        "\\sin\\left(\\frac{\\pi x^{2}}{2}\\right)"
    );
    assert_eq!(solve("H\\left(-2\\right)+\\delta_{11}"), "1");
}

#[test]
fn odes_with_impulses() {
    assert_eq!(
        solve("y''+y=\\delta\\left(x-1\\right)"),
        "y=C_{1}\\cos\\left(x\\right)+C_{2}\\sin\\left(x\\right)+H\\left(x-1\\right)\\sin\\left(x-1\\right)"
    );
    let r = solve("y'+2y=H\\left(x-1\\right)");
    assert!(r.contains("H\\left(x-1\\right)"), "{r}");
}
