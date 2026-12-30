//! The ⚄ re-randomize button changes the graph's seed: every random draw,
//! typed seeds and the probability sims included, must change with it.
//! Its own test binary, since the seed is global to the process.

use graph_expr::{analyze, set_random_seed, RowAnalysis, RowInput, Value};

fn run(latex: &[&str]) -> Vec<RowAnalysis> {
    let input: Vec<RowInput> = latex
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64 + 1,
            latex: (*l).into(),
            ..Default::default()
        })
        .collect();
    analyze(&input)
}

fn values(out: &[RowAnalysis]) -> Vec<String> {
    out.iter()
        .map(|r| {
            assert_eq!(r.error, None);
            match &r.value {
                Some(Value::Numbers(v)) => format!("{v:?}"),
                Some(Value::Number(v)) => format!("{v}"),
                other => format!("{other:?}"),
            }
        })
        .collect()
}

const ROWS: [&str; 7] = [
    "R=\\operatorname{random}\\left(5\\right)",
    "\\operatorname{random}\\left(3,1\\right)",
    "\\operatorname{shuffle}\\left(\\left[1...9\\right],2\\right)",
    "w=\\operatorname{walkends}\\left(10,20\\right)",
    "k=\\operatorname{markov}\\left(\\left[0.5,0.5,0.2,0.8\\right],1,30,1\\right)",
    "m=\\operatorname{samplemeans}\\left(\\operatorname{expdist}\\left(1\\right),2,20\\right)",
    "u=\\operatorname{randomwalk}\\left(20,1\\right).y",
];

#[test]
fn every_draw_changes_with_the_graph_seed() {
    set_random_seed(0);
    let first = values(&run(&ROWS));
    // Same seed, same draws.
    assert_eq!(values(&run(&ROWS)), first);
    set_random_seed(12345);
    let second = values(&run(&ROWS));
    for (i, (a, b)) in first.iter().zip(&second).enumerate() {
        assert_ne!(a, b, "row {i} ({}) did not re-randomize", ROWS[i]);
    }
    // A typed seed still draws the same in two rows.
    let twice = values(&run(&[ROWS[1], ROWS[1]]));
    assert_eq!(twice[0], twice[1]);
    // Going back gives the old draws again.
    set_random_seed(0);
    assert_eq!(values(&run(&ROWS)), first);
}
