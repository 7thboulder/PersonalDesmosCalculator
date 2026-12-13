//! Complex letters in Solve: equations in z, numbers written a + bi and
//! re^{iθ}, residues, Laurent series, contour integrals and the
//! Cauchy–Riemann equations.

use graph_expr::symbolic::{self, cplx};

fn solve(latex: &str, op: Option<&str>) -> symbolic::Report {
    cplx::set_complex_letters(cplx::ComplexLetters::default());
    symbolic::run(latex, &[], op)
}

fn result(latex: &str, op: Option<&str>) -> String {
    let r = solve(latex, op);
    assert!(r.error.is_none(), "{latex}: {:?}", r.error);
    r.result.unwrap_or_default()
}

#[test]
fn equations_in_z_have_complex_answers() {
    let r = result("z^2+1=0", None);
    assert!(r.contains("z=i") && r.contains("z=-i"), "{r}");
    // De Moivre: three cube roots, each a + bi then polar.
    let r = result("z^3=8i", None);
    assert!(r.contains("z=\\sqrt{3}+i=2e^{\\frac{\\pi i}{6}}"), "{r}");
    assert!(r.contains("z=-2i"), "{r}");
    let r = result("z^2+(1+i)z+i=0", None);
    assert!(r.contains("z=-i") && r.contains("z=-1"), "{r}");
    // Exponentials and trig: the general answer in k and the principal one.
    let r = result("e^z=1", None);
    assert!(
        r.contains("2\\pi ik") && r.contains("k\\in\\mathbb{Z}"),
        "{r}"
    );
    assert!(r.contains("principal: }z=0"), "{r}");
    let r = result("\\cos z=2", None);
    assert!(
        r.contains("2\\pi k") && r.contains("\\ln\\left(\\sqrt{3}+2\\right)"),
        "{r}"
    );
    let r = result("e^{2z}-3e^z+2=0", None);
    assert!(r.contains("\\ln\\left(2\\right)"), "{r}");
}

#[test]
fn conjugates_and_moduli_split_into_real_and_imaginary_parts() {
    let r = result("z+2\\overline{z}=3+i", None);
    assert!(r.starts_with("z=1-i"), "{r}");
    let r = result("\\left|z\\right|+z=2+i", None);
    assert!(r.starts_with("z=\\frac{3}{4}+i"), "{r}");
    let r = result("\\overline{z}=z^2", None);
    for z in ["z=0", "z=1", "z=-\\frac{1}{2}+\\frac{\\sqrt{3}}{2}i"] {
        assert!(r.contains(z), "{z} in {r}");
    }
}

#[test]
fn numbers_in_rectangular_and_polar_form() {
    assert!(result("(1+i)^{10}", None).starts_with("32i=32e^{\\frac{\\pi i}{2}}"));
    let r = result("i^i", None);
    assert!(r.starts_with("e^{-\\frac{\\pi }{2}}"), "{r}");
    assert!(r.contains("e^{-2\\pi k-\\frac{\\pi }{2}}"), "{r}");
    let r = result("\\sqrt{-4}", None);
    assert!(r.contains("2i") && r.contains("-2i"), "{r}");
}

#[test]
fn residues_and_laurent_series() {
    let r = result("f\\left(z\\right)=\\frac{1}{z^2+1}", None);
    assert!(
        r.contains("\\operatorname{Res}_{z=i}=-\\frac{1}{2}i"),
        "{r}"
    );
    assert_eq!(
        result("\\frac{e^z}{z^3}", None),
        "\\operatorname{Res}_{z=0}=\\frac{1}{2}"
    );
    // An essential singularity: infinitely many negative powers.
    assert_eq!(
        result("z^2e^{\\frac{1}{z}}", None),
        "\\operatorname{Res}_{z=0}=\\frac{1}{6}"
    );
    let r = result("\\frac{\\sin z}{z^4}", Some("laurent:0"));
    assert!(
        r.starts_with("f(z)=\\frac{1}{z^{3}}-\\frac{1}{6z}+\\frac{z}{120}"),
        "{r}"
    );
    // About z = 1, in powers of z − 1 out to the next singular point.
    let r = result("\\frac{1}{z(z-1)^2}", Some("laurent:1"));
    assert!(
        r.starts_with("f(z)=\\frac{1}{\\left(z-1\\right)^{2}}-\\frac{1}{z-1}+1-\\left(z-1\\right)"),
        "{r}"
    );
    assert!(r.contains("0<\\left|z-1\\right|<1"), "{r}");
    assert_eq!(
        result("\\operatorname{Res}_{z=0}\\frac{\\cos z}{z^3}", None),
        "-\\frac{1}{2}"
    );
}

