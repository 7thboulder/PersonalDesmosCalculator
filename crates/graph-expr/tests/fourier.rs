//! Fourier transforms worked by rules: the table, pieces and steps, shifts,
//! modulation, duality and partial fractions, the inverse, the cosine and
//! sine transforms, and the Hilbert transform. Each answer is checked
//! numerically by Solve itself, so the last step must say so.

use graph_expr::symbolic;

fn solve(latex: &str, op: &str) -> symbolic::Report {
    symbolic::set_test_budget(30_000);
    symbolic::run(latex, &[], Some(op))
}

/// The result, which must have passed Solve's numeric check when `checked`.
fn result(latex: &str, op: &str, checked: bool) -> String {
    let r = solve(latex, op);
    assert!(r.error.is_none(), "{latex}: {:?}", r.error);
    if checked {
        let last = r.steps.last().map(|s| s.note.clone()).unwrap_or_default();
        assert_eq!(last, "Checked numerically", "{latex}: {:?}", r.result);
    }
    r.result.unwrap_or_default()
}

#[test]
fn table_entries() {
    let r = result("e^{-\\left|x\\right|}", "fourier:x", true);
    assert!(r.ends_with("=\\frac{2}{\\omega ^{2}+1}"), "{r}");
    let r = result("e^{-x^{2}}", "fourier:x", true);
    assert!(
        r.contains("\\sqrt{\\pi }") && r.contains("\\frac{\\omega ^{2}}{4}"),
        "{r}"
    );
    let r = result("\\frac{1}{x^{2}+1}", "fourier:x", true);
    assert!(
        r.ends_with("=\\frac{\\pi }{e^{\\left|\\omega \\right|}}"),
        "{r}"
    );
    result("\\frac{1}{\\cosh\\left(x\\right)}", "fourier:x", true);
    result("xe^{-x^{2}}", "fourier:x", true);
    result("x^{2}e^{-\\left|x\\right|}", "fourier:x", true);
    result("\\frac{1}{\\left(x^{2}+1\\right)^{2}}", "fourier:x", true);
    result("\\frac{1}{x^{2}+2x+5}", "fourier:x", true);
    result(
        "e^{-\\left|x\\right|}\\cos\\left(2x\\right)",
        "fourier:x",
        true,
    );
}

#[test]
fn pieces_steps_and_impulses() {
    let r = result("\\left\\{-1<x<1:1,0\\right\\}", "fourier:x", true);
    assert!(
        r.ends_with("=\\frac{2\\sin\\left(\\omega \\right)}{\\omega }"),
        "{r}"
    );
    let r = result("e^{-2x}u\\left(x\\right)", "fourier:x", true);
    assert!(r.contains("\\frac{1}{i\\omega +2}"), "{r}");
    let r = result("\\delta\\left(x-2\\right)", "fourier:x", true);
    assert!(r.ends_with("e^{-2i\\omega }"), "{r}");
    // Generalized functions: δ in the answer, no numeric check.
    let r = result("\\cos\\left(3x\\right)", "fourier:x", false);
    assert!(
        r.contains("\\pi \\delta\\left(\\omega -3\\right)")
            && r.contains("\\delta\\left(\\omega +3\\right)"),
        "{r}"
    );
    let r = result("1", "fourier:x", false);
    assert!(r.ends_with("2\\pi \\delta\\left(\\omega \\right)"), "{r}");
    let r = result("u\\left(x\\right)", "fourier:x", false);
    assert!(r.contains("\\pi \\delta\\left(\\omega \\right)"), "{r}");
}

#[test]
fn inverse_transforms() {
    let r = result("\\frac{2}{1+\\omega^{2}}", "ifourier:omega", true);
    assert!(r.ends_with("=e^{-\\left|x\\right|}"), "{r}");
    let r = result(
        "\\frac{1}{\\left(1+i\\omega\\right)\\left(2+i\\omega\\right)}",
        "ifourier:omega",
        true,
    );
    assert!(r.contains("u\\left(x\\right)"), "{r}");
    let r = solve("\\frac{1}{2+i\\omega}", "ifourier:omega");
    assert_eq!(
        r.answer.as_deref(),
        Some("\\left\\{x\\ge0:e^{-2x},0\\right\\}")
    );
    result("e^{-\\omega^{2}}", "ifourier:omega", true);
    let r = result("\\pi e^{-\\left|\\omega\\right|}", "ifourier:omega", true);
    assert!(r.ends_with("=\\frac{1}{x^{2}+1}"), "{r}");
}

#[test]
fn cosine_sine_and_hilbert() {
    let r = result("e^{-2x}", "fcos:x", true);
    assert!(r.ends_with("=\\frac{2}{\\omega ^{2}+4}"), "{r}");
    let r = result("e^{-2x}", "fsin:x", true);
    assert!(r.ends_with("=\\frac{\\omega }{\\omega ^{2}+4}"), "{r}");
    result("\\frac{1}{x^{2}+1}", "fcos:x", true);
    result("\\frac{2}{4+\\omega^{2}}", "ifcos:omega", true);
    let r = result("\\frac{1}{x^{2}+1}", "hilbert:x", true);
    assert!(r.ends_with("=\\frac{x}{x^{2}+1}"), "{r}");
    result("\\frac{1}{x^{2}+2x+2}", "hilbert:x", true);
    let r = result("\\cos\\left(2x\\right)", "hilbert:x", false);
    assert!(r.ends_with("=\\sin\\left(2x\\right)"), "{r}");
}

#[test]
fn offered_on_expressions() {
    let r = symbolic::run("e^{-x^{2}}", &[], None);
    assert!(r.choices.iter().any(|c| c.op == "fourier:x"));
    let r = symbolic::run("\\frac{1}{\\omega^{2}+1}", &[], None);
    assert!(r.choices.iter().any(|c| c.op == "ifourier:omega"));
    // A step typed with braces, which Solve's own reading can't take.
    let r = symbolic::run("\\left\\{x\\ge0:e^{-x},0\\right\\}", &[], None);
    assert_eq!(r.op, "fourier:x");
    assert!(r.error.is_none(), "{:?}", r.error);
}
