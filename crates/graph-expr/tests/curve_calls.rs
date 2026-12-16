//! A curve that calls functions defined with x, like (t, f(t), g(t)), is
//! a curve of t: the functions' own x stands for t there.

use graph_expr::{analyze_mode, Cache, Mode, RowInput};

fn rows(latex: &[&str], mode: Mode) -> Vec<graph_expr::RowAnalysis> {
    let inputs: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.to_string(),
            ..Default::default()
        })
        .collect();
    analyze_mode(&inputs, &mut Cache::default(), mode)
}

#[test]
fn curves_through_functions_of_x_are_curves_of_t() {
    let r = rows(
        &[
            "R_0\\left(x\\right)=x^2",
            "I_0\\left(x\\right)=\\sin x",
            "\\left(t,R_0\\left(t\\right),I_0\\left(t\\right)\\right)",
        ],
        Mode::ThreeD,
    );
    assert_eq!(r[2].error, None);
    assert_eq!(r[2].curves3.len(), 1);
    let flat = rows(
        &[
            "f\\left(x\\right)=x^2",
            "\\left(f\\left(t\\right),t\\right)",
            "\\left(x,f\\left(y\\right)\\right)",
        ],
        Mode::Flat,
    );
    assert_eq!(flat[1].error, None);
    assert_eq!(flat[1].parametrics.len(), 1);
    // A field that passes x and y on to a function still reads the plane.
    assert_eq!(flat[2].error, None);
    assert!(flat[2].parametrics.is_empty());
}
