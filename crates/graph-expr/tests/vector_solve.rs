//! Vectors and multivariable calculus in Solve: products in the form the
//! vectors were typed, fields, Jacobians and Hessians, Lagrange
//! multipliers, and line and flux integrals checked by a second method.

use graph_expr::symbolic;

fn rows(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn solve(latex: &str, others: &[&str], op: Option<&str>) -> symbolic::Report {
    symbolic::run(latex, &rows(others), op)
}

fn result(latex: &str, others: &[&str], op: Option<&str>) -> String {
    let r = solve(latex, others, op);
    assert!(r.error.is_none(), "{latex}: {:?}", r.error);
    r.result.unwrap_or_default()
}

fn steps(r: &symbolic::Report) -> String {
    r.steps
        .iter()
        .map(|s| format!("{} | {}", s.note, s.latex))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn products_come_back_in_the_typed_form() {
    assert_eq!(
        result("(1,2,3)\\times(4,5,6)", &[], None),
        "\\left(-3,6,-3\\right)"
    );
    assert_eq!(
        result(
            "\\left\\langle 1,2,3\\right\\rangle \\cdot\\left\\langle 4,-5,6\\right\\rangle ",
            &[],
            None
        ),
        "12"
    );
    assert_eq!(
        result(
            "\\left(2\\hat{i}+\\hat{j}\\right)\\times\\left(\\hat{j}+\\hat{k}\\right)",
            &[],
            None
        ),
        "\\hat{i}-2\\hat{j}+2\\hat{k}"
    );
    let r = result(
        "\\left\\langle 1,0,1\\right\\rangle \\times\\left\\langle 0,1,0\\right\\rangle ",
        &[],
        None,
    );
    assert!(r.starts_with("\\left\\langle -1,0,1\\right\\rangle"), "{r}");
    // Named vectors on other rows.
    assert_eq!(
        result(
            "\\vec{a}\\times\\vec{b}",
            &["\\vec{a}=(1,0,0)", "\\vec{b}=(0,1,0)"],
            None
        ),
        "\\left(0,0,1\\right)"
    );
    assert_eq!(result("\\left|(3,4,12)\\right|", &[], None), "13");
    // A product of plain numbers is still ordinary Solve's.
    assert_ne!(solve("3\\cdot 4", &[], None).op, "vcalc");
}

#[test]
fn projections_lengths_angles_and_coordinates() {
    assert_eq!(
        result("\\operatorname{proj}_{(1,1,0)}(3,4,5)", &[], None),
        "\\left(\\frac{7}{2},\\frac{7}{2},0\\right)"
    );
    let r = result("3\\hat{i}-4\\hat{j}", &[], Some("unit"));
    assert_eq!(r, "\\hat{v}=\\frac{3}{5}\\hat{i}-\\frac{4}{5}\\hat{j}");
    let r = result("(1,2,3)\\cdot(4,-5,6)", &[], Some("angle"));
    assert!(r.contains("\\arccos") && r.contains("68.56"), "{r}");
    let r = result("(1,1,\\sqrt{2})", &[], Some("spherical"));
    assert!(
        r.ends_with("\\left(2,\\frac{\\pi }{4},\\frac{\\pi }{4}\\right)"),
        "{r}"
    );
    let r = result("(-1,\\sqrt{3})", &[], Some("polar"));
    assert!(r.ends_with("\\left(2,\\frac{2\\pi }{3}\\right)"), "{r}");
}

#[test]
fn gradient_divergence_curl_and_laplacian() {
    let field = ["F(x,y,z)=(x^2y,yz,xz^2)"];
    assert_eq!(
        result("F(x,y,z)=(x^2y,yz,xz^2)", &[], Some("div")),
        "\\nabla\\cdot F=2xy+2xz+z"
    );
    assert_eq!(
        result("\\nabla\\times F", &field, None),
        "\\left(-y,-z^{2},-x^{2}\\right)"
    );
    assert_eq!(result("\\nabla\\cdot(x^2,y^2,z^2)", &[], None), "2x+2y+2z");
    assert_eq!(result("\\nabla^{2}(x^2y+z^3)", &[], None), "2y+6z");
    // The plane's curl is one number.
    assert_eq!(
        result("F(x,y)=(-y,x)", &[], Some("curl")),
        "\\nabla\\times F=2"
    );
    let r = solve("\\nabla f", &["f(x,y)=x^2y"], None);
    assert_eq!(r.result.as_deref(), Some("\\left(2xy,x^{2}\\right)"));
    assert!(steps(&r).contains("\\frac{\\partial f}{\\partial x}=2xy"));
    // Scalar functions get the extra choices too.
    let r = solve("x^2yz", &[], None);
    assert!(r.choices.iter().any(|c| c.op == "laplacian"));
    assert_eq!(result("x^2yz", &[], Some("laplacian")), "\\nabla^{2}f=2yz");
}

#[test]
fn potentials_jacobians_and_hessians() {
    let r = result("F(x,y,z)=(yz,xz,xy)", &[], Some("potential"));
    assert_eq!(r, "\\text{conservative,}\\ \\phi\\left(x,y,z\\right)=xyz+C");
    let r = result("F(x,y)=(-y,x)", &[], Some("potential"));
    assert!(r.contains("not conservative"), "{r}");
    let r = result("F(u,v)=(u^2-v^2,2uv)", &[], Some("jacobian"));
    assert!(r.ends_with("\\det J=4u^{2}+4v^{2}"), "{r}");
    let r = result(
        "\\frac{\\partial\\left(x,y,z\\right)}{\\partial\\left(\\rho,\\phi,\\theta\\right)}",
        &[],
        None,
    );
    assert!(r.ends_with("=\\rho ^{2}\\sin\\left(\\phi \\right)"), "{r}");
    let r = result(
        "\\frac{\\partial\\left(x,y\\right)}{\\partial\\left(r,\\theta\\right)}",
        &[],
        None,
    );
    assert!(r.ends_with("=r"), "{r}");
    let r = result("x^3-3x+y^2", &[], Some("critical"));
    assert_eq!(
        r,
        "\\left(-1,0\\right)\\ \\text{saddle point},\\ \\left(1,0\\right)\\ \\text{local minimum}"
    );
    let r = result("x^2y+y^3", &[], Some("hessian"));
    assert!(r.contains("\\det H=-4x^{2}+12y^{2}"), "{r}");
}

#[test]
fn lagrange_multipliers_and_directional_derivatives() {
    let r = result("xy,\\ x^2+y^2=1", &[], None);
    assert!(r.starts_with("\\max f=\\frac{1}{2}"), "{r}");
    assert!(r.contains("\\min f=-\\frac{1}{2}"), "{r}");
    assert!(r.contains("\\frac{\\sqrt{2}}{2}"), "{r}");
    let r = result("x^2+y^2+z^2,\\ x+y+z=3", &[], None);
    assert!(
        r.starts_with("f=3\\ \\text{at}\\ \\left(1,1,1\\right)"),
        "{r}"
    );
    let r = result(
        "D_{\\vec{u}}f(1,2)",
        &["f(x,y)=x^2y", "\\vec{u}=(3,4)"],
        None,
    );
    assert_eq!(r, "D_{u}f=\\frac{16}{5}");
}

#[test]
fn line_integrals_with_a_second_method() {
    // Green's theorem agrees around the unit circle.
    let r = solve(
        "\\oint_{C}F\\cdot d\\vec{r}",
        &[
            "C(t)=(\\cos t,\\sin t)\\left\\{0\\le t\\le2\\pi\\right\\}",
            "F(x,y)=(-y,x)",
        ],
        None,
    );
    assert!(
        r.result.as_deref().unwrap().starts_with("2\\pi"),
        "{:?}",
        r.result
    );
    assert!(steps(&r).contains("Green's theorem"), "{}", steps(&r));
    // A conservative field: the fundamental theorem.
    let r = solve(
        "\\int_{C}F\\cdot d\\vec{r}",
        &[
            "C(t)=(t,t^2,t^3)\\left\\{0\\le t\\le1\\right\\}",
            "F(x,y,z)=(yz,xz,xy)",
        ],
        None,
    );
    assert_eq!(r.result.as_deref(), Some("1"));
    assert!(steps(&r).contains("fundamental theorem"), "{}", steps(&r));
    // Stokes' theorem for a closed curve in space; no range means 0 to 2π.
    let r = solve(
        "\\oint_{C}F\\cdot d\\vec{r}",
        &["C(t)=(\\cos t,\\sin t,0)", "F(x,y,z)=(-y,x,z)"],
        None,
    );
    assert!(r.result.as_deref().unwrap().starts_with("2\\pi"));
    assert!(steps(&r).contains("Stokes' theorem"), "{}", steps(&r));
    // In arc length.
    assert_eq!(
        result(
            "\\int_{C}x\\,ds",
            &["C(t)=(\\cos t,\\sin t)\\left\\{0\\le t\\le\\frac{\\pi}{2}\\right\\}"],
            None
        ),
        "1"
    );
    // A curve that isn't defined says how to define it.
    let r = solve("\\oint_{C}F\\cdot d\\vec{r}", &["F(x,y)=(-y,x)"], None);
    assert!(r.error.unwrap().starts_with("Define C on another row"));
    // An ordinary integral with bounds is left alone.
    assert_ne!(solve("\\int_{0}^{1}x\\,ds", &[], None).op, "lineint");
}

#[test]
fn flux_integrals_and_the_divergence_theorem() {
    let r = solve(
        "\\iint_{S}F\\cdot d\\vec{S}",
        &[
            "S(u,v)=(\\sin u\\cos v,\\sin u\\sin v,\\cos u)\\left\\{0\\le u\\le\\pi\\right\\}\\left\\{0\\le v\\le2\\pi\\right\\}",
            "F(x,y,z)=(x,y,z)",
        ],
        None,
    );
    assert!(
        r.result.as_deref().unwrap().starts_with("4\\pi"),
        "{:?}",
        r.result
    );
    assert!(steps(&r).contains("divergence theorem"), "{}", steps(&r));
    // An open paraboloid: no second method, the flux upward.
    let r = solve(
        "\\iint_{S}F\\cdot d\\vec{S}",
        &[
            "S(u,v)=(u\\cos v,u\\sin v,1-u^2)\\left\\{0\\le u\\le1\\right\\}\\left\\{0\\le v\\le2\\pi\\right\\}",
            "F(x,y,z)=(0,0,z)",
        ],
        None,
    );
    assert!(r.result.as_deref().unwrap().starts_with("\\frac{\\pi }{2}"));
    assert!(!steps(&r).contains("divergence theorem"));
}
