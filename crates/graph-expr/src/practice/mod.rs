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

mod answers;
mod derivatives;
mod dynamics;
mod exact;
mod expert;
mod integrals;
mod kit;
mod multiple;
mod odes;
mod pdes;
mod physics;
mod transforms;

pub use answers::{check_steps, mark_part, Mark, StepMark};

pub use exact::{Lin, Q};

use crate::{analyze, RowInput, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Integral,
    Derivative,
    Differential,
    /// A Physics mode problem (forces, motion, energy, momentum, torque).
    Physics,
    /// A physical system to model with differential equations: set the
    /// equations up, solve them, then find something about the motion.
    Dynamics,
    /// A partial differential equation (heat, wave, Laplace, transport).
    Pde,
    /// Double and triple integrals.
    Multiple,
    /// Laplace and Fourier transforms and Fourier series.
    Transform,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Integral,
        Kind::Derivative,
        Kind::Differential,
        Kind::Physics,
        Kind::Dynamics,
        Kind::Pde,
        Kind::Multiple,
        Kind::Transform,
    ];

    /// The name the daily problems use: integral, derivative, differential.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Integral => "integral",
            Kind::Derivative => "derivative",
            Kind::Differential => "differential",
            Kind::Physics => "physics",
            Kind::Dynamics => "dynamics",
            Kind::Pde => "pde",
            Kind::Multiple => "multiple",
            Kind::Transform => "transform",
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
    /// Past the daily problems' hardest: longer, with more to keep track of.
    Expert,
}

impl Level {
    pub const ALL: [Level; 5] = [
        Level::Beginner,
        Level::Easy,
        Level::Medium,
        Level::Hard,
        Level::Expert,
    ];

    /// As the daily problems write it: BEGINNER, EASY, MEDIUM, HARD (and
    /// EXPERT, which they don't have).
    pub fn name(self) -> &'static str {
        match self {
            Level::Beginner => "BEGINNER",
            Level::Easy => "EASY",
            Level::Medium => "MEDIUM",
            Level::Hard => "HARD",
            Level::Expert => "EXPERT",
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
    /// Why this step is the right move: the reasoning behind it.
    pub why: String,
    /// A heading over the steps that follow (a part of the problem), with
    /// no working of its own.
    pub heading: bool,
}

/// Rows the engine evaluates numerically; the last must come to `want`.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub rows: Vec<String>,
    pub want: f64,
}

/// One part of a problem, marked on its own: a number, an expression in
/// some variables (marked by its values at sample points), or equations
/// (marked as equivalent to the right ones).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// A short name: "Set up", "Solve", "Find x(2)". Empty for a problem
    /// of one part.
    pub label: String,
    /// What this part asks, as text with math between `$` signs.
    pub ask: String,
    /// What the answer box is for, as LaTeX shown before it: `x(t)=`.
    pub prefix: String,
    /// The answer as shown, LaTeX.
    pub answer: String,
    pub kind: PartKind,
    /// What lines of working for this part should come to, when they are
    /// expressions in these variables (a derivative's f'(x), an ODE's
    /// solution), for checking working line by line.
    pub working: Option<Expr>,
}

/// An expression in some variables, as LaTeX, with where to sample it.
#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub vars: Vec<String>,
    pub latex: String,
    /// Points to compare at, one value per variable.
    pub samples: Vec<Vec<f64>>,
    /// Right up to an added constant (an antiderivative).
    pub plus_c: bool,
    /// How close, relative to the largest value: series answers can't be
    /// summed exactly.
    pub tol: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PartKind {
    Number(f64),
    Function(Expr),
    /// Equations (one answer box each) in unknown functions of `vars`:
    /// right when they are the same equations, each maybe rearranged or
    /// scaled, or for a system any mix of them that says the same.
    Equations(Equations),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Equations {
    /// The right equations, LaTeX, in the problem's letters.
    pub eqs: Vec<String>,
    /// The unknown functions, as typed: `x`, `\theta`, `x_{1}`, `u`.
    pub unknowns: Vec<String>,
    /// What they are functions of: `t`, or `x`, `t`.
    pub vars: Vec<String>,
    /// Letters the problem gives values to (`m`, `k`), which may be typed
    /// as letters or as their values.
    pub consts: Vec<(String, f64)>,
    /// The range unknowns are sampled over (positive for a tank's depth).
    pub range: (f64, f64),
}

/// Something to open in the calculator after the problem: a PDE's live
/// simulation, or curves to look at.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub rows: Vec<String>,
    pub three_d: bool,
    /// x from, x to, y from, y to.
    pub range: Option<[f64; 4]>,
}

