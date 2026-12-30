//! Probability simulations: random walks, Markov chains and sample means
//! for the central limit theorem. Each is a list worked out once per edit,
//! from a seed, so a slider on the number of steps (or samples) grows the
//! same walk, chain or pile of means as it plays: the first n steps never
//! change when n goes up.

use super::statistics::{dist_of, fold_const};
use super::*;
use crate::stats::{self, Dist};

/// The most steps, states or samples in one simulation.
const MAX_STEPS: f64 = 1_000_000.0;
/// The most numbers drawn for one `samplemeans` (sample size × samples).
const MAX_DRAWN: f64 = 20_000_000.0;
const MAX_STATES: usize = 50;

fn whole(v: &Val) -> Option<f64> {
    match v.items.as_slice() {
        [Item::Num(l)] if !v.list => match l.clone().fold() {
            Low::Const(c) if c.is_finite() => Some(c),
            _ => None,
        },
        _ => None,
    }
}

fn numbers(v: &Val) -> Option<Vec<f64>> {
    v.items
        .iter()
        .map(|i| match i {
            Item::Num(l) => match l.clone().fold() {
                Low::Const(c) if c.is_finite() => Some(c),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn point(x: f64, y: f64) -> Item {
    Item::Point(Low::Const(x), Low::Const(y))
}

/// A transition matrix typed as its rows one after another, each row
/// scaled to add up to 1.
pub(crate) fn transitions(p: &[f64]) -> Result<Vec<Vec<f64>>, String> {
    let k = (p.len() as f64).sqrt().round() as usize;
    if k == 0 || k * k != p.len() || k > MAX_STATES {
        return Err(format!(
            "A transition matrix is k² probabilities, row by row (k states, up to {MAX_STATES}); this one has {}",
            p.len()
        ));
    }
    let mut rows = Vec::with_capacity(k);
    for (i, row) in p.chunks(k).enumerate() {
        if row.iter().any(|v| *v < 0.0) {
            return Err(format!(
                "Row {} of the transition matrix has a negative probability",
                i + 1
            ));
        }
        let total: f64 = row.iter().sum();
        if total <= 0.0 {
            return Err(format!("Row {} of the transition matrix is all 0", i + 1));
        }
        rows.push(row.iter().map(|v| v / total).collect());
    }
    Ok(rows)
}

/// The chain's states from `start` (1 to k), `n` steps.
pub(crate) fn chain(rows: &[Vec<f64>], start: usize, n: usize, rng: &mut stats::Rng) -> Vec<usize> {
    let mut out = Vec::with_capacity(n + 1);
    let mut s = start;
    out.push(s);
    for _ in 0..n {
        let u = rng.next();
        let row = &rows[s - 1];
        let mut acc = 0.0;
        let mut next = row.len();
        for (j, p) in row.iter().enumerate() {
            acc += p;
            if u < acc {
                next = j + 1;
                break;
            }
        }
        // Rounding can leave u past the last sum: take the last state
        // that can follow.
        if next == row.len() {
            next = row
                .iter()
                .rposition(|p| *p > 0.0)
                .map_or(row.len(), |j| j + 1);
        }
        s = next;
        out.push(s);
    }
    out
}

/// The long-run share of time in each state: π with πP = π, Σπ = 1, by
/// Gaussian elimination. A chain with more than one closed class has no
/// one answer; then this is the average over the start states of where
/// the chain goes, which is still a stationary distribution.
pub(crate) fn stationary(rows: &[Vec<f64>]) -> Vec<f64> {
    let k = rows.len();
    // (Pᵀ − I) π = 0 with the last equation replaced by Σπ = 1.
    let mut a = vec![vec![0.0; k + 1]; k];
    for i in 0..k {
        for j in 0..k {
            a[i][j] = rows[j][i] - if i == j { 1.0 } else { 0.0 };
        }
    }
    for j in 0..k {
        a[k - 1][j] = 1.0;
    }
    a[k - 1][k] = 1.0;
    let solved = (|| {
        for col in 0..k {
            let pivot = (col..k).max_by(|x, y| a[*x][col].abs().total_cmp(&a[*y][col].abs()))?;
            if a[pivot][col].abs() < 1e-12 {
                return None;
            }
            a.swap(col, pivot);
            for r in 0..k {
                if r != col {
                    let f = a[r][col] / a[col][col];
                    for c in col..=k {
                        a[r][c] -= f * a[col][c];
                    }
                }
            }
        }
        Some((0..k).map(|i| a[i][k] / a[i][i]).collect::<Vec<f64>>())
    })();
    match solved {
        Some(pi) if pi.iter().all(|v| *v > -1e-9) => pi.into_iter().map(|v| v.max(0.0)).collect(),
        _ => {
            // Average the distributions from each start, after many steps
            // (Cesàro averages, so periodic chains settle too).
            let mut total = vec![0.0; k];
            for s in 0..k {
                let mut d = vec![0.0; k];
                d[s] = 1.0;
                let mut sum = vec![0.0; k];
                for _ in 0..2000 {
                    let mut next = vec![0.0; k];
                    for i in 0..k {
                        for j in 0..k {
                            next[j] += d[i] * rows[i][j];
                        }
                    }
                    d = next;
                    for j in 0..k {
                        sum[j] += d[j];
                    }
                }
                for j in 0..k {
                    total[j] += sum[j] / 2000.0 / k as f64;
                }
            }
            total
        }
    }
}

impl Env {
    /// The seed for the draw: the one typed, or the row's own.
    fn sim_seed(&self, typed: Option<&Val>, usage: &str, problems: &mut Problems) -> Option<u64> {
        match typed {
            None => Some(self.next_seed()),
            Some(v) => match whole(v) {
                Some(s) => Some(stats::seed_of(&[s.to_bits()])),
                None => {
                    problems.error(format!("The seed must be a number: try {usage}"));
                    None
                }
            },
        }
    }

    fn sim_count(&self, v: &Val, what: &str, problems: &mut Problems) -> Option<usize> {
        match whole(v) {
            Some(n) if (0.0..=MAX_STEPS).contains(&n) => Some(n.round() as usize),
            Some(_) => {
                problems.error(format!("The number of {what} must be 0 to 1,000,000"));
                None
            }
            None => {
                problems.error(format!(
                    "The number of {what} must be a number that doesn't depend on x or y"
                ));
                None
            }
        }
    }

    /// `randomwalk(n)`, `randomwalk(n, seed)`: the points (k, Sₖ) of a walk
    /// of n steps of ±1, from 0. `planewalk` walks the square lattice of
    /// the plane: the points it visits, from the origin.
    pub(super) fn random_walk(&self, plane: bool, args: Vec<Val>, problems: &mut Problems) -> Val {
        let usage = if plane {
            "planewalk(n) or planewalk(n, seed)"
        } else {
            "randomwalk(n) or randomwalk(n, seed)"
        };
        if args.is_empty() || args.len() > 2 {
            problems.error(format!("Try {usage}"));
            return Val::nan();
        }
        let Some(n) = self.sim_count(&args[0], "steps", problems) else {
            return Val::nan();
        };
        let Some(seed) = self.sim_seed(args.get(1), usage, problems) else {
            return Val::nan();
        };
        let mut rng = stats::Rng::new(seed);
        let mut items = Vec::with_capacity(n + 1);
        let (mut x, mut y) = (0.0, 0.0);
        items.push(point(0.0, 0.0));
        for k in 1..=n {
            if plane {
                match rng.below(4) {
                    0 => x += 1.0,
                    1 => x -= 1.0,
                    2 => y += 1.0,
                    _ => y -= 1.0,
                }
                items.push(point(x, y));
            } else {
                y += if rng.next() < 0.5 { 1.0 } else { -1.0 };
                items.push(point(k as f64, y));
            }
        }
        Val::list(items)
    }

    /// `walkends(n, N)`: where N walks of n steps end, the walks
    /// `randomwalk(n, 1)` to `randomwalk(n, N)`, so a few drawn with those
    /// seeds are among them.
    pub(super) fn walk_ends(&self, args: Vec<Val>, problems: &mut Problems) -> Val {
        let [n, count] = args.as_slice() else {
            problems.error("Try walkends(n, N): where N walks of n steps end");
            return Val::nan();
        };
        let (Some(n), Some(count)) = (
            self.sim_count(n, "steps", problems),
            self.sim_count(count, "walks", problems),
        ) else {
            return Val::nan();
        };
        if (n as f64) * (count as f64) > MAX_DRAWN {
            problems.error("That takes too many steps: keep n × N under 20 million");
            return Val::nan();
        }
        Val::list(
            (1..=count)
                .map(|j| {
                    let mut rng = stats::Rng::new(stats::seed_of(&[(j as f64).to_bits()]));
                    let end: f64 = (0..n)
                        .map(|_| if rng.next() < 0.5 { 1.0 } else { -1.0 })
                        .sum();
                    Item::Num(Low::Const(end))
                })
                .collect(),
        )
    }

    /// `markov(P, s, n)`, `markov(P, s, n, seed)`: the states (1 to k) a
    /// chain with transition matrix P visits in n steps from state s.
    pub(super) fn markov(&self, args: Vec<Val>, problems: &mut Problems) -> Val {
        let usage = "markov(P, s, n): P the transition probabilities row by row, s the start state, n the steps";
        if args.len() < 3 || args.len() > 4 {
            problems.error(format!("Try {usage}"));
            return Val::nan();
        }
        let Some(p) = numbers(&args[0]) else {
            problems.error("The transition matrix must be a list of numbers, row by row");
            return Val::nan();
        };
        let rows = match transitions(&p) {
            Ok(r) => r,
            Err(e) => {
                problems.error(e);
                return Val::nan();
            }
        };
        let start = match whole(&args[1]) {
            Some(s) if s.fract() == 0.0 && s >= 1.0 && s as usize <= rows.len() => s as usize,
            _ => {
                problems.error(format!(
                    "The start state must be a whole number from 1 to {}",
                    rows.len()
                ));
                return Val::nan();
            }
        };
        let Some(n) = self.sim_count(&args[2], "steps", problems) else {
            return Val::nan();
        };
        let Some(seed) = self.sim_seed(args.get(3), "markov(P, s, n, seed)", problems) else {
            return Val::nan();
        };
        let mut rng = stats::Rng::new(seed);
        Val::list(
            chain(&rows, start, n, &mut rng)
                .into_iter()
                .map(|s| Item::Num(Low::Const(s as f64)))
                .collect(),
        )
    }

    /// `stationary(P)`: the long-run share of time in each state.
    pub(super) fn stationary(&self, args: Vec<Val>, problems: &mut Problems) -> Val {
        let p = match args.as_slice() {
            [p] => numbers(p),
            _ => None,
        };
        let Some(p) = p else {
            problems.error("Try stationary(P), with P the transition probabilities row by row");
            return Val::nan();
        };
        match transitions(&p) {
            Ok(rows) => Val::list(
                stationary(&rows)
                    .into_iter()
                    .map(|v| Item::Num(Low::Const(v)))
                    .collect(),
            ),
            Err(e) => {
                problems.error(e);
                Val::nan()
            }
        }
    }

    /// `samplemeans(D, n, N)`, `samplemeans(L, n, N)` and a seed after
    /// them: N means of n values drawn from the distribution D, or from the
    /// list L with replacement.
    pub(super) fn sample_means(&self, args: Vec<Val>, problems: &mut Problems) -> Val {
        let usage =
            "samplemeans(D, n, N): N means of samples of size n from a distribution D (or a list)";
        if args.len() < 3 || args.len() > 4 {
            problems.error(format!("Try {usage}"));
            return Val::nan();
        }
        enum Source {
            Dist(Dist),
            List(Vec<f64>),
        }
        let source = if let Some((kind, params)) = dist_of(&args[0]) {
            let d = params
                .iter()
                .map(fold_const)
                .collect::<Option<Vec<f64>>>()
                .and_then(|p| Dist::from_args(kind, &p));
            match d {
                Some(d) => Source::Dist(d),
                None => {
                    problems.error(format!("Try {}", kind.usage()));
                    return Val::nan();
                }
            }
        } else {
            match numbers(&args[0]) {
                Some(l) if args[0].list && !l.is_empty() => Source::List(l),
                _ => {
                    problems.error(format!("Try {usage}"));
                    return Val::nan();
                }
            }
        };
        let (Some(n), Some(count)) = (
            self.sim_count(&args[1], "values in each sample", problems),
            self.sim_count(&args[2], "samples", problems),
        ) else {
            return Val::nan();
        };
        if (n as f64) * (count as f64) > MAX_DRAWN {
            problems.error("That draws too many numbers: keep n × N under 20 million");
            return Val::nan();
        }
        let Some(seed) = self.sim_seed(args.get(3), "samplemeans(D, n, N, seed)", problems) else {
            return Val::nan();
        };
        if n == 0 {
            problems.error("Each sample needs at least 1 value");
            return Val::nan();
        }
        let mut rng = stats::Rng::new(seed);
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            let total: f64 = match &source {
                Source::Dist(d) => d.sample(n, &mut rng).iter().sum(),
                Source::List(l) => (0..n).map(|_| l[rng.below(l.len())]).sum(),
            };
            items.push(Item::Num(Low::Const(total / n as f64)));
        }
        Val::list(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stationary_of_a_weather_chain() {
        let rows = transitions(&[0.7, 0.2, 0.1, 0.3, 0.4, 0.3, 0.2, 0.3, 0.5]).unwrap();
        let pi = stationary(&rows);
        // πP = π.
        for j in 0..3 {
            let next: f64 = (0..3).map(|i| pi[i] * rows[i][j]).sum();
            assert!((next - pi[j]).abs() < 1e-12);
        }
        assert!((pi.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn reducible_chain_still_gets_an_answer() {
        // Two absorbing states.
        let rows = transitions(&[1.0, 0.0, 0.0, 0.5, 0.0, 0.5, 0.0, 0.0, 1.0]).unwrap();
        let pi = stationary(&rows);
        assert!((pi.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(pi[1] < 1e-9);
    }

    #[test]
    fn chain_visits_states_as_often_as_pi_says() {
        let rows = transitions(&[0.7, 0.2, 0.1, 0.3, 0.4, 0.3, 0.2, 0.3, 0.5]).unwrap();
        let pi = stationary(&rows);
        let mut rng = stats::Rng::new(7);
        let states = chain(&rows, 1, 200_000, &mut rng);
        for (k, p) in pi.iter().enumerate() {
            let share = states.iter().filter(|s| **s == k + 1).count() as f64 / states.len() as f64;
            assert!((share - p).abs() < 0.01, "state {}: {share} vs {p}", k + 1);
        }
    }

    #[test]
    fn rows_are_scaled_and_bad_sizes_refused() {
        let rows = transitions(&[1.0, 3.0, 2.0, 2.0]).unwrap();
        assert_eq!(rows, vec![vec![0.25, 0.75], vec![0.5, 0.5]]);
        assert!(transitions(&[0.5, 0.5, 1.0]).is_err());
        assert!(transitions(&[0.0, 0.0, 1.0, 0.0]).is_err());
    }
}
