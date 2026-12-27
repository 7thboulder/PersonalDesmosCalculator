//! Solve on piecewise definitions, {x<0: -x, x}: typed in the row, or in a
//! function another row defines.

use graph_expr::symbolic::{run, Report};

const F: &str = "f\\left(x\\right)=\\left\\{x<0:-x,x\\le2:x^2,4\\right\\}";
const G: &str = "g\\left(x\\right)=\\left\\{x<1:x^2,2x-1\\right\\}";
const H: &str = "h\\left(x\\right)=\\left\\{x<0:0,1\\right\\}";

fn solved(latex: &str, op: Option<&str>) -> Report {
    let rows: Vec<String> = [F, G, H]
        .iter()
        .filter(|r| **r != latex)
        .map(|r| r.to_string())
        .collect();
    let r = run(latex, &rows, op);
    assert!(r.error.is_none(), "{latex}: {:?}\n{:#?}", r.error, r.steps);
    r
}

fn result(latex: &str, op: Option<&str>) -> String {
    solved(latex, op).result.unwrap()
}

fn noted(r: &Report, words: &str) -> bool {
    r.steps.iter().any(|s| s.note.contains(words))
}

#[test]
fn equations_keep_solutions_in_their_own_piece() {
    assert_eq!(
        result("\\left\\{x<0:-x,x\\right\\}=3", None),
        "x=-3\\quad\\text{or}\\quad x=3"
    );
    // x² = 1 gives ±1, but x = −1 belongs to the piece −x.
    let r = solved("f\\left(x\\right)-1=0", None);
    assert_eq!(r.result.as_deref(), Some("x=-1\\quad\\text{or}\\quad x=1"));
    assert!(noted(&r, "covered by the earlier piece"), "{:#?}", r.steps);
    // A constant piece: 4 = 1 never holds.
    assert_eq!(
        result("f\\left(x\\right)=4", None),
        "x=-4\\quad\\text{or}\\quad x=2\\quad\\text{or}\\quad x>2"
    );
}

#[test]
fn values_use_the_piece_that_holds() {
    let r = solved("f\\left(-3\\right)+f\\left(1\\right)", None);
    assert_eq!(r.result.as_deref(), Some("4"));
    assert!(noted(&r, "Since $-3<0$ holds"), "{:#?}", r.steps);
    assert_eq!(result("f\\left(5\\right)", None), "4");
}

#[test]
fn derivatives_at_a_point_and_where_pieces_meet() {
    assert_eq!(result("f'\\left(1\\right)", None), "2");
    // g joins smoothly at 1; f has a corner at 0, h jumps at 0.
    assert_eq!(result("g'\\left(1\\right)", None), "2");
    assert!(result("f'\\left(0\\right)", None).contains("does not exist"));
    assert!(result("h'\\left(0\\right)", None).contains("does not exist"));
}

#[test]
fn limits_from_each_side() {
    assert_eq!(result("\\lim_{x\\to 2}f\\left(x\\right)", None), "4");
    assert_eq!(result("\\lim_{x\\to 0^+}h\\left(x\\right)", None), "1");
    assert_eq!(result("\\lim_{x\\to 0^-}h\\left(x\\right)", None), "0");
    assert!(result("\\lim_{x\\to 0}h\\left(x\\right)", None).contains("does not exist"));
    assert_eq!(result("\\lim_{x\\to\\infty}f\\left(x\\right)", None), "4");
}

#[test]
fn definite_integrals_split_where_pieces_change() {
    let r = solved("\\int_{-1}^{3}f\\left(x\\right)dx", None);
    assert_eq!(r.result.as_deref(), Some("\\frac{43}{6}"));
    assert!(noted(&r, "Split the integral"));
    assert_eq!(
        result("\\int_{-2}^{2}\\left\\{x<0:-x,x\\right\\}dx", None),
        "4"
    );
}

#[test]
fn derivatives_and_antiderivatives_stay_piecewise() {
    assert_eq!(
        result("\\frac{d}{dx}g\\left(x\\right)", None),
        "\\left\\{x<1:2x,2\\right\\}"
    );
    // Constants chosen so the antiderivative joins up at x = 1.
    assert_eq!(
        result("\\int g\\left(x\\right)dx", None),
        "\\left\\{x<1:\\frac{x^{3}}{3},x^{2}-x+\\frac{1}{3}\\right\\}+C"
    );
    assert_eq!(
        result(F, Some("diff:x")),
        "\\left\\{x<0:-1,x\\le2:2x,0\\right\\}"
    );
}

#[test]
fn the_definition_says_where_it_joins_up() {
    let r = solved(F, None);
    assert_eq!(r.op, "piecewise");
    assert!(r.result.unwrap().contains("no derivative at }x=0,\\ x=2"));
    assert_eq!(result(G, None), "\\text{continuous where the pieces meet}");
    assert!(result(H, None).contains("not continuous at }x=0"));
}

#[test]
fn sets_are_not_piecewise() {
    // {x : x > 0} has no comparison before its colon.
    let r = run("x^2=4", &["A=\\left\\{x:x>0\\right\\}".to_string()], None);
    assert_eq!(r.result.as_deref(), Some("x=-2\\quad\\text{or}\\quad x=2"));
}

#[test]
fn recurrences_are_left_to_the_recurrence_solver() {
    let fact = "f\\left(n\\right)=\\left\\{n=0:1,2f\\left(n-1\\right)+1\\right\\}";
    let r = run(fact, &[], None);
    assert_ne!(r.op, "piecewise");
}

#[test]
fn curve_analysis_of_a_piecewise_row_is_not_an_integral() {
    for latex in [
        "y=\\left\\{x<0:-x,x^2\\right\\}",
        "f\\left(x\\right)=\\left\\{x<0:-x,x^2\\right\\}",
    ] {
        let r = run(latex, &[], Some("analyze"));
        assert!(
            r.error.as_deref().unwrap_or("").contains("Curve analysis"),
            "{latex}: {r:?}"
        );
        assert!(r.result.is_none(), "{latex}: {:?}", r.result);
    }
}
