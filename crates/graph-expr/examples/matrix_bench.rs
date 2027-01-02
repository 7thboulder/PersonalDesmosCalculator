//! Times matrix graphs: `cargo run --release -p graph-expr --example
//! matrix_bench`. `... matrix_bench each` times each matrix function on a
//! 20×20 matrix; `... matrix_bench one LATEX` runs one row 50 times with
//! an entry changing, to profile (valgrind --tool=callgrind).

use graph_expr::{analyze_cached, Cache, RowInput};
use std::time::Instant;

fn grid(name: &str, n: usize, m: usize, f: impl Fn(usize, usize) -> String) -> RowInput {
    RowInput {
        latex: name.into(),
        matrix: Some((0..n).map(|i| (0..m).map(|j| f(i, j)).collect()).collect()),
        ..Default::default()
    }
}
fn row(l: &str) -> RowInput {
    RowInput {
        latex: l.into(),
        ..Default::default()
    }
}
fn num(i: usize, j: usize) -> String {
    format!(
        "{}",
        ((i * 7 + j * 13) % 17) as i64 - 8 + if i == j { 30 } else { 0 }
    )
}

fn time(label: &str, mut rows: Vec<RowInput>, slider: Option<usize>) {
    for (i, r) in rows.iter_mut().enumerate() {
        r.id = i as u64;
    }
    let mut cache = Cache::default();
    let first = Instant::now();
    let out = analyze_cached(&rows, &mut cache);
    let cold = first.elapsed();
    if let Some(e) = out.iter().find_map(|r| r.error.clone()) {
        println!("  !! {label}: {e}");
    }
    let reps = 20;
    let t = Instant::now();
    for k in 0..reps {
        if let Some(s) = slider {
            rows[s].latex = format!("a={}", 1.0 + k as f64 * 0.01);
        }
        std::hint::black_box(analyze_cached(&rows, &mut cache));
    }
    let warm = t.elapsed() / reps;
    println!(
        "{label:48} cold {:>9.3} ms  per update {:>9.3} ms",
        cold.as_secs_f64() * 1e3,
        warm.as_secs_f64() * 1e3
    );
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("each") {
        return each();
    }
    if let Some(f) = std::env::args().nth(2) {
        if std::env::args().nth(1).as_deref() == Some("one") {
            return one(&f, 20);
        }
    }
    let big = |n| grid("A", n, n, num);
    let slid = |n| {
        grid(
            "A",
            n,
            n,
            |i, j| if i == j { "a".into() } else { num(i, j) },
        )
    };
    for n in [3usize, 10, 20] {
        time(
            &format!("{n}x{n} A, det inv rref eig A^50"),
            vec![
                big(n),
                row("\\det\\left(A\\right)"),
                row("A^{-1}"),
                row("\\operatorname{rref}\\left(A\\right)"),
                row("\\operatorname{eigenvalues}\\left(A\\right)"),
                row("\\operatorname{eigenvectors}\\left(A\\right)"),
                row("A^{50}"),
            ],
            None,
        );
        time(
            &format!("{n}x{n} A(a) slider, same rows"),
            vec![
                row("a=1"),
                slid(n),
                row("\\det\\left(A\\right)"),
                row("A^{-1}"),
                row("\\operatorname{rref}\\left(A\\right)"),
                row("\\operatorname{eigenvalues}\\left(A\\right)"),
                row("\\operatorname{eigenvectors}\\left(A\\right)"),
                row("A^{50}"),
            ],
            Some(0),
        );
    }
    // A chain of definitions, each using the last.
    let mut rows = vec![row("a=1"), slid(10)];
    rows.push(row("B_{0}=A"));
    for i in 1..30 {
        rows.push(row(&format!(
            "B_{{{i}}}=B_{{{}}}A-\\operatorname{{inv}}\\left(A\\right)",
            i - 1
        )));
    }
    rows.push(row("\\det\\left(B_{29}\\right)"));
    time("10x10 chain of 30 matrix defs, slider", rows, Some(0));
    // Matrix used by a function and a curve.
    time(
        "2x2 rotation by slider, transformed curve",
        vec![
            row("a=1"),
            grid("R", 2, 2, |i, j| {
                ["\\cos a", "-\\sin a", "\\sin a", "\\cos a"][i * 2 + j].into()
            }),
            row("R\\left(\\cos t,\\sin t\\right)"),
            row("f\\left(x\\right)=\\det\\left(R\\right)x"),
            row("y=f\\left(x\\right)"),
        ],
        Some(0),
    );
    // Many small matrix rows.
    let mut rows = vec![row("a=1")];
    for i in 0..100 {
        rows.push(grid(&format!("M_{{{i}}}"), 3, 3, |r, c| {
            if r == c {
                format!("a+{i}")
            } else {
                num(r, c)
            }
        }));
        rows.push(row(&format!("\\det\\left(M_{{{i}}}\\right)")));
    }
    time("100 3x3 matrices + det, slider", rows, Some(0));
}

#[allow(dead_code)]
pub fn each() {
    for f in [
        "\\det\\left(A\\right)",
        "A^{-1}",
        "\\operatorname{rref}\\left(A\\right)",
        "\\operatorname{eigenvalues}\\left(A\\right)",
        "\\operatorname{eigenvectors}\\left(A\\right)",
        "A^{50}",
        "A",
    ] {
        time(
            &format!("20x20 only {f}"),
            vec![grid("A", 20, 20, num), row(f)],
            None,
        );
    }
}

#[allow(dead_code)]
pub fn one(f: &str, n: usize) {
    let mut rows = vec![grid("A", n, n, num), row(f)];
    for (i, r) in rows.iter_mut().enumerate() {
        r.id = i as u64;
    }
    let mut cache = Cache::default();
    for k in 0..50 {
        rows[0].matrix.as_mut().unwrap()[0][1] = format!("{k}");
        std::hint::black_box(analyze_cached(&rows, &mut cache));
    }
}
