use super::*;

fn value_of(rows: &[String]) -> Result<f64, String> {
    let input: Vec<RowInput> = rows
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.clone(),
            ..Default::default()
        })
        .collect();
    let last = analyze(&input).pop().unwrap();
    match last.value {
        Some(Value::Number(v)) => Ok(v),
        Some(Value::Complex(re, im)) if im.abs() < 1e-9 => Ok(re),
        other => Err(format!("{:?} / {:?}", other, last.error)),
    }
}

fn close(v: f64, want: f64) -> bool {
    (v - want).abs() <= 1e-6 * (1.0 + want.abs())
}

/// Every template, over many seeds: the engine's own numeric value of the
/// problem, and of the exact answer, must agree with the answer.
#[test]
fn every_template_checks_out() {
    let seeds: u64 = std::env::var("PRACTICE_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(40);
    let mut bad = Vec::new();
    for t in templates() {
        for seed in 0..seeds {
            let p = t.make(seed);
            assert!(
                p.value.is_finite(),
                "{} seed {seed}: value {}",
                t.id,
                p.value
            );
            assert!(
                !p.hints.is_empty() && !p.steps.is_empty(),
                "{} has no hints or steps",
                t.id
            );
            for c in &p.checks {
                match value_of(&c.rows) {
                    Ok(v) if close(v, c.want) => {}
                    got => bad.push(format!(
                        "{} seed {seed}: {:?} gave {got:?}, want {}",
                        t.id, c.rows, c.want
                    )),
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} failures:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn same_seed_same_problem() {
    for t in templates() {
        assert_eq!(t.make(7), t.make(7), "{}", t.id);
    }
}

#[test]
fn ids_are_unique() {
    let mut seen = std::collections::HashSet::new();
    for t in templates() {
        assert!(seen.insert(t.id), "{} twice", t.id);
    }
}

#[test]
fn every_daily_slot_has_templates() {
    for (k, l) in DAILY_SET {
        assert!(
            templates().any(|t| t.kind == k && t.level == l),
            "{k:?} {l:?}"
        );
    }
}

#[test]
fn marks_exact_and_decimal_answers() {
    let want = std::f64::consts::PI / 4.0;
    assert!(mark("\\frac{\\pi}{4}", want).right);
    assert!(mark("0.7854", want).right);
    assert!(!mark("0.785", want).right);
    assert!(mark("y\\left(2\\right)=\\frac{\\pi}{4}", want).right);
    assert!(mark("", want).problem.is_some());
    assert!(mark("x+", want).problem.is_some());
}

#[test]
#[ignore]
fn show() {
    let id = std::env::var("T").unwrap_or_default();
    for t in templates().filter(|t| id.is_empty() || t.id == id) {
        let p = t.make(
            std::env::var("S")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(1),
        );
        println!(
            "== {} ({})\n{:?}\nanswer {} = {}",
            t.id, p.title, p.lines, p.answer, p.value
        );
        for h in &p.hints {
            println!("hint: {h}");
        }
        for s in &p.steps {
            println!("step: {} || {}", s.note, s.latex);
        }
        for c in &p.checks {
            println!("check {:?} -> {:?}", c.rows, value_of(&c.rows));
        }
    }
}
