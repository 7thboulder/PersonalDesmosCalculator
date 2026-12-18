//! Fractal rows: `mandelbrot()`, `julia(c)`, `cobweb(f, x_0, n)` and
//! `bifurcation(f, x_0)`, as MathQuill writes them.

use graph_expr::{analyze, Fractal, RowAnalysis, RowInput};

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
    rows(latex).pop().unwrap()
}

#[test]
fn mandelbrot_with_and_without_iterations() {
    let row = last(&["\\operatorname{mandelbrot}\\left(\\right)"]);
    assert_eq!(row.error, None);
    assert_eq!(row.fractals, vec![Fractal::Mandelbrot { iterations: None }]);
    assert!(row.graphed());
    let row = last(&["n=500", "\\operatorname{mandelbrot}\\left(n\\right)"]);
    assert_eq!(
        row.fractals,
        vec![Fractal::Mandelbrot {
            iterations: Some(500)
        }]
    );
    let row = last(&["\\operatorname{mandelbrot}\\left(0\\right)"]);
    assert!(row.error.is_some() && row.fractals.is_empty());
}

#[test]
fn julia_takes_a_complex_number_or_a_point() {
    let row = last(&["\\operatorname{julia}\\left(-0.8+0.156i\\right)"]);
    assert_eq!(row.error, None);
    assert_eq!(
        row.fractals,
        vec![Fractal::Julia {
            c: [-0.8, 0.156],
            iterations: None
        }]
    );
    let row = last(&["\\operatorname{julia}\\left(\\left(0.3,0.5\\right),100\\right)"]);
    assert_eq!(
        row.fractals,
        vec![Fractal::Julia {
            c: [0.3, 0.5],
            iterations: Some(100)
        }]
    );
    // An undefined name is offered as a slider.
    let row = last(&["\\operatorname{julia}\\left(a+bi\\right)"]);
    assert_eq!(row.missing, vec!["a", "b"]);
    assert!(row.fractals.is_empty());
}

#[test]
fn cobweb_steps_between_the_curve_and_y_equals_x() {
    let row = last(&[
        "f\\left(x\\right)=kx\\left(1-x\\right)",
        "k=2",
        "\\operatorname{cobweb}\\left(f,0.2,3\\right)",
    ]);
    assert_eq!(row.error, None);
    assert_eq!(row.paths.len(), 1);
    let path = &row.paths[0];
    // From the axis up to the curve, across to y = x, three times.
    assert_eq!(path.len(), 7);
    assert_eq!(path[0], [0.2, 0.0]);
    let f = |x: f64| 2.0 * x * (1.0 - x);
    let x1 = f(0.2);
    assert!((path[1][1] - x1).abs() < 1e-12 && path[1][0] == 0.2);
    assert_eq!(path[2], [path[1][1], path[1][1]]);
    assert!((path[6][0] - f(f(x1))).abs() < 1e-12);
}

#[test]
fn cobweb_from_a_list_draws_one_path_each() {
    let row = last(&[
        "g\\left(x\\right)=\\cos\\left(x\\right)",
        "\\operatorname{cobweb}\\left(g,\\left[0,1,2\\right]\\right)",
    ]);
    assert_eq!(row.error, None);
    assert_eq!(row.paths.len(), 3);
    assert_eq!(row.paths[0].len(), 41, "20 steps by default");
}

#[test]
fn bifurcation_reads_r_then_x() {
    let row = last(&[
        "f\\left(r,x\\right)=rx\\left(1-x\\right)",
        "\\operatorname{bifurcation}\\left(f\\right)",
    ]);
    assert_eq!(row.error, None);
    let [Fractal::Bifurcation { program, start }] = &row.fractals[..] else {
        panic!("{row:?}");
    };
    assert_eq!(*start, 0.5);
    assert!((program.eval2(3.0, 0.5) - 0.75).abs() < 1e-12);
}

#[test]
fn fractal_rows_explain_mistakes() {
    let error = |latex: &[&str]| last(latex).error.unwrap_or_default();
    assert!(error(&["\\operatorname{cobweb}\\left(h,0.2\\right)"]).contains("isn't a function"));
    assert!(error(&[
        "f\\left(x\\right)=x^2",
        "\\operatorname{bifurcation}\\left(f\\right)"
    ])
    .contains("two arguments"));
    assert!(error(&["1+\\operatorname{mandelbrot}\\left(\\right)"]).contains("row of its own"));
}

fn recurrence(row: &RowAnalysis) -> &graph_expr::Recurrence {
    match row.fractals.as_slice() {
        [Fractal::Recurrence(r)] => r,
        other => panic!("expected one recurrence, got {other:?} ({:?})", row.error),
    }
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12
}

