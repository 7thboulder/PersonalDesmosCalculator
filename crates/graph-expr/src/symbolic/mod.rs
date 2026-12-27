//! Symbolic algebra for the Solve button: simplify, expand, factor, solve,
//! differentiate and integrate one row exactly, writing out each step.
//! Nothing here runs while graphing; it only runs when asked.

pub mod complex;
pub(crate) mod convert;
pub mod cplx;
pub mod curve;
pub mod diff;
mod extrema;
pub mod feed;
pub mod fourier;
mod impulse;
pub(crate) mod infinite;
pub mod integrate;
mod inverse;
pub mod latex;
pub mod limits;
mod mellin;
mod multiple;
mod nfold;
mod nth;
pub mod ode;
mod parametric;
pub mod pde;
mod piecewise;
pub mod poly;
mod sawtooth;
pub mod sets;
pub mod solve;
mod stepfn;
pub mod sym;
pub mod tidy;
pub(crate) mod trigint;
pub mod vecalc;
pub mod worked;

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

/// What a row is, for deciding what Solve can do with it.
enum Form {
    /// A bare expression, or the right side of `a = ...`.
    Expr(Sym),
    /// `f(x) = ...` or `y = ...`: an expression in `var` that can have roots.
    Function { body: Sym, var: String },
    /// An equation or inequality to solve.
    Relation(Sym, Relation, Sym),
    /// `d/dx ...` as the whole row: `vars` in the order they are applied,
    /// so ∂²/∂x∂y gives y then x.
    Derivative { vars: Vec<String>, body: Sym },
    /// `f'(a)` or `f^{(n)}(a)` with a number `a`: differentiate `body` in
    /// `var` `order` times, then put in `at`.
    DerivativeAt {
        fname: String,
        var: String,
        order: usize,
        body: Sym,
        at: Sym,
    },
    /// `∇f`: the partial derivatives of `body` in each of `vars`.
    Gradient { vars: Vec<String>, body: Sym },
    /// A differential equation `eq` = 0 in y(x).
    Ode { order: usize, eq: Sym },
    /// A system x' = f, y' = g in t.
    System { f: Sym, g: Sym },
    /// An integral as the whole row; no bounds means indefinite.
    Integral {
        var: String,
        body: Sym,
        bounds: Option<(Bound, Bound)>,
    },
}

#[derive(Clone)]
enum Bound {
    At(Sym),
    Infinite(f64),
}

/// Reads `\int x^2 dx`, which the graphing parser (like Desmos) rejects
/// for having no bounds.
fn indefinite(latex: &str, defs: &Defs) -> Option<Result<Form, String>> {
    let t = latex.trim();
    let mut rest = t.strip_prefix("\\int")?;
    // Typing int in the editor gives empty bounds: \int_{ }^{ }x dx.
    let compact: String = rest.chars().filter(|c| *c != ' ').collect();
    if compact.starts_with("_{}^{}") {
        let after_sub = &rest[rest.find('}')? + 1..];
        rest = &after_sub[after_sub.find('}')? + 1..];
    } else if rest.trim_start().starts_with('_') {
        return None;
    }
    let parsed = crate::parse(&format!("\\int_{{0}}^{{1}}{rest}")).ok()?;
    let Statement::Expr(Expr::Integral(v, _, _, body)) = parsed else {
        return None;
    };
    Some(to_sym(&body, defs).map(|body| Form::Integral {
        var: v,
        body,
        bounds: None,
    }))
}

fn read(latex: &str, defs: &Defs) -> Result<Form, String> {
    if let Some(form) = indefinite(latex, defs) {
        return form;
    }
    let statement = crate::parse(latex)?;
    if let Some(order) = crate::analyze::ode_order(&statement) {
        let Statement::Relation(l, Relation::Eq, r) = &statement else {
            return Err("Write a differential equation with =, like y' = x - y".into());
        };
        let is_system = |e: &Expr| matches!(e, Expr::Point(a, b) if matches!((&**a, &**b), (Expr::Var(p), Expr::Var(q)) if p == "x'" && q == "y'"));
        if is_system(l) || is_system(r) {
            let Expr::Point(f, g) = (if is_system(l) { r } else { l }) else {
                return Err("A system needs a point of slopes, like (y, -x)".into());
            };
            return Ok(Form::System {
                f: to_sym(f, defs)?,
                g: to_sym(g, defs)?,
            });
        }
        return Ok(Form::Ode {
            order,
            eq: sub(to_sym(l, defs)?, to_sym(r, defs)?),
        });
    }
    Ok(match statement {
        Statement::Expr(Expr::Derivative(v, body)) => {
            // d/dx d/dx f counts as a second derivative, and ∂/∂x ∂/∂y f
            // as a mixed one.
            let mut vars = vec![v];
            let mut body = *body;
            while let Expr::Derivative(w, inner) = &body {
                vars.push(w.clone());
                body = (**inner).clone();
            }
            vars.reverse();
            Form::Derivative {
                vars,
                body: to_sym(&convert::bare_function(&body, defs)?, defs)?,
            }
        }
        Statement::Expr(ref e @ (Expr::Point(..) | Expr::Point3(..))) => {
            // ∇f, as the parser writes it: one partial derivative of the same
            // body in each slot.
            let slots: Vec<&Expr> = match e {
                Expr::Point(a, b) => vec![&**a, &**b],
                Expr::Point3(a, b, c) => vec![&**a, &**b, &**c],
                _ => unreachable!(),
            };
            let mut vars = Vec::new();
            let mut body = None;
            for slot in slots {
                match slot {
                    Expr::Derivative(v, b) if body.is_none_or(|f| f == &**b) => {
                        vars.push(v.clone());
                        body = Some(&**b);
                    }
                    _ => {
                        return Err(
                            "Solve works on single expressions and equations, not on lists, points or piecewise definitions"
                                .into(),
                        )
                    }
                }
            }
            Form::Gradient {
                vars,
                body: to_sym(body.unwrap(), defs)?,
            }
        }
        Statement::Expr(Expr::Prime(f, k, args)) => {
            let (params, body) = defs
                .function(&f)
                .ok_or_else(|| format!("{f} isn't defined as a function"))?;
            if params.len() != 1 || args.len() != 1 {
                return Err("Primes work on functions of one variable".into());
            }
            let p = params[0].clone();
            let mut body = to_sym(body, defs)?;
            let mut arg = to_sym(&args[0], defs)?;
            // f'(1/C) with C = … on another row: C is that number, in f
            // too, so f is differentiated in its own variable.
            let set: Vec<(String, Sym)> = arg
                .names()
                .into_iter()
                .filter_map(|nm| defs.constant_value(&nm).map(|v| (nm, v)))
                .collect();
            if !set.is_empty() && set.len() == arg.names().len() {
                for (nm, v) in &set {
                    convert::note(
                        format!("Put in ${}$ from its row", name(nm)),
                        format!("{}={}", name(nm), latex::latex(v)),
                    );
                    arg = nice(&arg.subs_var(nm, v));
                    body = body.subs_var(nm, v);
                }
            }
            // f'(2): differentiate f first, then put in the number (putting
            // it in first would differentiate a constant).
            if arg.names().is_empty() {
                return Ok(Form::DerivativeAt {
                    fname: f,
                    var: p,
                    order: k as usize,
                    body,
                    at: arg,
                });
            }
            let body = if arg == var(&p) {
                body
            } else {
                body.subs_var(&p, &arg)
            };
            let v = arg.names().first().cloned().unwrap_or(p);
            Form::Derivative {
                vars: vec![v; k as usize],
                body,
            }
        }
        Statement::Expr(Expr::Integral(v, lo, _, body)) if convert::is_indefinite(&lo) => {
            Form::Integral {
                body: to_sym(&body, defs)?,
                var: v,
                bounds: None,
            }
        }
        // ½∫…: the constant goes inside, where Solve takes it out again.
        Statement::Expr(Expr::Mul(c, i))
            if matches!(&*i, Expr::Integral(_, lo, _, _) if !convert::is_indefinite(lo))
                && to_sym(&c, defs).is_ok_and(|k| k.is_constant()) =>
        {
            let Expr::Integral(v, lo, hi, body) = *i else {
                unreachable!()
            };
            let k = to_sym(&c, defs)?;
            let bound = |e: &Expr| -> Result<Bound, String> {
                Ok(match infinity(e) {
                    Some(inf) => Bound::Infinite(inf),
                    None => Bound::At(to_sym(e, defs)?),
                })
            };
            Form::Integral {
                bounds: Some((bound(&lo)?, bound(&hi)?)),
                body: mul2(k, to_sym(&body, defs)?),
                var: v,
            }
        }
        Statement::Expr(Expr::Integral(v, lo, hi, body)) => {
            let bound = |e: &Expr| -> Result<Bound, String> {
                Ok(match infinity(e) {
                    Some(inf) => Bound::Infinite(inf),
                    None => Bound::At(to_sym(e, defs)?),
                })
            };
            Form::Integral {
                bounds: Some((bound(&lo)?, bound(&hi)?)),
                body: to_sym(&body, defs)?,
                var: v,
            }
        }
        Statement::Expr(e) => Form::Expr(to_sym(&e, defs)?),
        // f(x) = ... defines f, unless another row already does.
        Statement::Relation(Expr::Apply(f, params), Relation::Eq, body)
            if params.len() == 1
                && matches!(&params[0], Expr::Var(_))
                && defs.function(&f).is_none() =>
        {
            let Expr::Var(p) = &params[0] else {
                unreachable!()
            };
            Form::Function {
                body: to_sym(&body, defs)?,
                var: p.clone(),
            }
        }
        Statement::Relation(Expr::Var(y), Relation::Eq, body)
            if (y == "y" && !body.mentions("y")) || (y == "r" && !body.mentions("r")) =>
        {
            let body = to_sym(&body, defs)?;
            let v =
                main_var(&body)
                    .unwrap_or_else(|| if y == "y" { "x".into() } else { "theta".into() });
            if body.is_constant() {
                Form::Expr(body)
            } else {
                Form::Function { body, var: v }
            }
        }
        Statement::Relation(Expr::Var(a), Relation::Eq, body)
            if !body.mentions(&a) && !matches!(a.as_str(), "x" | "y" | "z") =>
        {
            // a = 3 or a = 2b + 1: a definition, so simplify the right side.
            Form::Expr(to_sym(&body, defs)?)
        }
        Statement::Relation(l, rel, r) => Form::Relation(to_sym(&l, defs)?, rel, to_sym(&r, defs)?),
        Statement::Chain(_) => {
            return Err(
                "Solve can't do chained inequalities yet; solve each side on its own".into(),
            )
        }
        Statement::Regression(..) => {
            return Err("Regressions are fitted as you type; Solve has nothing to add".into())
        }
    })
}

/// The variable to work in: x if it is there, otherwise the first one.
fn main_var(s: &Sym) -> Option<String> {
    let names = s.names();
    for preferred in ["x", "t", "theta", "y"] {
        if names.iter().any(|n| n == preferred) {
            return Some(preferred.into());
        }
    }
    names.into_iter().next()
}

fn choice(op: &str, label: &str) -> Choice {
    Choice {
        op: op.into(),
        label: label.into(),
    }
}

