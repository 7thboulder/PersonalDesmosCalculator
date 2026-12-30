use super::*;

/// Derivatives in the thousands skip Giac, which would only wait out
/// its time limit writing each one out.
#[test]
fn many_derivatives_skip_giac() {
    assert!(many_derivatives("\\frac{f^{(2026)}(1)}{f^{(2027)}(1)}"));
    assert!(!many_derivatives("f^{(12)}(1)"));
    assert!(!many_derivatives("x^{(2)}"));
    assert!(giac_hopeless(
        Some("f isn't defined as a function"),
        "f^{(500)}(0)"
    ));
    assert!(!giac_hopeless(
        Some("f isn't defined as a function"),
        "f'(0)"
    ));
}

/// 𝓕{…}, ℋ{…} and the rest typed as symbols: Solve works out the inside.
#[test]
fn transform_symbols() {
    let ask = |latex: &str| {
        let rows = json!([{ "id": 1, "latex": latex }]);
        reply(&rows, 1, latex, None)
    };
    let r = ask("\\mathcal{F}\\left\\{e^{-\\left|x\\right|}\\right\\}");
    assert!(
        r["result"]
            .as_str()
            .unwrap()
            .ends_with("\\frac{2}{\\omega ^{2}+1}"),
        "{r}"
    );
    let r = ask("\\mathcal{F}^{-1}\\left\\{\\frac{1}{1+i\\omega}\\right\\}");
    assert!(
        r["result"].as_str().unwrap().contains("u\\left(x\\right)"),
        "{r}"
    );
    let r = ask("\\mathcal{F}_c\\left\\{e^{-2x}\\right\\}");
    assert!(r["result"].as_str().unwrap().starts_with("F_c"), "{r}");
    let r = ask("\\mathcal{H}\\left\\{\\frac{1}{x^{2}+1}\\right\\}");
    assert!(
        r["result"]
            .as_str()
            .unwrap()
            .ends_with("\\frac{x}{x^{2}+1}"),
        "{r}"
    );
    // The Mellin transform is its integral, after a step saying so.
    let r = ask("\\mathcal{M}\\left\\{e^{-x}\\right\\}");
    assert_eq!(
        r["steps"][0]["note"], "The Mellin transform is this integral",
        "{r}"
    );
    assert!(matches!(
        transform_request("\\mathcal{H}_{0}\\left\\{e^{-r}\\right\\}"),
        Some(Transform::Integral { .. })
    ));
    assert!(matches!(
        transform_request("\\mathcal{L}\\left\\{t\\right\\}"),
        Some(Transform::Op(_, ref o)) if o == "giac:laplace"
    ));
}

