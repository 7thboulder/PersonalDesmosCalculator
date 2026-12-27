//! Analysis with a cache kept across edits, as the app keeps one, must
//! match a fresh analysis of the same rows.
use graph_expr::{analyze, analyze_cached, Cache, RowAnalysis, RowInput, Value};

fn rows_of(latex: &[&str]) -> Vec<RowInput> {
    latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64 + 1,
            latex: l.to_string(),
            ..Default::default()
        })
        .collect()
}

fn number(r: &RowAnalysis) -> Option<f64> {
    match r.value {
        Some(Value::Number(v)) => Some(v),
        _ => None,
    }
}

#[test]
fn a_derivative_row_follows_its_function_once_defined() {
    let mut cache = Cache::default();
    let before = analyze_cached(&rows_of(&["d=f'(2)"]), &mut cache);
    assert!(before[0]
        .error
        .as_deref()
        .unwrap_or("")
        .contains("not a function"));
    let after = analyze_cached(&rows_of(&["d=f'(2)", "f(x)=x^2"]), &mut cache);
    assert_eq!(after[0].error, None, "{:?}", after[0]);
    // A literal-free variable shows its value under the row.
    assert_eq!(number(&after[0]), Some(4.0), "{:?}", after[0]);
}

#[test]
fn a_function_that_becomes_a_number_is_read_again() {
    let mut cache = Cache::default();
    let before = analyze_cached(&rows_of(&["f(x)=x", "c=f+1"]), &mut cache);
    assert!(before[1].error.is_some());
    let after = analyze_cached(&rows_of(&["f=2", "c=f+1"]), &mut cache);
    assert_eq!(after[1].error, None, "{:?}", after[1]);
    assert_eq!(number(&after[1]), Some(3.0));
}

#[test]
fn a_call_that_failed_elsewhere_says_why() {
    // P's g(1) fails first; the row g(1) must say why too, not "undefined".
    let out = analyze(&rows_of(&["P=(f(1),g(1))", "g(x)=2f(x)", "g(1)"]));
    assert_eq!(
        out[2].error.as_deref(),
        Some("'f' is not defined"),
        "{:?}",
        out[2]
    );
    // And each row offers sliders for every name it lacks.
    let out = analyze(&rows_of(&["P=(f(1),g(1))", "f(x)=x^2+b"]));
    assert_eq!(out[0].missing, ["b", "g"], "{:?}", out[0]);
}

#[test]
fn a_subscript_definition_is_not_missing_its_letter() {
    let out = analyze(&rows_of(&["H_n=\\sum_{k=1}^{n}\\frac{1}{k}", "H_{2}"]));
    assert_eq!(out[0].error, None, "{:?}", out[0]);
    assert!(out[0].missing.is_empty());
    assert_eq!(number(&out[1]), Some(1.5));
    // Its other letters still can be.
    let out = analyze(&rows_of(&["H_n=an"]));
    assert_eq!(out[0].missing, ["a"], "{:?}", out[0]);
    // With n defined it is H at that n, as before.
    let out = analyze(&rows_of(&["H_n=n^2", "n=3"]));
    assert_eq!(number(&out[0]), Some(9.0), "{:?}", out[0]);
}

const CORPUS: &[&str] = &[
    "a=1",
    "a=2",
    "b=a+1",
    "b=3",
    "f(x)=ax",
    "f(x)=x^2",
    "f(x)=x^2+b",
    "g(x)=f(x)+b",
    "g(x)=2f(x)",
    "f(2)",
    "g(1)",
    "H_n=n^2",
    "H_n=n^3+a",
    "H_{3}",
    "H_{a+1}",
    "y=f(x)",
    "y=g(x)",
    "L=[1,2,3]",
    "L=[a,b]",
    "L[2]",
    "\\operatorname{total}(L)",
    "n=3",
    "c=f(n)",
    "c",
    "c+1",
    "p=(a,b)",
    "p.x",
    "k=\\sum_{i=1}^{n}i",
    "k",
    "f(k)",
    "r(x)=f(x)+g(x)",
    "r(1)",
    "m(x)=\\left\\{x>0:f(x),g(x)\\right\\}",
    "m(-1)",
    "m(1)",
    "d=f'(2)",
    "d",
    "q(t)=t^2",
    "q'(3)",
    "e_1=a",
    "e_1+1",
    "s(n)=\\left\\{n=0:1,ns(n-1)\\right\\}",
    "s(4)",
    "a=b",
    "b=a",
    "w=\\int_{0}^{1}f(x)dx",
    "f=2",
    "g=a",
    "f''(1)",
    "v=g'(1)",
    "z=\\frac{d}{dx}f(x)",
    "h(x)=f'(x)",
    "h(2)",
    "j=[f(i) for i=[1...3]]",
    "j",
    "o=\\sum_{i=1}^{3}g(i)",
    "o",
    "l=\\lim_{x\\to0}f(x)",
    "l",
    "a=[1,2]",
    "y=H_{x}",
    "t_1=H_{2}",
    "t_1",
    "P=(f(1),g(1))",
    "P.y",
    "Q=\\operatorname{orbit}(f,0.5,3)",
    "\\operatorname{lyapunov}(f,0.3)",
    "y'=ay",
    "y(0)=b",
    "x'=y,y'=-ax",
    "u(0,t)=0",
    "F(x,y)=(y,-ax)",
    "\\operatorname{div}(F)",
    "y=a\\sin(bx)",
    "y<f(x)",
    "x^2+y^2=a",
    "r=a\\theta",
    "(\\cos t,a\\sin t)",
    "C=\\operatorname{rgb}(a,0,0)",
    "M=\\operatorname{mean}(L)",
    "S=\\operatorname{stdev}(L)",
    "\\operatorname{sort}(L)",
    "L.\\operatorname{sort}",
    "a\\to a+1",
    "q=x\\operatorname{with}x=a",
    "a=5\\%",
    "s(n)=\\left\\{n<1:1,2s(n-1)\\right\\}",
    "s(10)",
    "\\operatorname{taylor}(f,0,3)",
    "z=x^2+ay",
    "f(x,y)=x^2+y^2",
    "\\mathrm{seg}(p,P)",
    "\\operatorname{segment}(p,(0,0))",
    "\\operatorname{normaldist}(a,b)",
    "f(x,y)=x+y",
    "f(1,2)",
    "g(x)=\\left\\{x<0:0,1\\right\\}",
    "b=\\operatorname{length}(L)",
    "L=[1...n]",
    "w",
    "u_t=u_{xx}",
    "u(x,0)=a",
    "T=[f(1),g(2)]",
    "\\operatorname{mean}(T)",
];

