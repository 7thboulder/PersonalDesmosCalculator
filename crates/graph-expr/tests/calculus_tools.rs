//! The calculus tool rows: taylor, riemann, secant, newton, ε-δ and
//! revolve, each drawing a whole row and showing its numbers as LaTeX.

use graph_expr::{analyze, analyze_mode, Cache, Mode, RowAnalysis, RowInput, ToolOptions};

fn input(latex: &str, i: usize, tool: ToolOptions) -> RowInput {
    RowInput {
        id: i as u64,
        latex: latex.into(),
        tool,
        ..Default::default()
    }
}

fn rows(latex: &[&str]) -> Vec<RowAnalysis> {
    let inputs: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| input(l, i, ToolOptions::default()))
        .collect();
    analyze(&inputs)
}

fn last(latex: &[&str]) -> RowAnalysis {
    let r = rows(latex).pop().unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    r
}

#[test]
fn taylor_polynomials_are_exact() {
    let r = last(&[
        "f\\left(x\\right)=\\sin x",
        "\\operatorname{taylor}\\left(f,0,5\\right)",
    ]);
    assert_eq!(
        r.verdict.as_deref(),
        Some("x-\\frac{1}{6}x^{3}+\\frac{1}{120}x^{5}")
    );
    assert_eq!(r.tool, Some("taylor"));
    let t = &r.curves[0].program;
    assert!((t.eval(0.5) - (0.5 - 0.125 / 6.0 + 0.03125 / 120.0)).abs() < 1e-12);
    // The error between sin and its polynomial is shaded.
    assert!(!r.polygons.is_empty());

    let e = last(&["\\operatorname{taylor}\\left(e^x,1,2\\right)"]);
    assert_eq!(
        e.verdict.as_deref(),
        Some("e+e\\left(x-1\\right)+\\frac{e}{2}\\left(x-1\\right)^{2}")
    );
}

#[test]
fn riemann_sums_against_the_integral() {
    let methods = [
        ("left", 0.285),
        ("right", 0.385),
        ("mid", 0.3325),
        ("trap", 0.335),
    ];
    for (method, sum) in methods {
        let r = analyze(&[input(
            "\\operatorname{riemann}\\left(x^2,0,1,10\\right)",
            0,
            ToolOptions {
                method: Some(method.into()),
                ..Default::default()
            },
        )])
        .remove(0);
        let v = r.verdict.unwrap();
        assert!(v.starts_with(&format!("{sum}\\")), "{method}: {v}");
        assert!(v.contains("\\frac{1}{3}"), "{v}");
        assert_eq!(r.polygons.len(), 10);
    }
}

#[test]
fn secant_newton_and_epsilon_delta() {
    let s = last(&[
        "f\\left(x\\right)=x^2",
        "\\operatorname{secant}\\left(f,1,1\\right)",
    ]);
    assert!(s.verdict.unwrap().starts_with("3\\ "));
    assert_eq!(s.points, vec![[1.0, 1.0], [2.0, 4.0]]);

    let n = last(&["\\operatorname{newton}\\left(x^2-2,1,6\\right)"]);
    assert!(n.verdict.unwrap().starts_with("1.41421356237"));

    // Typed as epsilondelta, MathQuill writes ε then δ.
    let d = last(&["\\varepsilon\\delta\\left(x^2,2,0.5\\right)"]);
    let v = d.verdict.unwrap();
    assert!(
        v.starts_with("4\\ ") && v.contains("\\delta=0.12132"),
        "{v}"
    );
    assert_eq!(d.polygons.len(), 2);
}

#[test]
fn tools_draw_on_rows_of_their_own() {
    let r = rows(&["1+\\operatorname{taylor}\\left(x,0,1\\right)"]).remove(0);
    assert!(r.error.unwrap().contains("row of its own"));
}

#[test]
fn solids_of_revolution_and_double_integrals() {
    let three = |latex: &[&str], tool: ToolOptions| {
        let inputs: Vec<RowInput> = latex
            .iter()
            .enumerate()
            .map(|(i, l)| input(l, i, tool.clone()))
            .collect();
        analyze_mode(&inputs, &mut Cache::default(), Mode::ThreeD)
    };
    let discs = three(
        &[
            "f\\left(x\\right)=\\sqrt{x}",
            "\\operatorname{revolve}\\left(f,0,4\\right)",
        ],
        ToolOptions {
            slices: Some(4),
            ..Default::default()
        },
    );
    assert!(discs[0].error.is_none(), "a definition only defines");
    assert!(
        discs[1].verdict.as_deref().unwrap().starts_with("8\\pi"),
        "{:?}",
        discs[1].verdict
    );
    assert!(!discs[1].facets3.is_empty());
    let shells = three(
        &[
            "f\\left(x\\right)=\\sqrt{x}",
            "\\operatorname{revolve}\\left(f,0,4\\right)",
        ],
        ToolOptions {
            axis: Some("y".into()),
            ..Default::default()
        },
    );
    assert!(shells[1]
        .verdict
        .as_deref()
        .unwrap()
        .starts_with("\\frac{128\\pi }{5}"));
    let boxes = three(
        &[
            "g\\left(x,y\\right)=x^2+y^2",
            "\\operatorname{riemann}\\left(g,0,1,0,1,4\\right)",
        ],
        ToolOptions::default(),
    );
    assert_eq!(boxes[1].boxes3.len(), 16);
    assert!(boxes[1]
        .verdict
        .as_deref()
        .unwrap()
        .contains("\\frac{2}{3}"));
    let flat = rows(&["\\operatorname{revolve}\\left(x,0,1\\right)"]).remove(0);
    assert!(flat.error.unwrap().contains("3D"));
}
