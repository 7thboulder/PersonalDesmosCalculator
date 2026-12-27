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
    assert_eq!(result("\\frac{1}{2}+\\frac{1}{3}", None), "\\frac{5}{6}");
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
    assert_eq!(result("\\int_{0}^{1}x^{2}dx", None), "\\frac{1}{3}");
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
        "y=\\frac{e^{x}}{C+e^{x}}"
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
        "\\frac{x\\sqrt{1-x^{2}}+\\arcsin\\left(x\\right)}{2}+C"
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
    // The Gaussian has no elementary antiderivative, so Solve gives it
    // with erf.
    assert_eq!(
        result("\\int e^{-x^2}dx", None),
        "\\frac{\\sqrt{\\pi }\\operatorname{erf}\\left(x\\right)}{2}+C"
    );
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
        // Exact forms (1 − γ, π²/6) come with ≈ and the decimal.
        let shown = r.rsplit("\\approx").next().unwrap();
        let shown = if shown == "\\frac{1}{12}" {
            "0.08333333333333333"
        } else {
            shown
        };
        let got: f64 = shown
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
        "u(x,t)=\\sum_{n=1}^{\\infty}\\frac{4-4\\left(-1\\right)^{n}}{n^{3}\\pi ^{3}}e^{-\\alpha n^{2}\\pi ^{2}t}\\sin\\left(n\\pi x\\right)",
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

// ---- Weekly daily-problem regressions (week of 2026-11-25) ----------------------

/// Solves `row` with `others` in scope: the result, and the steps' notes.
fn with_rows(row: &str, others: &[&str]) -> (String, Vec<String>) {
    let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
    let r = run(row, &others, None);
    assert!(r.error.is_none(), "{row}: {:?}\n{:#?}", r.error, r.steps);
    let notes = r.steps.iter().map(|s| s.note.clone()).collect();
    (r.result.unwrap(), notes)
}

fn value_of(result: &str) -> f64 {
    let exact = result.split("\\approx").next().unwrap().trim();
    let Ok(crate::ast::Statement::Expr(e)) = crate::parse(exact) else {
        panic!("{result}")
    };
    to_sym(&e, &convert::Defs::from_rows(&[])).unwrap().value()
}

#[test]
fn derivative_at_a_number_differentiates_first() {
    // f'(1) used to differentiate the constant f(1) and give 0.
    let (r, notes) = with_rows("f''(1)", &["f(x)=\\frac{\\ln(5x-1)}{5x}"]);
    assert_eq!(
        r,
        "\\frac{64\\ln\\left(2\\right)-65}{80}\\approx -0.257982255552"
    );
    assert!(
        notes.iter().any(|n| n.contains("Differentiate $f$ first")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n == "Checked numerically"),
        "{notes:?}"
    );
    // The site writes the bottom with \dots.
    let (r, _) = with_rows("f'(1)", &["f(x)=\\frac{x^3+x^2+x+1}{x^9+x^8+\\dots+x+1}"]);
    assert_eq!(r, "-\\frac{6}{5}");
    let (r, _) = with_rows(
        "f'\\left(\\frac{1+\\sqrt{5}}{2}\\right)",
        &["f(x)=x^{2}-x-1"],
    );
    assert_eq!(r, "\\sqrt{5}\\approx 2.2360679775");
    let (r, _) = with_rows(
        "f'(e)",
        &["f(x)=\\left(\\frac{(x\\ln(x))^{2}}{e^{x-e}}\\right)^{4}"],
    );
    let e = std::f64::consts::E;
    assert!(
        (value_of(&r) - 4.0 * (4.0 - e) * e.powi(7)).abs() < 1e-6,
        "{r}"
    );
    // Similar ones.
    assert_eq!(with_rows("g'(0)", &["g(x)=\\frac{e^{2x}}{1+x}"]).0, "1");
    assert_eq!(
        with_rows("h'''(\\pi)", &["h(x)=x\\sin x"]).0,
        "\\pi \\approx 3.14159265359"
    );
}

