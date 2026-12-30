//! Symbolic algebra for the Solve button: simplify, expand, factor, solve,
//! differentiate and integrate one row exactly, writing out each step.
//! Nothing here runs while graphing; it only runs when asked.

mod algebra_ops;
pub mod complex;
pub(crate) mod convert;
pub mod cplx;
pub mod curve;
mod derivative_ops;
pub mod diff;
mod equations;
mod extrema;
pub mod feed;
pub mod fourier;
mod impulse;
pub(crate) mod infinite;
mod integral_ops;
pub mod integrate;
mod inverse;
pub mod latex;
pub mod limits;
mod mellin;
mod multiple;
mod nfold;
mod nth;
mod numbers;
pub mod ode;
mod parametric;
pub mod pde;
mod piecewise;
mod polishing;
pub mod poly;
mod reading;
mod row_ops;
mod sawtooth;
pub mod sets;
pub mod solve;
mod stepfn;
pub mod sym;
pub mod tidy;
pub(crate) mod trigint;
pub mod vecalc;
pub mod worked;
use algebra_ops::*;
use derivative_ops::*;
use equations::*;
use integral_ops::*;
use numbers::*;
pub use polishing::{answers_to_degrees, polish, with_sliders};
use reading::*;
use row_ops::*;

use std::cell::Cell;
use std::time::{Duration, Instant};

use crate::ast::{Expr, Relation, Statement};
use convert::{infinity, to_sym, Defs};

/// Replaces each integral written without bounds in a row with its
/// antiderivative (taking the constant as 0), so the graph can draw it.
/// `rows` are the rows' LaTeX, for functions they define.
pub fn resolve_indefinite(statement: Statement, rows: &[String]) -> Result<Statement, String> {
    let mut found = false;
    let mut look =
        |e: &Expr| found |= matches!(e, Expr::Integral(_, lo, _, _) if convert::is_indefinite(lo));
    match &statement {
        Statement::Expr(e) => e.walk(&mut look),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            a.walk(&mut look);
            b.walk(&mut look);
        }
        Statement::Chain(c) => c.operands.iter().for_each(|e| e.walk(&mut look)),
    }
    if !found {
        return Ok(statement);
    }
    let defs = Defs::from_rows(rows);
    let mut error = None;
    let mut f = |e: Expr| match e {
        Expr::Integral(v, lo, hi, body) if convert::is_indefinite(&lo) => {
            let whole = Expr::Integral(v, lo, hi, body);
            DEADLINE.with(|d| d.set(Some(Instant::now() + Duration::from_millis(500))));
            let found = to_sym(&whole, &defs);
            DEADLINE.with(|d| d.set(None));
            match found.and_then(|s| match crate::parse(&latex(&s))? {
                Statement::Expr(e) => Ok(e),
                _ => Err("Couldn't graph this antiderivative".into()),
            }) {
                Ok(e) => Ok(e),
                Err(m) => {
                    error.get_or_insert(m);
                    Ok(Expr::Num(f64::NAN))
                }
            }
        }
        e => Err(e),
    };
    let mut r = |e: Expr| crate::units::rewrite(e, &mut f);
    let out = match statement {
        Statement::Expr(e) => Statement::Expr(r(e)),
        Statement::Relation(a, rel, b) => {
            let a = r(a);
            Statement::Relation(a, rel, r(b))
        }
        Statement::Regression(a, b) => {
            let a = r(a);
            Statement::Regression(a, r(b))
        }
        Statement::Chain(c) => Statement::Chain(crate::ast::Condition {
            operands: c.operands.into_iter().map(&mut r).collect(),
            relations: c.relations,
        }),
    };
    match error {
        Some(m) => Err(m),
        None => Ok(out),
    }
}
use latex::{latex, name};
use solve::Outcome;
use sym::*;

/// One line of working: what was done, and the result.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Plain words, with any maths between `$` signs.
    pub note: String,
    pub latex: String,
}

/// Another thing Solve can do with the same row.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub op: String,
    /// Plain words, with any maths between `$` signs.
    pub label: String,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// The operation that ran.
    pub op: String,
    pub choices: Vec<Choice>,
    pub steps: Vec<Step>,
    /// The final answer in words and maths, as the last line shows it.
    pub result: Option<String>,
    /// The answer as a row that can be added to the graph.
    pub answer: Option<String>,
    pub error: Option<String>,
    /// Findings listed one per line, as curve analysis gives them.
    pub summary: Vec<SummaryLine>,
}

