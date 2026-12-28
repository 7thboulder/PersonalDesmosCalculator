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
            let numeric = matches!(p.parts.last().map(|x| &x.kind), Some(PartKind::Number(_)));
            assert!(
                !numeric || p.value.is_finite(),
                "{} seed {seed}: value {}",
                t.id,
                p.value
            );
            // Each part's own answer is marked right.
            for (i, part) in p.parts.iter().enumerate() {
                let given: Vec<String> = match &part.kind {
                    PartKind::Equations(e) => e.eqs.clone(),
                    _ => vec![part.answer.clone()],
                };
                let m = mark_part(part, &given);
                if !m.right {
                    bad.push(format!(
                        "{} seed {seed}: part {i}'s own answer {:?} marked {m:?}",
                        t.id, given
                    ));
                }
            }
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
        assert_eq!(
            format!("{:?}", t.make(7)),
            format!("{:?}", t.make(7)),
            "{}",
            t.id
        );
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

/// A PDE problem's graph opens as a live simulation: the engine reads its
/// rows as one.
#[test]
fn pde_graphs_simulate() {
    for t in templates().filter(|t| t.kind == Kind::Pde) {
        for seed in 0..6 {
            let p = t.make(seed);
            let Some(g) = &p.graph else {
                panic!("{} has nothing to open", t.id);
            };
            if g.three_d {
                continue;
            }
            let rows: Vec<RowInput> = g
                .rows
                .iter()
                .enumerate()
                .map(|(i, l)| RowInput {
                    id: i as u64,
                    latex: l.clone(),
                    ..Default::default()
                })
                .collect();
            let out = analyze(&rows);
            assert!(
                out[0].pde.is_some(),
                "{} seed {seed}: {:?} isn't simulated: {:?}",
                t.id,
                g.rows,
                out[0].error
            );
            for (r, a) in g.rows.iter().zip(&out) {
                assert!(
                    a.error
                        .as_deref()
                        .map_or(true, |e| !e.contains("doesn't use")
                            && !e.contains("needs ")),
                    "{} seed {seed}: {r}: {:?}",
                    t.id,
                    a.error
                );
            }
        }
    }
}

/// Every Dynamics problem has motion to play, and every part has a label.
#[test]
fn dynamics_have_motion() {
    for t in templates().filter(|t| t.kind == Kind::Dynamics) {
        let p = t.make(3);
        let m = p
            .motion
            .as_ref()
            .unwrap_or_else(|| panic!("{} has no motion", t.id));
        assert!(
            m.t.len() > 100
                && m.series
                    .iter()
                    .all(|s| s.len() == m.t.len() && s.iter().all(|v| v.is_finite())),
            "{}",
            t.id
        );
        assert!(
            matches!(p.parts[0].kind, PartKind::Equations(_)),
            "{} doesn't start with setting up",
            t.id
        );
    }
}

/// Every answer, step and statement for a few seeds, to read through:
/// `cargo test -p graph-expr --lib practice::tests::dump -- --ignored --nocapture`.
#[test]
#[ignore]
fn dump() {
    for t in templates() {
        for seed in 0..12 {
            let p = t.make(seed);
            let mut all = vec![p.answer.clone()];
            for l in &p.lines {
                all.push(match l {
                    Line::Text(s) | Line::Math(s) => s.clone(),
                });
            }
            for part in &p.parts {
                all.push(part.answer.clone());
                all.push(part.ask.clone());
            }
            for s in &p.steps {
                all.push(s.latex.clone());
                all.push(s.note.clone());
            }
            all.extend(p.hints.iter().cloned());
            for a in all {
                println!("{}\t{seed}\t{a}", t.id);
            }
        }
    }
}

/// Prints worked solutions for reading: `PRACTICE_ONLY=phys- cargo test
/// -p graph-expr --lib show_solutions -- --ignored --nocapture`.
#[test]
#[ignore]
fn show_solutions() {
    let only = std::env::var("PRACTICE_ONLY").unwrap_or_default();
    for t in templates().filter(|t| t.id.starts_with(&only)) {
        let p = t.make(1);
        println!("==== {} ({})\nIDEA: {}", t.id, p.title, p.idea);
        for s in &p.steps {
            if s.heading {
                println!("## {}", s.note);
                continue;
            }
            println!("- {}\n    {}", s.note, s.latex);
            if !s.why.is_empty() {
                println!("    WHY: {}", s.why);
            }
        }
        for v in &p.verify {
            println!("CHECK: {}\n    {}", v.note, v.latex);
        }
        println!("ANSWER: {}", p.answer);
    }
}

/// Writes every piece of shown LaTeX to `$PRACTICE_LATEX_OUT`, one
/// `id<TAB>latex` per line, so a browser test can render each in MathQuill.
#[test]
#[ignore]
fn export_latex() {
    use std::fmt::Write;
    let mut out = String::new();
    let inline = |text: &str, id: &str, out: &mut String| {
        for (k, seg) in text.split('$').enumerate() {
            if k % 2 == 1 && !seg.is_empty() {
                let _ = writeln!(out, "{id}\t{}", seg.replace('\n', " "));
            }
        }
    };
    for t in templates() {
        for seed in 0..3 {
            let p = t.make(seed);
            let id = format!("{}#{seed}", t.id);
            for s in p.steps.iter().chain(&p.verify) {
                if !s.latex.is_empty() {
                    let _ = writeln!(out, "{id}\t{}", s.latex);
                }
                inline(&s.note, &id, &mut out);
                inline(&s.why, &id, &mut out);
            }
            inline(&p.idea, &id, &mut out);
            for h in &p.hints {
                inline(h, &id, &mut out);
            }
            for part in &p.parts {
                inline(&part.ask, &id, &mut out);
                let _ = writeln!(out, "{id}\t{}", part.answer);
            }
            let _ = writeln!(out, "{id}\t{}", p.answer);
        }
    }
    std::fs::write(std::env::var("PRACTICE_LATEX_OUT").unwrap(), out).unwrap();
}

/// Every worked solution explains itself: the key idea, at least three
/// steps with reasons, and a way to check the answer; and its LaTeX has
/// balanced brackets.
#[test]
fn worked_solutions_explain() {
    let mut bad = Vec::new();
    for t in templates() {
        for seed in 0..4 {
            let p = t.make(seed);
            let steps: Vec<_> = p.steps.iter().filter(|s| !s.heading).collect();
            let whys = steps.iter().filter(|s| !s.why.is_empty()).count();
            if p.idea.is_empty() || steps.len() < 3 || whys < 2 || p.verify.is_empty() {
                bad.push(format!(
                    "{}: idea {}, {} steps, {} whys, {} checks",
                    t.id,
                    !p.idea.is_empty(),
                    steps.len(),
                    whys,
                    p.verify.len()
                ));
                break;
            }
            for s in p.steps.iter().chain(&p.verify) {
                let l = &s.latex;
                let opens = l.matches('{').count() as i64 - l.matches("\\{").count() as i64;
                let closes = l.matches('}').count() as i64 - l.matches("\\}").count() as i64;
                if opens != closes || l.matches("\\left").count() != l.matches("\\right").count() {
                    bad.push(format!("{} seed {seed}: unbalanced {l}", t.id));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} worked solutions fall short:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