#[test]
fn higher_derivatives_at_a_point() {
    let f = "f(x)=e^{4(x-2)^{2}}\\ln(2x^{2}-7x+7)";
    assert_eq!(with_rows("f^{(5)}(2)", &[f]).0, "424");
    assert_eq!(with_rows("f'''''(2)", &[f]).0, "424");
    // d⁵/dx⁵ written out must still be the fifth derivative at every x.
    let (d5, _) = with_rows("\\frac{d^{5}}{dx^{5}}f(x)", &[f]);
    let row = format!("g(x)={d5}");
    assert_eq!(with_rows("g(2)", &[&row]).0, "424");
    // Thousands of derivatives by the pattern for sin and cos.
    let sc = "f(x)=\\sin(x)\\cos(x)";
    let (r, _) = with_rows(
        "\\frac{f^{(2027)}\\left(\\frac{\\pi}{12}\\right)}{2^{2025}}",
        &[sc],
    );
    assert_eq!(r, "-\\sqrt{3}\\approx -1.73205080757");
    let (r, notes) = with_rows("f^{(2027)}\\left(\\frac{\\pi}{12}\\right)", &[sc]);
    assert_eq!(r, "-2^{2025}\\sqrt{3}");
    assert!(
        notes.iter().any(|n| n.contains("product-to-sum")),
        "{notes:?}"
    );
    assert!(with_rows("g^{(100)}(0)", &["g(x)=e^{3x}+x^{5}"])
        .0
        .starts_with("3^{100}\\approx"));
    let (r, notes) = with_rows("f'\\left(\\frac{\\pi}{12}\\right)", &[sc]);
    assert_eq!(r, "\\frac{\\sqrt{3}}{2}\\approx 0.866025403784");
    assert!(
        notes.iter().any(|n| n.contains("exact values")),
        "{notes:?}"
    );
}

#[test]
fn recursive_polynomial_families() {
    let rows = ["P_0(x)=1", "P_1(x)=x", "P_{n+1}(x)=2xP_n(x)-P_{n-1}(x)"];
    assert_eq!(with_rows("P_{17}''(1)", &rows).0, "27744");
    assert_eq!(with_rows("P_{4}(x)", &rows).0, "8x^{4}-8x^{2}+1");
    // Laguerre, with the index in the coefficients.
    let laguerre = [
        "L_0(x)=1",
        "L_1(x)=1-x",
        "L_{n}(x)=\\frac{(2n-1-x)L_{n-1}(x)-(n-1)L_{n-2}(x)}{n}",
    ];
    assert_eq!(
        with_rows("L_{3}(x)", &laguerre).0,
        "\\frac{-x^{3}+9x^{2}-18x+6}{6}"
    );
}