/// One finding of a report that lists several: a label, the maths, and
/// a row the graph can draw for it when there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryLine {
    pub label: String,
    pub latex: String,
    pub row: Option<String>,
}

/// The working being written down, or thrown away when `quiet`.
pub struct Steps {
    list: Vec<Step>,
    quiet: bool,
}

impl Steps {
    pub fn new() -> Steps {
        Steps {
            list: Vec::new(),
            quiet: false,
        }
    }

    pub fn quiet() -> Steps {
        Steps {
            list: Vec::new(),
            quiet: true,
        }
    }

    pub fn on(&self) -> bool {
        !self.quiet
    }

    pub fn push(&mut self, note: impl Into<String>, latex: impl Into<String>) {
        if !self.quiet {
            self.list.push(Step {
                note: note.into(),
                latex: latex.into(),
            });
        }
    }

    /// The working written so far.
    pub fn into_steps(self) -> Vec<Step> {
        self.list
    }

    /// Where the working is now, to go back to if an attempt fails.
    pub fn mark(&self) -> usize {
        self.list.len()
    }

    pub fn undo(&mut self, mark: usize) {
        self.list.truncate(mark);
    }
}

impl Default for Steps {
    fn default() -> Steps {
        Steps::new()
    }
}

thread_local! {
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// How long one press of Solve may take before it gives up.
#[cfg(not(test))]
const BUDGET: Duration = Duration::from_millis(2000);
/// The unit tests run unoptimized and many at once, on CI machines with two
/// cores, where a case that takes 0.8 s alone ran past 2 s and failed with
/// "This took too long". They check answers, not speed, so give them room.
#[cfg(test)]
const BUDGET: Duration = Duration::from_millis(30_000);

/// A longer budget set by another crate's unit tests (the app's run this
/// code unoptimized too, without `cfg(test)` here); 0 for the default.
static BUDGET_OVERRIDE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Gives every Solve `ms` milliseconds instead of the normal budget. For
/// unit tests, which check answers rather than speed.
pub fn set_test_budget(ms: u64) {
    BUDGET_OVERRIDE_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
}

fn budget() -> Duration {
    match BUDGET_OVERRIDE_MS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => BUDGET,
        ms => Duration::from_millis(ms),
    }
}

/// Runs `f` with Solve's time budget, unless one is already running.
pub(crate) fn with_budget<T>(f: impl FnOnce() -> T) -> T {
    let outer = DEADLINE.with(|d| d.get());
    if outer.is_none() {
        DEADLINE.with(|d| d.set(Some(Instant::now() + budget())));
    }
    let r = f();
    if outer.is_none() {
        DEADLINE.with(|d| d.set(None));
    }
    r
}

pub(crate) fn out_of_time() -> bool {
    DEADLINE.with(|d| d.get().is_some_and(|t| Instant::now() > t))
}

/// The tidiest of an expression's equivalent forms: as it is, multiplied
/// out, or over one denominator.
pub fn nice(s: &Sym) -> Sym {
    let mut best = s.clone();
    let mut best_len = latex(s).len();
    // Over one denominator is rarely tidier for big expressions, and slow.
    let x = expand(s);
    let mut inexact = false;
    trigint::walk(&x, &mut |t| inexact |= matches!(t, Sym::Real(_)));
    let forms = if x.size() > 120 || inexact || out_of_time() {
        vec![x]
    } else {
        let t = together(&x);
        vec![x, t]
    };
    for c in forms {
        let l = latex(&c).len();
        if l < best_len && well_conditioned(s, &c) {
            best = c;
            best_len = l;
        }
    }
    best
}

/// Whether `form` evaluates like `s`: multiplying out (x − 2)⁸-style
/// factors gives huge coefficients that cancel, and a form whose value is
/// lost to rounding is no simplification.
fn well_conditioned(s: &Sym, form: &Sym) -> bool {
    if s.names().is_empty() {
        return true;
    }
    for t in [0.37, 1.93, 2.61, -1.27] {
        let a = s.eval(&|_| Some(t));
        let b = form.eval(&|_| Some(t));
        if a.is_finite() && b.is_finite() && (a - b).abs() > 1e-8 * a.abs().max(1.0) {
            return false;
        }
    }
    true
}

