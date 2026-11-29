use super::*;

fn solved(latex: &str, op: Option<&str>) -> Report {
    let r = run(latex, &[], op);
    assert!(r.error.is_none(), "{latex}: {:?}\n{:#?}", r.error, r.steps);
    r
}

fn result(latex: &str, op: Option<&str>) -> String {
    solved(latex, op).result.unwrap()
}

#[test]
fn linear_and_quadratic() {
    assert_eq!(result("2x+3=7", None), "x=2");
    assert_eq!(result("x^2-5x+6=0", None), "x=2\\quad\\text{or}\\quad x=3");
    let r = result("x^2-2x-1=0", None);
    assert!(r.contains("\\sqrt{2}"), "{r}");
}

#[test]
fn checks_extraneous_roots() {
    let r = solved("\\sqrt{x+3}=x-3", None);
    assert_eq!(r.result.unwrap(), "x=6");
    assert!(r.steps.iter().any(|s| s.note.contains("drop it")));
}

#[test]
fn trig_and_exponentials() {
    let r = result("2\\sin x=1", None);
    assert!(r.contains("2\\pi k"), "{r}");
    assert_eq!(
        result("e^{x}=5", None),
        "x=\\ln\\left(5\\right)\\approx 1.60943791243"
    );
    let r = result("e^{2x}-3e^{x}+2=0", None);
    assert!(r.contains("\\ln\\left(2\\right)"), "{r}");
}

#[test]
fn fractions_and_cubics() {
    assert_eq!(result("\\frac{1}{x}+\\frac{1}{2}=1", None), "x=2");
    assert_eq!(
        result("x^3-6x^2+11x-6=0", None),
        "x=1\\quad\\text{or}\\quad x=2\\quad\\text{or}\\quad x=3"
    );
}

#[test]
fn inequalities() {
    let r = solved("x^2<4", None);
    assert_eq!(r.result.unwrap(), "-2<x<2");
    assert_eq!(r.answer.unwrap(), "-2<x<2");
    assert_eq!(result("2x+1\\ge 5", None), "x\\ge 2");
}

#[test]
fn rows_offer_the_right_operations() {
    let r = solved("y=x^2-4", None);
    assert_eq!(r.op, "roots:x");
    assert_eq!(
        r.answer.unwrap(),
        "\\left[\\left(-2,0\\right),\\left(2,0\\right)\\right]"
    );
    assert_eq!(
        result("\\frac{1}{2}+\\frac{1}{3}", None),
        "\\frac{5}{6}\\approx 0.833333333333"
    );
    assert_eq!(
        result("\\sqrt{12}", None),
        "2\\sqrt{3}\\approx 3.46410161514"
    );
}

#[test]
fn derivatives_and_integrals() {
    assert_eq!(
        result("\\frac{d}{dx}x^2\\sin x", None),
        "x^{2}\\cos\\left(x\\right)+2x\\sin\\left(x\\right)"
    );
    assert_eq!(result("\\int x^{2}dx", None), "\\frac{x^{3}}{3}+C");
    assert_eq!(result("\\int_{ }^{ }x^2dx", None), "\\frac{x^{3}}{3}+C");
    assert_eq!(
        result("\\int_{0}^{1}x^{2}dx", None),
        "\\frac{1}{3}\\approx 0.333333333333"
    );
    assert_eq!(result("\\int_{0}^{\\pi}\\sin x dx", None), "2");
}

#[test]
fn factoring() {
    assert_eq!(
        result("2x^2-8", Some("factor")),
        "2\\left(x-2\\right)\\left(x+2\\right)"
    );
    assert_eq!(result("x^2+2x+1", Some("factor")), "\\left(x+1\\right)^{2}");
}

#[test]
fn uses_functions_from_other_rows() {
    let r = run("f(x)=0", &["f(x)=x^2-9".into()], None);
    assert_eq!(r.result.unwrap(), "x=-3\\quad\\text{or}\\quad x=3");
}

#[test]
fn symbolic_letters() {
    let r = result("ax+b=0", Some("solve:x"));
    assert_eq!(r, "x=-\\frac{b}{a}");
}

#[test]
fn hatted_letters() {
    assert_eq!(result("2\\hat{k}+1=7", None), "\\hat{k}=3");
    let r = result("\\hat{a}x+b=0", Some("solve:x"));
    assert_eq!(r, "x=-\\frac{b}{\\hat{a}}");
    assert_eq!(
        result("\\hat{\\theta}^{2}=9", None),
        "\\hat{\\theta}=-3\\quad\\text{or}\\quad \\hat{\\theta}=3"
    );
}