/// A system's motion, sampled in time, for the panel to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    /// How to draw it: "springs", "pendulum", "double", "path", "tanks",
    /// "plot" (just the curves).
    pub picture: &'static str,
    /// Numbers the picture needs (lengths, how many masses, a wall).
    pub params: Vec<f64>,
    /// Names of the quantities, as LaTeX: `x_{1}`, `\theta`.
    pub names: Vec<String>,
    pub t: Vec<f64>,
    /// One list per quantity, a value per time.
    pub series: Vec<Vec<f64>>,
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
    /// The key idea: how to recognise the method and why it works.
    pub idea: String,
    /// Ways to check the answer once it's found.
    pub verify: Vec<Step>,
    pub checks: Vec<Check>,
    /// A physics problem's scene, to open in Physics mode.
    pub scene: Option<crate::physics::scene::Scene>,
    /// The parts, in order; a problem of one part has one with no label.
    pub parts: Vec<Part>,
    pub graph: Option<Graph>,
    pub motion: Option<Motion>,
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

    /// A number from `lo` to `hi`.
    pub fn real(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * ((self.next() >> 11) as f64 / (1u64 << 53) as f64)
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
    idea: String,
    verify: Vec<Step>,
    checks: Vec<Check>,
    parts: Vec<Part>,
    pub(crate) graph: Option<Graph>,
    pub(crate) motion: Option<Motion>,
}

impl Build {
    pub fn new(title: impl Into<String>) -> Build {
        Build {
            scene: None,
            title: title.into(),
            lines: Vec::new(),
            hints: Vec::new(),
            steps: Vec::new(),
            idea: String::new(),
            verify: Vec::new(),
            checks: Vec::new(),
            parts: Vec::new(),
            graph: None,
            motion: None,
        }
    }

    /// A part asking for a number.
    pub fn part_number(
        &mut self,
        label: &str,
        ask: impl Into<String>,
        prefix: &str,
        answer: impl Into<String>,
        value: f64,
    ) -> &mut Part {
        let answer = answer.into();
        self.checks.push(Check {
            rows: vec![answer.clone()],
            want: value,
        });
        self.push_part(label, ask.into(), prefix, answer, PartKind::Number(value))
    }

    /// A part asking for an expression in `vars`, sampled at `samples`.
    pub fn part_function(
        &mut self,
        label: &str,
        ask: impl Into<String>,
        prefix: &str,
        expr: Expr,
    ) -> &mut Part {
        let answer = expr.latex.clone();
        self.push_part(label, ask.into(), prefix, answer, PartKind::Function(expr))
    }

    /// A part asking for equations.
    pub fn part_equations(
        &mut self,
        label: &str,
        ask: impl Into<String>,
        eqs: Equations,
    ) -> &mut Part {
        let answer = eqs.eqs.join(",\\ ");
        self.push_part(label, ask.into(), "", answer, PartKind::Equations(eqs))
    }

    fn push_part(
        &mut self,
        label: &str,
        ask: String,
        prefix: &str,
        answer: String,
        kind: PartKind,
    ) -> &mut Part {
        self.parts.push(Part {
            label: label.into(),
            ask,
            prefix: prefix.into(),
            answer,
            kind,
            working: None,
        });
        self.parts.last_mut().unwrap()
    }