fn normalized(latex: &str) -> String {
    latex
        .replace("\\left", "")
        .replace("\\right", "")
        .replace("\\cdot", "*")
        .replace(['{', '}', ' '], "")
}

/// A decimal for a constant that is not already a plain number.
fn approx(s: &Sym) -> Option<String> {
    // Whole numbers and short fractions are already exact and plain.
    if !s.is_constant()
        || s.as_q()
            .is_some_and(|q| q.is_int() || (q.d <= 1000 && q.n.abs() < 1_000_000))
    {
        return None;
    }
    let v = s.value();
    if !v.is_finite() {
        return None;
    }
    if let Sym::Real(_) = s {
        return None;
    }
    Some(crate::format::value_latex(v))
}

pub(crate) fn with_approx(s: &Sym) -> String {
    match approx(s) {
        Some(a) => format!("{}\\approx {a}", latex(s)),
        None => latex(s),
    }
}

/// Runs Solve on one row. `others` are the other rows' LaTeX, so functions
/// they define can be used; `op` picks the operation, or the most likely
/// one when it is None.
pub fn run(latex_in: &str, others: &[String], op: Option<&str>) -> Report {
    run_row(latex_in, others, op, &Initial::default())
}

/// A differential equation row's initial point and derivatives, as typed.
#[derive(Clone, Debug, Default)]
pub struct Initial {
    pub seeds: Option<String>,
    /// The values of the third quantity on: y'(x₀), y''(x₀), … or a
    /// system's y.
    pub derivs: Vec<String>,
    /// Which quantities the point gives (x and y unless the row plots
    /// others, as y' against y), and the starting values of the first two
    /// when it does not give them.
    pub axes: Option<[usize; 2]>,
    pub start: [String; 2],
    /// Conditions typed as their own rows, y(0) = 0 and y(π) = 1, when
    /// they aren't one starting point: (which derivative, x, value).
    pub at: Vec<(usize, String, String)>,
}

impl Initial {
    /// Whether any initial or boundary condition is given.
    pub fn given(&self) -> bool {
        self.seeds.is_some() || !self.at.is_empty()
    }
}

/// Like `run`, with the row's initial conditions for differential equations.
pub fn run_row(latex_in: &str, others: &[String], op: Option<&str>, initial: &Initial) -> Report {
    DEADLINE.with(|d| d.set(Some(Instant::now() + budget())));
    let report = run_inner(latex_in, others, op, initial);
    DEADLINE.with(|d| d.set(None));
    sets::set_domains(Vec::new());
    cplx::clear_marks();
    report
}

/// The value of every quantity at a differential equation's single
/// initial point (x, y, y', … or a system's t, x, y): the two the point
/// gives, the rest from their boxes (0 when empty, as the graph takes them).
fn initial_values(initial: &Initial, defs: &Defs, quantities: usize) -> Option<Vec<Sym>> {
    let seeds = initial.seeds.as_deref()?.trim();
    let Ok(Statement::Expr(Expr::Point(a, b))) = crate::parse(seeds) else {
        return None;
    };
    let axes = initial
        .axes
        .filter(|[p, q]| p != q && *p < quantities && *q < quantities)
        .unwrap_or([0, 1]);
    let typed = |l: &str| -> Option<Sym> {
        if l.trim().is_empty() {
            return Some(n(0));
        }
        match crate::parse(l) {
            Ok(Statement::Expr(e)) => to_sym(&e, defs).ok(),
            _ => None,
        }
    };
    (0..quantities)
        .map(|k| {
            if k == axes[0] {
                to_sym(&a, defs).ok()
            } else if k == axes[1] {
                to_sym(&b, defs).ok()
            } else if k < 2 {
                typed(&initial.start[k])
            } else {
                typed(initial.derivs.get(k - 2).map_or("", String::as_str))
            }
        })
        .collect()
}