fn choices(form: &Form) -> Vec<Choice> {
    let mut out = Vec::new();
    let expr_ops = |s: &Sym, v: Option<&str>, out: &mut Vec<Choice>| {
        out.push(choice("simplify", "Simplify"));
        if let Some(v) = v {
            if expand(s) != *s {
                out.push(choice("expand", "Expand"));
            }
            out.push(choice("factor", "Factor"));
            let x = name(v);
            let x = x.trim_start_matches('\\').trim();
            let x = if x == "theta" { "θ" } else { x };
            let names = ordered_names(s);
            if names.len() > 1 {
                // Several variables: a partial derivative in each, the
                // gradient and the total differential.
                for w in &names {
                    let y = name(w);
                    let y = y.trim_start_matches('\\').trim();
                    let y = if y == "theta" { "θ" } else { y };
                    out.push(choice(&format!("diff:{w}"), &format!("∂/∂{y}")));
                }
                out.push(choice("grad", "Gradient ∇"));
                out.push(choice("differential", "Total differential"));
                out.extend(vecalc::scalar_choices(&names));
            } else {
                out.push(choice(&format!("diff:{v}"), &format!("d/d{x}")));
                if names.len() == 1 {
                    out.push(choice("critical", "Maximum and minimum"));
                    out.push(choice("analyze", "Curve analysis"));
                }
            }
            out.push(choice(&format!("int:{v}"), &format!("∫ d{x}")));
            if names.len() <= 3 {
                out.extend(fourier::choices(v));
            }
        }
    };
    match form {
        Form::Expr(s) => {
            let v = main_var(s);
            expr_ops(s, v.as_deref(), &mut out);
            if let Some(v) = v {
                out.insert(1, choice(&format!("roots:{v}"), "Roots"));
            }
        }
        Form::Function { body, var: v, .. } => {
            out.push(choice(&format!("roots:{v}"), "Roots"));
            expr_ops(body, Some(v), &mut out);
            // f(x) = ax² with a slider: still a curve in x.
            if !out.iter().any(|c| c.op == "analyze") {
                out.push(choice("analyze", "Curve analysis"));
            }
        }
        Form::Relation(l, _, r) => {
            let mut names = l.names();
            for n in r.names() {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            names.sort_by_key(|n| match n.as_str() {
                "x" => 0,
                "y" => 1,
                _ => 2,
            });
            let curve = names.iter().any(|v| v == "x") && names.iter().any(|v| v == "y");
            for v in names {
                out.push(choice(
                    &format!("solve:{v}"),
                    &format!("Solve for ${}$", name(&v)),
                ));
            }
            if curve {
                out.push(choice("analyze", "Curve analysis"));
            }
        }
        Form::Ode { .. } => {
            out.push(choice("ode", "Solve the equation"));
            out.push(choice("ode:general", "General solution"));
        }
        Form::System { .. } => {
            out.push(choice("ode", "Solve the system"));
            out.push(choice("ode:general", "General solution"));
        }
        Form::Derivative { .. } => out.push(choice("calc", "Differentiate")),
        Form::DerivativeAt { .. } => out.push(choice("calc", "Differentiate, then evaluate")),
        Form::Gradient { .. } => out.push(choice("calc", "Find the gradient")),
        Form::Integral { .. } => out.push(choice("calc", "Integrate")),
    }
    out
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

// ---- Operations ------------------------------------------------------------------

/// The name a row gives its function: f in `f(x) = …`, y in `y = …`, and f
/// for a bare expression.
fn function_name(source: &str) -> String {
    let Some(k) = top_level_eq(source) else {
        return "f".into();
    };
    let left = source[..k].trim();
    let left = left.split("\\left(").next().unwrap_or(left);
    let left = left.split('(').next().unwrap_or(left).trim();
    if !left.is_empty() && left.chars().count() <= 12 && !left.contains(['{', '^', '_', ' ']) {
        left.to_owned()
    } else {
        "f".into()
    }
}

/// `\max(…)` or `\min(…)` around a single expression in one letter.
fn largest_or_smallest(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let t = source.trim();
    let (want, rest) = if let Some(r) = t
        .strip_prefix("\\max")
        .or_else(|| t.strip_prefix("\\operatorname{max}"))
    {
        (extrema::Want::Max, r)
    } else {
        let r = t
            .strip_prefix("\\min")
            .or_else(|| t.strip_prefix("\\operatorname{min}"))?;
        (extrema::Want::Min, r)
    };
    // An optional subscript: an interval a ≤ t ≤ b, or a condition |z| = r.
    let mut rest = rest.trim_start();
    let mut under: Option<String> = None;
    if let Some(r) = rest.strip_prefix("_{") {
        let close = parametric_close(r)?;
        under = Some(r[..close].to_owned());
        rest = r[close + 1..].trim_start();
    }
    let inner = match rest
        .strip_prefix("\\left(")
        .and_then(|r| r.strip_suffix("\\right)"))
    {
        Some(i) if split_top(i).len() == 1 && balanced(i) => i.to_owned(),
        _ if !rest.is_empty() && !rest.starts_with('(') && split_top(rest).len() == 1 => {
            rest.to_owned()
        }
        _ => return None,
    };
    let (op, label) = match want {
        extrema::Want::Max => ("max", "Largest value"),
        _ => ("min", "Smallest value"),
    };
    let mut st = Steps::new();
    st.push(label, source.to_owned());
    // |z| = r on another row (or under the max): z goes round that circle.
    let circle = under
        .iter()
        .chain(others.iter())
        .find_map(|row| modulus_row(row, defs));
    let mut inner = inner;
    let mut circle_letter = None;
    if let Some((z, r)) = &circle {
        if mentions_letter(&inner, z) {
            let theta = "\\theta";
            let on = format!(
                "\\left({}\\left(\\cos\\left({theta}\\right)+i\\sin\\left({theta}\\right)\\right)\\right)",
                latex(r)
            );
            inner = replace_letter(&inner, z, &on);
            st.push(
                format!(
                    "On $\\left|{z}\\right|={}$ write ${z}={}\\left(\\cos\\theta+i\\sin\\theta\\right)$, so $\\theta$ goes all the way round the circle",
                    latex(r),
                    latex(r)
                ),
                inner.clone(),
            );
            circle_letter = Some(z.clone());
        }
    }
    let Ok(Form::Expr(body)) = read(&inner, defs) else {
        return None;
    };
    if circle_letter.is_some() {
        let tidy_body = tidy::final_form(&nice(&expand(&body)), &mut Steps::quiet());
        st.push("Work out the real part", latex(&tidy_body));
    }
    let names = ordered_names(&body);
    let [v] = names.as_slice() else {
        return None;
    };
    // A bare letter (often the solution of a differential equation on
    // another row) is not a function to maximize here.
    if matches!(&body, Sym::Var(_)) {
        return None;
    }
    let interval = under
        .as_deref()
        .filter(|_| circle_letter.is_none())
        .and_then(|u| read_interval(u, v, defs));
    let done = match interval {
        Some((a, b)) => extrema::on_interval(&body, v, &a, &b, want, &mut st),
        None => extrema::extrema(&body, v, "f", want, &mut st),
    };
    let mut report = Report {
        op: op.into(),
        choices: vec![choice(op, label)],
        steps: st.list,
        ..Default::default()
    };
    match done {
        Ok((result, answer)) => {
            report.result = Some(result);
            report.answer = answer;
        }
        Err(e) => report.error = Some(e),
    }
    Some(report)
}

/// The index of the `}` that closes a group whose `{` came just before `s`.
fn parametric_close(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// A row `|z| = r` with r a positive number: the letter and r.
fn modulus_row(row: &str, defs: &Defs) -> Option<(String, Sym)> {
    let compact: String = row.chars().filter(|c| !c.is_whitespace()).collect();
    let body = compact
        .strip_prefix("\\left|")
        .and_then(|r| r.split_once("\\right|="))
        .or_else(|| compact.strip_prefix('|').and_then(|r| r.split_once("|=")))?;
    let (z, r) = body;
    if z.chars().count() != 1 || !z.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let Ok(Statement::Expr(e)) = crate::parse(r) else {
        return None;
    };
    let r = to_sym(&e, defs).ok()?;
    (r.is_constant() && r.value() > 0.0).then(|| (z.to_owned(), r))
}

/// Whether the single letter `z` appears in `latex` on its own (not inside
/// a command name such as \zeta).
fn mentions_letter(latex: &str, z: &str) -> bool {
    replace_letter(latex, z, "\u{1}") != latex
}

fn replace_letter(latex: &str, z: &str, with: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = latex.chars().collect();
    let zc = z.chars().next().unwrap_or(' ');
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            // Copy the whole command name.
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        if c == zc {
            out.push_str(with);
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// `a \le t \le b` (or < ) under a max or min, for the letter `v`.
fn read_interval(u: &str, v: &str, defs: &Defs) -> Option<(Sym, Sym)> {
    let parts: Vec<&str> = u
        .split("\\le")
        .flat_map(|p| p.split('<'))
        .map(|p| p.trim().trim_start_matches("q").trim())
        .collect();
    let [a, mid, b] = parts.as_slice() else {
        return None;
    };
    if mid.trim() != v {
        return None;
    }
    let num = |s: &str| -> Option<Sym> {
        let Ok(Statement::Expr(e)) = crate::parse(s) else {
            return None;
        };
        to_sym(&e, defs).ok().filter(Sym::is_constant)
    };
    Some((num(a)?, num(b)?))
}

/// Whether `\left(` and `\right)` pair up all the way through `s`, so a
/// bracket opened at the start isn't closed before the end.
fn balanced(s: &str) -> bool {
    let mut depth = 0i32;
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with("\\left") {
            depth += 1;
            i += 5;
        } else if s[i..].starts_with("\\right") {
            depth -= 1;
            if depth < 0 {
                return false;
            }
            i += 6;
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    depth == 0
}

pub(crate) type Done = Result<(String, Option<String>), String>;

/// Where the `=` outside every brace and bracket is in `latex`.
pub(crate) fn top_level_eq(latex: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (k, c) in latex.char_indices() {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            '=' if depth == 0 => return Some(k),
            _ => {}
        }
    }
    None
}

fn simplify(s: &Sym, original: &str, st: &mut Steps) -> Done {
    st.push("Start with", original.to_owned());
    let mut best = s.clone();
    let sorted = |t: &str| {
        let mut c: Vec<char> = normalized(t).chars().collect();
        c.sort_unstable();
        c
    };
    // Only when something changed, not just the order of the terms.
    if sorted(&latex(&best)) != sorted(original) {
        st.push("Combine like terms and work out the numbers", latex(&best));
    }
    let x = expand(&best);
    if latex(&x).len() < latex(&best).len() {
        st.push("Multiply out and collect like terms", latex(&x));
        best = x;
    }
    let t = together(&best);
    if latex(&t).len() < latex(&best).len() {
        st.push("Combine into one fraction", latex(&t));
        best = t;
    }
    if let Some(v) = main_var(&best) {
        if let Some((c, g)) = cancel(&best, &v) {
            st.push(
                format!(
                    "Cancel the common factor ${}$ (the original is undefined where it is zero)",
                    latex(&g)
                ),
                latex(&c),
            );
            best = c;
        }
    }
    best = tidy::final_form(&best, st);
    let result = with_approx(&best);
    let answer = (!best.has("i")).then(|| latex(&best));
    Ok((result, answer))
}

/// `s` in its simplest form before Solve works on it, with the working
/// under a heading: what is being simplified, then one line per rule.
pub(crate) fn simplify_first(s: &Sym, what: &str, st: &mut Steps) -> Sym {
    if !st.on() || s.size() > 200 {
        return s.clone();
    }
    if let Some(r) = tidy::imaginary_arguments(s) {
        st.push(format!("Simplify the {what} first"), latex(s));
        st.push(
            "Trig of an imaginary argument is hyperbolic: $\\sin(iz)=i\\sinh z$, $\\cos(iz)=\\cosh z$",
            latex(&r),
        );
        return simplify_first(&r, what, st);
    }
    // x²(eˣ − e⁻ˣ)/e²ˣ is x²e⁻ˣ − x²e⁻³ˣ: terms of xᵏeᵃˣ (times sin or
    // cos), each done by parts on its own.
    let vars: Vec<String> = s
        .names()
        .into_iter()
        .filter(|n| !is_constant_name(n))
        .collect();
    if let [v] = vars.as_slice() {
        let mut has_exp = false;
        trigint::walk(s, &mut |t| {
            has_exp |= matches!(t, Sym::Pow(b, e) if **b == var("e") && e.has(v));
        });
        let e = expand(s);
        let terms = e.terms();
        if has_exp
            && e != *s
            && terms.len() <= 8
            && terms.iter().all(|t| ode::uc_shape(t, v).is_some())
            && !(matches!(s, Sym::Add(_))
                && s.terms().iter().all(|t| ode::uc_shape(t, v).is_some()))
        {
            st.push(format!("Simplify the {what} first"), latex(s));
            st.push("Multiply out and combine the powers of $e$", latex(&e));
            return e;
        }
    }
    let mut quiet = Steps::new();
    let out = tidy::final_form(s, &mut quiet);
    let (new_len, old_len) = (latex(&out).len(), latex(s).len());
    // As long, but with a root gone (√(1 − sin²x) = |cos x|), is simpler.
    let roots = |t: &str| t.matches("\\sqrt").count();
    let fewer_roots = roots(&latex(&out)) < roots(&latex(s));
    if out == *s || new_len > old_len || (new_len == old_len && !fewer_roots) {
        return s.clone();
    }
    st.push(format!("Simplify the {what} first"), latex(s));
    for step in quiet.into_steps() {
        st.push(step.note, step.latex);
    }
    out
}

/// The final answer of any Solve (Giac's included) in its simplest exact
/// form: each answer `lhs = value` (or a bare value) run through the
/// final-form rules, the working added as steps, and ≈ with a decimal
/// after any answer that isn't a whole number or fraction.
pub fn polish(report: &mut Report, others: &[String]) {
    let Some(result) = report.result.clone() else {
        return;
    };
    if report.error.is_some()
        || result.contains("\\text{every")
        || cplx::is_complex_op(&report.op)
        || vecalc::is_vector_op(&report.op)
        || fourier::is_fourier_op(&report.op)
        || matches!(report.op.as_str(), "max" | "min" | "critical" | "analyze")
    {
        return;
    }
    let defs = Defs::from_rows(others);
    let shape = requested_shape(&report.op);
    let parts: Vec<&str> = result.split("\\quad\\text{or}\\quad").collect();
    let mut out = Vec::new();
    let mut changed = false;
    let mut steps = Steps::new();
    for part in &parts {
        let part = part.trim();
        // A numeric-only answer stays as it is.
        let exact_text = part.split("\\approx").next().unwrap_or(part).trim();
        let (lhs, rhs) = match exact_text.rsplit_once('=') {
            Some((l, r)) if !l.contains('<') && !l.contains('>') => (Some(l.trim()), r.trim()),
            _ => (None, exact_text),
        };
        // x ≈ 0.5719 (a numeric root) and anything with decimals in it
        // stays as found.
        let has_decimal = rhs
            .as_bytes()
            .windows(2)
            .any(|w| w[0] == b'.' && w[1].is_ascii_digit());
        // Whole numbers past 15 digits would read back rounded (as f64).
        let long_number = rhs
            .split(|c: char| !c.is_ascii_digit())
            .any(|d| d.len() > 15);
        // Catalan's G would read back as the gravitational constant.
        if has_decimal || long_number || rhs.is_empty() || rhs.contains("\\mathrm{G}") {
            out.push(part.to_owned());
            continue;
        }
        let plus_c = rhs.ends_with("+C") && lhs.is_none();
        let rhs_body = if plus_c { &rhs[..rhs.len() - 2] } else { rhs };
        let parsed = match crate::parse(rhs_body) {
            Ok(Statement::Expr(e)) => to_sym(&e, &defs).ok(),
            _ => None,
        };
        let Some(value) = parsed.filter(|v| !matches!(v, Sym::Real(_)) && v.size() < 300) else {
            out.push(part.to_owned());
            continue;
        };
        // x ≈ 0.57 names a letter, not an exact value: it stays.
        if lhs.is_none() && part.contains("\\approx") && !value.is_constant() {
            out.push(part.to_owned());
            continue;
        }
        let mut quiet = Steps::new();
        let best = match shape {
            Some(shape) => tidy::final_form_in(&value, shape, &mut quiet),
            None => tidy::final_form(&value, &mut quiet),
        };
        let shown_lhs = lhs.map(|l| format!("{l}=")).unwrap_or_default();
        for step in quiet.into_steps() {
            steps.push(step.note, format!("{shown_lhs}{}", step.latex));
        }
        // Giac writes ½/(x − 1) as a fraction over a fraction: one bar
        // reads better, 1/(2(x − 1)).
        let nested = |t: &str| t.contains("\\frac{\\frac") || t.contains("}{\\frac");
        let flatten = nested(rhs_body) && !nested(&latex(&best));
        if flatten && best == value {
            steps.push(
                "Write each fraction with a single fraction bar",
                format!("{shown_lhs}{}", latex(&best)),
            );
        }
        let tail = if plus_c { "+C" } else { "" };
        let rewritten = format!("{shown_lhs}{}{tail}", with_approx(&best));
        if best != value || rewritten != part {
            changed = true;
        }
        out.push(
            if best == value && !flatten && !part.contains("\\approx") && approx(&best).is_none() {
                part.to_owned()
            } else {
                rewritten
            },
        );
    }
    if !changed {
        return;
    }
    let new_result = out.join("\\quad\\text{or}\\quad ");
    let mut added = steps.into_steps();
    if added.is_empty() && new_result == result {
        return;
    }
    // Before a closing numeric check, so it stays last.
    let at = match report.steps.last() {
        Some(s)
            if s.note.starts_with("Checked numerically")
                || s.note.contains("couldn't be checked") =>
        {
            report.steps.len() - 1
        }
        _ => report.steps.len(),
    };
    let tail = report.steps.split_off(at);
    report.steps.append(&mut added);
    report.steps.extend(tail);
    // The row to add to the graph: one answer, in its new form.
    if parts.len() == 1 {
        if let Some(a) = &report.answer {
            let exact = new_result
                .split("\\approx")
                .next()
                .unwrap_or(&new_result)
                .trim();
            let exact = exact.strip_suffix("+C").unwrap_or(exact);
            if !a.contains('=') || a.split_once('=').is_some_and(|(l, _)| exact.starts_with(l)) {
                report.answer = Some(exact.to_owned());
            }
        }
    }
    report.result = Some(new_result);
}

/// Turns a report whose answers are angles in radians into degrees: each
/// `x = θ` becomes `x = 180θ/π`, with a step saying so. False (and the report
/// unchanged) when an answer isn't a plain `name = value`.
pub fn answers_to_degrees(report: &mut Report) -> bool {
    let Some(result) = report.result.clone() else {
        return false;
    };
    let defs = Defs::from_rows(&[]);
    let mut out = Vec::new();
    for part in result.split("\\quad\\text{or}\\quad") {
        let exact = part.split("\\approx").next().unwrap_or(part).trim();
        let Some((lhs, rhs)) = exact.rsplit_once('=') else {
            return false;
        };
        let lhs = lhs.trim();
        if lhs.is_empty() || lhs.contains('<') || lhs.contains('>') || lhs.contains('=') {
            return false;
        }
        let value = match crate::parse(rhs.trim()) {
            Ok(Statement::Expr(e)) => match to_sym(&e, &defs) {
                Ok(v) => v,
                Err(_) => return false,
            },
            _ => return false,
        };
        let scaled = mul(vec![value, div(n(180), pi())]);
        let best = tidy::final_form(&scaled, &mut Steps::quiet());
        out.push(format!("{lhs}={}", with_approx(&best)));
    }
    let new_result = out.join("\\quad\\text{or}\\quad ");
    let periodic = new_result.contains('k');
    report.steps.push(Step {
        note: format!(
            "Degree mode: multiply by $\\frac{{180}}{{\\pi}}$ to turn radians into degrees{}",
            if periodic {
                ", for any integer $k$"
            } else {
                ""
            }
        ),
        latex: new_result.clone(),
    });
    if report.answer.is_some() {
        report.answer = (out.len() == 1).then(|| {
            out[0]
                .split("\\approx")
                .next()
                .unwrap_or(&out[0])
                .trim()
                .to_owned()
        });
    }
    report.result = Some(new_result);
    true
}

/// Answers in terms of a slider (`x = √a` with `a = 9` on the graph) get
/// the slider's value put in too, as a last step: `x = √a = 3`. The answer
/// row keeps the letter, so the graph follows the slider.
pub fn with_sliders(report: &mut Report, others: &[String]) {
    let Some(result) = report.result.clone() else {
        return;
    };
    if report.error.is_some()
        || result.replace("\\text{or}", "").contains("\\text")
        || result.contains('k') && result.contains("\\pi")
    {
        return;
    }
    let defs = Defs::from_rows(&[]);
    let mut sliders: Vec<(String, Sym, String)> = Vec::new();
    for o in others {
        if let Ok(Statement::Relation(Expr::Var(name), Relation::Eq, value)) = crate::parse(o) {
            if value.as_literal().is_some() || name != "x" && name != "y" {
                if let Ok(v) = to_sym(&value, &defs)
                    .ok()
                    .filter(|v| v.names().is_empty() && v.value().is_finite())
                    .ok_or(())
                {
                    let shown = o
                        .split_once('=')
                        .map(|(_, r)| r.trim().to_owned())
                        .unwrap_or_default();
                    sliders.push((name, v, shown));
                }
            }
        }
    }
    if sliders.is_empty() {
        return;
    }
    let mut used: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for part in result.split("\\quad\\text{or}\\quad") {
        let part = part.trim();
        let exact = part.split("\\approx").next().unwrap_or(part).trim();
        let (lhs, rhs) = match exact.rsplit_once('=') {
            Some((l, r)) if !l.contains('<') && !l.contains('>') => (Some(l.trim()), r.trim()),
            Some(_) => return,
            None => (None, exact),
        };
        let plus_c = rhs.ends_with("+C");
        let body = rhs.strip_suffix("+C").unwrap_or(rhs);
        let Ok(Statement::Expr(e)) = crate::parse(body) else {
            return;
        };
        let Ok(mut value) = to_sym(&e, &defs) else {
            return;
        };
        let names = value.names();
        let mut hit = false;
        for (name, v, _) in &sliders {
            if names.iter().any(|n| n == name) && lhs != Some(name.as_str()) {
                value = value.subs_var(name, v);
                hit = true;
                if !used.contains(name) {
                    used.push(name.clone());
                }
            }
        }
        if !hit {
            out.push(part.to_owned());
            continue;
        }
        let best = tidy::final_form(&value, &mut Steps::quiet());
        let shown_lhs = lhs.map(|l| format!("{l}=")).unwrap_or_default();
        let tail = if plus_c { "+C" } else { "" };
        out.push(format!("{shown_lhs}{rhs}={}{tail}", with_approx(&best)));
    }
    if used.is_empty() {
        return;
    }
    let values: Vec<String> = sliders
        .iter()
        .filter(|(n, _, _)| used.contains(n))
        .map(|(n, _, shown)| format!("${}={shown}$", name(n)))
        .collect();
    let new_result = out.join("\\quad\\text{or}\\quad ");
    report.steps.push(Step {
        note: format!("Put in {} from the graph", values.join(", ")),
        latex: new_result.clone(),
    });
    report.result = Some(new_result);
}

/// The form an operation asks for, which [`polish`] must not undo:
/// Factor keeps a product, Expand and Partial fractions keep a sum.
fn requested_shape(op: &str) -> Option<tidy::Shape> {
    match op.strip_prefix("giac:").unwrap_or(op) {
        "factor" => Some(tidy::Shape::Product),
        "expand" | "partfrac" => Some(tidy::Shape::Sum),
        _ => None,
    }
}

/// One answer `x = root` in its simplest form, each rule a step.
fn simplest_root(root: &Sym, xs: &str, st: &mut Steps) -> Sym {
    if matches!(root, Sym::Real(_)) {
        return root.clone();
    }
    let mut quiet = Steps::new();
    let out = tidy::final_form(root, &mut quiet);
    let steps = quiet.into_steps();
    for (i, step) in steps.iter().enumerate() {
        let note = if i == 0 {
            format!(
                "Simplify ${xs}={}$: {}",
                latex(root),
                lower_first(&step.note)
            )
        } else {
            step.note.clone()
        };
        st.push(note, format!("{xs}={}", step.latex));
    }
    out
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Cancels a polynomial factor shared by the top and bottom.
fn cancel(s: &Sym, v: &str) -> Option<(Sym, Sym)> {
    let (top, bottom) = num_den(s);
    if !bottom.has(v) {
        return None;
    }
    let pt = poly::rational(&poly::coeffs(&top, v)?)?;
    let pb = poly::rational(&poly::coeffs(&bottom, v)?)?;
    let g = poly::gcd_poly(&pt, &pb)?;
    if poly::deg(&g) == 0 {
        return None;
    }
    let (qt, _) = poly::divmod(&pt, &g)?;
    let (qb, _) = poly::divmod(&pb, &g)?;
    let gs = poly::factor(&g)
        .map(|f| f.to_sym(v))
        .unwrap_or_else(|| poly::build(&poly::to_sym(&g), v));
    let out = div(
        poly::build(&poly::to_sym(&qt), v),
        poly::build(&poly::to_sym(&qb), v),
    );
    Some((out, gs))
}

fn expand_op(s: &Sym, st: &mut Steps) -> Done {
    st.push("Start with", latex(s));
    let x = expand(s);
    st.push(
        "Multiply out every bracket and collect like terms",
        latex(&x),
    );
    Ok((latex(&x), Some(latex(&x))))
}

fn factor_op(s: &Sym, v: &str, st: &mut Steps) -> Done {
    st.push("Start with", latex(s));
    let x = var(v);
    if let Some(p) = poly::coeffs(s, v).and_then(|c| poly::rational(&c)) {
        if poly::deg(&p) == 0 {
            return Err("A number has no factors to take out".into());
        }
        let expanded = poly::build(&poly::to_sym(&p), v);
        if expanded != *s {
            st.push("Multiply out first", latex(&expanded));
        }
        let f = poly::factor(&p).ok_or("This is too big to factor")?;
        if f.unit != Q::ONE {
            let inside: Vec<Sym> = poly::to_sym(&p)
                .into_iter()
                .map(|c| div(c, Sym::Num(f.unit)))
                .collect();
            st.push(
                format!("Take out ${}$", latex(&Sym::Num(f.unit))),
                format!(
                    "{}\\left({}\\right)",
                    latex(&Sym::Num(f.unit)),
                    latex(&poly::build(&inside, v))
                ),
            );
        }
        let mut linear: Vec<&(Vec<i128>, u32)> =
            f.factors.iter().filter(|(g, _)| g.len() == 2).collect();
        linear.sort_by(|a, b| {
            let root = |g: &Vec<i128>| -g[0] as f64 / g[1] as f64;
            (root(&a.0) != 0.0)
                .cmp(&(root(&b.0) != 0.0))
                .then(root(&a.0).total_cmp(&root(&b.0)))
        });
        for (g, m) in linear {
            {
                let root = frac(-g[0], g[1]);
                let factor = poly::build(&[n(g[0]), n(g[1])], v);
                let times = if *m > 1 {
                    format!(" (it divides {m} times)")
                } else {
                    String::new()
                };
                if root.is_zero() {
                    st.push(
                        format!("Every term has ${}$, so take it out{times}", name(v)),
                        "",
                    );
                } else {
                    st.push(
                        format!(
                            "${}={}$ makes it zero, so ${}$ is a factor{times}",
                            name(v),
                            latex(&root),
                            latex(&factor)
                        ),
                        "",
                    );
                }
            }
        }
        let out = f.to_sym(v);
        if f.factors.len() == 1 && f.factors[0].1 == 1 && f.unit == Q::ONE {
            st.push(
                "This doesn't factor any further over the rational numbers",
                latex(&out),
            );
        } else {
            let leftover = f.factors.iter().any(|(g, _)| g.len() > 2);
            st.push(
                if leftover {
                    "Put the factors together (what is left has no rational roots)"
                } else {
                    "Put the factors together"
                },
                latex(&out),
            );
        }
        let _ = x;
        return Ok((latex(&out), Some(latex(&out))));
    }
    let c = solve::common_factor(&expand(s));
    if c != expand(s) {
        st.push("Take out the common factor", latex(&c));
        return Ok((latex(&c), Some(latex(&c))));
    }
    Err("Solve can't find anything to factor out".into())
}

/// Differentiates `s` in each of `vars` in turn. With other variables
/// about, these are partial derivatives: each of the others is held
/// constant, and the working is written with ∂.
fn derivative_op(s: &Sym, vars: &[String], st: &mut Steps) -> Done {
    let s = &simplify_first(s, "function", st);
    let d = partial_derivative(s, vars, st)?;
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    Ok((latex(&d), Some(latex(&d))))
}

/// `f^{(k)}(a)`: the k-th derivative as a function first, then its value at
/// a. Many derivatives (past what writing each one out allows) go through
/// a pattern for the n-th derivative instead.
fn derivative_at(f: &str, body: &Sym, v: &str, k: usize, at: &Sym, st: &mut Steps) -> Done {
    let fl = name(f);
    let x = name(v);
    let marks = |k: usize| match k {
        1..=3 => "'".repeat(k),
        _ => format!("^{{\\left({k}\\right)}}"),
    };
    let fk = format!("{fl}{}", marks(k));
    st.push(
        format!(
            "Differentiate ${fl}$ first, then put in ${x}={}$",
            latex(at)
        ),
        format!("{fl}\\left({x}\\right)={}", latex(body)),
    );
    let body = &simplify_first(body, "function", st);
    let d = if k <= NTH_WRITE_OUT {
        partial_derivative(body, &vec![v.to_owned(); k], st)?
    } else {
        nth::nth_derivative(body, v, k, st)
            .ok_or("Solve can only take this many derivatives of sines, cosines, exponentials and polynomials")?
    };
    st.push(
        format!("So ${fk}\\left({x}\\right)$ is"),
        format!("{fk}\\left({x}\\right)={}", latex(&d)),
    );
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    let raw = d.subs_var(v, at);
    // The simplified derivative can be 0/0 at the point (a factor that
    // cancels in f itself): its value there is the limit as x → a.
    let (_, bottom) = num_den(&d);
    let gap = at.is_constant() && nice(&bottom.subs_var(v, at)).value() == 0.0;
    let value = match gap.then(|| {
        st.push(
            format!(
                "Putting ${x}={}$ in gives $\\frac{{0}}{{0}}$, so the value there is the limit as ${x}\\to {}$ (the derivative is continuous there)",
                latex(at),
                latex(at)
            ),
            "",
        );
        limits::finite_limit(&d, v, at, st).or_else(|| {
            let l = convert::recognized_limit(&d, v, at.value())?;
            st.push(
                format!(
                    "Solve's limit rules don't reach this one; the limit matches ${}$ numerically (recognized from the number, not derived)",
                    latex(&l)
                ),
                "",
            );
            Some(l)
        })
    }) {
        Some(Some(l)) => l,
        Some(None) => {
            return Err(
                "Putting the point into the derivative gives 0/0, and Solve couldn't take the limit there with steps"
                    .into(),
            )
        }
        None => {
            let value = nice(&raw);
            st.push(
                format!("Put in ${x}={}$", latex(at)),
                format!("{fk}\\left({}\\right)={}", latex(at), latex(&raw)),
            );
            if value != raw {
                st.push("Simplify", format!("={}", latex(&value)));
            }
            value
        }
    };
    let value = tidy::final_form(&value, st);
    if out_of_time() {
        return Err("This took too long, so Solve stopped".into());
    }
    match derivative_check(body, v, k, at, &value) {
        Some(true) => st.push("Checked numerically", ""),
        // Never show an exact answer the numbers reject.
        Some(false) => {
            return Err("Solve's working didn't match the numeric value of the derivative".into())
        }
        None => {}
    }
    Ok((with_approx(&value), Some(latex(&value))))
}

/// Compares a k-th derivative's value with a central difference of the
/// function, for k up to 5. None when it can't be checked.
fn derivative_check(body: &Sym, v: &str, k: usize, at: &Sym, value: &Sym) -> Option<bool> {
    if k > 5 || !at.is_constant() || !value.is_constant() {
        return None;
    }
    let a = at.value();
    let want = value.value();
    let h = 10f64.powf(-16.0 / (k as f64 + 2.0)) * a.abs().max(1.0);
    let mut total = 0.0;
    let mut binom = 1.0;
    for j in 0..=k {
        let x = a + (k as f64 / 2.0 - j as f64) * h;
        let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
        total += sign * binom * body.at(v, x);
        binom = binom * (k - j) as f64 / (j + 1) as f64;
    }
    let got = total / h.powi(k as i32);
    if !got.is_finite() || !want.is_finite() {
        return None;
    }
    let tol = if k <= 2 { 1e-4 } else { 1e-2 };
    Some((got - want).abs() <= tol * want.abs().max(1.0))
}

/// Derivatives up to this many are written out one at a time.
pub(crate) const NTH_WRITE_OUT: usize = 12;

fn partial_derivative(s: &Sym, vars: &[String], st: &mut Steps) -> Result<Sym, String> {
    // ζ, Ai and Bi have no derivative among the functions Solve knows.
    let mut stuck = None;
    trigint::walk(s, &mut |t| {
        if let Sym::Fn(f @ (Func::ZetaPrime | Func::AiryAi | Func::AiryBi), a) = t {
            if vars.iter().any(|v| a.has(v)) {
                stuck = Some(*f);
            }
        }
    });
    if let Some(f) = stuck {
        return Err(format!(
            "Solve can't differentiate ${}$ exactly yet",
            latex::func_name(f)
        ));
    }
    let mut others: Vec<String> = s.names();
    others.retain(|n| !vars.contains(n));
    let mut distinct: Vec<&String> = Vec::new();
    for v in vars {
        if !distinct.contains(&v) {
            distinct.push(v);
        }
    }
    let partial = !others.is_empty() || distinct.len() > 1;
    let mut cur = s.clone();
    let times = vars.len();
    for (k, v) in vars.iter().enumerate() {
        let start = st.mark();
        if partial {
            let mut held: Vec<String> = ordered_names(s);
            held.retain(|n| n != v);
            if held.is_empty() {
                st.push(format!("Differentiate in ${}$", name(v)), "");
            } else {
                let held: Vec<String> = held.iter().map(|n| format!("${}$", name(n))).collect();
                st.push(
                    format!(
                        "Partial derivative in ${}$: hold {} constant",
                        name(v),
                        held.join(" and ")
                    ),
                    "",
                );
            }
        }
        if times > 1 {
            st.push(format!("Derivative number {}", k + 1), diff::dd(&cur, v));
        }
        let d = diff::derivative_steps(&cur, v, st);
        let shown = nice(&d);
        let together = format!("{}={}", diff::dd(&cur, v), latex(&d));
        if st.list.last().map(|s| &s.latex) != Some(&together) {
            st.push("Put it together", together);
        }
        if shown != d {
            st.push("Simplify", latex(&shown));
        }
        if partial {
            for step in &mut st.list[start..] {
                step.latex = to_partial(&step.latex);
            }
        }
        cur = shown;
    }
    if out_of_time() {
        return Err("This took too long, so Solve stopped".into());
    }
    Ok(cur)
}

/// The variables `s` reads, x, y and z first.
fn ordered_names(s: &Sym) -> Vec<String> {
    let mut names = s.names();
    names.sort_by_key(|n| match n.as_str() {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => 3,
    });
    names
}

/// `\frac{d}{dx}` written as `\frac{\partial}{\partial x}`.
fn to_partial(latex: &str) -> String {
    latex.replace("\\frac{d}{d", "\\frac{\\partial}{\\partial ")
}

/// ∇f: each partial derivative, then the vector of them.
fn gradient_op(s: &Sym, vars: &[String], st: &mut Steps) -> Done {
    if vars.len() < 2 {
        return Err("The gradient needs a function of two or three variables".into());
    }
    let mut parts = Vec::new();
    for v in vars {
        parts.push(partial_derivative(s, std::slice::from_ref(v), st)?);
    }
    let shown: Vec<String> = parts.iter().map(latex).collect();
    let names: Vec<String> = vars
        .iter()
        .map(|v| format!("\\frac{{\\partial f}}{{\\partial {}}}", name(v)))
        .collect();
    let vector = format!("\\left({}\\right)", shown.join(","));
    st.push(
        "The gradient is the vector of the partial derivatives",
        format!("\\nabla f=\\left({}\\right)={vector}", names.join(",")),
    );
    Ok((vector.clone(), Some(vector)))
}

/// df = f_x dx + f_y dy + …: how much f changes for small changes in each
/// variable.
fn differential_op(s: &Sym, vars: &[String], st: &mut Steps) -> Done {
    if vars.is_empty() {
        return Err("A differential needs a variable".into());
    }
    let mut terms = Vec::new();
    for v in vars {
        let d = partial_derivative(s, std::slice::from_ref(v), st)?;
        if d.is_zero() {
            continue;
        }
        let dv = format!("d{}", name(v));
        terms.push(if matches!(d, Sym::Add(_)) {
            format!("\\left({}\\right){dv}", latex(&d))
        } else if d == n(1) {
            dv
        } else if d == n(-1) {
            format!("-{dv}")
        } else {
            format!("{}\\ {dv}", latex(&d))
        });
    }
    let sum = if terms.is_empty() {
        "0".to_owned()
    } else {
        terms.join("+").replace("+-", "-")
    };
    st.push(
        "The total differential adds each partial derivative times a small change in its variable",
        format!("df={sum}"),
    );
    let result = format!("df={sum}");
    Ok((result.clone(), Some(sum)))
}

/// Symmetric bounds: an odd integrand gives 0, and an even one twice the
/// integral from 0, where |x| and √(x²) are just x.
fn symmetric(s: &Sym, v: &str, lo: &Bound, hi: &Bound, st: &mut Steps) -> Option<Done> {
    let top = match (lo, hi) {
        (Bound::Infinite(a), Bound::Infinite(b)) if *a < 0.0 && *b > 0.0 => Bound::Infinite(*b),
        (Bound::At(a), Bound::At(b))
            if a.is_constant() && b.value() > 0.0 && *a == neg(b.clone()) =>
        {
            Bound::At(b.clone())
        }
        _ => return None,
    };
    if s.names().iter().any(|n| n != v) {
        return None;
    }
    let mut even = true;
    let mut odd = true;
    for t in [0.3, 0.71, 1.37, 2.9] {
        let (p, q) = (s.at(v, t), s.at(v, -t));
        if !p.is_finite() || !q.is_finite() {
            return None;
        }
        even &= (p - q).abs() <= 1e-12 * p.abs().max(1.0);
        odd &= (p + q).abs() <= 1e-12 * p.abs().max(1.0);
    }
    let x = name(v);
    let shown = |b: &Bound| match b {
        Bound::At(a) => latex(a),
        Bound::Infinite(_) => "\\infty".into(),
    };
    if odd && !even {
        st.push(
            format!("The integrand is odd (changing ${x}$ to $-{x}$ flips its sign) and the bounds are symmetric, so the two halves cancel"),
            "0",
        );
        return Some(Ok(("0".into(), Some("0".into()))));
    }
    if !even {
        return None;
    }
    let positive = tidy::map(s, &|t| match t {
        Sym::Fn(Func::Abs, a) if **a == var(v) => Some(var(v)),
        _ => None,
    });
    let doubled = mul2(n(2), positive.clone());
    st.push(
        format!(
            "The integrand is even (the same at ${x}$ and $-{x}$) and the bounds are symmetric, so it is twice the integral from 0{}",
            if positive != *s { format!(", where ${x}\\ge 0$ makes $\\left|{x}\\right|={x}$") } else { String::new() }
        ),
        format!("2\\int_{{0}}^{{{}}}{}\\ d{x}", shown(&top), diff::paren(&positive)),
    );
    Some(integral_op(&doubled, v, Some((Bound::At(n(0)), top)), st))
}

fn integral_op(s: &Sym, v: &str, bounds: Option<(Bound, Bound)>, st: &mut Steps) -> Done {
    // Over x > 0, ln(xᵇ) = b ln x (ln x⁴ = 4 ln x, ln xˣ = x ln x).
    let positive = |b: &Bound| match b {
        Bound::At(a) => a.is_constant() && a.value() >= 0.0,
        Bound::Infinite(i) => *i > 0.0,
    };
    let s = &match &bounds {
        Some((lo, hi)) if positive(lo) && positive(hi) => {
            let out = tidy::map(s, &|t| match t {
                Sym::Fn(Func::Ln, a) => match &**a {
                    Sym::Pow(b, e) if **b == var(v) => {
                        Some(mul2((**e).clone(), func(Func::Ln, var(v))))
                    }
                    _ => None,
                },
                _ => None,
            });
            if out != *s {
                st.push(
                    format!("Log rule: $\\ln(a^b)=b\\ln a$, as ${}>0$ here", name(v)),
                    latex(&out),
                );
            }
            out
        }
        _ => s.clone(),
    };
    // The same number at both ends: no area at all.
    if let Some((Bound::At(lo), Bound::At(hi))) = &bounds {
        if lo.is_constant() && hi.is_constant() && nice(&sub(hi.clone(), lo.clone())).is_zero() {
            st.push(
                format!(
                    "The bounds are the same number, ${}={}$, so the integral is $0$",
                    latex(lo),
                    latex(hi)
                ),
                format!("{}=0", integrate::di(s, v, &latex(lo), &latex(hi))),
            );
            return Ok(("0".into(), Some("0".into())));
        }
    }
    let s = &simplify_first(s, "integrand", st);
    // δ sifts out a value and H cuts the interval.
    if let Some(done) = impulse::integral(s, v, &bounds, st) {
        return done;
    }
    if let Some((Bound::At(lo), Bound::Infinite(i))) = &bounds {
        if lo.is_zero() && *i > 0.0 {
            if let Some(done) = mellin::integral(s, v, st) {
                return done;
            }
        }
    }
    if let Some((Bound::At(lo), Bound::At(hi))) = &bounds {
        if let Some(done) = split_absolute(s, v, lo, hi, st) {
            return done;
        }
    }
    if let Some((lo, hi)) = &bounds {
        let mut quiet = Steps::quiet();
        if integrate::antiderivative(s, v, &mut quiet).is_none() {
            if let Some(done) = symmetric(s, v, lo, hi, st) {
                if done.is_ok() {
                    return done;
                }
            }
        }
    }
    let f = integrate::antiderivative(s, v, st);
    integral_with(s, v, bounds, f, st)
}

/// ∫ₐᵇ s dv numerically. With an infinite bound the value is only kept
/// when the integrals out to growing distances settle on it (directly, or
/// in t = ln v, which turns slow power-and-log tails into fast exponential
/// ones); an oscillating tail that never settles gives NaN rather than a
/// confident wrong number.
/// ∫ₐᵇ of something with |u| in it: split where u = 0, so on each piece
/// |u| is u or −u, and integrate each piece.
fn split_absolute(s: &Sym, v: &str, lo: &Sym, hi: &Sym, st: &mut Steps) -> Option<Done> {
    if !lo.is_constant() || !hi.is_constant() {
        return None;
    }
    let (a, b) = (lo.value(), hi.value());
    if a >= b || !a.is_finite() || !b.is_finite() {
        return None;
    }
    let mut inside: Vec<Sym> = Vec::new();
    trigint::walk(s, &mut |t| {
        if let Sym::Fn(Func::Abs, u) = t {
            if u.has(v) && !inside.contains(u) {
                inside.push((**u).clone());
            }
        }
    });
    if inside.is_empty()
        || inside.len() > 2
        || s.names().iter().any(|n| n != v && !is_constant_name(n))
    {
        return None;
    }
    // Where each inside is zero, strictly between the bounds.
    let mut cuts: Vec<Sym> = Vec::new();
    for u in &inside {
        let roots = match solve::solve(u.clone(), n(0), v, &mut Steps::quiet(), 0) {
            solve::Outcome::Roots(r) => r,
            _ => return None,
        };
        let k = solve::integer_name(v);
        for r in roots {
            let family: Vec<Sym> = if r.has(k) {
                (-200..=200).map(|j| nice(&r.subs_var(k, &n(j)))).collect()
            } else {
                vec![r]
            };
            for c in family {
                let x = c.value();
                if x > a + 1e-12
                    && x < b - 1e-12
                    && !cuts.iter().any(|d| (d.value() - x).abs() < 1e-9)
                {
                    cuts.push(c);
                }
            }
            if cuts.len() > 40 {
                return None;
            }
        }
    }
    cuts.sort_by(|p, q| p.value().total_cmp(&q.value()));
    let mut points = vec![lo.clone()];
    points.extend(cuts.iter().cloned());
    points.push(hi.clone());
    let mark = st.mark();
    let x = name(v);
    if cuts.is_empty() {
        st.push(
            "Inside the absolute value the sign doesn't change between the bounds",
            "",
        );
    } else {
        st.push(
            format!(
                "The absolute value changes form where its inside is zero: split the integral at ${}$",
                cuts.iter().map(|c| format!("{x}={}", latex(c))).collect::<Vec<_>>().join(",\\ ")
            ),
            "",
        );
    }
    let mut total = Vec::new();
    for w in points.windows(2) {
        let (p, q) = (&w[0], &w[1]);
        let mid = (p.value() + q.value()) / 2.0;
        let piece = nice(&tidy::map(s, &|t| match t {
            Sym::Fn(Func::Abs, u) if u.has(v) => Some(if u.at(v, mid) >= 0.0 {
                (**u).clone()
            } else {
                neg((**u).clone())
            }),
            _ => None,
        }));
        st.push(
            format!(
                "From ${}$ to ${}$ the absolute value is the inside{}",
                latex(p),
                latex(q),
                if inside.iter().all(|u| u.at(v, mid) >= 0.0) {
                    ""
                } else {
                    " with its sign changed"
                }
            ),
            format!(
                "\\int_{{{}}}^{{{}}}{}\\ d{x}",
                latex(p),
                latex(q),
                latex(&piece)
            ),
        );
        let Some(f) = integrate::antiderivative(&piece, v, st) else {
            st.undo(mark);
            return None;
        };
        let value = nice(&sub(f.subs_var(v, q), f.subs_var(v, p)));
        if !value.value().is_finite() {
            st.undo(mark);
            return None;
        }
        st.push(
            "Put in the bounds",
            format!(
                "\\int_{{{}}}^{{{}}}{}\\ d{x}={}",
                latex(p),
                latex(q),
                latex(&piece),
                latex(&value)
            ),
        );
        total.push(value);
    }
    let sum = nice(&add(total));
    if points.len() > 2 {
        st.push("Add the pieces", latex(&sum));
    }
    let sum = tidy::final_form(&sum, st);
    let check = settled_integral(s, v, a, b);
    if check.is_finite() && (check - sum.value()).abs() > 1e-6 * (1.0 + check.abs()) {
        st.undo(mark);
        return None;
    }
    st.push("Checked numerically", "");
    Some(Ok((with_approx(&sum), Some(latex(&sum)))))
}

pub(crate) fn settled_integral(s: &Sym, v: &str, a: f64, b: f64) -> f64 {
    let integrate = crate::calculus::integrate;
    if a.is_finite() && b.is_finite() {
        return integrate(&mut |t| s.at(v, t), a, b);
    }
    if a > b {
        return -settled_integral(s, v, b, a);
    }
    if a.is_infinite() && b.is_infinite() {
        return settled_integral(s, v, a, 0.0) + settled_integral(s, v, 0.0, b);
    }
    // One end at ±∞: the integral out to growing distances from the other.
    let settles = |f: &dyn Fn(f64) -> f64, start: f64, dir: f64, radii: &[f64]| -> Option<f64> {
        let total = integrate(
            &mut |t| f(t),
            if dir > 0.0 { start } else { f64::NEG_INFINITY },
            if dir > 0.0 { f64::INFINITY } else { start },
        );
        let mut acc = 0.0;
        let mut prev = start;
        let mut partials = Vec::new();
        for &r in radii {
            let end = start + dir * r;
            acc += integrate(&mut |t| f(t), prev.min(end), prev.max(end));
            partials.push(acc);
            prev = end;
        }
        let n = partials.len();
        let (p, q) = (partials[n - 1], partials[n - 2]);
        let tol = 1e-7 * (1.0 + p.abs());
        if !p.is_finite() || (p - q).abs() > tol {
            return None;
        }
        // The full integral agrees with the settled partial ones.
        Some(if total.is_finite() && (total - p).abs() <= 10.0 * tol {
            total
        } else {
            p
        })
    };
    let (start, dir) = if b.is_infinite() {
        (a, b.signum())
    } else {
        (b, a.signum())
    };
    let direct = |t: f64| s.at(v, t);
    if let Some(value) = settles(&direct, start, dir, &[16.0, 64.0, 256.0, 1024.0, 4096.0]) {
        return value;
    }
    // v = eᵗ for an integral out to +∞ from a point ≥ 0.
    if dir > 0.0 && start >= 0.0 {
        let logged = |t: f64| {
            let x = t.exp();
            let y = s.at(v, x) * x;
            // Past where eᵗ over- or underflows, a decaying tail is 0.
            if !y.is_finite() && t.abs() > 600.0 {
                0.0
            } else {
                y
            }
        };
        let from = if start == 0.0 {
            f64::NEG_INFINITY
        } else {
            start.ln()
        };
        // Out to t = 512 only: eᵗ itself overflows past about 709.
        let radii = [16.0, 32.0, 64.0, 128.0, 256.0, 512.0];
        let value = if from.is_infinite() {
            let left = settles(&logged, 0.0, -1.0, &radii);
            let right = settles(&logged, 0.0, 1.0, &radii);
            left.zip(right).map(|(l, r)| l + r)
        } else {
            settles(&logged, from, 1.0, &radii)
        };
        if let Some(value) = value {
            return value;
        }
    }
    f64::NAN
}

/// An integral finished from the antiderivative `f` (if there is one):
/// + C, or the bounds put in, with limits where the integral is improper.
fn integral_with(
    s: &Sym,
    v: &str,
    bounds: Option<(Bound, Bound)>,
    f: Option<Sym>,
    st: &mut Steps,
) -> Done {
    let Some((lo, hi)) = bounds else {
        let f = f.ok_or(if trigint::non_elementary(s, v) {
            "This has no antiderivative made of elementary functions; Solve can still find definite integrals of it numerically"
        } else {
            "Solve couldn't find an antiderivative for this"
        })?;
        let f = tidy::final_form(&nice(&f), st);
        st.push(
            "So, adding the constant of integration",
            format!("{}={}+C", integrate::ii(s, v), latex(&f)),
        );
        return Ok((format!("{}+C", latex(&f)), Some(latex(&f))));
    };
    let numeric_bounds = |b: &Bound| match b {
        Bound::At(x) if x.is_constant() => Some(x.value()),
        Bound::Infinite(i) => Some(*i),
        _ => None,
    };
    let only_v = s.names().iter().all(|n| n == v);
    let numeric = match (numeric_bounds(&lo), numeric_bounds(&hi)) {
        (Some(a), Some(b)) if only_v => Some(settled_integral(s, v, a, b)),
        _ => None,
    };
    let finite = |b: &Bound| match b {
        Bound::At(x) => Some(x.clone()),
        Bound::Infinite(_) => None,
    };
    let infinite_bound = matches!(lo, Bound::Infinite(_)) || matches!(hi, Bound::Infinite(_));
    let singular = match (numeric_bounds(&lo), numeric_bounds(&hi), only_v) {
        (Some(a), Some(b), true) => singularity(s, v, a, b),
        _ => None,
    };
    if infinite_bound || singular.is_some() {
        return improper(v, f, &lo, &hi, singular, numeric, st);
    }
    match (f, finite(&lo), finite(&hi)) {
        (Some(f), Some(a), Some(b)) => {
            let f = nice(&f);
            // Where the antiderivative isn't defined at a bound (sec at
            // π/2), its value there is the limit from inside the interval.
            let inside = |at: &Sym, side: f64, st: &mut Steps| -> Sym {
                let put = f.subs_var(v, at);
                let direct = nice(&put);
                if !at.is_constant() || (direct.value().is_finite() && !has_pole(&put)) {
                    return direct;
                }
                let l = one_sided_value(&f, v, at.value(), side)
                    .or_else(|| {
                        // ln(tan x + 1)/(tan x + 1) → 0 too slowly for the
                        // numbers: the limit worked out.
                        let mut quiet = Steps::quiet();
                        match limits::worked_end(&f, v, Some(at), 0, side as i8, &mut quiet) {
                            limits::End::Exact(s) => Some(s),
                            _ => None,
                        }
                    })
                    .or_else(|| {
                        // f depends on x only through tan x (or sec, cot, csc),
                        // which blows up there: put w = tan x and let w → ±∞.
                        let mut pole: Option<Sym> = None;
                        trigint::walk(&f, &mut |t| {
                            if pole.is_none() {
                                if let Sym::Fn(Func::Tan | Func::Sec | Func::Cot | Func::Csc, a) = t
                                {
                                    if a.has(v) && has_pole(&t.subs_var(v, at)) {
                                        pole = Some(t.clone());
                                    }
                                }
                            }
                        });
                        let g = pole?;
                        let w = "w";
                        let h = tidy::map(&f, &|t| (*t == g).then(|| var(w)));
                        if h.has(v) || f.has(w) {
                            return None;
                        }
                        let near = g.at(v, at.value() + side * 1e-7 * (1.0 + at.value().abs()));
                        let sign = if near > 0.0 { 1 } else { -1 };
                        let l = limits::limit_at_infinity(&h, w, sign, &mut Steps::quiet())?;
                        let num = f.at(v, at.value() + side * 1e-9);
                        (num.is_finite()
                            && (num - l.value()).abs() < 1e-3 * (1.0 + l.value().abs()))
                        .then_some(l)
                    });
                let Some(l) = l else {
                    return direct;
                };
                st.push(
                    format!(
                        "The antiderivative isn't defined at ${}={}$, so use its limit from inside the interval",
                        name(v),
                        latex(at)
                    ),
                    format!(
                        "\\lim_{{{}\\to {}^{{{}}}}}{}={}",
                        name(v),
                        latex(at),
                        if side < 0.0 { "-" } else { "+" },
                        latex(&f),
                        latex(&l)
                    ),
                );
                l
            };
            let at_b = inside(&b, -1.0, st);
            let at_a = inside(&a, 1.0, st);
            st.push(
                "Evaluate the antiderivative at the top bound minus the bottom bound",
                format!(
                    "\\left[{}\\right]_{{{}}}^{{{}}}={}-{}",
                    latex(&f),
                    latex(&a),
                    latex(&b),
                    diff::paren(&at_b),
                    diff::paren(&at_a)
                ),
            );
            let value = nice(&sub(at_b, at_a));
            if let Some(num) = numeric {
                let exact = value.value();
                if value.is_constant() && !((exact - num).abs() <= 1e-6 * num.abs().max(1.0)) {
                    st.push(
                        "That doesn't match adding up the area numerically, so the antiderivative must jump inside the interval (the integrand isn't continuous there). The numerical value is",
                        crate::format::value_latex(num),
                    );
                    return Ok((
                        format!("\\approx {}", crate::format::value_latex(num)),
                        Some(crate::format::value_latex(num)),
                    ));
                }
            }
            let value = tidy::final_form(&value, st);
            let result = with_approx(&value);
            st.push("So", result.clone());
            Ok((result, Some(latex(&value))))
        }
        (_, _, _) => {
            let num = numeric.ok_or("Solve couldn't find an antiderivative for this")?;
            st.push(
                "Solve couldn't find an antiderivative, so it adds up the area numerically",
                "",
            );
            finish_numeric(num, st)
        }
    }
}

/// Whether a constant expression has sec, tan, csc or cot at a pole, or
/// ln of 0, in it (which floating point can hide as a huge number).
fn has_pole(s: &Sym) -> bool {
    let mut found = false;
    trigint::walk(s, &mut |t| {
        if let Sym::Fn(f, a) = t {
            if !a.is_constant() {
                return;
            }
            let x = a.value();
            found |= match f {
                Func::Sec | Func::Tan => x.cos().abs() < 1e-12,
                Func::Csc | Func::Cot => x.sin().abs() < 1e-12,
                Func::Ln => x.abs() < 1e-300,
                _ => false,
            };
        }
    });
    found
}

/// The limit of `f` at a from one side (side −1: from below), when the
/// values settle on a whole number or a known constant.
fn one_sided_value(f: &Sym, v: &str, a: f64, side: f64) -> Option<Sym> {
    let vals: Vec<f64> = (2..=11)
        .map(|k| f.at(v, a + side * 10f64.powi(-k) * a.abs().max(1.0)))
        .collect();
    if !vals.iter().all(|x| x.is_finite()) {
        return None;
    }
    let last = vals[vals.len() - 1];
    let gaps: Vec<f64> = vals.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    if gaps[gaps.len() - 1] > 1e-9 * (1.0 + last.abs()) {
        return None;
    }
    if (last - last.round()).abs() < 1e-9 {
        return Some(n(last.round() as i128));
    }
    identify(last)
}

/// Where an improper integral's pieces start and end.
#[derive(Clone)]
enum At {
    Point(Sym),
    Infinity(i8),
}

/// An integral over an infinite range, or across a point where the
/// integrand is undefined: the antiderivative's limits at those ends, each
/// piece on its own. It diverges when one of them is infinite, or doesn't
/// exist because the antiderivative keeps oscillating.
fn improper(
    v: &str,
    f: Option<Sym>,
    lo: &Bound,
    hi: &Bound,
    singular: Option<Sym>,
    numeric: Option<f64>,
    st: &mut Steps,
) -> Done {
    let x = name(v);
    let at = |b: &Bound| match b {
        Bound::At(s) => At::Point(s.clone()),
        Bound::Infinite(i) => At::Infinity(if *i > 0.0 { 1 } else { -1 }),
    };
    let shown = |p: &At| match p {
        At::Point(s) => latex(s),
        At::Infinity(1) => "\\infty".into(),
        At::Infinity(_) => "-\\infty".into(),
    };
    match &singular {
        Some(c) => st.push(
            format!(
                "The integrand is undefined at ${x}={}$, so this is an improper integral: split it there and take limits of the antiderivative",
                latex(c)
            ),
            "",
        ),
        None => st.push(
            "A bound is infinite, so this is an improper integral: take the limit of the antiderivative there",
            "",
        ),
    }
    let Some(f) = f.map(|f| nice(&f)) else {
        let num = numeric.filter(|n| n.is_finite()).ok_or(
            "Solve couldn't find an antiderivative, and the area doesn't settle when added up numerically",
        )?;
        st.push(
            "Solve couldn't find an antiderivative, so it adds up the area numerically",
            "",
        );
        return finish_numeric(num, st);
    };
    let fl = latex(&f);
    let mut points = vec![at(lo)];
    // A bad point strictly inside splits the range; at an end it is
    // approached from inside.
    let same = |p: &At, c: &Sym| matches!(p, At::Point(a) if (a.value() - c.value()).abs() < 1e-12);
    if let Some(c) = &singular {
        if !same(&at(lo), c) && !same(&at(hi), c) {
            points.push(At::Point(c.clone()));
        }
    }
    points.push(at(hi));
    // Reversed bounds are worked out the right way round, then negated.
    let flip = match (&points[0], &points[points.len() - 1]) {
        (At::Point(a), At::Point(b)) => a.value() > b.value(),
        (At::Infinity(1), _) | (_, At::Infinity(-1)) => true,
        _ => false,
    };
    if flip {
        points.reverse();
    }
    // Each piece's top end from below, minus its bottom end from above.
    let mut exact: Option<Sym> = Some(n(0));
    let mut total = 0.0;
    let mut runaway: Vec<i8> = Vec::new();
    for pair in points.windows(2) {
        for (p, side, sign) in [(&pair[1], -1i8, 1i8), (&pair[0], 1, -1)] {
            let is_singular = singular.as_ref().is_some_and(|c| same(p, c));
            let end = match p {
                At::Point(a) if !is_singular => {
                    let val = nice(&f.subs_var(v, a));
                    if val.value().is_finite() {
                        limits::End::Exact(val)
                    } else {
                        limits::end_value(&f, v, Some(a), 0, side)
                    }
                }
                At::Point(a) => {
                    // An antiderivative that is continuous there (√x at 0)
                    // has its value as the limit.
                    let a = &match a {
                        Sym::Real(r) => recognize(*r).unwrap_or_else(|| a.clone()),
                        _ => a.clone(),
                    };
                    let val = nice(&f.subs_var(v, a));
                    let at = a.value();
                    let here = val.value();
                    let gap = |h: f64| (f.at(v, at + side as f64 * h) - here).abs();
                    let (far, near) = (gap(1e-6), gap(1e-12));
                    if !has_decimal(&val)
                        && here.is_finite()
                        && near.is_finite()
                        && near <= far
                        && near < 1e-4 * here.abs().max(1.0)
                    {
                        limits::End::Exact(val)
                    } else {
                        limits::end_value(&f, v, Some(a), 0, side)
                    }
                }
                At::Infinity(s) => limits::end_value(&f, v, None, *s, 0),
            };
            let limit_latex = match p {
                At::Point(a) if is_singular => format!(
                    "\\lim_{{{x}\\to {}^{{{}}}}}\\left({fl}\\right)",
                    latex(a),
                    if side > 0 { "+" } else { "-" }
                ),
                At::Infinity(_) => {
                    format!("\\lim_{{{x}\\to {}}}\\left({fl}\\right)", shown(p))
                }
                At::Point(_) => String::new(),
            };
            match end {
                limits::End::Exact(val) => {
                    if !matches!(p, At::Point(_)) || is_singular {
                        st.push(
                            format!("Take the limit of the antiderivative ${fl}$"),
                            format!("{limit_latex}={}", latex(&val)),
                        );
                    }
                    total += sign as f64 * val.value();
                    exact = exact.map(|e| add2(e, mul2(n(sign as i128), val)));
                }
                limits::End::Number(num) => {
                    st.push(
                        format!("Take the limit of the antiderivative ${fl}$ numerically"),
                        format!("{limit_latex}\\approx {}", crate::format::value_latex(num)),
                    );
                    total += sign as f64 * num;
                    exact = None;
                }
                limits::End::Infinite(s) => {
                    st.push(
                        format!("The antiderivative ${fl}$ grows without bound there"),
                        format!(
                            "{limit_latex}={}",
                            if s > 0 { "\\infty" } else { "-\\infty" }
                        ),
                    );
                    runaway.push(s * sign);
                }
                limits::End::None => {
                    st.push(
                        format!(
                            "The antiderivative ${fl}$ keeps oscillating as ${x}\\to {}$ and never settles, so the integral diverges",
                            shown(p)
                        ),
                        format!("{limit_latex}\\ \\text{{does not exist}}"),
                    );
                    return Ok(("\\text{diverges}".into(), None));
                }
            }
        }
    }
    if !runaway.is_empty() {
        let all = runaway[0];
        let flip_sign = if flip { -1 } else { 1 };
        if runaway.iter().all(|s| *s == all) {
            let inf = if all * flip_sign > 0 {
                "\\infty"
            } else {
                "-\\infty"
            };
            st.push(
                format!("So the area grows without bound: the integral diverges to ${inf}$"),
                "",
            );
            return Ok((format!("\\text{{diverges to }}{inf}"), None));
        }
        st.push(
            "The pieces run off to ∞ and -∞, and each must converge on its own, so the integral diverges",
            "",
        );
        return Ok(("\\text{diverges}".into(), None));
    }
    if flip {
        total = -total;
        exact = exact.map(|e| mul2(n(-1), e));
    }
    // The antiderivative must not jump in between: compare with the area
    // added up numerically.
    if let Some(num) = numeric.filter(|n| n.is_finite()) {
        if (num - total).abs() > 1e-6 * num.abs().max(1.0) {
            st.push(
                "That doesn't match adding up the area numerically, so the antiderivative must jump inside the interval (the integrand isn't continuous there). The numerical value is",
                crate::format::value_latex(num),
            );
            let shown = crate::format::value_latex(num);
            return Ok((format!("\\approx {shown}"), Some(shown)));
        }
    }
    match exact.map(|e| nice(&e)) {
        Some(value) => {
            let result = with_approx(&value);
            st.push("So", result.clone());
            Ok((result, Some(latex(&value))))
        }
        None => finish_numeric(total, st),
    }
}

/// A numerical value of an integral, recognized as a simple exact number
/// when it is one, or reported as diverging when it runs away.
pub(crate) fn finish_numeric(num: f64, st: &mut Steps) -> Done {
    if num.is_nan() {
        return Err("The area doesn't settle when added up numerically".into());
    }
    if !num.is_finite() || num.abs() > 1e9 {
        st.push("The area grows without bound, so the integral diverges", "");
        return Ok(("\\text{diverges}".into(), None));
    }
    if let Some(exact) = recognize(num) {
        let result = with_approx(&exact);
        st.push("So", result.clone());
        return Ok((result, Some(latex(&exact))));
    }
    if let Some(exact) = identify(num) {
        let result = with_approx(&exact);
        let catalan = if exact.has(CATALAN) {
            " ($\\mathrm{G}=1-\\frac{1}{3^{2}}+\\frac{1}{5^{2}}-\\dots\\approx 0.9160$ is Catalan's constant)"
        } else {
            ""
        };
        st.push(
            format!(
                "The value matches ${}$ to 10 significant figures, so that is almost certainly its exact value (recognized from the number, not derived){catalan}",
                latex(&exact)
            ),
            result.clone(),
        );
        // G alone would read as the gravitational constant on the graph.
        let answer = if exact.has(CATALAN) {
            crate::format::value_latex(num)
        } else {
            latex(&exact)
        };
        return Ok((result, Some(answer)));
    }
    let shown = crate::format::value_latex(num);
    st.push("So", format!("\\approx {shown}"));
    Ok((format!("\\approx {shown}"), Some(shown)))
}

/// An exact form for a value worked out numerically: a + c·K for a known
/// constant K (π², √π, ζ(3), ln 2, π/√3, …), a whole or half number a, and
/// a simple fraction c, when they agree to about 10 significant figures.
pub(crate) fn identify(v: f64) -> Option<Sym> {
    if !v.is_finite() || v == 0.0 || v.abs() > 1e6 {
        return None;
    }
    let ln = |k: i128| func(Func::Ln, n(k));
    let basis: Vec<Sym> = vec![
        pi(),
        powi(pi(), 2),
        powi(pi(), 3),
        powi(pi(), 4),
        sqrt(pi()),
        sqrt(n(2)),
        sqrt(n(3)),
        sqrt(n(5)),
        mul2(pi(), sqrt(n(2))),
        mul2(pi(), sqrt(n(3))),
        sqrt(mul2(n(2), pi())),
        ln(2),
        ln(3),
        powi(ln(2), 2),
        mul2(pi(), ln(2)),
        func(Func::Zeta, n(3)),
        func(Func::Zeta, n(5)),
        var("e"),
        powi(var("e"), 2),
        pow(var("e"), n(-1)),
        var(EULER),
        powi(func(Func::Gamma, frac(1, 4)), 2),
        powi(func(Func::Gamma, frac(1, 3)), 3),
        var(CATALAN),
        func(Func::Ln, add2(n(1), var("e"))),
        mul2(pi(), func(Func::Ln, div(add2(n(1), sqrt(n(5))), n(2)))),
        mul2(pi(), func(Func::Ln, add2(n(1), sqrt(n(2))))),
        powi(func(Func::Ln, n(2)), 3),
        mul2(powi(pi(), 2), func(Func::Ln, n(2))),
    ];
    let tol = 2e-10 * v.abs().max(1.0);
    let mut best: Option<(i128, Sym)> = None;
    for k in &basis {
        let kv = k.value();
        for a2 in -6i128..=6 {
            let a = a2 as f64 / 2.0;
            for d in 1..=48i128 {
                let c = (v - a) * d as f64 / kv;
                let p = c.round();
                if p == 0.0 || p.abs() > 2000.0 || (c - p).abs() * kv / d as f64 > tol {
                    continue;
                }
                // The simplest: smallest denominator and numerator.
                let cost = d * 4 + p.abs() as i128 + a2.abs() * 8;
                if best.as_ref().is_none_or(|(b, _)| cost < *b) {
                    let s = add2(frac(a2, 2), mul2(frac(p as i128, d), k.clone()));
                    best = Some((cost, s));
                }
                break;
            }
        }
    }
    if best.is_some() {
        return best.map(|(_, s)| s);
    }
    // a + c·K with a fraction a (25/3 − 10 ln 2): small coefficients only,
    // so a match is very unlikely to be a coincidence.
    for k in &basis {
        let kv = k.value();
        for d in 1..=12i128 {
            for p in -40i128..=40 {
                if p == 0 || gcd(p.abs(), d) != 1 {
                    continue;
                }
                let a = v - p as f64 / d as f64 * kv;
                for q in 1..=12i128 {
                    let top = a * q as f64;
                    let r = top.round();
                    if (top - r).abs() / (q as f64) > tol || r.abs() > 5000.0 {
                        continue;
                    }
                    let cost = d * 4 + p.abs() + q * 6 + (r.abs() as i128) / 4;
                    if best.as_ref().is_none_or(|(b, _)| cost < *b) {
                        let s = add2(frac(r as i128, q), mul2(frac(p, d), k.clone()));
                        best = Some((cost, s));
                    }
                    break;
                }
            }
        }
    }
    best.map(|(_, s)| s)
}

pub(crate) fn has_decimal(s: &Sym) -> bool {
    let mut found = false;
    trigint::walk(s, &mut |t| found |= matches!(t, Sym::Real(_)));
    found
}

/// p/q or p/q·π for small q, when `v` is within rounding of one.
pub(crate) fn recognize(v: f64) -> Option<Sym> {
    for d in 1..=12i128 {
        for (unit, scale) in [(n(1), 1.0), (pi(), std::f64::consts::PI)] {
            let k = v * d as f64 / scale;
            if (k - k.round()).abs() < 1e-9 && k.abs() < 1e6 {
                return Some(mul2(frac(k.round() as i128, d), unit));
            }
        }
    }
    None
}

/// Where an integrand is undefined between a and b: a zero of its
/// denominator.
fn singularity(s: &Sym, v: &str, a: f64, b: f64) -> Option<Sym> {
    let (_, bottom) = num_den(s);
    if !bottom.has(v) {
        return None;
    }
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    match solve::solve(expand(&bottom), n(0), v, &mut Steps::quiet(), 0) {
        Outcome::Roots(rs) => rs
            .into_iter()
            .find(|r| r.is_constant() && (lo - 1e-12..=hi + 1e-12).contains(&r.value())),
        _ => None,
    }
}

/// Solves f = 0 for the roots of a function or curve.
fn roots(f: Sym, v: &str, st: &mut Steps) -> Done {
    let (result, answer) = equation(f, n(0), v, st)?;
    // Roots of a curve are points on the x-axis, which the graph can show.
    let answer = answer.and_then(|a| {
        let values = a.split_once('=')?.1.to_owned();
        let list: Vec<String> = match values
            .strip_prefix("\\left[")
            .and_then(|s| s.strip_suffix("\\right]"))
        {
            Some(inner) => split_top(inner),
            None => vec![values],
        };
        let points: Vec<String> = list
            .iter()
            .map(|x| format!("\\left({x},0\\right)"))
            .collect();
        Some(if points.len() == 1 {
            points[0].clone()
        } else {
            format!("\\left[{}\\right]", points.join(","))
        })
    });
    Ok((result, answer))
}

/// Splits on commas that are not inside braces or brackets.
pub(crate) fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    let chars = s.chars().peekable();
    for c in chars {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

/// An equation in x solved for another letter, such as
/// d/dx[(x − k)⁵(x + 3)⁷] = (x − k)⁴(x + 3)⁶(px + 1) for k: it has to hold
/// for every x, so after cancelling the factors both sides share, the
/// coefficients of each power of x must agree.
fn identity_in_x(l: &Sym, r: &Sym, v: &str, st: &mut Steps) -> Option<Done> {
    if v == "x" || !(l.has("x") || r.has("x")) || r.is_zero() {
        return None;
    }
    let ratio = nice(&div(l.clone(), r.clone()));
    let (top, bottom) = num_den(&together(&ratio));
    let diff = nice(&expand(&sub(top, bottom)));
    let cs = poly::coeffs(&diff, "x")?;
    if cs.len() < 2 || cs.iter().any(|c| c.has("x")) {
        return None;
    }
    let eqs: Vec<Sym> = cs.into_iter().filter(|c| !c.is_zero()).collect();
    let shown: Vec<String> = eqs.iter().map(|c| format!("{}=0", latex(c))).collect();
    let mark = st.mark();
    st.push(
        format!(
            "This has to hold for every $x$, so the two sides must match power by power: every coefficient of their difference is $0$"
        ),
        shown.join(",\\quad "),
    );
    // Solve the coefficient that reads only the wanted letter, then check
    // the rest with each root (other letters may each be found the same way).
    let only = eqs
        .iter()
        .find(|c| c.has(v) && c.names().iter().all(|n| n == v || is_constant_name(n)))?;
    let roots = match solve::solve(only.clone(), n(0), v, &mut Steps::quiet(), 0) {
        Outcome::Roots(rs) if !rs.is_empty() => rs,
        _ => {
            st.undo(mark);
            return None;
        }
    };
    let mut good = Vec::new();
    for root in roots {
        let rest: Vec<Sym> = eqs.iter().map(|c| nice(&c.subs_var(v, &root))).collect();
        // Every other coefficient must be solvable in the remaining letters,
        // or already 0.
        let ok = rest
            .iter()
            .all(|c| c.is_zero() || c.names().iter().any(|n| !is_constant_name(n)));
        if ok {
            good.push(root);
        }
    }
    if good.is_empty() {
        st.undo(mark);
        return None;
    }
    let shown: Vec<String> = good
        .iter()
        .map(|g| format!("{}={}", name(v), with_approx(g)))
        .collect();
    let result = shown.join("\\quad\\text{or}\\quad ");
    st.push(
        format!("Solve the one with only ${}$ in it", name(v)),
        result.clone(),
    );
    // With one value, the other letters follow the same way.
    if let [root] = good.as_slice() {
        let mut rest: Vec<Sym> = eqs
            .iter()
            .map(|c| nice(&expand(&c.subs_var(v, root))))
            .filter(|c| !c.is_zero())
            .collect();
        let mut found = Vec::new();
        while let Some(c) = rest.iter().find(|c| {
            let ns: Vec<String> = c
                .names()
                .into_iter()
                .filter(|n| !is_constant_name(n))
                .collect();
            ns.len() == 1
        }) {
            let o = c
                .names()
                .into_iter()
                .find(|n| !is_constant_name(n))
                .unwrap_or_default();
            let Outcome::Roots(rs) = solve::solve(c.clone(), n(0), &o, &mut Steps::quiet(), 0)
            else {
                break;
            };
            let Some(val) = rs.into_iter().find(|val| {
                rest.iter().all(|c| {
                    !c.names().iter().all(|n| n == &o || is_constant_name(n))
                        || nice(&expand(&c.subs_var(&o, val))).is_zero()
                })
            }) else {
                break;
            };
            rest = rest
                .iter()
                .map(|c| nice(&expand(&c.subs_var(&o, &val))))
                .filter(|c| !c.is_zero())
                .collect();
            found.push(format!("{}={}", name(&o), with_approx(&val)));
        }
        if !found.is_empty() {
            st.push(
                format!(
                    "Put ${}={}$ into the other coefficients to find the other letters",
                    name(v),
                    latex(root)
                ),
                found.join(",\\quad "),
            );
        }
    }
    let answer = (good.len() == 1).then(|| latex(&good[0]));
    Some(Ok((result, answer)))
}

/// `p = q, r = s` in two unknowns, solved with working: both linear by
/// elimination, otherwise one letter from the equation it appears in once,
/// put into the other. None leaves it to Giac.
fn equation_pair(source: &str, defs: &Defs) -> Option<Report> {
    let pieces = split_top(source);
    if pieces.len() != 2 {
        return None;
    }
    let mut eqs: Vec<(Sym, Sym)> = Vec::new();
    for p in &pieces {
        let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(p.trim()) else {
            return None;
        };
        eqs.push((to_sym(&l, defs).ok()?, to_sym(&r, defs).ok()?));
    }
    let mut vars: Vec<String> = Vec::new();
    for (l, r) in &eqs {
        for nm in l.names().into_iter().chain(r.names()) {
            if !is_constant_name(&nm) && !vars.contains(&nm) {
                vars.push(nm);
            }
        }
    }
    if vars.len() != 2 {
        return None;
    }
    // Keep the order letters are usually written in: x before a.
    vars.sort_by_key(|v| (!matches!(v.as_str(), "x" | "y" | "z"), v.clone()));
    let zeroes: Vec<Sym> = eqs
        .iter()
        .map(|(l, r)| nice(&sub(l.clone(), r.clone())))
        .collect();
    let mut st = Steps::new();
    st.push("Solve the equations together", source.to_owned());
    let (x, y) = (vars[0].as_str(), vars[1].as_str());
    let free = |s: &Sym| s.names().iter().all(|n| is_constant_name(n));
    let mut sols: Vec<(Sym, Sym)> = Vec::new();
    let mut found = false;
    'outer: for (i, j) in [(0usize, 1usize), (1, 0)] {
        for (one, other) in [(y, x), (x, y)] {
            if solve::occurrences(&zeroes[i], one) != 1 {
                continue;
            }
            let mark = st.mark();
            st.push(
                format!(
                    "Solve the {} equation for ${}$",
                    if i == 0 { "first" } else { "second" },
                    name(one)
                ),
                format!("{}=0", latex(&zeroes[i])),
            );
            let Outcome::Roots(vals) = solve::solve(zeroes[i].clone(), n(0), one, &mut st, 0)
            else {
                st.undo(mark);
                continue;
            };
            if vals.len() != 1 || vals[0].has("k") {
                st.undo(mark);
                continue;
            }
            let val = nice(&vals[0]);
            let rest = nice(&expand(&zeroes[j].subs_var(one, &val)));
            st.push(
                format!(
                    "Put ${}={}$ into the other equation",
                    name(one),
                    latex(&val)
                ),
                format!("{}=0", latex(&rest)),
            );
            let Outcome::Roots(os) = solve::solve(rest, n(0), other, &mut st, 0) else {
                st.undo(mark);
                continue;
            };
            if os.is_empty() || os.iter().any(|o| o.has("k") || !free(o)) {
                st.undo(mark);
                continue;
            }
            let mut back = Vec::new();
            for o in &os {
                let b = nice(&val.subs_var(other, o));
                if !free(&b) {
                    st.undo(mark);
                    continue 'outer;
                }
                back.push(format!("{}={}", name(one), latex(&b)));
                sols.push(if one == x {
                    (b, o.clone())
                } else {
                    (o.clone(), b)
                });
            }
            st.push(
                format!("Put each value back into ${}={}$", name(one), latex(&val)),
                back.join(",\\quad "),
            );
            found = true;
            break 'outer;
        }
    }
    if !found {
        return None;
    }
    // Every solution checked in both equations.
    for (xv, yv) in &sols {
        for z in &zeroes {
            let (a, b) = (xv.value(), yv.value());
            let v = z.eval(&|nm: &str| {
                if nm == x {
                    Some(a)
                } else if nm == y {
                    Some(b)
                } else {
                    None
                }
            });
            if !(v.abs() < 1e-7 * (1.0 + a.abs() + b.abs())) {
                return None;
            }
        }
    }
    let each: Vec<String> = sols
        .iter()
        .map(|(a, b)| format!("{}={},\\ {}={}", name(x), latex(a), name(y), latex(b)))
        .collect();
    let result = each.join("\\quad\\text{or}\\quad ");
    st.push("So", result.clone());
    let answer = (x == "x" && y == "y").then(|| {
        let pts: Vec<String> = sols
            .iter()
            .map(|(a, b)| format!("\\left({},{}\\right)", latex(a), latex(b)))
            .collect();
        if pts.len() == 1 {
            pts[0].clone()
        } else {
            format!("\\left[{}\\right]", pts.join(","))
        }
    });
    Some(Report {
        op: "solve".into(),
        steps: st.into_steps(),
        result: Some(result),
        answer,
        ..Report::default()
    })
}

fn equation(l: Sym, r: Sym, v: &str, st: &mut Steps) -> Done {
    let x = var(v);
    let xs = name(v);
    // sgn u = 1 holds wherever u > 0 and sgn u = −1 wherever u < 0: a
    // whole side of a point, so these become inequalities.
    let sign_of = |a: &Sym, b: &Sym| match a {
        Sym::Fn(Func::Sign, u) if b.is_int(1) => Some(((**u).clone(), Relation::Gt)),
        Sym::Fn(Func::Sign, u) if b.is_int(-1) => Some(((**u).clone(), Relation::Lt)),
        _ => None,
    };
    if let Some((u, rel)) = sign_of(&l, &r).or_else(|| sign_of(&r, &l)) {
        st.push(
            format!(
                "sgn is {} exactly where its inside is {}",
                if rel == Relation::Gt { "1" } else { "−1" },
                if rel == Relation::Gt {
                    "positive"
                } else {
                    "negative"
                }
            ),
            format!("{}{}0", latex(&u), solve::rel_latex(rel)),
        );
        return solve::inequality(u, rel, n(0), v, st);
    }
    let before = st.mark();
    let outcome = solve::solve(l.clone(), r.clone(), v, st, 0);
    let found = match outcome {
        Outcome::All => return Ok((format!("\\text{{every }}{xs}"), None)),
        Outcome::Fail => {
            st.undo(before);
            if let Some(done) = identity_in_x(&l, &r, v, st) {
                return done;
            }
            return Err(format!("Solve couldn't find ${xs}$ here"));
        }
        Outcome::Roots(r) => r,
    };
    // Drop repeats, and answers that don't work in the original equation.
    let k = solve::integer_name(v);
    let checkable = l.names().iter().chain(r.names().iter()).all(|n| n == v);
    let mut roots: Vec<Sym> = Vec::new();
    for root in found {
        let root = match root {
            Sym::Real(x) => Sym::Real(x),
            other => nice(&other),
        };
        let same = |a: &Sym| {
            *a == root
                || (a.is_constant()
                    && root.is_constant()
                    && (a.value() - root.value()).abs() < 1e-9)
        };
        if roots.iter().any(same) {
            continue;
        }
        if checkable && root.is_constant() && !root.has(k) {
            let t = root.value();
            let (a, b) = (l.at(v, t), r.at(v, t));
            let scale = a.abs().max(b.abs()).max(1.0);
            let exact = !matches!(root, Sym::Real(_));
            let tolerance = if exact { 1e-7 } else { 1e-5 };
            if !(a.is_finite() && b.is_finite() && (a - b).abs() <= tolerance * scale) {
                let why = if a.is_finite() && b.is_finite() {
                    "it doesn't work in the original equation"
                } else {
                    "the original equation is undefined there"
                };
                st.push(
                    format!("Check ${xs}={}$: {why}, so drop it", latex(&root)),
                    "",
                );
                continue;
            }
        }
        roots.push(root);
    }
    // Each answer in its simplest form, with the working.
    let mut roots: Vec<Sym> = roots
        .into_iter()
        .map(|root| simplest_root(&root, &xs, st))
        .collect();
    if roots.iter().all(Sym::is_constant) {
        roots.sort_by(|a, b| a.value().total_cmp(&b.value()));
    }
    let restricted = sets::domain_of(v);
    let roots = sets::restrict(roots, v, st);
    if roots.is_empty() {
        if let Some(d) = restricted {
            st.push(format!("So there is no solution with ${}$", d.latex), "");
            return Ok((format!("\\text{{no solution with }}{}", d.latex), None));
        }
        st.push("So there is no real solution", "");
        return Ok(("\\text{no real solution}".into(), None));
    }
    let shown: Vec<String> = roots
        .iter()
        // A root found numerically is only close: ≈, not =.
        .map(|r| match r {
            Sym::Real(_) => format!("{xs}\\approx {}", latex(r)),
            _ => format!("{xs}={}", with_approx(r)),
        })
        .collect();
    let result = shown.join("\\quad\\text{or}\\quad ");
    let general = roots.iter().any(|r| r.has(k));
    if general {
        st.push(format!("So, for any integer ${}$", name(k)), result.clone());
        // The ones in one turn, for a feel of where they are.
        let mut within: Vec<Sym> = Vec::new();
        for r in &roots {
            for j in -8..=8 {
                let s = nice(&r.subs_var(k, &n(j)));
                if s.is_constant() {
                    let t = s.value();
                    let two_pi = 2.0 * std::f64::consts::PI;
                    if t > -1e-12
                        && t < two_pi - 1e-12
                        && !within.iter().any(|w| (w.value() - t).abs() < 1e-9)
                    {
                        within.push(s);
                    }
                }
            }
        }
        within.sort_by(|a, b| a.value().total_cmp(&b.value()));
        if !within.is_empty() {
            let list: Vec<String> = within.iter().map(with_approx).collect();
            st.push(
                "The solutions from $0$ up to $2\\pi$ are".to_owned(),
                format!("{xs}={}", list.join(",\\ ")),
            );
        }
        return Ok((result, None));
    }
    st.push("So", result.clone());
    let answer =
        (roots.iter().all(Sym::is_constant) && !roots.iter().any(|r| r.has("i"))).then(|| {
            let values: Vec<String> = roots.iter().map(latex).collect();
            if values.len() == 1 {
                format!("{}={}", latex(&x), values[0])
            } else {
                format!("{}=\\left[{}\\right]", latex(&x), values.join(","))
            }
        });
    Ok((result, answer))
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