#[test]
fn letter_functions_stay_unknowns_in_odes() {
    // S, H and C are also the Fresnel integrals and the step, but an
    // equation in S(t) is still an equation for S.
    let ask = |latex: &str| {
        let rows = json!([{ "id": 1, "latex": latex }]);
        reply(&rows, 1, latex, None)["result"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(
        ask("S'\\left(t\\right)=-S\\left(t\\right)"),
        "S\\left(t\\right)=\\frac{C}{e^{t}}"
    );
    assert_eq!(
        ask("H'\\left(t\\right)=2H\\left(t\\right)"),
        "H\\left(t\\right)=Ce^{2t}"
    );
    assert_eq!(
        ask("u''\\left(t\\right)+u\\left(t\\right)=0"),
        "u\\left(t\\right)=C_{1}\\cos\\left(t\\right)+C_{2}\\sin\\left(t\\right)"
    );
}

#[test]
fn checks_documents_steps() {
    let r = check_reply(&json!({
        "seq": 7,
        "groups": [["x^2=3x", "x=3"], ["\\left(x+1\\right)^2", "=x^2+2x+1"]],
        "context": []
    }));
    assert_eq!(r["seq"], 7);
    assert_eq!(r["groups"][0][0]["status"], "unknown");
    assert_eq!(r["groups"][0][1]["status"], "bad");
    assert!(r["groups"][0][1]["reason"]
        .as_str()
        .unwrap()
        .starts_with("Lost the solution x = 0."));
    // The first wrong line can show the step it should have been.
    assert_eq!(r["groups"][0][1]["first"], true);
    assert_eq!(r["groups"][0][1]["source"], "x^2=3x");
    assert_eq!(r["groups"][0][1]["equation"], true);
    assert_eq!(r["groups"][1][1]["status"], "ok");
}

/// A document has no start-point box: Solve takes y(0) = 1 and
/// y'(0) = 2 from live lines of their own.
#[test]
fn documents_give_conditions_on_lines() {
    let solve = |latex: &str, lines: &[&str]| -> String {
        let rows = doc_rows(&json!(lines));
        let r = reply(&rows, 0, latex, None);
        assert_eq!(r["error"], Value::Null, "{r:#}");
        r["result"].as_str().unwrap().to_owned()
    };
    assert_eq!(
        solve("y''+y=0", &["y\\left(0\\right)=1", "y'\\left(0\\right)=2"]),
        "y=\\cos\\left(x\\right)+2\\sin\\left(x\\right)"
    );
    assert_eq!(solve("\\frac{dy}{dx}=2y", &["y(0)=3"]), "y=3e^{2x}");
    assert_eq!(
        solve("x''=-9x", &["x(0)=1, x'(0)=0"]),
        "x=\\cos\\left(3t\\right)"
    );
    assert_eq!(
        solve("y''+y=0", &["y(0)=0", "y(\\frac{\\pi}{2})=2"]),
        "y=2\\sin\\left(x\\right)"
    );
    // f(L) = 0 with L a letter, and the eigenvalue problem it makes.
    assert_eq!(
        solve("X''(x)+\\lambda X(x)=0", &["X(0)=0", "X(L)=0"]),
        "X\\left(x\\right)=C_{2}\\sin\\left(\\frac{\\pi nx}{L}\\right)"
    );
    assert_eq!(
        solve("f''(x)+f(x)=0", &["f(0)=0", "f(\\pi)=0"]),
        "f\\left(x\\right)=C_{2}\\sin\\left(x\\right)"
    );
    // The solution through the conditions, used on another line.
    assert!(solve("y(1)", &["y'=2y", "y(0)=3"]).starts_with("3e^{2}"));
    // A system's starting values.
    assert_eq!(
        solve("x'=y", &["y'=-x", "x(0)=1", "y(0)=0"]),
        "\\left(x,y\\right)=\\left(\\cos\\left(t\\right),-\\sin\\left(t\\right)\\right)"
    );
}

#[test]
fn replies_with_steps() {
    let rows = json!([{"id": 1, "latex": "f(x)=x^2-1"}, {"id": 2, "latex": "f(x)=3"}]);
    let r = reply(&rows, 2, "f(x)=3", None);
    assert_eq!(r["result"], "x=-2\\quad\\text{or}\\quad x=2");
    assert!(r["steps"].as_array().unwrap().len() > 1);
    assert_eq!(r["error"], Value::Null);
}

/// New kinds of problem: systems, inequalities, recurrences, matrices,
/// Fourier transforms and assumptions. Needs the Giac worker.
#[test]
fn giac_problem_types() {
    if !crate::giac::available() {
        eprintln!("GRAPHCALC_GIAC isn't set; skipping");
        return;
    }
    let none = symbolic::Initial::default();
    let a = "A=\\begin{bmatrix}2&1\\\\1&2\\end{bmatrix}";
    let fact = "f\\left(n\\right)=\\left\\{n=0:1,2f\\left(n-1\\right)+1\\right\\}";
    let cases: &[(&str, &[&str], Option<&str>, &str)] = &[
        // Systems, in one row and with another row.
        ("x+y=3,x-y=1", &[], None, "x=2,\\ y=1"),
        ("x^{2}+y^{2}=25", &["y=x+1"], Some("giac:system"), "y=4"),
        // Inequalities Solve's own algebra can't do.
        ("-1<2x+1<5", &[], None, "-1<x<2"),
        (
            "\\sin\\left(x\\right)>2",
            &[],
            Some("giac:solve"),
            "No solutions",
        ),
        // Recurrences: a recursive function, and a subscript one.
        (fact, &[], None, "2^{n"),
        ("a_{n+1}=3a_{n}", &["a_{0}=2"], None, "3^{n}"),
        // Matrices.
        ("A", &[a], Some("giac:eigenvals"), "\\lambda="),
        ("A", &[a], Some("giac:eigenvects"), "P="),
        ("A", &[a], Some("giac:inv"), "\\frac{2}{3}"),
        ("A", &[a], Some("giac:det"), "3"),
        ("A", &[a], Some("giac:charpoly"), "\\lambda"),
        // Fourier.
        (
            "e^{-\\left|x\\right|}",
            &[],
            Some("giac:fourier"),
            "\\omega",
        ),
        // Exact where Solve's own answer was only numeric.
        ("e^{x}+x=5", &[], None, "W\\left(e^{5}\\right)"),
        // The tidiest form, from several of Giac's.
        ("\\frac{1}{x}+\\frac{1}{x+1}", &[], None, "\\frac{2x+1}"),
        (
            "\\frac{\\sin\\left(2x\\right)}{2\\cos\\left(x\\right)}",
            &[],
            None,
            "\\sin\\left(x\\right)",
        ),
        // Assumptions as a restriction.
        ("\\sqrt{x^{2}}\\left\\{x>0\\right\\}", &[], None, "x"),
        ("x^{2}=4\\left\\{x>0\\right\\}", &[], None, "x=2"),
    ];
    for (latex, others, op, want) in cases {
        let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
        let r = solve(latex, &others, *op, &none, true);
        let result = r.result.clone().unwrap_or_default();
        eprintln!(
            "{latex} -> {result:?} / {:?}",
            r.steps.last().map(|s| &s.note)
        );
        for st in &r.steps {
            eprintln!("    {} | {}", st.note, st.latex);
        }
        assert!(r.error.is_none(), "{latex}: {r:?}");
        assert!(result.contains(want), "{latex}: {result}");
        let last = &r.steps.last().unwrap().note;
        assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
    }
}

/// Runs with the real Giac worker when `GRAPHCALC_GIAC` names it (the
/// Windows CI build does); skipped otherwise.
#[test]
fn giac_answers_are_checked() {
    if !crate::giac::available() {
        eprintln!("GRAPHCALC_GIAC isn't set; skipping");
        return;
    }
    let none = symbolic::Initial::default();
    let cases: &[(&str, &[&str], Option<&str>, &str)] = &[
        (
            "\\int_{ }^{ }e^{-x^{2}}dx",
            &[],
            Some("giac:integrate"),
            "erf",
        ),
        (
            "\\int_{0}^{\\infty}e^{-x^{2}}dx",
            &[],
            Some("giac:integrate"),
            "\\sqrt{\\pi}",
        ),
        ("\\lim_{x\\to0}\\frac{\\sin x}{x}", &[], None, "1"),
        (
            "\\sum_{n=1}^{\\infty}\\frac{1}{n^{2}}",
            &[],
            Some("giac:simplify"),
            "\\pi",
        ),
        ("x^{4}-1", &[], Some("giac:factor"), "x^{2}+1"),
        ("t^{2}", &[], Some("giac:laplace"), "s"),
        ("\\frac{1}{s^{2}+1}", &[], Some("giac:ilaplace"), "\\sin"),
        // Laplace from any variable and from f(t) = …; Z-transforms.
        ("x^{2}", &[], Some("giac:laplace"), "\\frac{2}{s^{3}}"),
        (
            "f\\left(t\\right)=e^{2t}",
            &[],
            Some("giac:laplace"),
            "\\frac{1}{s-2}",
        ),
        ("2^{n}", &[], Some("giac:ztrans"), "\\frac{z}{z-2}"),
        ("\\frac{z}{z-3}", &[], Some("giac:iztrans"), "3^{n}"),
        (
            "y''+y=\\sin\\left(x\\right)",
            &[],
            Some("giac:desolve"),
            "c_{0}",
        ),
        (
            "\\int_{0}^{a}f\\left(x\\right)dx",
            &["a=2", "f\\left(t\\right)=t^{2}"],
            Some("giac:integrate"),
            "8",
        ),
    ];
    for (latex, others, op, want) in cases {
        let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
        let r = solve(latex, &others, *op, &none, true);
        let result = r.result.clone().unwrap_or_default();
        eprintln!(
            "{latex} -> {result:?} {:?}",
            r.steps.last().map(|s| &s.note)
        );
        assert!(r.error.is_none(), "{latex}: {r:?}");
        assert!(result.contains(want), "{latex}: {result}");
        let last = &r.steps.last().unwrap().note;
        assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
    }
    // Degree mode: trig in degrees, checked in degrees.
    let deg: &[(&str, Option<&str>, &str)] = &[
        ("\\sin\\left(x\\right)=\\frac{1}{2}", None, "30"),
        ("\\frac{d}{dx}\\sin\\left(x\\right)", None, "180"),
        ("\\cos\\left(60\\right)", None, "\\frac{1}{2}"),
        ("\\arctan\\left(1\\right)", None, "45"),
    ];
    for (latex, op, want) in deg {
        let r = solve_in(latex, &[], *op, &none, true, true);
        let result = r.result.clone().unwrap_or_default();
        eprintln!("deg {latex} -> {result:?}");
        assert!(r.error.is_none(), "{latex}: {r:?}");
        assert!(result.contains(want), "{latex}: {result}");
        let last = &r.steps.last().unwrap().note;
        assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
    }
    // Infinite bounds and partial derivatives.
    let inf: &[(&str, &[&str], &str)] = &[
        (
            "\\prod_{n=2}^{\\infty}\\left(1-\\frac{1}{n^{2}}\\right)",
            &[],
            "\\frac{1}{2}",
        ),
        (
            "\\prod_{n=1}^{\\infty}\\frac{4n^{2}}{4n^{2}-1}",
            &[],
            "\\pi",
        ),
        ("\\sum_{n=0}^{\\infty}\\frac{1}{n!}", &[], "e"),
        (
            "\\sum_{n=1}^{\\infty}\\frac{1}{n}",
            &[],
            "\\text{diverges to }\\infty",
        ),
        (
            "\\sum_{n=0}^{\\infty}\\left(-1\\right)^{n}",
            &[],
            "\\text{diverges}",
        ),
        ("\\sum_{n=-\\infty}^{\\infty}e^{-n^{2}}", &[], "1.7726372"),
        (
            "\\prod_{n=1}^{\\infty}\\left(1+\\frac{1}{n}\\right)",
            &[],
            "\\text{diverges to }\\infty",
        ),
        (
            "\\int_{0}^{\\infty}\\frac{\\sin x}{x}dx",
            &[],
            "\\frac{\\pi }{2}",
        ),
        ("\\int_{0}^{\\infty}\\sin xdx", &[], "\\text{diverges}"),
        ("\\int_{-1}^{1}\\frac{1}{x}dx", &[], "\\text{diverges}"),
        ("\\lim_{x\\to\\infty}\\sin x", &[], "\\text{does not exist}"),
        (
            "\\frac{\\partial}{\\partial y}f\\left(x,y\\right)",
            &["f\\left(x,y\\right)=x^{2}y^{3}"],
            "3x^{2}y^{2}",
        ),
    ];
    for (latex, others, want) in inf {
        let others: Vec<String> = others.iter().map(|s| s.to_string()).collect();
        let r = solve(latex, &others, None, &none, true);
        let result = r.result.clone().unwrap_or_default();
        eprintln!("{latex} -> {result:?}");
        assert!(r.error.is_none(), "{latex}: {r:?}");
        assert!(result.contains(want), "{latex}: {result}");
        let last = &r.steps.last().unwrap().note;
        assert!(!last.contains("doesn't agree"), "{latex}: {r:?}");
    }
    // No trig: Solve's own algebra, as in radians.
    let r = solve_in("x^{2}=4", &[], None, &none, true, true);
    assert_eq!(r.result.as_deref(), Some("x=-2\\quad\\text{or}\\quad x=2"));
    // Something Rust can't do falls through to Giac by itself.
    let r = solve("\\lim_{x\\to0^{+}}x\\ln x", &[], None, &none, true);
    assert!(r.error.is_none(), "{r:?}");
    // Stopping a problem leaves Giac ready for the next.
    let started = std::thread::spawn(|| {
        let none = symbolic::Initial::default();
        solve(
            "\\sum_{n=1}^{100000000}\\frac{1}{n}",
            &[],
            Some("giac:simplify"),
            &none,
            true,
        )
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    crate::giac::cancel();
    let _ = started.join();
    let r = solve("x^{2}-1", &[], Some("giac:factor"), &none, true);
    assert!(r.error.is_none(), "{r:?}");
}
/// Solves the last row of `rows` (with seeds on any row as (row, seeds)).
fn solve_rows(rows: &[&str], seeds: &[(usize, &str)]) -> Value {
    symbolic::set_test_budget(30_000);
    let list: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let mut r = json!({"id": k + 1, "latex": l});
            if let Some((_, s)) = seeds.iter().find(|(i, _)| *i == k + 1) {
                r["seeds"] = json!(s);
            }
            r
        })
        .collect();
    let id = rows.len() as u64;
    reply(&Value::Array(list), id, rows[rows.len() - 1], None)
}

fn notes(v: &Value) -> Vec<String> {
    v["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| s["note"].as_str().unwrap_or("").to_owned())
        .collect()
}

#[test]
fn giac_answers_are_simplified_with_steps() {
    if !crate::giac::available() {
        eprintln!("GRAPHCALC_GIAC isn't set; skipping");
        return;
    }
    // (rows, simplified answer, before the ≈)
    let cases: &[(&[&str], &str)] = &[
            // Giac gives √(2/(2π²))(π/2+π/2)²π/8.
            (
                &["\\int_{-\\frac{\\pi}{2}}^{\\frac{\\pi}{2}}\\sqrt{\\frac{1}{4}-\\frac{u^{2}}{\\pi^{2}}}du"],
                "\\frac{\\pi ^{2}}{8}",
            ),
        ];
    for (rows, want) in cases {
        let r = solve_rows(rows, &[]);
        let result = r["result"].as_str().unwrap_or_default();
        assert!(result.starts_with(want), "{rows:?}: {r:#}");
        let n = notes(&r);
        assert!(
            n.iter().any(|s| s.starts_with("Checked numerically")),
            "{n:?}"
        );
    }
    // An antiderivative from Giac loses its x − −√3/2.
    let r = solve_rows(&["\\int\\frac{x^{6}}{(1-x^{2}+x^{4})^{2}}dx"], &[]);
    let result = r["result"].as_str().unwrap_or_default();
    assert!(!result.contains("--"), "{r:#}");
    // Worked from Giac's antiderivative, checked by differentiating.
    assert!(
        notes(&r)
            .iter()
            .any(|s| s.starts_with("Check it: differentiate")),
        "{r:#}"
    );
}

#[test]
fn differential_equation_rows_feed_other_rows() {
    if !crate::giac::available() {
        eprintln!("GRAPHCALC_GIAC isn't set; skipping");
        return;
    }
    let r = solve_rows(&["y'+y-1=x", "y(2)"], &[(1, "(0,1)")]);
    assert!(
        r["result"]
            .as_str()
            .unwrap_or_default()
            .starts_with("\\frac{1}{e^{2}}+2"),
        "{r:#}"
    );
    let r = solve_rows(
        &["y'=\\frac{1+y}{1+x^2}", "\\lim_{x\\to\\infty}y(x)"],
        &[(1, "(0,0)")],
    );
    // Exact first, then ≈ and a decimal.
    assert!(
        r["result"]
            .as_str()
            .unwrap_or_default()
            .replace(' ', "")
            .starts_with("e^{\\frac{\\pi}{2}}-1\\approx"),
        "{r:#}"
    );
    let r = solve_rows(&["y''+4y'+5y=0", "y(\\pi)"], &[(1, "(0,1)")]);
    let n = notes(&r);
    assert!(n[0].contains("on its row first"), "{n:?}");
    // Giac's "Unable to solve" is a failure, not an answer.
    let r = solve_rows(&["-y''+(x^6-7x^2)y=Ey"], &[]);
    assert!(r["result"].is_null() && r["error"].is_string(), "{r:#}");
}

/// Solves the last of `rows`: (latex, seeds, derivs) like the panel sends them.
fn solve_with(rows: &[(&str, Option<&str>, &[f64])]) -> Value {
    symbolic::set_test_budget(30_000);
    let list: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(k, (l, seeds, derivs))| {
            let mut r = json!({"id": k + 1, "latex": l});
            if let Some(s) = seeds {
                r["seeds"] = json!(s);
            }
            if !derivs.is_empty() {
                r["derivs"] = json!(derivs);
            }
            r
        })
        .collect();
    reply(
        &Value::Array(list),
        rows.len() as u64,
        rows[rows.len() - 1].0,
        None,
    )
}

fn result_of(v: &Value) -> String {
    v["result"].as_str().unwrap_or_default().replace(' ', "")
}

/// Checks the answer (exact part, before any ≈) and that each wanted note is a step.
fn expect(v: &Value, answer: &str, wanted: &[&str]) {
    let got = result_of(v);
    let exact = got.split("\\approx").next().unwrap_or_default();
    assert_eq!(exact, answer.replace(' ', ""), "{v:#}");
    let n = notes(v);
    for w in wanted {
        assert!(n.iter().any(|s| s.contains(w)), "no step {w:?} in {n:#?}");
    }
}

#[test]
fn implicit_rows_give_exact_derivatives() {
    // y⁵+y=x, so at x=2 y=1 and y''=−5/54.
    let r = solve_with(&[("y^{5}+y=x", None, &[]), ("y''(2)", None, &[])]);
    expect(
        &r,
        "-\\frac{5}{54}",
        &[
            "treating $y$ as a func",
            "Solve for $y'$",
            "find $y$ from the equation",
        ],
    );
    let r = solve_with(&[("ye^{y^{2}}=x", None, &[]), ("y''(e)", None, &[])]);
    expect(&r, "-\\frac{10}{27e^{2}}", &["Put in $x=e$, $y=1$"]);
    // A similar one: y³+y=x at x=10 (y=2), y'=1/13.
    let r = solve_with(&[("y^{3}+y=x", None, &[]), ("y'(10)", None, &[])]);
    expect(&r, "\\frac{1}{13}", &["Solve for $y'$"]);
}

#[test]
fn differential_rows_in_other_letters() {
    // x'' = −9x is an equation in t, not x.
    let r = solve_with(&[
        ("x''=-9x", Some("(0,1)"), &[6.0]),
        ("x\\left(\\frac{\\pi}{12}\\right)", None, &[]),
    ]);
    expect(
        &r,
        "\\frac{3\\sqrt{2}}{2}",
        &["on its row first", "Put the constants back"],
    );
    let r = solve_with(&[("x''=-9x", Some("(0,1)"), &[6.0])]);
    assert_eq!(
        result_of(&r),
        "x=\\cos\\left(3t\\right)+2\\sin\\left(3t\\right)",
        "{r:#}"
    );
    // f(x) notation, and a separable equation that keeps its 5.
    let r = solve_with(&[("3f'(x)+(f(x))^{2}=f(x)", Some("(0,5)"), &[])]);
    expect(
        &r,
        "f\\left(x\\right)=\\frac{5e^{\\frac{x}{3}}}{5e^{\\frac{x}{3}}-4}",
        &["Separate the variables"],
    );
    let r = solve_with(&[("2f'(x)+f(x)=x^{2}", Some("(0,8)"), &[])]);
    expect(&r, "f\\left(x\\right)=x^{2}-4x+8", &[]);
    // No starting point: say so instead of answering with a bare 5y.
    let r = solve_with(&[("2y'+y=x^{2}", None, &[]), ("y(5)", None, &[])]);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or_default()
            .contains("no starting point"),
        "{r:#}"
    );
}

#[test]
fn spurious_constants_are_dropped() {
    // Squaring gives C = −2 or C = −62; only −2 satisfies y' = 4x√y.
    let r = solve_with(&[
        ("y'=4x\\sqrt{y}", Some("(4,225)"), &[]),
        (
            "\\sqrt{\\frac{y\\left(2\\right)y'\\left(3\\right)}{6}}",
            None,
            &[],
        ),
    ]);
    expect(&r, "12", &["Use the initial condition"]);
    let r = solve_with(&[("y'=4x\\sqrt{y}", Some("(4,225)"), &[])]);
    assert_eq!(result_of(&r), "y=x^{4}-2x^{2}+1", "{r:#}");
    assert!(
        notes(&r).iter().any(|s| s.starts_with("Drop")),
        "{:#?}",
        notes(&r)
    );
}

#[test]
fn cauchy_euler_with_forcing() {
    let r = solve_with(&[
        (
            "x^{3}y'''+2x^{2}y''-4xy'+4y=\\frac{12\\ln(x)}{x}",
            Some("(1,2)"),
            &[1.0, 4.0],
        ),
        ("y(e)", None, &[]),
    ]);
    expect(
        &r,
        "\\frac{5e^{4}+10e+9}{6e^{2}}",
        &["Cauchy–Euler", "put $x=e^{t}$", "Put $t=\\ln x$ back"],
    );
    // A second-order one: x²y''−2y = x.
    let r = solve_with(&[
        ("x^{2}y''-2y=x", Some("(1,0)"), &[0.0]),
        ("y(2)", None, &[]),
    ]);
    expect(&r, "\\frac{5}{12}", &["Cauchy–Euler"]);
}

#[test]
fn forced_linear_systems() {
    let r = solve_with(&[
        ("x'=-y+\\cos\\left(t\\right)", Some("(0,0)"), &[]),
        ("y'=x+\\sin\\left(t\\right)", Some("(0,0)"), &[]),
    ]);
    expect(
        &r,
        "\\left(x,y\\right)=\\left(t\\cos\\left(t\\right),t\\sin\\left(t\\right)\\right)",
        &["eliminate $y$"],
    );
    // The area from those, as a definite integral of x y' − y x'.
    let r = solve_with(&[
            ("x\\left(t\\right)=t\\cos\\left(t\\right)", None, &[]),
            ("y\\left(t\\right)=t\\sin\\left(t\\right)", None, &[]),
            (
                "\\frac{1}{2}\\int_{0}^{\\pi}\\left(x\\left(t\\right)y'\\left(t\\right)-y\\left(t\\right)x'\\left(t\\right)\\right)dt",
                None,
                &[],
            ),
        ]);
    expect(
        &r,
        "\\frac{\\pi^{3}}{6}",
        &[
            "Simplify the integrand first",
            "Take the constant $\\frac{1}{2}$ outside",
        ],
    );
}

#[test]
fn floor_and_ceiling_integrals_split_at_whole_numbers() {
    let r = solve_with(&[(
        "\\int_{0}^{100}\\left\\lceil x\\right\\rceil\\left\\lfloor x\\right\\rfloor dx",
        None,
        &[],
    )]);
    expect(
        &r,
        "333300",
        &["the floor and ceiling are constant", "power-sum"],
    );
    // Few pieces are added one by one: ∫₀³ x⌊x⌋ = 0 + 3/2 + 5 = 13/2.
    let r = solve_with(&[(
        "\\int_{0}^{3}x\\left\\lfloor x\\right\\rfloor dx",
        None,
        &[],
    )]);
    expect(&r, "\\frac{13}{2}", &[]);
    // Bounds that aren't whole: ∫₀^{5/2} ⌊x⌋ = 1 + 1 = 2.
    let r = solve_with(&[(
        "\\int_{0}^{\\frac{5}{2}}\\left\\lfloor x\\right\\rfloor dx",
        None,
        &[],
    )]);
    expect(&r, "2", &[]);
}

#[test]
fn improper_integrals_settle_and_simplify() {
    // Multiplied out first; was called divergent.
    let r = solve_with(&[(
        "\\int_{0}^{\\infty}\\frac{x^{2}\\left(e^{x}-e^{-x}\\right)}{e^{2x}}dx",
        None,
        &[],
    )]);
    expect(
        &r,
        "\\frac{52}{27}",
        &[
            "Multiply out and combine the powers of $e$",
            "Integrate by parts",
        ],
    );
    // A similar one: ∫₀^∞ x e^{−2x} = 1/4.
    let r = solve_with(&[("\\int_{0}^{\\infty}\\frac{x}{e^{2x}}dx", None, &[])]);
    expect(&r, "\\frac{1}{4}", &[]);
    // No antiderivative; the area settles with x = e^t and is recognized.
    let r = solve_with(&[(
        "\\int_{0}^{\\infty}\\frac{\\ln^{2}\\left(x\\right)}{\\sqrt{x}\\left(1+x\\right)}dx",
        None,
        &[],
    )]);
    expect(&r, "\\pi^{3}", &["matches $\\pi ^{3}$"]);
    // sin x / x through Si.
    let r = solve_with(&[(
        "\\int_{0}^{\\infty}\\frac{\\sin\\left(x\\right)}{x}dx",
        None,
        &[],
    )]);
    expect(&r, "\\frac{\\pi}{2}", &[]);
}

#[test]
fn constants_from_rows_and_roots_of_fractions() {
    // f'(1/C) differentiates in x, with C put in from its row.
    let r = solve_with(&[
        ("f\\left(x\\right)=2e^{Cx}", None, &[]),
        ("C=\\sqrt{1-\\frac{1}{e}}", None, &[]),
        ("f'\\left(\\frac{1}{C}\\right)", None, &[]),
    ]);
    expect(
        &r,
        "2\\sqrt{e^{2}-e}",
        &[
            "Put in $C$ from its row",
            "Write what is under the root over one denominator",
        ],
    );
    let r = solve_with(&[
        ("g\\left(x\\right)=x^{2}+ax", None, &[]),
        ("a=3", None, &[]),
        ("g'\\left(a\\right)", None, &[]),
    ]);
    expect(&r, "9", &["Put in $a$ from its row"]);
}

#[test]
fn numeric_values_are_recognized_exactly() {
    let r = solve_with(&[
        ("(3(y')^{2}+x+1)y''+y'=2", Some("(0,0)"), &[0.0]),
        ("y(2)", None, &[]),
    ]);
    expect(
        &r,
        "\\frac{25}{3}-10\\ln\\left(2\\right)",
        &["integrate it n", "recognized"],
    );
    let r = solve_with(&[
        (
            "y''+\\frac{8y}{\\left(1+x^{2}\\right)^{2}}=\\frac{1}{y^{3}}",
            Some("(0,1)"),
            &[1.0],
        ),
        ("y\\left(1\\right)", None, &[]),
    ]);
    expect(&r, "\\frac{\\sqrt{5}}{3}", &["recognized"]);
}

#[test]
fn trig_of_inverse_trig_is_exact() {
    let r = solve_with(&[
        (
            "x\\left(\\theta\\right)=\\tan\\left(\\theta\\right)\\cos\\left(\\theta\\right)",
            None,
            &[],
        ),
        (
            "x'\\left(\\arcsin\\left(\\sqrt{1-\\frac{1}{\\sqrt{2}}}\\right)\\right)",
            None,
            &[],
        ),
    ]);
    expect(&r, "\\frac{\\sqrt[4]{8}}{2}", &["Simplify"]);
}

#[test]
fn giac_solutions_are_fitted_and_simplified() {
    if !crate::giac::available() {
        eprintln!("GRAPHCALC_GIAC isn't set; skipping");
        return;
    }
    let r = solve_with(&[
        ("y'=2+\\left(2x-y+1\\right)^{2}", Some("(1,2)"), &[]),
        ("y\\left(2\\right)+y'\\left(2\\right)", None, &[]),
    ]);
    expect(&r, "\\frac{27}{4}", &[]);
    let r = solve_with(&[("y'=2+\\left(2x-y+1\\right)^{2}", Some("(1,2)"), &[])]);
    assert_eq!(result_of(&r), "y=2x-\\frac{1}{x}+1", "{r:#}");
    // arctan(√2±1) become exact angles (now worked natively, over the
    // two quadratic factors of 1 + x⁴).
    let r = solve_with(&[("\\int_{0}^{1}\\frac{1+x+x^{2}+x^{3}}{1+x^{4}}dx", None, &[])]);
    expect(
        &r,
        "\\frac{2\\ln\\left(2\\right)+2\\sqrt{2}\\pi+\\pi}{8}",
        &["Factor the bottom by completing the square"],
    );
}

// ---- Daily problems, week of 2026-12-07 ----------------------------------

#[test]
fn derivative_at_a_removable_point_is_a_limit() {
    // (The Li₂ series from the daily problems is in graph-expr's tests:
    // it needs more than the app's 2 s budget on slow CI machines.)
    let r = solve_with(&[
        ("f(x)=\\frac{\\sin(x)}{x}", None, &[]),
        ("f'(0)", None, &[]),
    ]);
    expect(&r, "0", &["the limit as", "Checked numerically"]);
}

#[test]
fn euler_and_exact_numeric_roots() {
    // e^{iπ} = −1, so the equation has real roots; x = 1 is exact.
    let r = solve_with(&[
            (
                "f''\\left(x\\right)+2f\\left(x\\right)=f'\\left(x\\right)+1",
                Some("(0,0.5)"),
                &[0.5],
            ),
            (
                "-\\frac{f\\left(x\\right)}{e^{i\\pi}}=\\sqrt{\\frac{e}{7}}\\sin\\left(\\sqrt{\\frac{7}{4}}\\right)+\\frac{1}{2}",
                None,
                &[],
            ),
        ]);
    assert!(result_of(&r).starts_with("x=1\\quad"), "{r:#}");
    expect(&solve_with(&[("x+e^{i\\pi}=2", None, &[])]), "x=3", &[]);
    let r = solve_with(&[("e^{x}\\sin(x)=e\\sin(1)", None, &[])]);
    assert!(result_of(&r).starts_with("x=1\\quad"), "{r:#}");
    let r = solve_with(&[("x^{2}-2x-1=0", Some("x>0"), &[])]);
    assert!(!result_of(&r).is_empty(), "{r:#}");
}

#[test]
fn unsolved_differential_unknowns_are_not_letters() {
    // y(1/2) is the ODE's solution, never the product y·½.
    let r = solve_with(&[
        (
            "\\left(1-x^{2}\\right)y'-2xy=K\\sum_{n=1}^{\\infty}\\frac{x^{n-1}}{n^{2}}",
            Some("(0,1)"),
            &[],
        ),
        ("y\\left(\\frac{1}{2}\\right)", None, &[]),
    ]);
    assert!(
        r["error"]
            .as_str()
            .is_some_and(|e| e.contains("solution of the differential equation")),
        "{r:#}"
    );
    let r = solve_with(&[
        (
            "xy'\\left(x\\right)=y\\left(\\frac{1}{x}\\right)+y\\left(-x\\right)",
            None,
            &[],
        ),
        ("y\\left(e^{\\frac{\\pi}{2}}\\right)", None, &[]),
    ]);
    assert!(r["error"].as_str().is_some(), "{r:#}");
    // u″ + u′/x = sinh u: lim u/(−ln x) isn't 0 with u a constant.
    let r = solve_with(&[
        ("u''+\\frac{1}{x}u'=\\sinh\\left(u\\right)", None, &[]),
        (
            "\\lim_{x\\to0^{+}}\\frac{u\\left(x\\right)}{-\\ln\\left(x\\right)}",
            None,
            &[],
        ),
    ]);
    assert!(r["error"].as_str().is_some(), "{r:#}");
    // A row that defines V is still fine with V' on another row.
    let r = solve_with(&[
        (
            "V\\left(h\\right)=\\frac{\\pi}{3}\\left(\\frac{h}{2}\\right)^{2}h",
            None,
            &[],
        ),
        ("V'\\left(h\\right)=0", None, &[]),
    ]);
    expect(&r, "h=0", &[]);
}

#[test]
fn sums_of_derivatives_become_an_ode() {
    // Σ_{n≥1} y⁽ⁿ⁾ = 1 − x: (1 − D) gives y′ = 2 − x.
    let r = solve_with(&[(
            "\\sum_{n=1}^{\\infty}y^{\\left(n\\right)}=\\left(\\sum_{n=1}^{\\infty}x^{n}+1\\right)^{-1}",
            Some("(0,4)"),
            &[],
        )]);
    expect(&r, "y=-\\frac{x^{2}}{2}+2x+4", &["Apply $1-D$"]);
    let r = solve_with(&[("\\sum_{n=0}^{\\infty}y^{(n)}=x^{2}", None, &[])]);
    expect(&r, "y=x^{2}-2x", &["geometric series in $D$"]);
}

#[test]
fn hyperbolic_and_imaginary_arguments() {
    let r = solve_with(&[
            ("f\\left(x\\right)=\\sinh\\left(\\ln\\left(x\\right)\\right)\\cosh\\left(\\ln\\left(x\\right)\\right)", None, &[]),
            ("f'\\left(2\\right)", None, &[]),
        ]);
    expect(&r, "\\frac{17}{16}", &["hyperbolic functions of a log"]);
    let r = solve_with(&[("f(x)=\\cosh(\\ln(x))", None, &[]), ("f'(3)", None, &[])]);
    expect(&r, "\\frac{4}{9}", &["hyperbolic functions of a log"]);
    let r = solve_with(&[("f(x)=\\cos(ix)", None, &[]), ("f''(0)", None, &[])]);
    expect(&r, "1", &["imaginary argument"]);
    // f = −sinh(3x/(1+x)): the second derivative is real.
    let r = solve_with(&[
        (
            "f\\left(x\\right)=\\frac{-i}{-1}\\sin\\left(-\\frac{3x}{i\\left(1+x\\right)}\\right)",
            None,
            &[],
        ),
        ("f''\\left(e^{\\frac{2\\pi}{11}}\\right)", None, &[]),
    ]);
    let got = result_of(&r);
    assert!(!got.contains('i') || got.contains("\\sinh"), "{r:#}");
    assert!(got.contains("\\sinh"), "{r:#}");
}

#[test]
fn integrals_with_shifts_eighths_and_undefined_bounds() {
    let r = solve_with(&[(
            "\\int_{0}^{\\frac{\\pi}{2}}\\frac{2\\sec^{2}\\left(x\\right)\\tan\\left(x\\right)}{e^{\\sec^{2}\\left(x\\right)}}dx",
            None,
            &[],
        )]);
    expect(&r, "\\frac{1}{e}", &["limit from inside the interval"]);
    let r = solve_with(&[(
        "\\int_{0}^{\\frac{\\pi}{2}}\\sec^{2}(x)e^{-\\tan(x)}dx",
        None,
        &[],
    )]);
    expect(&r, "1", &["limit from inside the interval"]);
    let r = solve_with(&[(
            "\\int_{\\frac{\\pi}{2}}^{\\pi}-\\sin\\left(x\\right)\\left(\\sin\\left(x+\\frac{\\pi}{2}\\right)\\right)^{5}dx",
            None,
            &[],
        )]);
    expect(&r, "\\frac{1}{6}", &["Shift the angle"]);
    let n = notes(&r);
    assert!(!n.iter().any(|s| s.contains("Giac")), "{n:?}");
    let r = solve_with(&[("\\tan(\\frac{3\\pi}{8})", None, &[])]);
    expect(&r, "\\sqrt{2}+1", &["half-angle"]);
    let r = solve_with(&[(
        "\\int_{0}^{\\frac{\\pi}{4}}\\frac{1-\\tan\\left(x\\right)}{1-\\sin\\left(x\\right)}dx",
        None,
        &[],
    )]);
    assert!(!result_of(&r).contains("\\tan"), "{r:#}");
    // The sum's lower bound isn't cut at its = in the first step.
    let r = solve_with(&[(
        "\\sum_{k=1}^{3}\\int_{k-1}^{k}\\left(x-k\\right)^{2}dx",
        None,
        &[],
    )]);
    assert_eq!(
        r["steps"][0]["latex"].as_str().unwrap_or_default(),
        "\\sum_{k=1}^{3}\\int_{k-1}^{k}\\left(x-k\\right)^{2}dx",
        "{r:#}"
    );
}

#[test]
fn first_order_odes_by_substitution_and_branches() {
    // y′ = 2 − 1/(4x − 2y − 1): v = 4x − 2y − 1.
    let r = solve_with(&[("\\frac{dy}{dx}=2-\\frac{1}{4x-2y-1}", Some("(1,1)"), &[])]);
    expect(
        &r,
        "y=2x-\\sqrt{x-\\frac{3}{4}}-\\frac{1}{2}",
        &["substitute $v=4x-2y-1$"],
    );
    let r = solve_with(&[
        ("\\frac{dy}{dx}=2-\\frac{1}{4x-2y-1}", Some("(1,1)"), &[]),
        ("y\\left(x\\right)=4", None, &[]),
    ]);
    expect(&r, "x=3", &[]);
    let r = solve_with(&[("y'=(x+y)^{2}", Some("(0,0)"), &[])]);
    expect(&r, "y=\\tan\\left(x\\right)-x", &["substitute $v=x+y$"]);
    // √y: native separation, no false warning.
    let r = solve_with(&[("y'=6x^{2}\\sqrt{y}", Some("(1,9)"), &[])]);
    expect(&r, "y=x^{6}+4x^{3}+4", &["Separate the variables"]);
    assert!(
        !notes(&r).iter().any(|s| s.contains("doesn't agree")),
        "{r:#}"
    );
    let r = solve_with(&[("y'=x\\sqrt{y}", Some("(0,4)"), &[])]);
    expect(
        &r,
        "y=\\frac{x^{4}}{16}+x^{2}+4",
        &["Separate the variables"],
    );
    // |x| comes off on the interval through the starting point.
    let r = solve_with(&[("y-xy'=y^{2}", Some("(1,\\frac{1}{2})"), &[])]);
    expect(&r, "y=\\frac{x}{x+1}", &["the bars come off"]);
    let r = solve_with(&[
        ("y-xy'=y^{2}", Some("(1,\\frac{1}{2})"), &[]),
        ("y\\left(x\\right)=\\frac{2}{3}", None, &[]),
    ]);
    expect(&r, "x=2", &[]);
}

// ---- Week of 2026-12-14 .. 12-20 -----------------------------------------

#[test]
fn maximum_and_minimum_of_one_variable() {
    // Daily 12-15: y = sin x cos x has largest value 1/2.
    let r = solve_rows(
        &["\\max\\left(\\sin\\left(x\\right)\\cos\\left(x\\right)\\right)"],
        &[],
    );
    assert_eq!(r["answer"], "\\frac{1}{2}", "{r:#}");
    let n = notes(&r);
    assert!(
        n.iter().any(|s| s.contains("Use $\\sin^2 u=1-\\cos^2 u$")),
        "{n:#?}"
    );
    assert!(
        n.iter().any(|s| s.contains("so it is the maximum value")),
        "{n:#?}"
    );
    // The critical-points choice on f(x) no longer crashes.
    let r = reply(
        &json!([{"id": 1, "latex": "f\\left(x\\right)=\\frac{2\\ln(x)}{x^{2}}"}]),
        1,
        "f\\left(x\\right)=\\frac{2\\ln(x)}{x^{2}}",
        Some("critical"),
    );
    assert_eq!(
        result_of(&r),
        "\\maxf=\\frac{1}{e}\\approx0.367879441171\\text{at}x=\\sqrt{e}",
        "{r:#}"
    );
    // Daily 12-19: a cos t + b sin t peaks at √(a² + b²) = 540.
    let row = "g(t)=324\\cos(t)-432\\sin(t)";
    let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
    let got = result_of(&r);
    assert!(
        got.starts_with("\\maxg=540") && got.contains("\\ming=-540"),
        "{r:#}"
    );
    assert!(notes(&r).iter().any(|s| s.contains("Take arctan")), "{r:#}");
    // Daily 12-20: the drug model peaks at 2^{-2/3} = ∛2/2.
    let row = "y(t)=\\frac{4}{3}\\left(e^{-0.05t}-e^{-0.2t}\\right)";
    let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
    assert!(
        result_of(&r).starts_with("\\maxy=\\frac{\\sqrt[3]{2}}{2}"),
        "{r:#}"
    );
    // Similar: x³ − 3x has a local max 2 and local min −2, no overall ones.
    let row = "f(x)=x^{3}-3x";
    let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
    let got = result_of(&r);
    assert!(
        got.contains("localminimum}-2") && got.contains("localmaximum}2"),
        "{r:#}"
    );
    let r = solve_rows(&["\\min\\left(x^{2}-4x+7\\right)"], &[]);
    assert_eq!(r["answer"], "3", "{r:#}");
}

#[test]
fn parametric_second_derivative() {
    // Daily 12-14: x = tan t, y = sin t, d²y/dx² = −3cos⁴t sin t.
    let r = solve_rows(
        &[
            "x\\left(t\\right)=\\tan\\left(t\\right)",
            "y\\left(t\\right)=\\sin\\left(t\\right)",
            "\\frac{d^{2}y}{dx^{2}}",
        ],
        &[],
    );
    assert_eq!(
        result_of(&r),
        "\\frac{d^{2}y}{dx^{2}}=-3\\cos^{4}\\left(t\\right)\\sin\\left(t\\right)",
        "{r:#}"
    );
    let r = solve_rows(
        &[
            "x\\left(t\\right)=\\tan\\left(t\\right)",
            "y\\left(t\\right)=\\sin\\left(t\\right)",
            "\\frac{d^{2}y}{dx^{2}}|_{t=\\frac{\\pi}{6}}",
        ],
        &[],
    );
    expect(&r, "-\\frac{27}{32}", &["chain rule", "divided by"]);
    // Similar: the cycloid x = t − sin t, y = 1 − cos t.
    let r = solve_rows(
        &[
            "x(t)=t-\\sin(t)",
            "y(t)=1-\\cos(t)",
            "\\frac{dy}{dx}|_{t=\\frac{\\pi}{2}}",
        ],
        &[],
    );
    expect(&r, "1", &[]);
}

#[test]
fn inverse_functions_are_not_division() {
    // Daily 12-15: g(t) = t + t³, f = g⁻¹, f″(2) = −3/32.
    let r = solve_rows(
        &[
            "g\\left(t\\right)=t+t^{3}",
            "f\\left(x\\right)=g^{-1}\\left(x\\right)",
            "f''\\left(2\\right)",
        ],
        &[],
    );
    expect(&r, "-\\frac{3}{32}", &["inverse of", "Checked numerically"]);
    // The same as f(g(t)) = t.
    let r = solve_rows(
        &[
            "g\\left(t\\right)=t+t^{3}",
            "f\\left(g\\left(t\\right)\\right)=t",
            "f'\\left(2\\right)",
        ],
        &[],
    );
    expect(&r, "\\frac{1}{4}", &[]);
    // Daily 12-16: only f(3) = 2 and f′(3) = 4 are known.
    let r = solve_rows(
        &[
            "f\\left(3\\right)=2",
            "f'\\left(3\\right)=4",
            "g\\left(x\\right)=f^{-1}\\left(x\\right)",
            "g'\\left(2\\right)",
        ],
        &[],
    );
    expect(&r, "\\frac{1}{4}", &["The row"]);
    // Similar: the inverse of eˣ + x at 1 (x = 0), derivative 1/2.
    let r = solve_rows(&["h(x)=e^{x}+x", "k(x)=h^{-1}(x)", "k'(1)"], &[]);
    expect(&r, "\\frac{1}{2}", &[]);
}

#[test]
fn differential_forms_and_other_letters() {
    // Daily 12-18: M dx + N dy = 0 is a differential equation, so
    // y(16) is its value there, never 16·y.
    let r = solve_rows(
            &[
                "30y\\sqrt{5x}dx+\\left(x+4\\right)\\left(\\left(5x\\right)^{\\frac{3}{2}}-10y\\left(x+4\\right)^{\\frac{3}{2}}\\right)dy=0",
                "y\\left(1\\right)=1",
                "16+y\\left(16\\right)",
            ],
            &[],
        );
    assert!(result_of(&r).starts_with("18"), "{r:#}");
    // Similar, exact: y dx − x dy = 0 through (1, 2) is y = 2x.
    let r = solve_rows(&["y\\ dx-x\\ dy=0", "y(1)=2", "y(3)"], &[]);
    expect(&r, "6", &[]);
    // Daily 12-20: y′ with t and no x is an equation in t.
    let r = solve_rows(&["y(0)=0", "y'=0.2e^{-0.2t}-0.05y"], &[]);
    let got = result_of(&r);
    assert!(
        got.starts_with("y=") && got.contains("{20}") && !got.contains('x'),
        "{r:#}"
    );
    assert!(
        notes(&r).iter().any(|s| s.contains("linear in $y$")),
        "{r:#}"
    );
}

#[test]
fn integrals_with_floors_bars_and_roots() {
    // Daily 12-20: ∫₀⁵ ⌊x⌋⌈x⌉/x² = 4 (the piece from 0 to 1 is 0).
    let r = solve_rows(
        &["\\int_{0}^{5}\\frac{\\lfloor x\\rfloor\\lceil x\\rceil}{x^{2}}dx"],
        &[],
    );
    expect(&r, "4", &["worked out on its own"]);
    let r = solve_rows(
        &["\\int_{0}^{100}\\lceil x\\rceil\\lfloor x\\rfloor dx"],
        &[],
    );
    expect(&r, "333300", &[]);
    // Daily 12-20: √(1 − sin²x) = |cos x|, split where cos x = 0.
    let r = solve_rows(&["\\int_{0}^{2\\pi}\\sqrt{1-\\sin^{2}(x)}dx"], &[]);
    expect(&r, "4", &["Pythagorean identity", "split the integral"]);
    // Daily 12-18: x sin(πx − π/2) − |x| on [−1, 1].
    let r = solve_rows(
            &["\\int_{-1}^{1}\\left(x\\sin\\left(\\pi x-\\frac{\\pi}{2}\\right)-\\left|x\\right|\\right)dx"],
            &[],
        );
    expect(&r, "-1", &["split the integral"]);
    // Similar: ∫₋₂³ |x − 1| dx = 9/2 + 2 = 13/2.
    let r = solve_rows(&["\\int_{-2}^{3}\\left|x-1\\right|dx"], &[]);
    expect(&r, "\\frac{13}{2}", &[]);
    // Daily 12-20: ∫ xˣ(1 + ln x) dx is xˣ, natively.
    let r = solve_rows(&["\\int x^{x}(1+\\ln(x))dx"], &[]);
    expect(&r, "x^{x}+C", &[]);
}

#[test]
fn limit_conditions_on_differential_equations() {
    // Daily 12-20: y′ = xˣ(1 + ln x), y → 1 as x → 0⁺, y(e)/y′(e) = 1/2.
    let r = solve_rows(
        &[
            "y'=x^{x}(1+\\ln(x))",
            "\\lim_{x\\to0^{+}}y(x)=1",
            "\\frac{y(e)}{y'(e)}",
        ],
        &[],
    );
    expect(&r, "\\frac{1}{2}", &["Use the condition"]);
    // Similar: y′ = 1/(1 + x²) with y → 0 as x → 0⁺ is arctan x.
    let r = solve_rows(
        &["y'=\\frac{1}{1+x^{2}}", "\\lim_{x\\to0^{+}}y(x)=0", "y(1)"],
        &[],
    );
    expect(&r, "\\frac{\\pi}{4}", &[]);
}

#[test]
fn final_answers_simplified_with_named_steps() {
    // Daily 12-14: arccosh 1 − arcsinh 1 + √2.
    let r = solve_rows(
            &["\\int_{1}^{\\infty}\\left(\\sinh^{-1}\\left(x\\right)-\\cosh^{-1}\\left(x\\right)\\right)dx"],
            &[],
        );
    expect(
        &r,
        "\\sqrt{2}-\\ln\\left(\\sqrt{2}+1\\right)",
        &["Inverse hyperbolic values as logarithms"],
    );
    // Daily 12-17: (−70π − 92)/4 shares a 2.
    let r = solve_rows(
            &[
                "f\\left(x\\right)=\\frac{3\\csc\\left(x\\right)\\sec\\left(x\\right)+14x}{10\\tan\\left(x\\right)-8}",
                "f'\\left(\\frac{\\pi}{4}\\right)",
            ],
            &[],
        );
    expect(
        &r,
        "\\frac{-35\\pi-46}{2}",
        &["Cancel the common factor $2$"],
    );
    // Daily 12-15: π² + 42π + 441 is (π + 21)², and (π + 21) comes out.
    let r = solve_rows(
        &[
            "f\\left(x\\right)=\\cosh\\left(i\\cdot\\frac{1+3x}{7-\\pi x}\\right)",
            "f''\\left(\\pi\\right)",
        ],
        &[],
    );
    let n = notes(&r);
    assert!(n.iter().any(|s| s.contains("perfect square")), "{n:#?}");
    assert!(!result_of(&r).contains("441"), "{r:#}");
    // Similar: (6√2 + 9)/12 and arcsinh(3/4) = ln 2.
    let r = solve_rows(&["\\frac{6\\sqrt{2}+9}{12}"], &[]);
    expect(&r, "\\frac{2\\sqrt{2}+3}{4}", &[]);
    let r = solve_rows(&["\\operatorname{arcsinh}\\left(\\frac{3}{4}\\right)"], &[]);
    expect(&r, "\\ln\\left(2\\right)", &[]);
}

#[test]
fn recognized_constants() {
    // Daily 12-17: ∫₀^{π/2} arctan(sin x cos x)/(sin x cos x) = π ln φ.
    let r = solve_rows(
            &["\\int_{0}^{\\frac{\\pi}{2}}\\frac{\\tan^{-1}\\left(\\sin\\left(x\\right)\\cos\\left(x\\right)\\right)}{\\sin\\left(x\\right)\\cos\\left(x\\right)}dx"],
            &[],
        );
    expect(
        &r,
        "\\pi\\ln\\left(\\frac{\\sqrt{5}+1}{2}\\right)",
        &["recognized from the number"],
    );
    // Daily 12-14: ∫₀¹ arctan x / x = Catalan's G; the answer row stays a number.
    let r = solve_rows(&["\\int_{0}^{1}\\frac{\\arctan\\left(x\\right)}{x}dx"], &[]);
    expect(&r, "\\mathrm{G}", &["Catalan's constant"]);
    assert!(
        r["answer"]
            .as_str()
            .unwrap_or_default()
            .starts_with("0.9159"),
        "{r:#}"
    );
}

fn answer_of(v: &Value) -> String {
    v["answer"].as_str().unwrap_or_default().replace(' ', "")
}

#[test]
fn sums_with_many_terms() {
    // Daily 12-20: I(k) = ∫₀ᵏ ⌊x⌋⌈x⌉/x² dx = k − 1, Σ to 2026.
    let r = solve_rows(
        &[
            "I(k)=\\int_{0}^{k}\\frac{\\lfloor x\\rfloor\\lceil x\\rceil}{x^{2}}dx",
            "\\sum_{k=1}^{2026}I(k)",
        ],
        &[],
    );
    expect(&r, "2051325", &["unit pieces", "power-sum"]);
    // The same written out (fewer terms), and a ⌊x⌋·x piece formula.
    let r = solve_rows(
        &[
            "I(k)=\\int_{0}^{k}\\frac{\\lfloor x\\rfloor\\lceil x\\rceil}{x^{2}}dx",
            "\\sum_{k=1}^{10}I(k)",
        ],
        &[],
    );
    expect(&r, "45", &[]);
    let r = solve_rows(
        &["J(m)=\\int_{1}^{m}\\lfloor x\\rfloor x\\ dx", "J(7)"],
        &[],
    );
    expect(&r, "\\frac{203}{2}", &[]);
    // Polynomial and geometric terms, kept exact.
    let r = solve_rows(&["\\sum_{k=1}^{2026}k^{2}"], &[]);
    expect(&r, "2774077201", &["power-sum"]);
    let r = solve_rows(&["\\sum_{k=1}^{120}\\left(\\frac{1}{2}\\right)^{k}"], &[]);
    expect(&r, "1-\\frac{1}{2^{120}}", &["geometric"]);
    let r = solve_rows(&["\\sum_{k=1}^{100}\\left(\\frac{1}{2}\\right)^{k}"], &[]);
    assert!(
        result_of(&r).starts_with("\\frac{1267650600228229401496703205375}"),
        "{r:#}"
    );
    // Daily 12-18: g(y) = Σ y^{2k} to 1013, g'(1) = Σ 2k = 1013·1014.
    let r = solve_rows(
        &[
            "g\\left(y\\right)=\\sum_{k=1}^{1013}y^{2k}",
            "g'\\left(1\\right)",
        ],
        &[],
    );
    expect(&r, "1027182", &["L'Hôpital's rule twice"]);
}

#[test]
fn integro_differential_rows() {
    // Daily 12-26: a memory term ∫₀ˣe^{x−s}y(s)ds (was a wrong number).
    let r = solve_rows(
            &[
                "f\\left(x\\right)=\\left(\\frac{3}{2}x-\\frac{3}{8}\\right)e^{5x}+\\frac{32}{3}e^{4x}+\\left(2x+\\frac{713}{24}\\right)e^{x}",
                "y''-10y'+25y+\\int_{0}^{x}e^{x-s}y\\left(s\\right)ds=f\\left(x\\right)",
                "y\\left(0\\right)=10",
                "y'\\left(0\\right)=40",
                "y\\left(1\\right)",
            ],
            &[],
        );
    expect(
        &r,
        "8e^{4}+6e^{5}+2e",
        &["Differentiating under the integral sign"],
    );
}

#[test]
fn double_and_triple_integrals() {
    let r = solve_rows(&["\\int_{0}^{1}\\int_{0}^{x}xy\\ dy\\ dx"], &[]);
    expect(&r, "\\frac{1}{8}", &["inside integral first"]);
    // No antiderivative of e^{x²} inside: swap the order.
    let r = solve_rows(&["\\int_{0}^{1}\\int_{y}^{1}e^{x^{2}}dxdy"], &[]);
    expect(&r, "\\frac{e-1}{2}", &["so swap the order"]);
    let r = solve_rows(
        &["\\int_{0}^{1}\\int_{x}^{1}\\sin\\left(y^{2}\\right)dydx"],
        &[],
    );
    expect(
        &r,
        "\\frac{1-\\cos\\left(1\\right)}{2}",
        &["so swap the order"],
    );
    let r = solve_rows(
        &["\\int_{0}^{2}\\int_{0}^{1}\\int_{0}^{3}xyz\\ dz\\ dy\\ dx"],
        &[],
    );
    expect(&r, "\\frac{9}{2}", &[]);
    // Daily 12-15: numerically, recognized as 7ζ(3)/8.
    let r = solve_rows(
            &["\\int_{0}^{1}\\int_{0}^{1}\\frac{1}{\\left(1-x\\right)\\left(1-y\\right)}\\ln\\left(\\frac{\\left(2-x\\right)\\left(2-y\\right)}{2-xy}\\right)dxdy"],
            &[],
        );
    expect(
        &r,
        "\\frac{7\\zeta\\left(3\\right)}{8}",
        &["recognized from the number"],
    );
}

#[test]
fn regression_rows_give_exact_fitted_letters() {
    // Daily 11-25: the least-squares line through (1, 2), (3, 5), (4, 11)
    // is m = 39/14, b = −10/7, so f(12) = 32.
    let r = solve_rows(
        &[
            "x_{1}=\\left[1,3,4\\right]",
            "y_{1}=\\left[2,5,11\\right]",
            "y_{1}\\sim mx_{1}+b",
            "m\\cdot12+b",
        ],
        &[],
    );
    let got = result_of(&r);
    assert!(got.ends_with("=32"), "{r:#}");
    let n = notes(&r);
    assert!(n.iter().any(|s| s.contains("least squares")), "{n:#?}");
}

#[test]
fn linear_systems_of_three_rows() {
    // Daily 12-12: A′ = B − A, B′ = C − B, C′ = A − C from (1, 0, 0);
    // B = C first again at t = 2π/√3.
    symbolic::set_test_budget(30_000);
    let rows = json!([
        {"id": 1, "latex": "A'\\left(t\\right)=B\\left(t\\right)-A\\left(t\\right)", "seeds": "(0,1)"},
        {"id": 2, "latex": "B'\\left(t\\right)=C\\left(t\\right)-B\\left(t\\right)", "seeds": "(0,0)"},
        {"id": 3, "latex": "C'\\left(t\\right)=A\\left(t\\right)-C\\left(t\\right)", "seeds": "(0,0)"},
        {"id": 4, "latex": "B\\left(t\\right)=C\\left(t\\right)"},
    ]);
    let r = reply(&rows, 4, "B\\left(t\\right)=C\\left(t\\right)", None);
    let n = notes(&r);
    assert!(
        n.iter().any(|s| s.contains("characteristic polynomial")),
        "{n:#?}"
    );
    let steps = r["steps"].to_string();
    assert!(steps.contains("\\\\frac{2\\\\sqrt{3}\\\\pi }{3}"), "{r:#}");
}

#[test]
fn two_equations_solved_by_hand() {
    // Daily 12-09: a double root of 2x³ + ax + 3 needs p = 0 and p′ = 0.
    symbolic::set_test_budget(30_000);
    let rows = json!([
        {"id": 1, "latex": "2x^{3}+ax+3=0"},
        {"id": 2, "latex": "6x^{2}+a=0"},
    ]);
    let r = reply(&rows, 1, "2x^{3}+ax+3=0", Some("giac:system"));
    expect(
        &r,
        "x=\\frac{\\sqrt[3]{6}}{2},\\ a=-\\frac{3\\sqrt[3]{36}}{2}",
        &["Solve the first equation for $a$", "Put each value back"],
    );
}

#[test]
fn identity_in_x_matches_coefficients() {
    // Daily 12-11: d/dx[(x − k)⁵(x + 3)⁷] = (x − k)⁴(x + 3)⁶(px + 1)
    // for every x gives k = 2 and p = 12.
    symbolic::set_test_budget(30_000);
    let latex = "\\frac{d}{dx}\\left(\\left(x-k\\right)^{5}\\left(x+3\\right)^{7}\\right)=\\left(x-k\\right)^{4}\\left(x+3\\right)^{6}\\left(px+1\\right)";
    let rows = json!([{"id": 1, "latex": latex}]);
    let r = reply(&rows, 1, latex, Some("solve:k"));
    expect(
        &r,
        "k=2",
        &["match power by power", "find the other letters"],
    );
}

#[test]
fn clairaut_and_quadratic_in_the_derivative() {
    let r = solve_rows(&["y=xy'+(y')^{2}"], &[]);
    expect(
        &r,
        "y=C^{2}+Cx",
        &["Clairaut's equation", "singular solution"],
    );
    let r = solve_rows(&["(y')^{2}-3y'+2=0"], &[]);
    expect(
        &r,
        "y=C+x\\quad\\text{or}\\quad y=C_{2}+2x",
        &["quadratic in"],
    );
    // Daily 12-19: u = x², v = y² makes it Clairaut; the line through
    // (1, √3) gives y(2)² = 9 (the singular solution gives 8).
    let ode = "xy^{2}(y')^{2}-y(x^{2}+y^{2})y'+x(y^{2}+1)=0";
    let r = solve_rows(&[ode, "y(1)=\\sqrt{3}", "y(2)^{2}"], &[]);
    expect(
        &r,
        "9\\quad\\text{or}\\quad 8",
        &[
            "Change letters to $u=x^{2}$",
            "The other solution through the starting point",
        ],
    );
    let r = solve_rows(&["y(1)=\\sqrt{3}", ode], &[]);
    expect(
        &r,
        "y^{2}=2x^{2}+1\\quad\\text{or}\\quad y^{2}=x^{2}+2\\left|x\\right|",
        &["second solution through it"],
    );
}

#[test]
fn hypergeometric_and_polynomial_solutions() {
    // Daily 12-16: ₂F₁(½, ½; 1; 16x) = (2/π)K(4√x), y(1/32) = Γ(¼)²/(2π^{3/2}).
    let r = solve_rows(
        &[
            "x\\left(1-16x\\right)y''+\\left(1-32x\\right)y'-4y=0",
            "y\\left(0\\right)=1",
            "y\\left(\\frac{1}{32}\\right)",
        ],
        &[],
    );
    expect(
        &r,
        "\\frac{\\left(\\Gamma\\left(\\frac{1}{4}\\right)\\right)^{2}}{2\\pi^{\\frac{3}{2}}}",
        &["Gauss's hypergeometric equation"],
    );
    let r = solve_rows(&["x\\left(1-x\\right)y''+\\left(2-3x\\right)y'-y=0"], &[]);
    expect(
        &r,
        "y=\\frac{C_{1}\\ln\\left(1-x\\right)}{x}",
        &["hypergeometric"],
    );
    // Daily 12-18: a polynomial y with y(y' − 1) = 8x³ + 34x² + 78x + 60.
    let r = solve_rows(
        &[
            "y\\left(\\frac{dy}{dx}-1\\right)=8x^{3}+34x^{2}+78x+60",
            "y\\left(2\\right)",
        ],
        &[],
    );
    expect(&r, "32", &["polynomial solution"]);
}

#[test]
fn integrating_factor_for_differential_forms() {
    // Daily 12-18: μ = (x + 4)^{−5/2} makes it exact; y(16) = 2.
    let r = solve_rows(
        &[
            "30y\\sqrt{5x}dx+(x+4)\\left[(5x)^{\\frac{3}{2}}-10y(x+4)^{\\frac{3}{2}}\\right]dy=0",
            "y(1)=1",
            "16+y(16)",
        ],
        &[],
    );
    expect(
        &r,
        "18",
        &["multiplying by $\\mu", "The solution is $\\psi"],
    );
}

#[test]
fn max_on_a_circle_or_interval() {
    // Daily 12-19: |z| = 4, max Re((75 + 117i)z + (96 + 144i)/z) = 540.
    let r = solve_rows(
        &[
            "\\left|z\\right|=4",
            "\\max\\operatorname{Re}\\left(\\left(75+117i\\right)z+\\frac{96+144i}{z}\\right)",
        ],
        &[],
    );
    assert_eq!(answer_of(&r), "540", "{r:#}");
    assert!(
        notes(&r)
            .iter()
            .any(|n| n.contains("goes all the way round")),
        "{r:#}"
    );
    let r = solve_rows(
        &["\\max_{0\\le t\\le 2\\pi}\\left(324\\cos(t)-432\\sin(t)\\right)"],
        &[],
    );
    assert_eq!(answer_of(&r), "540", "{r:#}");
    let r = solve_rows(&["\\min_{0\\le x\\le 3}\\left(x^{3}-3x\\right)"], &[]);
    assert_eq!(answer_of(&r), "-2", "{r:#}");
    assert!(
        notes(&r).iter().any(|n| n.contains("closed interval")),
        "{r:#}"
    );
}

#[test]
fn rows_relating_two_functions() {
    // Daily 12-19: 2f = 2g + 1, f(0) = ½, g' = tan³x + tan x.
    let r = solve_rows(
        &[
            "2f(x)=2g(x)+1",
            "f(0)=\\frac{1}{2}",
            "g'(x)=\\tan^{3}(x)+\\tan(x)",
            "\\frac{f(\\frac{\\pi}{3})}{g(\\frac{\\pi}{3})}",
        ],
        &[],
    );
    expect(&r, "\\frac{4}{3}", &["so everything is about $g$"]);
}

#[test]
fn differential_rows_in_any_letter() {
    // Daily 12-27: A' = A(1 − A), A(0) = 1/4, A(T) = 3/4 is a logistic
    // ODE in A, so T = 2 ln 3 (A(T) was read as A·T before).
    for ode in [
        "A'=A\\left(1-A\\right)",
        "\\frac{dA}{dt}=A\\left(1-A\\right)",
    ] {
        let r = solve_rows(
            &[
                ode,
                "A\\left(0\\right)=\\frac{1}{4}",
                "A\\left(T\\right)=\\frac{3}{4}",
            ],
            &[],
        );
        expect(&r, "T=2\\ln\\left(3\\right)", &["Separate the variables"]);
    }
    // Similar: P' = 2P through (0, 3) gives P(1) = 3e².
    let r = solve_rows(&["P'=2P", "P(0)=3", "P(1)"], &[]);
    expect(&r, "3e^{2}", &[]);
}

#[test]
fn critical_points_checked_restricted_and_at_corners() {
    // Daily 12-27: f = arcsin((sin x + cos x)/√2)/x for x > π/4. Squaring
    // gave x = −π/8 and 3π/8, which aren't critical; the extrema are
    // the corners x = π/4 + kπ.
    let row = "f\\left(x\\right)=\\frac{1}{x}\\sin^{-1}\\left(\\frac{1}{\\sqrt{2}}\\sin\\left(x\\right)+\\frac{1}{\\sqrt{2}}\\cos\\left(x\\right)\\right)\\left\\{x>\\frac{\\pi}{4}\\right\\}";
    let r = reply(&json!([{"id": 1, "latex": row}]), 1, row, Some("critical"));
    let got = result_of(&r);
    assert!(
        got.contains("\\frac{2}{8k+1}")
            && got.contains("k\\ge1")
            && !got.contains("\\frac{3\\pi}{8}"),
        "{r:#}"
    );
    let n = notes(&r);
    assert!(n.iter().any(|s| s.contains("came from squaring")), "{n:#?}");
    assert!(n.iter().any(|s| s.contains("a corner")), "{n:#?}");
    // 1 − 2 sin x cos x = 0 only touches zero: it was "no real solution".
    let r = reply(
        &json!([{"id": 1, "latex": "1-2\\cos(x)\\sin(x)"}]),
        1,
        "1-2\\cos(x)\\sin(x)",
        Some("roots:x"),
    );
    expect(
        &r,
        "x=\\pi k+\\frac{\\pi}{4}",
        &["$2\\sin u\\cos u=\\sin 2u$"],
    );
}

#[test]
fn alternating_sums_and_quartic_integrals() {
    // Daily 12-27: the sum of f at its extrema, Σ f(π/4 + nπ), is
    // Σ 2(−1)ⁿ/(4n+1) = π/(2√2) + ln(1+√2)/√2 − 2.
    let r = solve_rows(
            &[
                "f\\left(x\\right)=\\frac{1}{x}\\sin^{-1}\\left(\\frac{1}{\\sqrt{2}}\\sin\\left(x\\right)+\\frac{1}{\\sqrt{2}}\\cos\\left(x\\right)\\right)",
                "\\sum_{n=1}^{\\infty}f\\left(\\frac{\\pi}{4}+n\\pi\\right)",
            ],
            &[],
        );
    let got = result_of(&r);
    assert!(got.contains("\\approx-0.266054025"), "{r:#}");
    assert!(!got.starts_with("\\approx"), "{r:#}");
    let n = notes(&r);
    assert!(n.iter().any(|s| s.contains("is a whole number")), "{n:#?}");
    assert!(n.iter().any(|s| s.contains("geometric series")), "{n:#?}");
    // Similar: Σ (−1)ⁿ/(3n+1) = (3 ln 2 + √3π)/9, and Leibniz's π/4.
    let r = solve_rows(&["\\sum_{n=0}^{\\infty}\\frac{(-1)^{n}}{3n+1}"], &[]);
    expect(&r, "\\frac{3\\ln\\left(2\\right)+\\sqrt{3}\\pi}{9}", &[]);
    let r = solve_rows(&["\\sum_{n=0}^{\\infty}\\frac{(-1)^{n}}{2n+1}"], &[]);
    expect(&r, "\\frac{\\pi}{4}", &[]);
    // ∫₀¹ 1/(1+t⁴) natively: x⁴ + 1 = (x² + √2x + 1)(x² − √2x + 1), and
    // the logs combine to 2√2 ln(√2 + 1).
    let r = solve_rows(&["\\int_{0}^{1}\\frac{1}{1+t^{4}}dt"], &[]);
    expect(
        &r,
        "\\frac{2\\sqrt{2}\\ln\\left(\\sqrt{2}+1\\right)+\\sqrt{2}\\pi}{8}",
        &[
            "Factor the bottom by completing the square",
            "Combine the logs",
        ],
    );
    assert!(!notes(&r).iter().any(|s| s.contains("Giac")), "{r:#}");
    let r = solve_rows(
        &["\\sqrt{2}\\ln\\left(4\\sqrt{2}+8\\right)-\\sqrt{2}\\ln\\left(8-4\\sqrt{2}\\right)"],
        &[],
    );
    expect(
        &r,
        "2\\sqrt{2}\\ln\\left(\\sqrt{2}+1\\right)",
        &["write what is inside as a square"],
    );
}

#[test]
fn wave_on_a_half_line_with_an_end_row() {
    // Daily 12-21: u_tt = u_xx for x ≥ 0 with u_tt + 12u = 7u_x at x = 0:
    // u(ln 2, 2 ln 2) = 155/64 (d'Alembert on the whole line gave 147/64).
    let r = solve_rows(
        &[
            "\\frac{\\partial^{2}u}{\\partial t^{2}}=\\frac{\\partial^{2}u}{\\partial x^{2}}",
            "u(x,0)=3(1-e^{-x})^{2}",
            "u_{t}(x,0)=6e^{-x}(1-e^{-x})",
            "u_{tt}(0,t)+12u(0,t)=7u_{x}(0,t)",
            "u(\\ln(2),2\\ln(2))",
        ],
        &[],
    );
    expect(&r, "\\frac{155}{64}", &["There is a row for the end"]);
    // Similar, speed 2 and a Robin end u_x = u: H' + 2H = −2e^{−2t}.
    let r = solve_rows(
        &[
            "\\frac{\\partial^{2}u}{\\partial t^{2}}=4\\frac{\\partial^{2}u}{\\partial x^{2}}",
            "u(x,0)=e^{-x}",
            "u_{t}(x,0)=0",
            "u_{x}(0,t)=u(0,t)",
            "u(1,1)",
        ],
        &[],
    );
    expect(&r, "\\frac{1-e^{2}}{2e^{3}}", &[]);
}

#[test]
fn principal_logs_degrees_dots_and_pole_bounds() {
    // Daily 12-23: Log² of −e^{2πix}(1−uv)/(1+uv) over the unit cube is
    // −π⁴/48, never 0 (the antiderivative jumped a branch cut).
    let r = solve_rows(
            &["\\int_{0}^{1}\\int_{0}^{1}\\int_{0}^{1}\\frac{\\ln\\left(-e^{2\\pi ix}\\frac{1-uv}{1+uv}\\right)^{2}}{1-u^{2}v^{2}}dxdudv"],
            &[],
        );
    expect(&r, "-\\frac{\\pi^{4}}{48}", &["principal logarithm"]);
    // Daily 12-27: the degree sign.
    let r = solve_rows(&["\\int_{0}^{180}\\sin\\left(x^{\\circ}\\right)dx"], &[]);
    expect(&r, "\\frac{360}{\\pi}", &[]);
    let r = solve_rows(&["\\sin\\left(30^{\\circ}\\right)"], &[]);
    expect(&r, "\\frac{1}{2}", &[]);
    // Daily 12-27: 1 + x + x² + … + x²⁰²⁶ reads, and the common factor
    // x²⁰²⁷ − 1 cancels: 2 − e.
    let r = solve_rows(
        &["\\int_{1}^{e}\\frac{x^{-1}-x^{2026}}{1+x+x^{2}+...+x^{2026}}dx"],
        &[],
    );
    expect(&r, "2-e", &["Cancel the common factor $x^{2027}-1$"]);
    let r = solve_rows(&["1+x+x^{2}+...+x^{5}"], &[]);
    expect(&r, "x^{5}+x^{4}+x^{3}+x^{2}+x+1", &[]);
    // Daily 12-21 and 12-27: tan(π/2) at a bound is a limit, giving 1.
    let r = solve_rows(
            &["\\int_{0}^{\\frac{\\pi}{2}}\\frac{\\ln\\left(1+\\tan\\left(x\\right)\\right)}{1+\\sin\\left(2x\\right)}dx"],
            &[],
        );
    expect(&r, "1", &["use its limit from inside the interval"]);
}

/// This week's daily problems (2026-12-28, 12-29) that Solve got wrong.
#[test]
fn week_of_2026_12_28() {
    let ask = |rows: &[&str], op: Option<&str>| {
        let list: Vec<Value> = rows
            .iter()
            .enumerate()
            .map(|(k, l)| json!({"id": k + 1, "latex": l}))
            .collect();
        let id = rows.len() as u64;
        reply(&Value::Array(list), id, rows[rows.len() - 1], op)
    };
    // g = f⁻¹ with f given by an equation: g′(1) = 1/f′(2) = 28/9.
    let r = ask(
        &[
            "18f\\left(x\\right)^{3}+2f\\left(x\\right)=x^{3}+6x",
            "g\\left(x\\right)=f^{-1}\\left(x\\right)",
            "g'\\left(1\\right)",
        ],
        None,
    );
    assert_eq!(r["answer"], "\\frac{28}{9}", "{r}");
    // y(t − 1) and y(1/x) in the equation: not read as products.
    let r = ask(
        &[
            "y'\\left(t\\right)=y\\left(t-1\\right)",
            "y\\left(0\\right)=1",
            "y\\left(2\\right)",
        ],
        None,
    );
    assert!(r["error"].as_str().unwrap().contains("delay"), "{r}");
    let r = ask(
        &[
            "y''\\left(x\\right)=\\frac{2}{x^{2}}y\\left(\\frac{1}{x}\\right)",
            "y\\left(1\\right)=1",
            "y\\left(4\\right)",
        ],
        None,
    );
    assert!(r["error"].as_str().unwrap().contains("delay"), "{r}");
    // x and y of an unsolved system aren't constants.
    let r = ask(
        &[
            "x'=y-x^{3}",
            "y'=-x-y^{3}",
            "x\\left(0\\right)=1",
            "y\\left(0\\right)=0",
            "\\lim_{t\\to\\infty}t\\left(x^{2}+y^{2}\\right)",
        ],
        None,
    );
    assert!(r["error"].as_str().unwrap().contains("system"), "{r}");
    // f(x, y) on x > 0, y > 0: the maximum there, not its mirror image.
    let f = "f\\left(x,y\\right)=\\frac{xy}{1+xy}e^{-\\frac{x^{2}+3y^{2}}{4}}\\left\\{x>0\\right\\}\\left\\{y>0\\right\\}";
    let r = ask(&[f], Some("max"));
    let res = r["result"].as_str().unwrap();
    assert!(res.contains("0.2246") && res.contains("(1.0894"), "{r}");
    let r = ask(&[f], Some("critical"));
    let res = r["result"].as_str().unwrap();
    assert!(!res.contains("test fails") && !res.contains("-1.08"), "{r}");
    // f(x) = ∫₀ˣ 1/f(t) dt: f′ = 1/f with f(0) = 0, so f(3) = √6.
    let r = ask(
        &[
            "f\\left(x\\right)=\\int_{0}^{x}\\frac{1}{f\\left(t\\right)}dt",
            "f\\left(3\\right)",
        ],
        None,
    );
    assert_eq!(r["answer"], "\\sqrt{6}", "{r}");
}