/// The conditions a differential equation of this order must meet: its
/// starting point and boxes, or conditions typed as rows.
pub(crate) fn conditions_of(
    initial: &Initial,
    defs: &Defs,
    order: usize,
) -> Option<ode::Conditions> {
    if initial.seeds.is_some() && initial.at.is_empty() {
        let mut values = initial_values(initial, defs, order + 1)?;
        return Some(ode::Conditions {
            x0: values.remove(0),
            values,
            points: Vec::new(),
        });
    }
    if initial.at.is_empty() {
        return None;
    }
    let sym = |l: &str| -> Option<Sym> {
        match crate::parse(l) {
            Ok(Statement::Expr(e)) => to_sym(&e, defs).ok(),
            _ => None,
        }
    };
    let mut points = Vec::new();
    let mut values = Vec::new();
    for (k, x, v) in &initial.at {
        points.push((*k, sym(x)?));
        values.push(sym(v)?);
    }
    Some(ode::Conditions {
        x0: points.first()?.1.clone(),
        values,
        points,
    })
}

fn run_inner(source: &str, others: &[String], op: Option<&str>, initial: &Initial) -> Report {
    let defs = Defs::from_rows(others);
    convert::take_notes();
    let mut report = Report::default();
    if source.trim().is_empty() {
        report.error = Some("Type an expression or equation first".into());
        return report;
    }
    // `{x∈ℝ}` and `w∈ℂ` say which letters are real and which complex.
    let marked = cplx::take_marks(source, others);
    let source = marked.as_str();
    // `x^2 = 4, x \in \mathbb{N}` (or a row saying x ∈ ℕ) keeps the
    // answers in ℕ.
    let (stripped, domains) = match sets::split(source, others, &defs) {
        Ok(found) => found,
        Err(e) => {
            report.error = Some(e);
            return report;
        }
    };
    let source = stripped.as_str();
    // ∀ and ∃, ∈, ⊂ and logic: a statement to prove or disprove.
    if let Some(statement) = crate::parser::parse_statement(source) {
        return match statement {
            Ok(prop) => sets::prove(&prop, source, others, &defs),
            Err(e) => {
                report.error = Some(e);
                report
            }
        };
    }
    sets::set_domains(domains);
    // f(x, y) = …{x > 0}{y > 0}: a function of several letters on a region,
    // for its critical points and extremes.
    if vecalc::restricted_several(source) {
        if let Some(r) = vecalc::run(source, others, &defs, op) {
            return r;
        }
    }
    // {x<0: -x, x}, typed here or in a function another row defines: each
    // piece on its own, put back together by where it holds.
    if let Some(r) = piecewise::run(source, others, &defs, op, initial) {
        return r;
    }
    // f(a), f'(a), f''(a) of f = g⁻¹ (a row f(x) = g^{-1}(x)).
    if let Some(r) = inverse::run(source, others, &defs) {
        return r;
    }
    // Two equations in two unknowns: solved by hand when one gives a letter
    // that can be put into the other.
    if op.is_none() {
        if let Some(r) = equation_pair(source, &defs) {
            return r;
        }
    }
    // dy/dx and d²y/dx² of a curve given by rows x(t) and y(t).
    if let Some(r) = parametric::run(source, &defs) {
        return r;
    }
    // Double and triple integrals: inside out, swapping the order if needed.
    if let Some(r) = multiple::run(source, &defs) {
        return r;
    }
    // max(f(x)) or min(f(x)) of one expression: its largest or smallest
    // value, from the critical points.
    if let Some(r) = largest_or_smallest(source, others, &defs) {
        return r;
    }
    // Vectors, fields, line and flux integrals, Lagrange multipliers.
    if let Some(r) = vecalc::run(source, others, &defs, op) {
        return r;
    }
    // Complex letters: answers in ℂ, residues, contour integrals.
    if let Some(r) = cplx::run(source, others, &defs, op) {
        return r;
    }
    // Fourier transforms, their inverse, cosine and sine transforms.
    if let Some(r) = fourier::run(source, &defs, op) {
        return r;
    }
    // The engine works limits out numerically; Giac finds them exactly.
    if source.contains("\\lim") {
        report.op = "limit".into();
        report.choices = vec![Choice {
            op: "limit".into(),
            label: "Take the limit".into(),
        }];
        let mut st = Steps::new();
        st.push("Take the limit", source.to_owned());
        match limits::solve(source, others, &defs, &mut st) {
            Ok(result) => {
                report.steps = st.list;
                report.result = Some(result);
            }
            Err(e) => report.error = Some(e),
        }
        return report;
    }
    if crate::dots::is_symbolic(source) {
        report.op = "nfold".into();
        report.choices = vec![Choice {
            op: "nfold".into(),
            label: "Work out the integral".into(),
        }];
        let mut st = Steps::new();
        st.push("Start with", source.to_owned());
        let outcome = nfold::solve(source, others, &defs, &mut st);
        report.steps = st.list;
        match outcome {
            Ok((result, answer)) => {
                report.result = Some(result);
                report.answer = answer;
            }
            Err(e) => report.error = Some(e),
        }
        return report;
    }
    // Partial differential equations, with conditions from other rows.
    if let Some(pde) = pde::read(source, others) {
        report.op = "pde".into();
        let general = op == Some("pde:general");
        let pde = match pde {
            Ok(p) => p,
            Err(e) => {
                report.error = Some(e);
                return report;
            }
        };
        report.choices = vec![choice("pde", "Solve the PDE")];
        if pde::has_conditions(&pde, others) {
            report
                .choices
                .push(choice("pde:general", "General solution"));
            if general {
                report.op = "pde:general".into();
            }
        }
        let mut st = Steps::new();
        st.push("Solve the partial differential equation", source.to_owned());
        match pde::solve(&pde, others, general, &mut st) {
            Ok((result, answer)) => {
                report.result = Some(result);
                report.answer = answer;
            }
            Err(e) => report.error = Some(e),
        }
        report.steps = st.list;
        return report;
    }
    // Sums and products out to ∞: numerically here, exactly by Giac.
    if let Some(series) = infinite::read(source) {
        let what = if series.product { "product" } else { "sum" };
        report.op = "calc".into();
        report.choices = vec![choice("calc", &format!("Work out the {what}"))];
        let mut st = Steps::new();
        match infinite::solve(source, others, &series, &mut st) {
            Ok((result, answer)) => {
                report.result = Some(result);
                report.answer = answer;
            }
            Err(e) => report.error = Some(e),
        }
        report.steps = st.list;
        return report;
    }
    // ∫ of ⌊x⌋ and ⌈x⌉: a sum over the unit pieces.
    {
        let mut st = Steps::new();
        if let Some(done) = stepfn::integral(source, &defs, &mut st) {
            report.op = "calc".into();
            report.choices = vec![choice("calc", "Integrate")];
            report.steps = st.list;
            match done {
                Ok((result, answer)) => {
                    report.result = Some(result);
                    report.answer = answer;
                }
                Err(e) => report.error = Some(e),
            }
            return report;
        }
    }
    // ∫ arccos(cos x) and its kin: straight pieces between corners.
    {
        let mut st = Steps::new();
        if let Some(done) = sawtooth::integral(source, &defs, &mut st) {
            report.op = "calc".into();
            report.choices = vec![choice("calc", "Integrate")];
            report.steps = st.list;
            match done {
                Ok((result, answer)) => {
                    report.result = Some(result);
                    report.answer = answer;
                }
                Err(e) => report.error = Some(e),
            }
            return report;
        }
    }
    let form = match read(source, &defs) {
        Ok(f) => f,
        Err(e) => {
            // Steps, boxes and δ that only the transforms read.
            if op.is_none() {
                if let Some(v) = fourier::accepts(source, &defs) {
                    if let Some(r) = fourier::run(source, &defs, Some(&format!("fourier:{v}"))) {
                        return r;
                    }
                }
            }
            report.error = Some(e);
            return report;
        }
    };
    // Two unknowns kept to whole numbers: a Diophantine equation.
    if let Form::Relation(l, Relation::Eq, r) = &form {
        let vars = ordered_names(&sub(l.clone(), r.clone()));
        if vars.len() == 2 && vars.iter().all(|v| sets::domain_of(v).is_some()) {
            let mut st = Steps::new();
            st.push("Solve in whole numbers", source.to_owned());
            if let Some(done) = sets::diophantine(l, r, &vars, &mut st) {
                report.op = "solve:integers".into();
                report.choices = vec![choice("solve:integers", "Solve in whole numbers")];
                report.steps = st.list;
                match done {
                    Ok((result, answer)) => {
                        report.result = Some(result);
                        report.answer = answer;
                    }
                    Err(e) => report.error = Some(e),
                }
                return report;
            }
        }
    }
    report.choices = choices(&form);
    let Some(default) = report.choices.first().map(|c| c.op.clone()) else {
        report.error = Some("There's nothing here for Solve to work on".into());
        return report;
    };
    let op = op
        .filter(|o| report.choices.iter().any(|c| c.op == *o))
        .map(str::to_owned)
        .unwrap_or(default);
    report.op = op.clone();
    let mut st = Steps::new();
    for (text, latex) in convert::take_notes() {
        st.push(text, latex);
    }
    let (kind, v) = match op.split_once(':') {
        Some((k, v)) => (k.to_owned(), v.to_owned()),
        None => (op.clone(), String::new()),
    };
    let mut summary: Vec<SummaryLine> = Vec::new();
    let mut listed =
        |found: Result<Vec<SummaryLine>, String>| -> Result<(String, Option<String>), String> {
            let lines = found?;
            let joined = lines
                .iter()
                .map(|l| format!("\\text{{{}: }}{}", l.label, l.latex))
                .collect::<Vec<_>>()
                .join(",\\ ");
            summary = lines;
            for l in &mut summary {
                l.latex = curve::short_decimals(&l.latex);
            }
            Ok((joined, None))
        };
    let outcome: Result<(String, Option<String>), String> = match (&form, kind.as_str()) {
        (Form::Function { body, var: fv }, "analyze") => {
            let fname = function_name(source);
            listed(curve::explicit(body, fv, &fname, others, &mut st))
        }
        (Form::Expr(body), "analyze") => {
            let v = main_var(body).unwrap_or_else(|| "x".into());
            listed(curve::explicit(body, &v, "f", others, &mut st))
        }
        (Form::Relation(l, Relation::Eq, r), "analyze") => {
            listed(curve::implicit(l, r, others, &mut st))
        }
        (Form::Relation(l, rel, r), "solve") => {
            st.push(format!("Solve for ${}$", name(&v)), source.to_owned());
            if *rel == Relation::Eq {
                equation(l.clone(), r.clone(), &v, &mut st)
            } else {
                solve::inequality(l.clone(), *rel, r.clone(), &v, &mut st).map(|(result, row)| {
                    match sets::domain_of(&v) {
                        // The answer, with the set the row keeps it in.
                        Some(d) => {
                            let both = format!("{result},\\ {}", d.latex);
                            st.push(format!("Together with ${}$", d.latex), both.clone());
                            (both, None)
                        }
                        None => (result, row),
                    }
                })
            }
        }
        (Form::Function { body, .. }, "roots") | (Form::Expr(body), "roots") => {
            let shown = format!("{}=0", latex(body));
            st.push(
                format!("Find where it equals zero: solve for ${}$", name(&v)),
                shown,
            );
            roots(body.clone(), &v, &mut st)
        }
        (Form::Function { body, .. }, k) | (Form::Expr(body), k) => {
            // The right of `f(x) = …`, not of the = in a sum's lower bound.
            let original = top_level_eq(source).map_or(source, |k| &source[k + 1..]);
            let v = match (&form, v.is_empty()) {
                (Form::Function { var, .. }, true) => var.clone(),
                (_, true) => main_var(body).unwrap_or_default(),
                _ => v.clone(),
            };
            match k {
                "simplify" => simplify(body, original, &mut st),
                "expand" => expand_op(body, &mut st),
                "factor" => factor_op(body, &v, &mut st),
                "diff" => derivative_op(body, std::slice::from_ref(&v), &mut st),
                "grad" => gradient_op(body, &ordered_names(body), &mut st),
                "differential" => differential_op(body, &ordered_names(body), &mut st),
                "int" => integral_op(body, &v, None, &mut st),
                "critical" => {
                    let fname = function_name(source);
                    extrema::extrema(body, &v, &fname, extrema::Want::Both, &mut st)
                }
                _ => Err("Unknown operation".into()),
            }
        }
        (Form::Ode { order, eq }, _) => {
            st.push("Solve the differential equation", source.to_owned());
            let conditions = (op == "ode")
                .then(|| conditions_of(initial, &defs, *order))
                .flatten();
            ode::solve_ode(eq, *order, conditions.as_ref(), &mut st)
        }
        (Form::System { f, g }, _) => {
            st.push("Solve the system", source.to_owned());
            // Solutions start at t = 0.
            let start = (op == "ode")
                .then(|| {
                    let system = Initial {
                        axes: Some(initial.axes.unwrap_or([1, 2])),
                        ..initial.clone()
                    };
                    initial_values(&system, &defs, 3)
                })
                .flatten()
                .filter(|q| q[0] == n(0))
                .map(|q| (q[1].clone(), q[2].clone()));
            ode::solve_system(f, g, start, &mut st)
        }
        (Form::Derivative { vars, body }, _) => derivative_op(body, vars, &mut st),
        (
            Form::DerivativeAt {
                fname,
                var: v,
                order,
                body,
                at,
            },
            _,
        ) => derivative_at(fname, body, v, *order, at, &mut st),
        (Form::Gradient { vars, body }, _) => gradient_op(body, vars, &mut st),
        (
            Form::Integral {
                var: v,
                body,
                bounds,
            },
            _,
        ) => integral_op(body, v, bounds.clone(), &mut st),
        _ => Err("Unknown operation".into()),
    };
    if out_of_time() {
        report.steps = st.list;
        report.error = Some("This took too long, so Solve stopped".into());
        return report;
    }
    report.steps = st.list;
    report.summary = summary;
    match outcome {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(e) => report.error = Some(e),
    }
    report
}