fn ode(latex: &str, seeds: Option<&str>, derivs: &[&str]) -> String {
    let initial = Initial {
        seeds: seeds.map(str::to_owned),
        derivs: derivs.iter().map(|d| d.to_string()).collect(),
        ..Initial::default()
    };
    let op = if seeds.is_some() {
        "ode"
    } else {
        "ode:general"
    };
    let r = run_row(latex, &[], Some(op), &initial);
    assert!(r.error.is_none(), "{latex}: {:?}\n{:#?}", r.error, r.steps);
    r.result.unwrap()
}

#[test]
fn first_order_equations() {
    // Linear, by an integrating factor.
    assert_eq!(ode("y'=x-y", None, &[]), "y=\\frac{C}{e^{x}}+x-1");
    assert_eq!(ode("xy'+y=x^2", None, &[]), "y=\\frac{x^{3}+C}{3x}");
    // Separable, solved for y with the constants folded together.
    assert_eq!(ode("y'=y^2", None, &[]), "y=-\\frac{1}{C+x}");
    assert_eq!(ode("y'=ky", None, &[]), "y=Ce^{kx}");
    assert_eq!(ode("y'=1+y^2", None, &[]), "y=\\tan\\left(C+x\\right)");
    assert_eq!(
        ode("y'=y\\left(1-y\\right)", None, &[]),
        "y=\\frac{Ce^{x}}{Ce^{x}+1}"
    );
    // Exact.
    assert_eq!(
        ode("2xy+\\left(x^2+3y^2\\right)y'=0", None, &[]),
        "x^{2}y+y^{3}=C"
    );
    // Bernoulli and homogeneous.
    assert!(ode("y'+y=xy^2", None, &[]).starts_with("y="));
    assert!(ode("y'=\\frac{y}{x}+\\frac{x}{y}", None, &[]).contains("\\ln"));
}

#[test]
fn initial_conditions() {
    assert_eq!(
        ode("y'=x-y", Some("\\left(0,1\\right)"), &[]),
        "y=x+\\frac{2}{e^{x}}-1"
    );
    assert_eq!(
        ode("y''+y=0", Some("\\left(0,1\\right)"), &["2"]),
        "y=\\cos\\left(x\\right)+2\\sin\\left(x\\right)"
    );
    assert_eq!(
        ode("y'=\\frac{x}{y}", Some("\\left(0,2\\right)"), &[]),
        "y=\\sqrt{x^{2}+4}"
    );
}

#[test]
fn higher_order_equations() {
    assert_eq!(
        ode("y''+\\omega^2y=0", None, &[]),
        "y=C_{1}\\cos\\left(\\omega x\\right)+C_{2}\\sin\\left(\\omega x\\right)"
    );
    assert_eq!(
        ode("y''+y=\\cos x", None, &[]),
        "y=C_{1}\\cos\\left(x\\right)+C_{2}\\sin\\left(x\\right)+\\frac{x\\sin\\left(x\\right)}{2}"
    );
    assert_eq!(ode("y''-2y'+y=0", None, &[]), "y=C_{2}xe^{x}+C_{1}e^{x}");
    assert_eq!(
        ode("x^2y''+xy'-y=0", None, &[]),
        "y=C_{1}x+\\frac{C_{2}}{x}"
    );
    assert_eq!(ode("y''=\\frac{y'}{x}", None, &[]), "y=C_{1}x^{2}+C_{2}");
    // Variation of parameters.
    assert!(ode("y''+y=\\tan x", None, &[]).contains("\\ln"));
    // Quartic characteristic equations with exact complex roots.
    assert!(ode("y''''+y=0", None, &[]).contains("\\sqrt{2}"));
}

#[test]
fn systems() {
    let r = run_row(
        "x'=y,y'=-x",
        &[],
        Some("ode"),
        &Initial {
            seeds: Some("\\left(1,0\\right)".into()),
            derivs: Vec::new(),
            ..Initial::default()
        },
    );
    assert_eq!(
        r.result.unwrap(),
        "\\left(x,y\\right)=\\left(\\cos\\left(t\\right),-\\sin\\left(t\\right)\\right)"
    );
}