#[test]
fn contour_integrals_by_residues_and_along_paths() {
    let cases = [
        ("\\oint_{\\left|z\\right|=2}\\frac{1}{z^2+1}dz", "0"),
        (
            "\\oint_{\\left|z-i\\right|=1}\\frac{1}{z^2+1}dz",
            "\\pi \\approx 3.1416",
        ),
        (
            "\\oint_{\\left|z\\right|=1}\\frac{e^z}{z^3}dz",
            "\\pi i=\\pi e^{\\frac{\\pi i}{2}}\\approx 3.1416i",
        ),
        (
            "\\oint_{\\left|z\\right|=1}\\overline{z}dz",
            "2\\pi i=2\\pi e^{\\frac{\\pi i}{2}}\\approx 6.2832i",
        ),
        (
            "\\oint_{\\left|z\\right|=4}\\tan z\\ dz",
            "-4\\pi i=4\\pi e^{-\\frac{\\pi i}{2}}\\approx -12.5664i",
        ),
    ];
    for (latex, want) in cases {
        assert_eq!(result(latex, None), want, "{latex}");
    }
    // A path on another row: F(end) − F(start).
    let rows = vec!["C\\left(t\\right)=t+it^2\\left\\{0\\le t\\le 1\\right\\}".to_owned()];
    let r = symbolic::run("\\int_{C}z^2dz", &rows, None);
    assert!(r.result.unwrap().starts_with("-\\frac{2}{3}+\\frac{2}{3}i"));
    // A path through a pole has no integral.
    let r = solve("\\oint_{\\left|z\\right|=1}\\frac{1}{z-1}dz", None);
    assert!(r.error.unwrap().contains("passes through"));
}

#[test]
fn cauchy_riemann() {
    let r = result("e^z", Some("cr"));
    assert!(r.contains("analytic") && r.contains("f'(z)=e^{z}"), "{r}");
    let r = result("\\left|z\\right|^2", Some("cr"));
    assert!(r.contains("only at }z=0"), "{r}");
    let r = result("\\overline{z}", Some("cr"));
    assert!(r.contains("nowhere"), "{r}");
}

#[test]
fn the_menu_chooses_which_letters_are_complex() {
    // x is real unless the menu says otherwise.
    cplx::set_complex_letters(cplx::ComplexLetters::default());
    let r = symbolic::run("x^2+1=0", &[], None);
    assert!(!r.op.starts_with("csolve"), "{:?}", r.op);
    cplx::set_complex_letters(cplx::ComplexLetters::parse("z, w, x", false));
    let r = symbolic::run("x^2+1=0", &[], None);
    assert_eq!(r.op, "csolve:x");
    cplx::set_complex_letters(cplx::ComplexLetters::parse("", true));
    let r = symbolic::run("s^2=-9", &[], None);
    assert!(r.result.unwrap().contains("s=3i"));
    // {z∈ℝ} keeps z real, and w∈ℂ makes w complex.
    cplx::set_complex_letters(cplx::ComplexLetters::default());
    let r = symbolic::run("z^2+1=0\\left\\{z\\in\\mathbb{R}\\right\\}", &[], None);
    assert!(!r.op.starts_with("csolve"), "{:?}", r.op);
    let r = symbolic::run("u^2=-4,u\\in\\mathbb{C}", &[], None);
    assert_eq!(r.op, "csolve:u");
    assert!(r.result.unwrap().contains("u=2i"));
    // A bar over a complex letter is its conjugate, over any other a name.
    assert!(cplx::is_complex("z") && !cplx::is_complex("x"));
}