#[cfg(test)]
mod tests;

/// Writes Solve's working for an equation typed in a Greek letter, as
/// θ'' = -sin θ in t, which is read as one in y and x, back in the letters
/// that were typed.
/// When `latex` is a differential equation (ordinary or partial), its
/// solution as a definition other rows can use, as `y(x) = …` or
/// `u(x,t) = …`, so a row `y(2)` or `lim y(x)` means the solution there.
/// `wanted` is the row that would use it: nothing is solved unless it
/// calls the unknown.
pub fn solution_definition(
    latex: &str,
    others: &[String],
    initial: &Initial,
    wanted: &str,
) -> Option<(String, Vec<Step>)> {
    let statement = crate::parse(latex).ok();
    let ode = statement
        .as_ref()
        .and_then(crate::analyze::ode_order)
        .is_some();
    let calls = |letter: &str| {
        let compact: String = wanted.chars().filter(|c| !c.is_whitespace()).collect();
        compact.contains(&format!("{letter}("))
            || compact.contains(&format!("{letter}\\left("))
            || compact.contains(&format!("{letter}'"))
    };
    if ode {
        // With no starting point only a solution with no constant left
        // (such as the polynomial solution) can be used.
        if !calls("y") {
            return None;
        }
        let r = run_row(latex, others, Some("ode"), initial);
        let answer = r.answer.filter(|_| r.error.is_none())?;
        let root;
        let body = match answer.strip_prefix("y=") {
            Some(b) => b,
            None => {
                // y² = B: y = √B or −√B, whichever goes through the start.
                let b = answer.strip_prefix("y^{2}=")?;
                let (x0, y0) = start_point(initial, others)?;
                let defs = Defs::from_rows(others);
                let Ok(Statement::Expr(e)) = crate::parse(b) else {
                    return None;
                };
                let bv = to_sym(&e, &defs).ok()?.at("x", x0);
                let through = bv > 0.0 && (bv.sqrt() - y0.abs()).abs() <= 1e-9 * (1.0 + y0.abs());
                if !through {
                    return None;
                }
                root = if y0 > 0.0 {
                    format!("\\sqrt{{{b}}}")
                } else {
                    format!("-\\sqrt{{{b}}}")
                };
                &root
            }
        };
        let mut steps = r.steps;
        let fixed;
        let body = if body.contains("c_{") || body.contains('C') {
            // A row C = 0 (or any number) picks the constant.
            let defs = Defs::from_rows(others);
            let Ok(Statement::Expr(e)) = crate::parse(body) else {
                return None;
            };
            let g = to_sym(&e, &defs).ok()?;
            if !g.has("C") || g.names().iter().any(|n| n.starts_with("c_")) {
                return None;
            }
            let (row, value) = others.iter().find_map(|o| {
                let (l, rv) = o.split_once('=')?;
                if l.trim() != "C" {
                    return None;
                }
                let Ok(Statement::Expr(e)) = crate::parse(rv.trim()) else {
                    return None;
                };
                let v = to_sym(&e, &Defs::default()).ok()?;
                v.is_constant().then(|| (o.clone(), v))
            })?;
            let put = nice(&g.subs_var("C", &value));
            fixed = latex::latex(&tidy::final_form(&put, &mut Steps::quiet()));
            steps.push(Step {
                note: format!("Put in ${row}$ from its row"),
                latex: format!("y={fixed}"),
            });
            fixed.as_str()
        } else {
            body
        };
        let v = crate::parser::greek_unknown_of(latex).map_or("x".to_owned(), |(_, v)| v);
        let v = if v == "t" { "x" } else { v.as_str() }.to_owned();
        return Some((format!("y\\left({v}\\right)={body}"), steps));
    }
    // u(x,t) = … from a partial differential equation and its conditions.
    pde::read(latex, others)?.ok()?;
    if !calls("u") {
        return None;
    }
    let r = run(latex, others, None);
    let answer = r.answer.filter(|_| r.error.is_none())?;
    answer
        .contains("(x,t)=")
        .then(|| (answer.replace("(x,t)", "\\left(x,t\\right)"), r.steps))
}