#[test]
fn geometric_series_inside_integrals() {
    let (r, notes) = with_rows(
        "\\int_{\\frac{\\pi}{6}}^{\\frac{\\pi}{3}}\\sum_{n=1}^{\\infty}\\left(\\sin^{4n-2}(x)+\\cos^{4n}(x)\\right)dx",
        &[],
    );
    assert_eq!(r, "\\frac{4\\sqrt{3}-\\pi }{6}\\approx 0.631101762781");
    assert!(notes.iter().any(|n| n.contains("geometric")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("\\tan x")), "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("arctangents")), "{notes:?}");
    // Similar: Σ xⁿ = x/(1 − x) inside an integral.
    let (r, _) = with_rows("\\int_{0}^{\\frac{1}{2}}\\sum_{n=1}^{\\infty}x^{n}dx", &[]);
    assert!((value_of(&r) - (2f64.ln() - 0.5)).abs() < 1e-12, "{r}");
}

#[test]
fn real_and_imaginary_parts() {
    let g = "g(x)=\\operatorname{real}\\left(\\frac{e^{(1+i)x^{2}}}{x+i}\\right)";
    let (r, notes) = with_rows("g'(1)", &[g]);
    assert_eq!(
        r,
        "2e\\cos\\left(1\\right)-\\frac{e\\sin\\left(1\\right)}{2}\\approx 1.79371023624"
    );
    assert!(
        notes.iter().any(|n| n.contains("imaginary parts")),
        "{notes:?}"
    );
    assert_eq!(
        with_rows("\\operatorname{imag}\\left((2+3i)^{2}\\right)", &[]).0,
        "12"
    );
    assert_eq!(
        with_rows("\\operatorname{real}\\left(\\frac{1}{x+i}\\right)", &[]).0,
        "\\frac{x}{x^{2}+1}"
    );
}

#[test]
fn modulus_argument_and_conjugate() {
    let (r, notes) = with_rows("\\left|\\frac{3+4i}{1-i}\\right|", &[]);
    assert!(r.starts_with("\\frac{5\\sqrt{2}}{2}"), "{r}");
    assert!(notes.iter().any(|n| n.contains("modulus")), "{notes:?}");
    assert_eq!(
        with_rows("\\left|x+iy\\right|", &[]).0,
        "\\sqrt{x^{2}+y^{2}}"
    );
    for (z, want) in [
        ("1+i", "\\frac{\\pi }{4}"),
        ("-1-\\sqrt{3}i", "-\\frac{2\\pi }{3}"),
        ("-2", "\\pi "),
        ("-3i", "-\\frac{\\pi }{2}"),
    ] {
        let (r, notes) = with_rows(&format!("\\arg\\left({z}\\right)"), &[]);
        assert!(r.starts_with(want), "arg({z}) = {r}");
        assert!(notes.iter().any(|n| n.contains("arg")), "{notes:?}");
    }
    // The quadrant of x + i depends on the sign of x.
    let r = run("\\operatorname{Arg}\\left(x+i\\right)", &[], None);
    assert!(r.error.is_some_and(|e| e.contains("quadrant")));
    assert_eq!(
        with_rows("\\overline{e^{i\\theta}}", &[]).0,
        "\\cos\\left(\\theta \\right)-i\\sin\\left(\\theta \\right)"
    );
    assert_eq!(
        with_rows(
            "\\operatorname{Re}\\left(\\frac{1}{x+i}\\right)+\\Im \\left(2+i\\right)",
            &[]
        )
        .0,
        "\\frac{x}{x^{2}+1}+1"
    );
}

#[test]
fn native_integrals_from_the_week() {
    // u = x^π, then arctan.
    let (r, notes) = with_rows("\\int_{0}^{1}\\frac{x^{\\pi-1}}{x^{2\\pi}+1}dx", &[]);
    assert_eq!(r, "\\frac{1}{4}");
    assert!(
        notes.iter().any(|n| n.contains("u = x^{\\pi }")),
        "{notes:?}"
    );
    // Even symmetry, then u = x².
    let (r, notes) = with_rows(
        "\\int_{-\\infty}^{\\infty}\\frac{\\sqrt{x^{2}}}{x^{4}+1}dx",
        &[],
    );
    assert_eq!(r, "\\frac{\\pi }{2}\\approx 1.57079632679");
    assert!(notes.iter().any(|n| n.contains("even")), "{notes:?}");
    // Odd over symmetric bounds.
    assert_eq!(with_rows("\\int_{-2}^{2}x^{3}\\cos(x)dx", &[]).0, "0");
    // Final answers start with a positive term.
    assert_eq!(
        with_rows(
            "\\int_{0}^{\\frac{\\pi}{2}}\\left(\\sin(x)-\\frac{2x}{\\pi}\\right)dx",
            &[]
        )
        .0,
        "1-\\frac{\\pi }{4}\\approx 0.214601836603"
    );
}

#[test]
fn restrictions_and_exact_trig_roots() {
    let (r, notes) = with_rows(
        "f'(x)=0\\left\\{\\frac{\\pi}{2}\\le x\\le\\pi\\right\\}",
        &["f(x)=\\sin(x)+\\cos(2x)"],
    );
    assert_eq!(
        r,
        "x=\\frac{\\pi }{2}\\approx 1.57079632679\\quad\\text{or}\\quad x=\\pi -\\arcsin\\left(\\frac{1}{4}\\right)\\approx 2.88891239845"
    );
    assert!(
        notes.iter().any(|n| n.contains("double-angle")),
        "{notes:?}"
    );
    let (r, _) = with_rows(
        "f'(x)=0\\left\\{0<x<\\frac{\\pi}{2}\\right\\}",
        &["f(x)=\\frac{(\\cos(x)-\\sin(x))(\\sin(x)-\\cos(x+\\pi))}{\\sin(2x+6\\pi)}+\\tan(x)"],
    );
    assert_eq!(r, "x=\\frac{\\pi }{4}\\approx 0.785398163397");
    let (r, _) = with_rows("\\sin(2x)=\\cos(x)\\left\\{0\\le x\\le\\pi\\right\\}", &[]);
    assert_eq!(r.matches("x=").count(), 3, "{r}");
}

#[test]
fn simpler_final_forms() {
    assert_eq!(with_rows("\\frac{\\ln 4}{\\ln 2}", &[]).0, "2");
    assert_eq!(
        with_rows("\\sqrt{2}\\sqrt{6}", &[]).0,
        "2\\sqrt{3}\\approx 3.46410161514"
    );
    assert_eq!(
        with_rows("\\sqrt{\\frac{1}{\\pi^{2}}}", &[]).0,
        "\\frac{1}{\\pi }\\approx 0.318309886184"
    );
    let (r, _) = with_rows("e^{-2\\ln(\\frac{1+\\sqrt{5}}{2})+2\\ln 2-1}-1", &[]);
    assert!(!r.contains("\\ln"), "{r}");
}

#[test]
fn logs_of_roots_are_tidied() {
    let mut st = Steps::new();
    let Ok(crate::ast::Statement::Expr(e)) = crate::parse(
        "1-\\frac{2\\sqrt{2}-\\ln\\left(\\frac{\\sqrt{2}+1}{\\sqrt{2}-1}\\right)}{2\\sqrt{2}}",
    ) else {
        panic!()
    };
    let s = to_sym(&e, &convert::Defs::from_rows(&[])).unwrap();
    let out = tidy::final_form(&nice(&s), &mut st);
    assert_eq!(
        latex(&out),
        "\\frac{\\sqrt{2}\\ln\\left(\\sqrt{2}+1\\right)}{2}"
    );
    assert!(st
        .into_steps()
        .iter()
        .any(|s| s.note.contains("as a square")));
}

// ---- Simplest form (thread "Simplify every Solve answer fully") ---------------

/// The exact part of a result, without spaces.
fn exact_part(result: &str) -> String {
    result
        .split("\\approx")
        .next()
        .unwrap()
        .trim()
        .replace(' ', "")
}

#[test]
fn answers_come_out_in_simplest_form() {
    let cases = [
        // Logs combined into one.
        ("\\int_{\\ln5}^{\\ln12}\\sqrt{e^x+4}dx", None, "2+2\\ln\\left(\\frac{5}{3}\\right)"),
        ("\\int_{1}^{2}\\frac{1}{x\\left(x+1\\right)}dx", None, "\\ln\\left(\\frac{4}{3}\\right)"),
        // A common factor cancelled, then the denominator rationalized.
        (
            "\\frac{2\\sqrt{2}e^{\\frac{\\sqrt{2}}{2}}+2e^{\\frac{\\sqrt{2}}{2}}}{2\\left(e^{\\frac{\\sqrt{2}}{2}}-\\sqrt{2}e^{\\frac{\\sqrt{2}}{2}}\\right)}",
            Some("simplify"),
            "-2\\sqrt{2}-3",
        ),
        // 1/tan(π/2) is cot(π/2) = 0.
        ("e^{\\frac{\\pi}{2}-\\frac{1}{\\tan\\left(\\frac{\\pi}{2}\\right)}+1}", Some("simplify"), "e^{\\frac{\\pi}{2}+1}"),
        // An inverse function of a function value.
        ("\\operatorname{arccosh}\\left(\\frac{e}{2}+\\frac{1}{2e}\\right)", Some("simplify"), "1"),
        // Γ kept exact, and paired by the reflection formula.
        (
            "\\Gamma\\left(\\frac{1}{4}\\right)\\Gamma\\left(\\frac{3}{4}\\right)",
            Some("simplify"),
            "\\sqrt{2}\\pi",
        ),
        ("\\Gamma\\left(\\frac{7}{2}\\right)", Some("simplify"), "\\frac{15\\sqrt{\\pi}}{8}"),
        ("\\psi\\left(1\\right)", Some("simplify"), "-\\gamma"),
        ("\\zeta\\left(4\\right)", Some("simplify"), "\\frac{\\pi^{4}}{90}"),
        // Exponentials shared by the top and bottom.
        ("\\frac{1+e^{t}+e^{2t}}{1+e^{-t}+e^{-2t}}", Some("simplify"), "e^{2t}"),
        // A substitution that needs sin 2x = 2 sin x cos x.
        ("\\int_0^{\\frac{\\pi}{2}}e^{\\sin^2x}\\sin2xdx", None, "e-1"),
        // u = √(e^{2x} − 1).
        ("\\int_0^{\\ln\\sqrt{2}}\\frac{1}{\\sqrt{e^{2x}-1}}dx", None, "\\frac{\\pi}{4}"),
        // A continuous antiderivative at a bad point of the integrand.
        (
            "\\int_{0}^{\\frac{1}{4}}\\left(\\frac{e^{1+\\sqrt{x}}}{2\\sqrt{x}}-e^{1+\\sqrt{x}}\\right)dx",
            None,
            "2e^{\\frac{3}{2}}-3e",
        ),
        // A numeric value recognized as a known constant.
        ("\\int_0^1\\frac{\\ln\\left(1+x\\right)^2}{x}dx", None, "\\frac{\\zeta\\left(3\\right)}{4}"),
    ];
    for (row, op, want) in cases {
        let r = run(row, &[], op);
        let got = exact_part(
            r.result
                .as_deref()
                .unwrap_or_else(|| panic!("{row}: {:?}", r.error)),
        );
        assert_eq!(got, want.replace(' ', ""), "{row}\n{:#?}", r.steps);
    }
    // Fractions and whole numbers have no ≈; other exact answers do.
    assert_eq!(
        run("\\int_0^1x^2dx", &[], None).result.as_deref(),
        Some("\\frac{1}{3}")
    );
    assert!(run("\\int_0^1e^xdx", &[], None)
        .result
        .unwrap()
        .contains("\\approx"));
}

#[test]
fn simplification_shows_each_rule() {
    let r = run("\\int_{\\ln5}^{\\ln12}\\sqrt{e^x+4}dx", &[], None);
    assert!(
        r.steps
            .iter()
            .any(|s| s.note.starts_with("Combine the logs into one")),
        "{:#?}",
        r.steps
    );
    // The problem is simplified before it is worked on.
    let r = run("\\int_0^\\infty\\frac{x^5-1}{x-1}e^{-x^2}dx", &[], None);
    assert!(
        r.steps[0].note.starts_with("Simplify the integrand first"),
        "{:#?}",
        r.steps
    );
    assert!(
        r.steps[1]
            .note
            .starts_with("Cancel the common factor $x-1$"),
        "{:#?}",
        r.steps
    );
    // Exact answers never turn into decimals.
    let r = run("\\frac{\\Gamma\\left(\\frac{1}{4}\\right)\\sqrt{\\pi}}{\\Gamma\\left(\\frac{3}{4}\\right)}", &[], Some("simplify"));
    assert!(!exact_part(&r.result.unwrap()).contains('.'));
}

/// Polishes `result` as the answer of `op`, as the app does to every Solve.
fn polished_as(op: &str, result: &str) -> Report {
    let mut r = Report {
        op: op.into(),
        result: Some(result.into()),
        answer: Some(result.into()),
        ..Default::default()
    };
    polish(&mut r, &[]);
    r
}

#[test]
fn polish_keeps_factored_answers() {
    // Rust's own Factor: the product is not multiplied back out.
    for (input, factored) in [
        ("x^2-5x+6", "\\left(x-2\\right)\\left(x-3\\right)"),
        ("x^3-1", "\\left(x^{2}+x+1\\right)\\left(x-1\\right)"),
        ("x^4-2x^2+1", "\\left(x-1\\right)^{2}\\left(x+1\\right)^{2}"),
    ] {
        let mut r = run(input, &[], Some("factor"));
        polish(&mut r, &[]);
        assert_eq!(r.result.as_deref(), Some(factored), "{input}");
        let last = r.steps.last().unwrap();
        assert_eq!(last.latex, factored, "{input}: {:?}", r.steps);
    }
    // Giac's Factor, as its answer comes back.
    for factored in [
        "x\\left(x-\\sqrt{2}\\right)\\left(x+\\sqrt{2}\\right)",
        "\\left(x-\\sqrt{2}\\right)\\left(x+\\sqrt{2}\\right)\\left(x^{2}+2\\right)",
        "\\frac{x-1}{x+2}",
    ] {
        let r = polished_as("giac:factor", factored);
        assert_eq!(r.result.as_deref(), Some(factored));
    }
}

#[test]
fn polish_keeps_partial_fractions() {
    for (giac, kept) in [
        (
            "\\frac{\\frac{1}{2}}{x-1}-\\frac{\\frac{1}{2}}{x+1}",
            "\\frac{1}{2\\left(x-1\\right)}-\\frac{1}{2\\left(x+1\\right)}",
        ),
        (
            "x+3+\\frac{9}{x-2}-\\frac{2}{x-1}",
            "x+3+\\frac{9}{x-2}-\\frac{2}{x-1}",
        ),
        (
            "\\frac{1}{x}-\\frac{x}{x^{2}+1}",
            "\\frac{1}{x}-\\frac{x}{x^{2}+1}",
        ),
    ] {
        let r = polished_as("giac:partfrac", giac);
        let result = r.result.unwrap();
        assert_eq!(result, kept);
        // Every step still shows the answer as separate fractions.
        for s in &r.steps {
            assert!(
                s.latex.matches("\\frac").count() >= 2 || !s.latex.contains("\\frac"),
                "{s:?}"
            );
        }
    }
}

#[test]
fn polish_keeps_expanded_answers() {
    let r = polished_as("giac:expand", "x^{2}-5x+6");
    assert_eq!(r.result.as_deref(), Some("x^{2}-5x+6"));
    let r = polished_as("expand", "x^{3}-3x^{2}+3x-1");
    assert_eq!(r.result.as_deref(), Some("x^{3}-3x^{2}+3x-1"));
    // Anything else still gets the shorter of factored and expanded.
    let r = polished_as("simplify", "\\left(x-2\\right)\\left(x-3\\right)");
    assert_eq!(r.result.as_deref(), Some("x^{2}-5x+6"));
}

#[test]
fn derivative_at_a_removable_point_is_its_limit() {
    // f′(−1) of the Li₂ geometric series is 0/0 once simplified.
    let f = "f\\left(x\\right)=\\sum_{n=1}^{\\infty}\\left(\\operatorname{Li}_{2}\\left(\\frac{1+x}{1-x}\\right)-\\operatorname{Li}_{2}\\left(\\frac{1}{1-x}\\right)\\right)^{n}";
    let (r, notes) = with_rows("f'\\left(-1\\right)", &[f]);
    assert!(
        r.starts_with("\\frac{72-72\\ln\\left(2\\right)}{\\left(\\pi ^{2}-6\\ln^{2}\\left(2\\right)+12\\right)^{2}}"),
        "{r}"
    );
    assert!(notes.iter().any(|n| n.contains("L'Hôpital")), "{notes:?}");
    assert!((value_of(&r) - 0.0612851303672).abs() < 1e-9, "{r}");
    // Inside a sum, through the tower's Lambert W form: 1 + 2.
    let w =
        "f\\left(x\\right)=-\\frac{W\\left(-\\ln\\left(x\\right)\\right)}{\\ln\\left(x\\right)}";
    assert_eq!(
        with_rows("f'\\left(1\\right)+f''\\left(1\\right)", &[w]).0,
        "3"
    );
}

#[test]
fn telescoping_arctan_sums() {
    for (sum, want) in [
        (
            "\\sum_{n=1}^{\\infty}\\arctan\\left(\\frac{1}{n^{2}+n+1}\\right)",
            "\\frac{\\pi }{4}",
        ),
        (
            "\\sum_{n=1}^{\\infty}\\arctan\\left(\\frac{1}{2n^{2}}\\right)",
            "\\frac{\\pi }{4}",
        ),
        (
            "\\sum_{n=0}^{\\infty}\\arctan\\left(\\frac{1}{n^{2}+n+1}\\right)",
            "\\frac{\\pi }{2}",
        ),
    ] {
        let (r, notes) = with_rows(sum, &[]);
        assert!(r.starts_with(want), "{sum}: {r}");
        assert!(notes.iter().any(|n| n.contains("telescopes")), "{notes:?}");
    }
}

#[test]
fn conditions_typed_as_rows() {
    use super::feed::conditions_for;
    let rows = |r: &[&str]| r.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    // y(0) and y'(0) on rows of their own are the starting point.
    let (i, used) = conditions_for(
        "y''+y=0",
        &rows(&["y\\left(0\\right)=1", "y'\\left(0\\right)=2", "a=3"]),
    )
    .unwrap();
    assert_eq!(i.seeds.as_deref(), Some("\\left(0,1\\right)"));
    assert_eq!(i.derivs, ["2"]);
    assert_eq!(used.len(), 2);
    // Several on one row, sides either way round, other letters.
    let (i, _) = conditions_for("x''=-9x", &rows(&["1=x(0), x'(0)=0"])).unwrap();
    assert_eq!(i.seeds.as_deref(), Some("\\left(0,1\\right)"));
    assert_eq!(i.derivs, ["0"]);
    // Values at two points are boundary conditions.
    let (i, _) = conditions_for("y''+y=0", &rows(&["y(0)=0", "y(\\frac{\\pi}{2})=2"])).unwrap();
    assert!(i.seeds.is_none());
    assert_eq!(i.at.len(), 2);
    let r = run_row("y''+y=0", &[], Some("ode"), &i);
    assert_eq!(r.result.as_deref(), Some("y=2\\sin\\left(x\\right)"));
    // Letters as points, and fewer conditions than constants.
    let solve = |ode: &str, r: &[&str]| {
        let (i, _) = conditions_for(ode, &rows(r)).unwrap();
        run_row(ode, &[], Some("ode"), &i).result.unwrap()
    };
    assert_eq!(
        solve("y''+y=0", &["y(0)=0"]),
        "y=C_{2}\\sin\\left(x\\right)"
    );
    assert_eq!(
        solve("y''+y=0", &["y(0)=0", "y(\\pi)=0"]),
        "y=C_{2}\\sin\\left(x\\right)"
    );
    // Conditions all 0: nonzero solutions only for some λ (eigenvalues).
    assert_eq!(
        solve("y''+\\lambda y=0", &["y(0)=0", "y(L)=0"]),
        "y=C_{2}\\sin\\left(\\frac{\\pi nx}{L}\\right)"
    );
    assert_eq!(
        solve("y''+k^2y=0", &["y(0)=0", "y(L)=0"]),
        "y=C_{2}\\sin\\left(\\frac{\\pi nx}{L}\\right)"
    );
    // Not a condition: x in the value, or not an equation.
    assert!(conditions_for("y'=y", &rows(&["y(0)=x", "y(1)"])).is_none());
    // Not a differential equation.
    assert!(conditions_for("y=x^2", &rows(&["y(0)=1"])).is_none());
}

#[test]
fn zigzag_integrals_split_at_corners() {
    // Daily 12-23: arccos(cos x) is x, then 2π − x.
    let r = solved(
        "\\int_{0}^{2\\pi}\\cos^{-1}\\left(\\cos\\left(x\\right)\\right)dx",
        None,
    );
    assert!(
        r.result.as_deref().unwrap_or("").starts_with("\\pi ^{2}"),
        "{r:?}"
    );
    assert!(r.steps.iter().any(|s| s.note.contains("zigzag")), "{r:?}");
    let r = solved(
        "\\int_{0}^{3\\pi}x\\arcsin\\left(\\sin\\left(x\\right)\\right)dx",
        None,
    );
    assert!(
        r.result
            .as_deref()
            .unwrap_or("")
            .starts_with("\\frac{3\\pi ^{3}}{8}"),
        "{r:?}"
    );
    let r = solved(
        "\\int_{0}^{5}\\arctan\\left(\\tan\\left(x\\right)\\right)dx",
        None,
    );
    assert!(r.steps.iter().any(|s| s.note.contains("sawtooth")), "{r:?}");
}

#[test]
fn equation_pairs_by_substitution() {
    let r = solved("xy=6,x+y=5", None);
    assert_eq!(
        r.result.as_deref(),
        Some("x=2,\\ y=3\\quad\\text{or}\\quad x=3,\\ y=2"),
        "{r:?}"
    );
    assert!(r
        .steps
        .iter()
        .any(|s| s.note.contains("into the other equation")));
}
