//! Practice problems like the daily ones (an integral, a derivative or a
//! differential equation at a level from beginner to hard), made from
//! templates for each technique with new numbers each time.
//!
//! A template builds the problem from its answer's side: it picks the
//! numbers, works the problem out with them exactly, and so knows the
//! answer's exact form, its value, the hints and the worked solution
//! without asking Solve (which still gets some daily problems wrong).
//! Each problem also carries checks: rows the engine evaluates on its own,
//! numerically, which must come to the same value. The tests run every
//! template over many seeds against them.

mod derivatives;
mod exact;
mod integrals;
mod odes;
mod physics;

pub use exact::{Lin, Q};

use crate::{analyze, RowInput, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Integral,
    Derivative,
    Differential,
    /// A Physics mode problem (forces, motion, energy, momentum, torque).
    Physics,
}

impl Kind {
    pub const ALL: [Kind; 4] = [
        Kind::Integral,
        Kind::Derivative,
        Kind::Differential,
        Kind::Physics,
    ];

    /// The name the daily problems use: integral, derivative, differential.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Integral => "integral",
            Kind::Derivative => "derivative",
            Kind::Differential => "differential",
            Kind::Physics => "physics",
        }
    }

    pub fn from_name(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    Beginner,
    Easy,
    Medium,
    Hard,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Beginner, Level::Easy, Level::Medium, Level::Hard];

    /// As the daily problems write it: BEGINNER, EASY, MEDIUM, HARD.
    pub fn name(self) -> &'static str {
        match self {
            Level::Beginner => "BEGINNER",
            Level::Easy => "EASY",
            Level::Medium => "MEDIUM",
            Level::Hard => "HARD",
        }
    }

    pub fn from_name(s: &str) -> Option<Level> {
        Level::ALL
            .into_iter()
            .find(|l| l.name().eq_ignore_ascii_case(s))
    }
}

/// The levels the daily problems come in: integrals at all four, the others
/// from easy up. A practice set is one problem of each.
pub const DAILY_SET: [(Kind, Level); 10] = [
    (Kind::Integral, Level::Beginner),
    (Kind::Integral, Level::Easy),
    (Kind::Integral, Level::Medium),
    (Kind::Integral, Level::Hard),
    (Kind::Derivative, Level::Easy),
    (Kind::Derivative, Level::Medium),
    (Kind::Derivative, Level::Hard),
    (Kind::Differential, Level::Easy),
    (Kind::Differential, Level::Medium),
    (Kind::Differential, Level::Hard),
];

/// One line of a problem, as documents store lines: text with math between
/// `$` signs, or a line of math.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Text(String),
    Math(String),
}

/// One step of the worked solution: what is done, in words (math between
/// `$` signs), and the result as LaTeX.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub note: String,
    pub latex: String,
}

/// Rows the engine evaluates numerically; the last must come to `want`.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub rows: Vec<String>,
    pub want: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// Which template made it; with the seed, the same problem again.
    pub template: &'static str,
    pub seed: u64,
    pub kind: Kind,
    pub level: Level,
    /// The technique, as the record groups problems: "Integration by parts".
    pub topic: &'static str,
    pub title: String,
    pub lines: Vec<Line>,
    /// The exact answer, as LaTeX.
    pub answer: String,
    pub value: f64,
    pub hints: Vec<String>,
    pub steps: Vec<Step>,
    pub checks: Vec<Check>,
    /// A physics problem's scene, to open in Physics mode.
    pub scene: Option<crate::physics::scene::Scene>,
}

/// A small, fast, seedable random source (SplitMix64), so a problem can be
/// made again from its seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x5DEE_CE66_D1CE_4E5B)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number from `lo` to `hi`, both included.
    pub fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }

    /// A whole number from `lo` to `hi` other than 0.
    pub fn nonzero(&mut self, lo: i64, hi: i64) -> i64 {
        loop {
            let n = self.int(lo, hi);
            if n != 0 {
                return n;
            }
        }
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() % items.len() as u64) as usize]
    }

    pub fn chance(&mut self, p: f64) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }
}