/// The starting point (x₀, y(x₀)) of a differential equation's row.
fn start_point(initial: &Initial, others: &[String]) -> Option<(f64, f64)> {
    let defs = Defs::from_rows(others);
    let value = |t: &str| -> Option<f64> {
        let Ok(Statement::Expr(e)) = crate::parse(t) else {
            return None;
        };
        Some(to_sym(&e, &defs).ok()?.value()).filter(|v| v.is_finite())
    };
    if let Some(seeds) = &initial.seeds {
        if let Ok(Statement::Expr(Expr::Point(a, b))) = crate::parse(seeds) {
            let (a, b) = (
                to_sym(&a, &defs).ok()?.value(),
                to_sym(&b, &defs).ok()?.value(),
            );
            return (a.is_finite() && b.is_finite()).then_some((a, b));
        }
    }
    let (k, x, y) = initial.at.first()?;
    (*k == 0).then_some(())?;
    Some((value(x)?, value(y)?))
}

pub fn in_typed_letters(report: &mut Report, source: &str) {
    let Some((g, var)) = crate::parser::greek_unknown_of(source) else {
        return;
    };
    let unknown = format!("\\{g} ");
    let to_t = var == "t";
    let math = |s: &str| rename_letters(s, &unknown, to_t);
    // Notes are words with maths between $ signs.
    let note = |s: &str| {
        s.split('$')
            .enumerate()
            .map(|(i, part)| {
                if i % 2 == 1 {
                    math(part)
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("$")
    };
    for step in &mut report.steps {
        step.latex = math(&step.latex);
        step.note = note(&step.note);
    }
    // The answer stays in y and x: added to the graph, it is drawn over
    // the solution curves, which go across in t and up in θ.
    if let Some(r) = &mut report.result {
        *r = math(r);
    }
}

/// `latex` with every y written `unknown`, and every x written t when
/// `to_t`, leaving command names and text alone.
fn rename_letters(latex: &str, unknown: &str, to_t: bool) -> String {
    let chars: Vec<char> = latex.chars().collect();
    let mut out = String::with_capacity(latex.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            if i == start + 1 && i < chars.len() {
                i += 1; // \{ or \, and the like
            }
            let name: String = chars[start + 1..i].iter().collect();
            out.extend(&chars[start..i]);
            // Words stay as they are.
            if matches!(name.as_str(), "text" | "operatorname" | "mathrm" | "textrm")
                && chars.get(i) == Some(&'{')
            {
                let mut depth = 0;
                while i < chars.len() {
                    out.push(chars[i]);
                    match chars[i] {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            continue;
        }
        match c {
            'y' => out.push_str(unknown),
            'x' if to_t => out.push('t'),
            c => out.push(c),
        }
        i += 1;
    }
    out
}