#[test]
fn harder_integrals() {
    assert_eq!(
        result("\\int\\sqrt{1-x^2}dx", None),
        "\\frac{x\\sqrt{-x^{2}+1}+\\arcsin\\left(x\\right)}{2}+C"
    );
    assert_eq!(
        result("\\int\\frac{1}{x^2\\sqrt{x^2+4}}dx", None),
        "-\\frac{\\sqrt{x^{2}+4}}{4x}+C"
    );
    assert_eq!(
        result("\\int\\frac{1}{\\left(x^2+1\\right)^2}dx", None),
        "\\frac{\\arctan\\left(x\\right)}{2}+\\frac{x}{2\\left(x^{2}+1\\right)}+C"
    );
    assert!(
        result("\\int\\sec^3x\\ dx", None).contains("\\sec\\left(x\\right)\\tan\\left(x\\right)")
    );
    assert!(
        result("\\int\\frac{1}{2+\\cos x}dx", None).contains("\\tan\\left(\\frac{x}{2}\\right)")
    );
    let r = run("\\int e^{-x^2}dx", &[], None);
    assert!(r.error.unwrap().contains("elementary"));
}

#[test]
fn integrals_without_bounds_graph() {
    let s = crate::parse("y=\\int x\\cos x\\ dx").unwrap();
    let s = resolve_indefinite(s, &[]).unwrap();
    let Statement::Relation(_, _, rhs) = s else {
        panic!()
    };
    assert!(!format!("{rhs:?}").contains("Integral"));
}

#[test]
fn letter_special_functions_are_functions() {
    // ψ(2) is digamma, not ψ times 2, as the calculator reads it.
    for (latex, want) in [
        ("\\psi\\left(2\\right)", 0.422_784_335_098_467_1),
        ("\\Gamma\\left(5\\right)", 24.0),
        ("\\zeta\\left(2\\right)", 1.644_934_066_848_226_4),
        ("B\\left(2,3\\right)", 1.0 / 12.0),
        ("W\\left(1\\right)", 0.567_143_290_409_783_8),
        ("K\\left(0.5\\right)", 1.685_750_354_812_596),
        ("E\\left(0.5\\right)", 1.467_462_209_339_427),
        ("J_0\\left(1\\right)", 0.765_197_686_557_966_6),
        ("J_{0}\\left(1\\right)", 0.765_197_686_557_966_6),
    ] {
        let r = solved(latex, None).result.unwrap();
        let got: f64 = r
            .split('\\')
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{latex} gave {r}, want {want}"));
        assert!(
            (got - want).abs() < 1e-6 * (1.0 + want.abs()),
            "{latex} gave {r}"
        );
    }
    // A row that sets the letter makes it a product again.
    let r = run("K\\left(2\\right)", &["K=3".to_string()], None);
    assert_eq!(r.result.as_deref(), Some("2K"), "{:?}", r.error);
}

#[test]
fn limits_with_working() {
    let cases = [
        ("\\lim_{x\\to0}\\frac{\\sin x}{x}", "1", "L'Hôpital"),
        ("\\lim_{x\\to2}\\frac{x^{2}-4}{x-2}", "4", "cancel"),
        (
            "\\lim_{x\\to\\infty}\\frac{3x^{2}+1}{2x^{2}-x}",
            "\\frac{3}{2}",
            "highest power",
        ),
        (
            "\\lim_{x\\to0}\\frac{1-\\cos\\left(x\\right)}{x^{2}}",
            "\\frac{1}{2}",
            "L'Hôpital",
        ),
        ("\\lim_{x\\to\\infty}\\frac{x}{e^{x}}", "0", "L'Hôpital"),
        ("\\lim_{x\\to0^{+}}\\frac{1}{x}", "\\infty", "without bound"),
    ];
    for (src, want, how) in cases {
        let r = super::run(src, &[], None);
        assert_eq!(r.result.as_deref(), Some(want), "{src}: {r:?}");
        assert!(r.steps.iter().any(|s| s.note.contains(how)), "{src}: {r:?}");
    }
    // Two sides that disagree are left to Giac.
    assert!(super::run("\\lim_{x\\to0}\\frac{1}{x}", &[], None)
        .error
        .is_some());
}

