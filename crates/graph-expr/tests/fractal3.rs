//! 3D fractals typed as recurrences on 3D points: the Mandelbulb
//! `p_{n+1} = p_n^8 + c`, the Mandelbox with boxfold and spherefold, and
//! quaternion Julia sets with qpow.

use graph_expr::{analyze, analyze_mode, Cache, Fractal, Mode, Recurrence3, RowAnalysis, RowInput};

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

fn rows3(latex: &[&str]) -> Vec<RowAnalysis> {
    analyze_mode(&inputs(latex), &mut Cache::default(), Mode::ThreeD)
}

fn recurrence(row: &RowAnalysis) -> &Recurrence3 {
    assert!(row.error.is_none(), "{:?}", row.error);
    match row.fractals.as_slice() {
        [Fractal::Recurrence3(r)] => r,
        other => panic!("not a 3D fractal: {other:?}"),
    }
}

/// The triplex power, by its definition.
fn triplex(p: [f64; 3], d: f64) -> [f64; 3] {
    let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    if r == 0.0 {
        return [0.0; 3];
    }
    let theta = (p[2] / r).acos() * d;
    let phi = p[1].atan2(p[0]) * d;
    let rd = r.powf(d);
    [
        rd * theta.sin() * phi.cos(),
        rd * theta.sin() * phi.sin(),
        rd * theta.cos(),
    ]
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9 * (1.0 + b[i].abs()))
}

#[test]
fn the_mandelbulb_is_a_triplex_power() {
    let rows = rows3(&["p_{n+1}=p_n^8+c"]);
    let r = recurrence(&rows[0]);
    let bulb = r.bulb.expect("p^8 + c is a bulb");
    assert_eq!(bulb.d, 8.0);
    assert_eq!(bulb.julia, None);
    assert_eq!(r.first([0.3, -0.2, 0.5]), [0.0; 3]);
    let c = [0.3, -0.2, 0.5];
    let p = [0.4, 0.1, -0.7];
    let want = triplex(p, 8.0).map(|v| v);
    let want = [want[0] + c[0], want[1] + c[1], want[2] + c[2]];
    assert!(
        close(r.next(p, c, 0.0), want),
        "{:?} vs {want:?}",
        r.next(p, c, 0.0)
    );
    // The centre is in the set, far away is not.
    assert_eq!(r.escape_time([0.0; 3], 50, 4.0), None);
    assert!(r.escape_time([1.5, 1.5, 1.5], 50, 4.0).is_some());
}

#[test]
fn a_slider_power_and_a_fixed_c_give_a_julia_bulb() {
    let rows = rows3(&["d=5", "c=\\left(0.2,-0.4,0.1\\right)", "z_{n+1}=z_n^{d}+c"]);
    let r = recurrence(&rows[2]);
    let bulb = r.bulb.expect("a Julia bulb");
    assert_eq!(bulb.d, 5.0);
    assert_eq!(bulb.julia, Some([0.2, -0.4, 0.1]));
    // Starts at each point.
    assert_eq!(r.first([0.3, 0.2, 0.1]), [0.3, 0.2, 0.1]);
}

#[test]
fn the_mandelbox_folds() {
    let rows = rows3(&[
        "s=2",
        "p_{n+1}=s\\cdot\\operatorname{spherefold}\\left(\\operatorname{boxfold}\\left(p_n\\right)\\right)+c",
    ]);
    let r = recurrence(&rows[1]);
    assert!(r.bulb.is_none());
    // Box fold: 1.5 → 0.5, -3 → 1; then |(0.5, 1, 0.2)|² = 1.29 ≥ 1 keeps it.
    let got = r.next([1.5, -3.0, 0.2], [0.0; 3], 0.0);
    assert!(close(got, [1.0, 2.0, 0.4]), "{got:?}");
    // Inside the fixed sphere, turned inside out: |(0.6, 0, 0)|² = 0.36.
    let got = r.next([0.6, 0.0, 0.0], [0.0; 3], 0.0);
    assert!(close(got, [2.0 * 0.6 / 0.36, 0.0, 0.0]), "{got:?}");
    // Inside the small sphere, scaled by 4.
    let got = r.next([0.1, 0.2, 0.0], [1.0, 0.0, 0.0], 0.0);
    assert!(close(got, [1.8, 1.6, 0.0]), "{got:?}");
}