/// Builds a problem a line at a time.
pub(crate) struct Build {
    pub(crate) scene: Option<crate::physics::scene::Scene>,
    title: String,
    lines: Vec<Line>,
    hints: Vec<String>,
    steps: Vec<Step>,
    checks: Vec<Check>,
}

impl Build {
    pub fn new(title: impl Into<String>) -> Build {
        Build {
            scene: None,
            title: title.into(),
            lines: Vec::new(),
            hints: Vec::new(),
            steps: Vec::new(),
            checks: Vec::new(),
        }
    }

    pub fn text(&mut self, t: impl Into<String>) -> &mut Self {
        self.lines.push(Line::Text(t.into()));
        self
    }

    pub fn math(&mut self, m: impl Into<String>) -> &mut Self {
        self.lines.push(Line::Math(m.into()));
        self
    }

    pub fn hint(&mut self, h: impl Into<String>) -> &mut Self {
        self.hints.push(h.into());
        self
    }

    pub fn step(&mut self, note: impl Into<String>, latex: impl Into<String>) -> &mut Self {
        self.steps.push(Step {
            note: note.into(),
            latex: latex.into(),
        });
        self
    }

    /// The engine evaluates `rows`; the last must come to `want`.
    pub fn check(&mut self, rows: &[&str], want: f64) -> &mut Self {
        self.checks.push(Check {
            rows: rows.iter().map(|r| r.to_string()).collect(),
            want,
        });
        self
    }

    pub fn checks(&mut self, rows: Vec<String>, want: f64) -> &mut Self {
        self.checks.push(Check { rows, want });
        self
    }

    pub fn done(&mut self, answer: &Lin) -> Done {
        self.done_with(answer.latex(), answer.value())
    }

    pub fn done_with(&mut self, answer: String, value: f64) -> Done {
        // The exact answer must itself come to the value.
        self.checks.push(Check {
            rows: vec![answer.clone()],
            want: value,
        });
        Done {
            title: std::mem::take(&mut self.title),
            lines: std::mem::take(&mut self.lines),
            answer,
            value,
            hints: std::mem::take(&mut self.hints),
            steps: std::mem::take(&mut self.steps),
            checks: std::mem::take(&mut self.checks),
            scene: self.scene.take(),
        }
    }
}

/// What a template makes; the registry adds who made it.
pub(crate) struct Done {
    title: String,
    lines: Vec<Line>,
    answer: String,
    value: f64,
    hints: Vec<String>,
    steps: Vec<Step>,
    checks: Vec<Check>,
    scene: Option<crate::physics::scene::Scene>,
}

/// A template: an id that never changes (the record keeps it), where it
/// sits, the technique, and the function that makes a problem.
pub struct Template {
    pub id: &'static str,
    pub kind: Kind,
    pub level: Level,
    pub topic: &'static str,
    make: fn(&mut Rng) -> Done,
}

impl Template {
    pub fn make(&self, seed: u64) -> Problem {
        let mut rng = Rng::new(seed);
        let d = (self.make)(&mut rng);
        Problem {
            template: self.id,
            seed,
            kind: self.kind,
            level: self.level,
            topic: self.topic,
            title: d.title,
            lines: d.lines,
            answer: d.answer,
            value: d.value,
            hints: d.hints,
            steps: d.steps,
            checks: d.checks,
            scene: d.scene,
        }
    }
}

pub(crate) const fn template(
    id: &'static str,
    kind: Kind,
    level: Level,
    topic: &'static str,
    make: fn(&mut Rng) -> Done,
) -> Template {
    Template {
        id,
        kind,
        level,
        topic,
        make,
    }
}

/// Every template, integrals first.
pub fn templates() -> impl Iterator<Item = &'static Template> {
    integrals::TEMPLATES
        .iter()
        .chain(derivatives::TEMPLATES.iter())
        .chain(odes::TEMPLATES.iter())
        .chain(physics::TEMPLATES.iter())
}