#[test]
fn partial_derivatives() {
    let r = solved("\\frac{\\partial}{\\partial x}x^{2}y", None);
    assert_eq!(r.result.as_deref(), Some("2xy"));
    assert!(
        r.steps.iter().any(|s| s.note.contains("hold $y$ constant")),
        "{r:?}"
    );
    assert!(
        r.steps.iter().any(|s| s.latex.contains("\\partial")),
        "{r:?}"
    );
    assert_eq!(
        result(
            "\\frac{\\partial^{2}}{\\partial x\\partial y}x^{2}y^{3}",
            None
        ),
        "6xy^{2}"
    );
    assert_eq!(
        result("\\frac{\\partial^2}{\\partial y^2}x^{2}y^{3}", None),
        "6x^{2}y"
    );
    assert_eq!(result("\\frac{d^{2}}{dx^{2}}x^{4}", None), "12x^{2}");
    assert_eq!(
        result("\\nabla\\left(x^{2}+y^{2}z\\right)", None),
        "\\left(2x,2yz,y^{2}\\right)"
    );
    assert_eq!(
        result("x^{2}y+\\sin y", Some("grad")),
        "\\left(2xy,x^{2}+\\cos\\left(y\\right)\\right)"
    );
    assert_eq!(
        result("x^{2}y", Some("differential")),
        "df=2xy\\ dx+x^{2}\\ dy"
    );
    assert_eq!(result("x^{2}y^{3}", Some("diff:y")), "3x^{2}y^{2}");
    // A function from another row.
    let r = run(
        "\\frac{\\partial}{\\partial x}f\\left(x,y\\right)",
        &["f\\left(x,y\\right)=x^{3}y".to_string()],
        None,
    );
    assert_eq!(r.result.as_deref(), Some("3x^{2}y"), "{r:?}");
    // Leibniz form: ∂f/∂x of a defined f is f at its own variables.
    let f = ["f\\left(x,y\\right)=x^{3}y^{2}".to_string()];
    let r = run("\\frac{\\partial f}{\\partial x}", &f, None);
    assert_eq!(r.result.as_deref(), Some("3x^{2}y^{2}"), "{r:?}");
    let r = run("\\frac{\\partial^{2}f}{\\partial x\\partial y}", &f, None);
    assert_eq!(r.result.as_deref(), Some("6x^{2}y"), "{r:?}");
    // An unknown function is a PDE, not a constant.
    let r = run(
        "\\frac{\\partial u}{\\partial t}=\\frac{\\partial^{2}u}{\\partial x^{2}}",
        &[],
        None,
    );
    assert_eq!(r.op, "pde", "{r:?}");
    assert!(r.error.is_none(), "{r:?}");
}

/// Solves `row` with conditions in `others`, expecting `want` exactly.
fn pde(row: &str, others: &[&str], want: &str) {
    let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
    let r = run(row, &others, None);
    assert_eq!(r.op, "pde", "{row}: {r:?}");
    assert_eq!(r.result.as_deref(), Some(want), "{row}: {r:?}");
}

