//! spline(P) and curvefit(P, n): curves through a list of points, in 3D
//! and flat graphs.

use graph_expr::{analyze_mode, Cache, Mode, RowAnalysis, RowInput};

fn rows(latex: &[&str], mode: Mode) -> Vec<RowAnalysis> {
    let inputs: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: (*l).into(),
            ..Default::default()
        })
        .collect();
    analyze_mode(&inputs, &mut Cache::default(), mode)
}

fn last(latex: &[&str], mode: Mode) -> RowAnalysis {
    let r = rows(latex, mode).pop().unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    r
}

const POINTS: &str = "P=\\left[\\left(0,0,0\\right),\\left(1,2,1\\right),\\left(3,1,2\\right),\\left(4,4,0\\right),\\left(6,3,-1\\right)\\right]";

#[test]
fn spline_passes_through_every_point_in_3d() {
    let r = last(
        &[POINTS, "\\operatorname{spline}\\left(P\\right)"],
        Mode::ThreeD,
    );
    assert_eq!(r.tool, Some("spline"));
    assert_eq!(r.curves3.len(), 1);
    let c = &r.curves3[0];
    assert_eq!(c.domain, (0.0, 1.0));
    let pts = [
        [0.0, 0.0, 0.0],
        [1.0, 2.0, 1.0],
        [3.0, 1.0, 2.0],
        [4.0, 4.0, 0.0],
        [6.0, 3.0, -1.0],
    ];
    // Every point is reached somewhere along t.
    for p in pts {
        let close = (0..=100_000).any(|i| {
            let t = i as f64 / 100_000.0;
            let q = [c.x.eval(t), c.y.eval(t), c.z.eval(t)];
            (0..3).all(|k| (q[k] - p[k]).abs() < 1e-3)
        });
        assert!(close, "{p:?}");
    }
    // The ends are the first and last points exactly.
    assert!((c.x.eval(0.0)).abs() < 1e-12 && (c.x.eval(1.0) - 6.0).abs() < 1e-12);
    // P is drawn on its own row, so the spline row adds no points.
    assert!(r.points3.is_empty());
}

#[test]
fn inline_points_are_drawn_with_their_curve() {
    let r = last(
        &["\\operatorname{spline}\\left(\\left[\\left(0,0,0\\right),\\left(1,1,1\\right),\\left(2,0,3\\right)\\right]\\right)"],
        Mode::ThreeD,
    );
    assert_eq!(r.points3.len(), 3);
}

#[test]
fn closed_lists_make_closed_curves() {
    // Corners of a square at z = 1, back to the start.
    let r = last(
        &[
            "Q=\\left[\\left(1,0,1\\right),\\left(0,1,1\\right),\\left(-1,0,1\\right),\\left(0,-1,1\\right),\\left(1,0,1\\right)\\right]",
            "\\operatorname{spline}\\left(Q\\right)",
        ],
        Mode::ThreeD,
    );
    let c = &r.curves3[0];
    let h = 1e-6;
    let slope0 = (c.y.eval(h) - c.y.eval(0.0)) / h;
    let slope1 = (c.y.eval(1.0) - c.y.eval(1.0 - h)) / h;
    assert!((slope0 - slope1).abs() < 1e-3, "{slope0} {slope1}");
    assert!(slope0 > 0.0);
}

#[test]
fn curvefit_finds_the_closest_polynomial_curve() {
    // Points on a straight line with a little noise: a degree-1 fit.
    let r = last(
        &[
            "P=\\left[\\left(0,0.1,0\\right),\\left(1,0.9,2\\right),\\left(2,2.1,4\\right),\\left(3,2.9,6\\right)\\right]",
            "\\operatorname{curvefit}\\left(P,1\\right)",
        ],
        Mode::ThreeD,
    );
    assert_eq!(r.tool, Some("curvefit"));
    let v = r.verdict.as_deref().unwrap();
    assert!(v.contains("0\\le t\\le1") && v.contains("RMS"), "{v}");
    let c = &r.curves3[0];
    // The noise makes the spacing a little uneven, so close, not exact.
    assert!((c.z.eval(0.0)).abs() < 0.05 && (c.z.eval(1.0) - 6.0).abs() < 0.05);
    // Left out, the degree is chosen: noisy points along a line get a
    // line, not a wiggly curve through the noise.
    let d = last(
        &[
            "P=\\left[\\left(n+0.05\\sin\\left(37n\\right),2n+0.05\\cos\\left(23n\\right),3-n\\right)\\operatorname{for}n=\\left[0...20\\right]\\right]",
            "\\operatorname{curvefit}\\left(P\\right)",
        ],
        Mode::ThreeD,
    );
    assert_eq!(d.curves3.len(), 1);
    let v = d.verdict.unwrap();
    assert!(v.ends_with("degree}\\ 1"), "{v}");
}

#[test]
fn flat_points_give_flat_curves() {
    let r = last(
        &[
            "P=\\left[\\left(0,0\\right),\\left(1,2\\right),\\left(3,1\\right)\\right]",
            "\\operatorname{spline}\\left(P\\right)",
        ],
        Mode::Flat,
    );
    assert_eq!(r.parametrics.len(), 1);
    assert!((r.parametrics[0].y.eval(1.0) - 1.0).abs() < 1e-12);
}

#[test]
fn table_columns_as_a_point_list() {
    let r = last(
        &[
            "x_{1}=\\left[0,1,2,3\\right]",
            "y_{1}=\\left[0,1,0,1\\right]",
            "z_{1}=\\left[0,1,4,9\\right]",
            "\\operatorname{spline}\\left(\\left(x_{1},y_{1},z_{1}\\right)\\right)",
        ],
        Mode::ThreeD,
    );
    assert_eq!(r.curves3.len(), 1);
    assert!((r.curves3[0].z.eval(1.0) - 9.0).abs() < 1e-12);
}

#[test]
fn bad_input_says_how_to_use_it() {
    let r = rows(&["\\operatorname{spline}\\left(3\\right)"], Mode::ThreeD)
        .pop()
        .unwrap();
    assert!(r.error.unwrap().contains("spline(P)"));
    let r = rows(
        &["\\operatorname{spline}\\left(\\left[\\left(1,1,1\\right)\\right]\\right)"],
        Mode::ThreeD,
    )
    .pop()
    .unwrap();
    assert!(r.error.unwrap().contains("2 different points"));
    // An undefined list offers a slider-free missing name, not a crash.
    let r = rows(&["\\operatorname{spline}\\left(W\\right)"], Mode::ThreeD)
        .pop()
        .unwrap();
    assert!(r.error.is_some());
}