pub fn find(id: &str) -> Option<&'static Template> {
    templates().find(|t| t.id == id)
}

/// The same problem again, from its template and seed.
pub fn remake(id: &str, seed: u64) -> Option<Problem> {
    find(id).map(|t| t.make(seed))
}

/// A new problem of the kind and level asked for (None for any). `weight`
/// says how much more often a template comes up (1 for usual): the record
/// gives the ones missed more weight when practice focuses on misses.
/// Templates in `avoid` (the last few made) come up only when nothing else
/// fits.
pub fn generate(
    kind: Option<Kind>,
    level: Option<Level>,
    seed: u64,
    weight: &dyn Fn(&Template) -> f64,
    avoid: &[&str],
) -> Option<Problem> {
    let fits: Vec<&Template> = templates()
        .filter(|t| kind.is_none_or(|k| t.kind == k) && level.is_none_or(|l| t.level == l))
        .collect();
    let fresh: Vec<&Template> = fits
        .iter()
        .copied()
        .filter(|t| !avoid.contains(&t.id))
        .collect();
    let pool = if fresh.is_empty() { fits } else { fresh };
    if pool.is_empty() {
        return None;
    }
    let mut rng = Rng::new(seed);
    let weights: Vec<f64> = pool.iter().map(|t| weight(t).max(0.0)).collect();
    let total: f64 = weights.iter().sum();
    let mut at = if total > 0.0 {
        (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * total
    } else {
        0.0
    };
    let mut chosen = pool[pool.len() - 1];
    for (t, w) in pool.iter().zip(&weights) {
        if at < *w {
            chosen = t;
            break;
        }
        at -= w;
    }
    // Seeds stay below 2⁵³ so the panel's JavaScript numbers keep them exact.
    Some(chosen.make(rng.next() >> 11))
}

/// What marking a typed answer says.
#[derive(Clone, Debug, PartialEq)]
pub struct Marked {
    pub right: bool,
    /// The typed answer's value, when it has one.
    pub value: Option<f64>,
    /// Why it couldn't be marked (it isn't a number, say).
    pub problem: Option<String>,
}

/// Marks a typed answer against the right value. The answer may be exact
/// (π/4, 2ln(3)) or a decimal; like the daily site, it is right when it
/// agrees to four decimal places. A leading `y(2) =` is left off.
pub fn mark(given: &str, want: f64) -> Marked {
    let latex = answer_side(given);
    if latex.trim().is_empty() {
        return Marked {
            right: false,
            value: None,
            problem: Some("Type an answer first.".into()),
        };
    }
    let rows = [RowInput {
        id: 0,
        latex: latex.to_string(),
        ..Default::default()
    }];
    let out = analyze(&rows);
    let value = match out.first().and_then(|r| r.value.clone()) {
        Some(Value::Number(v)) if v.is_finite() => v,
        Some(Value::Complex(re, im)) if im.abs() < 1e-12 && re.is_finite() => re,
        _ => {
            let why = out.first().and_then(|r| r.error.clone());
            return Marked {
                right: false,
                value: None,
                problem: Some(match why {
                    Some(e) => format!("That isn't a number: {e}"),
                    None => "That isn't a number. Type the value, exact or as a decimal.".into(),
                }),
            };
        }
    };
    Marked {
        right: agrees(value, want),
        value: Some(value),
        problem: None,
    }
}

/// Four decimal places, or six significant figures for large answers.
pub fn agrees(v: f64, want: f64) -> bool {
    (v - want).abs() <= 5e-5_f64.max(5e-6 * want.abs())
}

/// The value side of a typed answer: `y(2)=3` is `3`.
fn answer_side(given: &str) -> &str {
    let mut depth = 0i32;
    let bytes = given.as_bytes();
    let mut cut = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth -= 1,
            b'=' if depth == 0 => cut = Some(i),
            _ => {}
        }
    }
    match cut {
        Some(i) => &given[i + 1..],
        None => given,
    }
}

#[cfg(test)]
mod tests;