#[test]
fn partial_differential_equations() {
    let heat = "\\frac{\\partial u}{\\partial t}=\\alpha \\frac{\\partial ^2u}{\\partial x^2}";
    pde(
        heat,
        &[],
        "u(x,t)=e^{-\\alpha \\lambda t}\\left(A\\cos\\left(\\sqrt{\\lambda }x\\right)+B\\sin\\left(\\sqrt{\\lambda }x\\right)\\right)",
    );
    let ends = ["u\\left(0,t\\right)=0", "u\\left(1,t\\right)=0"];
    // A start that is already a sum of modes stays a finite sum.
    pde(
        heat,
        &[ends[0], ends[1], "u\\left(x,0\\right)=\\sin\\left(\\pi x\\right)+3\\sin\\left(2\\pi x\\right)"],
        "u(x,t)=e^{-\\alpha \\pi ^{2}t}\\sin\\left(\\pi x\\right)+3e^{-4\\alpha \\pi ^{2}t}\\sin\\left(2\\pi x\\right)",
    );
    pde(
        heat,
        &[ends[0], ends[1], "u\\left(x,0\\right)=x\\left(1-x\\right)"],
        "u(x,t)=\\sum_{n=1}^{\\infty}\\frac{-4\\left(-1\\right)^{n}+4}{n^{3}\\pi ^{3}}e^{-\\alpha n^{2}\\pi ^{2}t}\\sin\\left(n\\pi x\\right)",
    );
    // Ends held at other values: the steady line comes off first.
    pde(
        "u_{t}=ku_{xx}",
        &["u\\left(0,t\\right)=0", "u\\left(1,t\\right)=100", "u\\left(x,0\\right)=0"],
        "u(x,t)=100x+\\sum_{n=1}^{\\infty}\\frac{200\\left(-1\\right)^{n}}{n\\pi }e^{-kn^{2}\\pi ^{2}t}\\sin\\left(n\\pi x\\right)",
    );
    // Insulated ends give a cosine series.
    pde(
        "u_{t}=u_{xx}",
        &["u_{x}\\left(0,t\\right)=0", "u_{x}\\left(\\pi,t\\right)=0", "u\\left(x,0\\right)=x"],
        "u(x,t)=\\frac{\\pi }{2}+\\sum_{n=1}^{\\infty}\\frac{2\\left(-1\\right)^{n}-2}{n^{2}\\pi }e^{-n^{2}t}\\cos\\left(nx\\right)",
    );
    let wave = "\\frac{\\partial^2u}{\\partial t^2}=c^2\\frac{\\partial^2u}{\\partial x^2}";
    pde(
        wave,
        &[],
        "u(x,t)=F\\left(x-ct\\right)+G\\left(x+ct\\right)",
    );
    pde(
        "u_{tt}=4u_{xx}",
        &[
            "u\\left(x,0\\right)=\\sin x",
            "u_{t}\\left(x,0\\right)=\\cos x",
        ],
        "u(x,t)=\\frac{\\sin\\left(x-2t\\right)}{4}+\\frac{3\\sin\\left(x+2t\\right)}{4}",
    );
    pde(
        "u_{tt}=u_{xx}",
        &[
            "u\\left(0,t\\right)=0",
            "u\\left(\\pi,t\\right)=0",
            "u\\left(x,0\\right)=\\sin\\left(2x\\right)",
        ],
        "u(x,t)=\\cos\\left(2t\\right)\\sin\\left(2x\\right)",
    );
    pde(
        "u_{xx}+u_{yy}=0",
        &[],
        "u(x,y)=\\left(A\\cos\\left(kx\\right)+B\\sin\\left(kx\\right)\\right)\\left(Ce^{ky}+De^{-ky}\\right)",
    );
    pde("u_{t}+3u_{x}=0", &[], "u(x,t)=F\\left(x-3t\\right)");
    pde(
        "u_{t}+3u_{x}=0",
        &["u\\left(x,0\\right)=e^{-x^2}"],
        "u(x,t)=e^{-\\left(x-3t\\right)^{2}}",
    );
    // The answer can be added to the graph, and conditions can be ignored.
    let r = run(
        heat,
        &[
            ends[0].into(),
            ends[1].into(),
            "u\\left(x,0\\right)=1".into(),
        ],
        None,
    );
    assert!(r.answer.is_some_and(|a| crate::parse(&a).is_ok()));
    assert!(r.choices.iter().any(|c| c.op == "pde:general"));
    let r = run(heat, &[ends[0].into(), ends[1].into()], Some("pde:general"));
    assert!(r.result.is_some_and(|a| a.contains("\\lambda")));
    // What Solve can't do says so.
    for (row, says) in [
        ("u_{t}=uu_{x}", "linear"),
        ("u_{t}=u_{xx}+x", "homogeneous"),
        ("u_{t}=xu_{xx}", "constants"),
        ("u_{t}=u_{xx}+u_{x}", "beyond"),
    ] {
        let r = run(row, &[], None);
        assert!(
            r.error.as_deref().is_some_and(|e| e.contains(says)),
            "{row}: {r:?}"
        );
    }
    // A derivative of a function a row defines is not a PDE.
    let r = run(
        "\\frac{\\partial f}{\\partial x}",
        &["f\\left(x,y\\right)=x^{2}y".into()],
        None,
    );
    assert_eq!(r.result.as_deref(), Some("2xy"));
}