#[test]
fn a_recurrence_with_c_free_reads_c_as_the_point() {
    let rows = rows(&["z_{n+1}=z_n^2+c"]);
    let row = &rows[0];
    assert_eq!(row.error, None);
    assert!(row.graphed() && row.missing.is_empty());
    let r = recurrence(row);
    // z starts at 0 and steps to z^2 + c, with c the point.
    assert!(close(r.first([0.3, 0.4]), [0.0, 0.0]));
    assert!(close(
        r.next([0.1, 0.2], [0.3, 0.4], [0.0, 0.0], 0.0),
        [0.27, 0.44]
    ));
    // It is the Mandelbrot set, so it can zoom by perturbation.
    assert_eq!(r.power, Some(graph_expr::Power { d: 2, julia: None }));
}

#[test]
fn a_start_row_moves_where_z_starts() {
    let rows = rows(&["z_{n+1}=z_n^2+c", "z_0=c"]);
    let r = recurrence(&rows[0]);
    assert!(close(r.first([0.3, 0.4]), [0.3, 0.4]));
    // Started elsewhere, it is no longer the plain Mandelbrot set.
    assert_eq!(r.power, None);
    // The start row is part of the fractal, not an error for c.
    assert_eq!(rows[1].kind, graph_expr::RowKind::NotYet);
    assert!(rows[1].missing.is_empty());
}

#[test]
fn with_c_defined_z_starts_at_the_point() {
    let rows = rows(&["c=-0.8+0.156i", "z_{n+1}=z_n^3+c"]);
    let r = recurrence(&rows[1]);
    assert!(close(r.first([0.3, 0.4]), [0.3, 0.4]));
    assert!(close(
        r.next([0.0, 0.0], [9.0, 9.0], [0.0, 0.0], 0.0),
        [-0.8, 0.156]
    ));
    assert_eq!(
        r.power,
        Some(graph_expr::Power {
            d: 3,
            julia: Some([-0.8, 0.156])
        })
    );
}

#[test]
fn newtons_method_starts_at_the_point() {
    let rows = rows(&["w_{k+1}=w_k-\\frac{w_k^3-1}{3w_k^2}"]);
    let r = recurrence(&rows[0]);
    assert!(close(r.first([2.0, 0.0]), [2.0, 0.0]));
    let next = r.next([2.0, 0.0], [2.0, 0.0], [0.0, 0.0], 0.0);
    assert!(close(next, [2.0 - 7.0 / 12.0, 0.0]), "{next:?}");
}

#[test]
fn recurrences_read_the_previous_term_n_and_sliders() {
    let rows = rows(&["p=-0.5", "z_{n+1}=z_n^2+c+pz_{n-1}+n"]);
    let r = recurrence(&rows[1]);
    let next = r.next([1.0, 0.0], [0.5, 0.0], [2.0, 1.0], 3.0);
    // 1 + 0.5 - 0.5 (2 + i) + 3
    assert!(close(next, [3.5, -0.5]), "{next:?}");
    // An undefined letter offers a slider, as anywhere else.
    let row = last(&["z_{n+1}=z_n^2+ac"]);
    assert_eq!(row.missing, vec!["a".to_string()]);
}

#[test]
fn recurrences_that_cannot_draw_say_why() {
    let rows = rows(&["c=1", "z_0=2", "z_{n+1}=z_n^2+c"]);
    assert!(
        rows[2]
            .error
            .as_deref()
            .is_some_and(|e| e.contains("changes across the plane")),
        "{:?}",
        rows[2].error
    );
    let row = last(&["z_{n+1}=z_{n+2}+c"]);
    assert!(row.error.is_some() && row.fractals.is_empty());
    // Factorials have no form on the graphics card.
    let row = last(&["z_{n+1}=z_n!+c"]);
    assert!(row.error.is_some() && row.fractals.is_empty());
}

#[test]
fn recurrences_become_shaders() {
    let row = last(&["a=0.3", "z_{n+1}=\\sin\\left(z_n\\right)+ac"]);
    let shader = graph_expr::wgsl::recurrence_body(recurrence(&row)).expect("WGSL");
    assert!(shader.step.contains("return vec2<f32>("), "{}", shader.step);
    assert!(
        shader.step.contains("e0") && shader.step.contains("(z)"),
        "{}",
        shader.step
    );
    assert!(shader.constants.contains(&0.3));
}

#[test]
fn recurrences_have_perturbed_shaders() {
    // Every formula the fractal mode draws also has a delta form for deep zoom,
    // trig and exp included, with sin and exp in their cancellation-free forms.
    for latex in [
        "z_{n+1}=z_n-\\frac{z_n^3-1}{3z_n^2}",
        "z_{n+1}=\\sin\\left(z_n\\right)c",
        "z_{n+1}=e^{z_n}+c",
    ] {
        let row = last(&[latex]);
        let s = graph_expr::wgsl::perturbed_body(recurrence(&row)).unwrap();
        assert!(s.step.contains("return D2("), "{latex}: {}", s.step);
    }
    let row = last(&["z_{n+1}=\\sin\\left(z_n\\right)c"]);
    let s = graph_expr::wgsl::perturbed_body(recurrence(&row)).unwrap();
    assert!(
        s.step.contains("d_sinhalf") || s.step.contains("d_sinhhalf"),
        "{}",
        s.step
    );
}