fn rng(state: &mut u64) -> usize {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*state >> 33) as usize
}

fn summary(r: &graph_expr::RowAnalysis) -> String {
    format!(
        "{} kind={:?} value={:?} error={:?} slider={:?} missing={:?} curves={} graphed={}",
        r.id,
        r.kind,
        r.value,
        r.error,
        r.slider,
        r.missing,
        r.curves.len(),
        r.graphed()
    )
}

#[derive(Clone, Debug)]
enum Op {
    Insert(usize, &'static str),
    Delete(usize),
    Edit(usize, &'static str),
}

/// Plays the ops; returns the first mismatch.
fn play(ops: &[Op]) -> Option<String> {
    let mut cache = Cache::default();
    let mut rows: Vec<RowInput> = Vec::new();
    let mut next_id = 1;
    for op in ops {
        match *op {
            Op::Insert(at, l) => {
                let at = at.min(rows.len());
                rows.insert(
                    at,
                    RowInput {
                        id: next_id,
                        latex: l.into(),
                        ..Default::default()
                    },
                );
                next_id += 1;
            }
            Op::Delete(at) => {
                if at < rows.len() {
                    rows.remove(at);
                }
            }
            Op::Edit(at, l) => {
                if at < rows.len() {
                    rows[at].latex = l.into();
                }
            }
        }
        let mode = if std::env::var("FUZZ_3D").is_ok() {
            graph_expr::Mode::ThreeD
        } else {
            graph_expr::Mode::Flat
        };
        let deg = std::env::var("FUZZ_DEG").is_ok();
        let cached = graph_expr::analyze_angles(&rows, &mut cache, mode, deg);
        let fresh = graph_expr::analyze_angles(&rows, &mut Cache::default(), mode, deg);
        if format!("{cached:?}") != format!("{fresh:?}") {
            let diff: Vec<String> = cached
                .iter()
                .zip(&fresh)
                .filter(|(a, b)| a != b)
                .map(|(a, b)| {
                    format!(
                        "  cached {}\n  fresh  {}\n  CD {:?}\n  FD {:?}",
                        summary(a),
                        summary(b),
                        a,
                        b
                    )
                })
                .collect();
            let rows: Vec<&str> = rows.iter().map(|r| r.latex.as_str()).collect();
            return Some(format!("rows {rows:?}\n{}", diff.join("\n")));
        }
    }
    None
}

/// Random edits (FUZZ_RUNS sequences; FUZZ_3D, FUZZ_DEG for those modes),
/// shrunk to the fewest steps that still differ.
#[test]
#[ignore]
fn cached_matches_fresh() {
    let runs: u64 = std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    let mut failures = std::collections::BTreeMap::new();
    for run in 0..runs {
        let mut s = run * 7919 + 1;
        let mut ops = Vec::new();
        let mut len = 0usize;
        for _ in 0..30 {
            let op = rng(&mut s) % 4;
            let pick = CORPUS[rng(&mut s) % CORPUS.len()];
            let at = rng(&mut s) % (len + 1);
            if len == 0 || op == 0 {
                ops.push(Op::Insert(at, pick));
                len += 1;
            } else if op == 1 && len > 1 {
                ops.push(Op::Delete(at % len));
                len -= 1;
            } else {
                ops.push(Op::Edit(at % len, pick));
            }
        }
        if play(&ops).is_none() {
            continue;
        }
        // Shrink: drop ops while it still fails.
        let mut i = 0;
        while i < ops.len() {
            let mut fewer = ops.clone();
            fewer.remove(i);
            if play(&fewer).is_some() {
                ops = fewer;
            } else {
                i += 1;
            }
        }
        let msg = play(&ops).unwrap();
        let key = msg
            .lines()
            .skip(1)
            .map(|l| l.split_whitespace().skip(2).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("|");
        failures.entry(key).or_insert(format!("{ops:?}\n{msg}"));
    }
    assert!(
        failures.is_empty(),
        "{} kinds\n{}",
        failures.len(),
        failures.values().cloned().collect::<Vec<_>>().join("\n\n")
    );
}