#[test]
fn pde_rows_in_the_graph() {
    let rows: Vec<String> = [
        "u_{t}=u_{xx}",
        "u\\left(0,t\\right)=0",
        "u\\left(x,0\\right)=x",
        "a=1",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let notes = super::pde::graph_notes(&rows);
    assert!(notes[0]
        .as_deref()
        .is_some_and(|n| n.contains("press Solve")));
    assert!(notes[1].is_some() && notes[2].is_some());
    assert!(notes[3].is_none());
}

#[test]
fn infinite_series_numerically() {
    let r = result("\\sum_{n=1}^{\\infty}\\frac{1}{n^{2}}", None);
    assert_eq!(r, "\\approx 1.64493406685");
    let r = result(
        "\\prod_{n=2}^{\\infty}\\left(1-\\frac{1}{n^{2}}\\right)",
        None,
    );
    assert_eq!(r, "\\approx 0.5");
    assert_eq!(
        result("\\sum_{n=1}^{\\infty}\\frac{1}{\\sqrt{n}}", None),
        "\\text{diverges to }\\infty"
    );
    let r = solved("\\sum_{n=1}^{\\infty}\\sin\\left(n\\right)", None);
    assert_eq!(r.result.as_deref(), Some("\\text{diverges}"));
    assert!(
        r.steps.iter().any(|s| s.note.contains("don't approach 0")),
        "{r:?}"
    );
}

#[test]
fn improper_integrals() {
    assert_eq!(result("\\int_{1}^{\\infty}\\frac{1}{x^{2}}dx", None), "1");
    assert_eq!(result("\\int_{0}^{1}\\frac{1}{\\sqrt{x}}dx", None), "2");
    assert_eq!(
        result("\\int_{1}^{\\infty}\\frac{1}{x}dx", None),
        "\\text{diverges to }\\infty"
    );
    assert_eq!(
        result("\\int_{0}^{2}\\frac{1}{\\left(x-1\\right)^{2}}dx", None),
        "\\text{diverges to }\\infty"
    );
    let r = solved("\\int_{0}^{\\infty}\\sin xdx", None);
    assert_eq!(r.result.as_deref(), Some("\\text{diverges}"));
    assert!(
        r.steps.iter().any(|s| s.note.contains("oscillating")),
        "{r:?}"
    );
    // No antiderivative and no settled area: left to Giac, not called
    // divergent.
    assert!(run("\\int_{0}^{\\infty}\\frac{\\sin x}{x}dx", &[], None)
        .result
        .is_none_or(|r| !r.contains("diverges")));
}

#[test]
fn phase_axes_and_greek_unknowns() {
    // Plotted as y' against y, the point (1, 0) means y = 1, y' = 0 at x = 0.
    let initial = Initial {
        seeds: Some("\\left(1,0\\right)".into()),
        axes: Some([1, 2]),
        ..Initial::default()
    };
    let mut r = run_row("y''=-y", &[], Some("ode"), &initial);
    assert_eq!(r.result.as_deref(), Some("y=\\cos\\left(x\\right)"));
    // Typed in θ and t, the working is written in them too.
    let latex = "\\theta''=-\\theta";
    r = run_row(latex, &[], Some("ode"), &initial);
    in_typed_letters(&mut r, latex);
    assert_eq!(r.result.as_deref(), Some("\\theta =\\cos\\left(t\\right)"));
    assert_eq!(r.answer.as_deref(), Some("y=\\cos\\left(x\\right)"));
    assert!(
        r.steps.iter().all(|s| !s.latex.contains('y')),
        "{:#?}",
        r.steps
    );
    assert_eq!(
        rename_letters("\\text{xy} \\exp\\left(xy\\right)", "\\theta ", true),
        "\\text{xy} \\exp\\left(t\\theta \\right)"
    );
}

#[test]
fn zz_debug_fifth() {
    let defs = convert::Defs::from_rows(&[]);
    let Ok(crate::ast::Statement::Expr(e)) = crate::parse("e^{4(x-2)^{2}}\\ln(2x^{2}-7x+7)") else { panic!() };
    let mut cur = to_sym(&e, &defs).unwrap();
    for k in 0..4 {
        let d = diff::derivative(&cur, "x");
        let n = nice(&d);
        eprintln!("k={} raw(2.3)={} nice(2.3)={}", k+1, d.at("x", 2.3), n.at("x", 2.3));
        let x = expand(&d);
        eprintln!("   expand(2.3)={}", x.at("x", 2.3));
        if (x.at("x",2.3) - d.at("x",2.3)).abs() > 1e-6 * d.at("x",2.3).abs() {
            for t in d.terms() { let xt = expand(&t); if (xt.at("x",2.3)-t.at("x",2.3)).abs() > 1e-6*t.at("x",2.3).abs().max(1.0) { eprintln!("BAD TERM {:?}\n  -> {:?}", t, xt); break; } }
        }
        cur = n;
    }
}