#[test]
fn quaternion_powers() {
    let rows = rows3(&[
        "c=\\left(-0.2,0.6,0.2\\right)",
        "q_{n+1}=\\operatorname{qpow}\\left(q_n,2\\right)+c",
        "w_{n+1}=\\operatorname{qpow}\\left(w_n,3\\right)+c",
    ]);
    let r = recurrence(&rows[1]);
    let got = r.next([0.5, 0.2, -0.3], [9.0; 3], 0.0);
    // (a + v)² = a² − |v|² + 2av, plus c.
    let want = [0.25 - 0.04 - 0.09 - 0.2, 0.2 + 0.6, -0.3 + 0.2];
    assert!(close(got, want), "{got:?} vs {want:?}");
    // The cube, as (q²)·q.
    let cube = recurrence(&rows[2]).next([0.5, 0.2, -0.3], [0.0; 3], 0.0);
    let (a, b, c) = (0.5f64, 0.2f64, -0.3f64);
    let (a2, b2, c2) = (a * a - b * b - c * c, 2.0 * a * b, 2.0 * a * c);
    // Both in the span of 1 and (0, b, c), so they commute.
    let want = [a2 * a - b2 * b - c2 * c, a2 * b + b2 * a, a2 * c + c2 * a];
    assert!(
        close(
            cube.map(|v| v + 0.0),
            [want[0] - 0.2, want[1] + 0.6, want[2] + 0.2]
        ),
        "{cube:?} vs {want:?}"
    );
}

#[test]
fn formulas_read_the_point_by_coordinates() {
    // A burning-ship bulb: absolute values of each coordinate first.
    let rows = rows3(&[
        "p_{n+1}=\\left(\\left|p_n.x\\right|,\\left|p_n.y\\right|,p_n.z\\right)^{8}+\\left(x,y,z\\right)",
    ]);
    let r = recurrence(&rows[0]);
    assert!(r.bulb.is_none());
    let got = r.next([-0.5, 0.25, 0.1], [0.1, 0.2, 0.3], 0.0);
    let t = triplex([0.5, 0.25, 0.1], 8.0);
    assert!(close(got, [t[0] + 0.1, t[1] + 0.2, t[2] + 0.3]), "{got:?}");
}

#[test]
fn mistakes_are_explained() {
    let rows = rows3(&[
        "p_{n+1}=p_n^2+p_{n-1}+c",
        "q_{n+1}=q_n.x^2+c",
        "c_1=\\left(1,2,3\\right)",
        "r_{n+1}=\\operatorname{boxfold}\\left(r_n.x\\right)+c",
    ]);
    assert!(
        rows[0].error.as_deref().unwrap_or("").contains("p_n"),
        "{:?}",
        rows[0].error
    );
    assert!(rows[1].error.is_some());
    assert!(
        rows[3].error.as_deref().unwrap_or("").contains("3D points"),
        "{:?}",
        rows[3].error
    );
}

#[test]
fn flat_graphs_keep_complex_fractals() {
    let rows = analyze(&inputs(&["z_{n+1}=z_n^2+c"]));
    assert!(matches!(
        rows[0].fractals.as_slice(),
        [Fractal::Recurrence(_)]
    ));
}

#[test]
fn the_shader_shares_repeated_work() {
    let rows = rows3(&["p_{n+1}=p_n^8+c"]);
    let r = recurrence(&rows[0]);
    let shader = graph_expr::wgsl::recurrence3_body(r).expect("runs on the GPU");
    // r and the angles once, not once per coordinate.
    assert_eq!(shader.step.matches("sqrt(").count(), 2, "{}", shader.step);
    assert!(shader.step.contains("vec3<f32>("));
}