    /// Finishes a problem made of parts: its answer is the last part's.
    pub fn done_parts(&mut self) -> Done {
        let last = self.parts.last().expect("a problem of parts has parts");
        let value = match last.kind {
            PartKind::Number(v) => v,
            _ => f64::NAN,
        };
        let answer = last.answer.clone();
        self.finish(answer, value)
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
            why: String::new(),
            heading: false,
        });
        self
    }

    /// The reasoning behind the last step.
    pub fn why(&mut self, why: impl Into<String>) -> &mut Self {
        if let Some(s) = self.steps.last_mut() {
            s.why = why.into();
        }
        self
    }

    /// The key idea, shown above the steps.
    pub fn idea(&mut self, idea: impl Into<String>) -> &mut Self {
        self.idea = idea.into();
        self
    }

    /// A heading over the steps that follow, as a part's name.
    pub fn heading(&mut self, text: impl Into<String>) -> &mut Self {
        self.steps.push(Step {
            note: text.into(),
            latex: String::new(),
            why: String::new(),
            heading: true,
        });
        self
    }

    /// A way to check the answer, shown after the steps.
    pub fn verify(&mut self, note: impl Into<String>, latex: impl Into<String>) -> &mut Self {
        self.verify.push(Step {
            note: note.into(),
            latex: latex.into(),
            why: String::new(),
            heading: false,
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
        self.finish(answer, value)
    }

    fn finish(&mut self, answer: String, value: f64) -> Done {
        if self.parts.is_empty() {
            self.parts.push(Part {
                label: String::new(),
                ask: String::new(),
                prefix: String::new(),
                answer: answer.clone(),
                kind: PartKind::Number(value),
                working: None,
            });
        }
        Done {
            parts: std::mem::take(&mut self.parts),
            graph: self.graph.take(),
            motion: self.motion.take(),
            title: std::mem::take(&mut self.title),
            lines: std::mem::take(&mut self.lines),
            answer,
            value,
            hints: std::mem::take(&mut self.hints),
            steps: std::mem::take(&mut self.steps),
            idea: std::mem::take(&mut self.idea),
            verify: std::mem::take(&mut self.verify),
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
    idea: String,
    verify: Vec<Step>,
    checks: Vec<Check>,
    scene: Option<crate::physics::scene::Scene>,
    parts: Vec<Part>,
    graph: Option<Graph>,
    motion: Option<Motion>,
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
        let mut d = (self.make)(&mut rng);
        // What's shown, tidied; the checks and the marking keep their own.
        use kit::{tidy, tidy_text};
        d.answer = tidy(&d.answer);
        for l in &mut d.lines {
            match l {
                Line::Text(t) => *t = tidy_text(t),
                Line::Math(m) => *m = tidy(m),
            }
        }
        for h in &mut d.hints {
            *h = tidy_text(h);
        }
        for s in d.steps.iter_mut().chain(d.verify.iter_mut()) {
            s.note = tidy_text(&s.note);
            s.latex = tidy(&s.latex);
            s.why = tidy_text(&s.why);
        }
        d.idea = tidy_text(&d.idea);
        for p in &mut d.parts {
            p.answer = tidy(&p.answer);
            p.ask = tidy_text(&p.ask);
            if let PartKind::Equations(e) = &mut p.kind {
                for q in &mut e.eqs {
                    *q = tidy(q);
                }
            }
        }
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
            idea: d.idea,
            verify: d.verify,
            checks: d.checks,
            scene: d.scene,
            parts: d.parts,
            graph: d.graph,
            motion: d.motion,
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
        .chain(expert::TEMPLATES.iter())
        .chain(dynamics::TEMPLATES.iter())
        .chain(pdes::TEMPLATES.iter())
        .chain(multiple::TEMPLATES.iter())
        .chain(transforms::TEMPLATES.iter())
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
    generate_in(
        &|t| kind.is_none_or(|k| t.kind == k) && level.is_none_or(|l| t.level == l),
        seed,
        weight,
        avoid,
    )
}

/// A new problem from the templates `fits` lets in, as [`generate`] makes
/// them: for sets of the person's own choosing.
pub fn generate_in(
    fits: &dyn Fn(&Template) -> bool,
    seed: u64,
    weight: &dyn Fn(&Template) -> f64,
    avoid: &[&str],
) -> Option<Problem> {
    let fits: Vec<&Template> = templates().filter(|t| fits(t)).collect();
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
pub(crate) fn answer_side(given: &str) -> &str {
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