/// The formulas the reference panel's fractal sections offer each draw.
#[test]
fn reference_fractals_draw() {
    let flat: &[&[&str]] = &[
        &["z_{n+1}=z_n^{-2}+c"],
        &["c=-0.123+0.745i", "z_{n+1}=z_n^2+c"],
        &["z_{n+1}=\\left(\\left|\\operatorname{real}\\left(z_n\\right)\\right|+i\\left|\\operatorname{imag}\\left(z_n\\right)\\right|\\right)^2+c"],
        &["z_{n+1}=\\left|\\operatorname{real}\\left(z_n^2\\right)\\right|+i\\operatorname{imag}\\left(z_n^2\\right)+c"],
        &["z_{n+1}=\\operatorname{conj}\\left(z_n\\right)^2+c"],
        &["a=1", "z_{n+1}=z_n-a\\frac{z_n^3-1}{3z_n^2}"],
        &["z_0=1", "z_{n+1}=z_n-\\frac{z_n^3-1}{3z_n^2}+c"],
        &["c=0.36", "z_{n+1}=c\\cdot e^{z_n}"],
        &["c=1+0.3i", "z_{n+1}=c\\cdot\\sin\\left(z_n\\right)"],
        &["z_{n+1}=\\operatorname{cosh}\\left(z_n\\right)+c"],
        &["z_{n+1}=\\left(\\frac{z_n^2+c-1}{2z_n+c-2}\\right)^2"],
        &["z_0=0.5", "z_{n+1}=cz_n\\left(1-z_n\\right)"],
        &["z_{n+1}=\\frac{1}{4}\\left(2+7z_n-\\left(2+5z_n\\right)\\cos\\left(\\pi z_n\\right)\\right)"],
        &["z_{n+1}=z_n^2+\\frac{c}{n+1}"],
        &["p=-0.5", "z_{n+1}=z_n^2+0.5667+p\\cdot z_{n-1}"],
        &["z_{n+1}=z_n^{2.5}+c"],
        &["c=0.1", "z_{n+1}=z_n^2+\\frac{c}{z_n}"],
        &["z_{n+1}=e^{z_n}+c"],
        &["z_{n+1}=z_n^2+e^{-z_n}+c"],
    ];
    for rows in flat {
        let out = analyze(&inputs(rows));
        let last = out.last().expect("a row");
        assert!(last.error.is_none(), "{rows:?}: {:?}", last.error);
        assert!(!last.fractals.is_empty(), "{rows:?} draws nothing");
    }
    let space: &[&[&str]] = &[
        &["p_{n+1}=\\left(p_n.x^2-p_n.y^2-p_n.z^2,\\ 2p_n.xp_n.y,\\ 2p_n.xp_n.z\\right)+c"],
        &["c=\\left(0.45,0.5,-0.2\\right)", "p_{n+1}=p_n^8+c"],
        &["c=\\left(-0.8,0.156,0\\right)", "q_{n+1}=\\operatorname{qpow}\\left(q_n,2\\right)+c"],
        &["q_{n+1}=\\operatorname{qpow}\\left(q_n,3\\right)+c"],
        &["c=\\left(1,1,1\\right)", "p_{n+1}=2\\operatorname{spherefold}\\left(\\operatorname{boxfold}\\left(p_n\\right)\\right)+c"],
        &["p_{n+1}=\\operatorname{boxfold}\\left(p_n\\right)^2+c"],
        &["p_{n+1}=\\left(\\left|p_n.x\\right|,\\left|p_n.y\\right|,p_n.z\\right)^8+c"],
        &["a=0.3", "p_{n+1}=\\left(p_n.x\\cos a-p_n.y\\sin a,\\ p_n.x\\sin a+p_n.y\\cos a,\\ p_n.z\\right)^8+c"],
        &["s=-1.5", "p_{n+1}=s\\cdot\\operatorname{spherefold}\\left(\\operatorname{boxfold}\\left(p_n\\right)\\right)+c"],
        &["p_{n+1}=\\operatorname{spherefold}\\left(p_n,0.25,1.2\\right)\\cdot2+\\operatorname{boxfold}\\left(c,2\\right)"],
    ];
    for rows in space {
        let out = rows3(rows);
        let last = out.last().expect("a row");
        assert!(last.error.is_none(), "{rows:?}: {:?}", last.error);
        assert!(
            matches!(last.fractals.as_slice(), [Fractal::Recurrence3(_)]),
            "{rows:?}"
        );
    }
}
