//! Partial differential equations that evolve in time, read for a live
//! simulation: `u_t = k u_{xx}`, `u_{tt} = c^2 u_{xx}`, Burgers'
//! `u_t + u u_x = 0`, `u_t = ∇²u` in the plane, and anything else of the
//! form "some time derivative of u equals an expression of u, its space
//! derivatives, x, y and t". Linear or not, with or without an answer Solve
//! can find.
//!
//! Other rows set the start and the edges:
//!
//! - `u(x,0) = f(x)` (or `u(x,y,0)` in the plane) is the starting shape;
//!   `u_t(x,0) = g(x)` the starting velocity of a second-order equation.
//! - `u(0,t) = a(t)` holds an end at a value; `u_x(0,t) = b(t)` sets its
//!   slope; `u(-π,t) = u(π,t)` joins the two ends (periodic).
//!
//! Space derivatives up to fourth order are read, mixed ones (u_xy,
//! u_xxyy, u_rθ) included, and so are derivatives mixing time and space
//! (u_xt, u_xyt, u_xxt): of u_t in a second-order equation they are
//! simply read, and of the derivative the equation is solved for they make
//! each step solve for it over the whole grid.
//!
//! The ends on each axis give the region simulated. An axis with no ends
//! runs from -10 to 10 with free (zero-slope) ends.
//!
//! Equations written in polar coordinates, reading u_r, u_{rr}, u_θ,
//! u_{θθ} (or ∂u/∂r, ∂²u/∂θ²), or with conditions such as u(r,θ,0) = …,
//! run on a disk: u(r,t) when nothing reads θ, u(r,θ,t) otherwise. They
//! are read with r in x's place and θ in y's (x and y themselves stand
//! for r cos θ and r sin θ), so the rest is as in the plane. θ always runs
//! all the way round; r runs from the center to the edge given, as
//! u(1,t) = 0, or between two edges for a ring. ∇²u is the polar
//! Laplacian u_rr + u_r/r + u_θθ/r².

use super::*;

/// What a simulation's equation reads: x, y and t as the graph variables,
/// then u and its derivatives as extra values, one per [`Deriv`] in
/// [`PdeSim::reads`] (the first always the top time derivative).
pub mod slot {
    use crate::compile::Arg;
    pub const X: Arg = Arg::X;
    pub const Y: Arg = Arg::Y;
    pub const T: Arg = Arg::Z;
}

/// Which field a derivative is taken of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    /// u itself.
    U,
    /// u_t, in a second-order equation (where it is stepped beside u).
    Ut,
    /// The top time derivative the equation is solved for: u_t, or u_tt
    /// in a second-order equation.
    Top,
}

/// A derivative the equation reads: of `field`, `x` times in x (r) and
/// `y` times in y (θ). Field::U with 0 and 0 is u itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Deriv {
    pub field: Field,
    pub x: u8,
    pub y: u8,
}

/// The most times a simulation differentiates in space, x and y together.
pub const MAX_SPACE_ORDER: usize = 4;

/// How many values [`Program::eval_n`] takes for a simulation's equation.
pub const VALUES: usize = 14;

/// What holds at one edge of the region.
#[derive(Clone, Debug, PartialEq)]
pub enum Side {
    /// Nothing given: the slope across the edge is 0, so nothing flows
    /// through it and waves reflect.
    Free,
    /// u is held at a value, a program of x, y and t.
    Fixed(Program),
    /// The slope across the edge, a program of x, y and t.
    Slope(Program),
    /// Joined to the opposite edge.
    Periodic,
    /// The center r = 0 of a polar simulation: no edge at all, the grid
    /// carries on through to the other side.
    Center,
}

impl Side {
    /// What a simulation restarts over when it changes: the kind of edge,
    /// not the values a slider moves.
    pub fn kind(&self) -> u8 {
        match self {
            Side::Free => 0,
            Side::Fixed(_) => 1,
            Side::Slope(_) => 2,
            Side::Periodic => 3,
            Side::Center => 4,
        }
    }
}

/// A PDE row read for simulation.
#[derive(Clone, Debug, PartialEq)]
pub struct PdeSim {
    /// The unknown as LaTeX, as `u` or `\phi`.
    pub unknown: String,
    /// And as typed, as `u` or `phi`, for messages.
    pub plain: String,
    /// 1 for u(x, t), 2 for u(x, y, t).
    pub dims: usize,
    /// Set for polar coordinates: x is r and y is θ, so 1 is u(r, t) on a
    /// disk and 2 is u(r, θ, t).
    pub polar: bool,
    /// The order in time: 1 (u_t = …) or 2 (u_tt = …).
    pub order: usize,
    /// The equation as one side minus the other. It is linear in
    /// [`slot::TOP`], which a step solves it for.
    pub equation: Program,
    /// The starting shape, a program of x and y.
    pub start: Program,
    /// The starting velocity of a second-order equation, of x and y.
    pub velocity: Option<Program>,
    /// When the simulation starts.
    pub t0: f64,
    /// The region: x from, to; y from, to.
    pub domain: [[f64; 2]; 2],
    /// The edges: low x, high x, low y, high y.
    pub sides: [Side; 4],
    /// What the equation reads after y and t, in order: the top time
    /// derivative first, then the rest.
    pub reads: Vec<Deriv>,
    /// Set when no row gives the starting shape, so it starts from 0.
    pub no_start: bool,
}

/// Notes on condition rows that another row overrules.
const UNUSED_START: &str =
    "Another row already gives the starting shape, so the simulation doesn't use this one";
const UNUSED_VELOCITY: &str =
    "Another row already gives the starting speed, so the simulation doesn't use this one";
const UNUSED_EDGE: &str =
    "Another row already sets this end, so the simulation doesn't use this one";

/// What a condition row says about the unknown.
enum Says {
    /// The starting shape, and when it is.
    Start(Program, f64),
    Velocity(Program),
    /// On `axis`, at `at`: u held, or its slope.
    Edge {
        axis: usize,
        at: f64,
        side: Side,
    },
    /// u at `a` on `axis` is u at `b`.
    Joined {
        axis: usize,
        a: f64,
        b: f64,
    },
}

/// The letters a space or time derivative of u may be taken in.
const LETTERS: [&str; 3] = ["x", "y", "t"];

/// Placeholder names for u and its derivatives while lowering.
const MARK: char = '\u{1}';

fn mark(key: &str) -> String {
    format!("{MARK}{key}")
}

/// The letters of a subscript such as u_xt, sorted (t last, as in u_xt).
fn sorted(mut letters: Vec<String>) -> String {
    letters.sort_by_key(|l| match l.as_str() {
        "x" => 0,
        "y" => 1,
        _ => 2,
    });
    letters.concat()
}

/// The unknown and derivative letters of u_xt, ∂²u/∂x∂t or u(x,t).
fn key_of(e: &Expr, unknown: Option<&str>) -> Option<(String, String)> {
    let subscripted = |v: &str| -> Option<(String, Vec<String>)> {
        let (base, sub) = v.split_once('_')?;
        if base.is_empty() || sub.is_empty() || LETTERS.contains(&base) {
            return None;
        }
        let letters: Vec<String> = sub.chars().map(|c| c.to_string()).collect();
        letters
            .iter()
            .all(|c| LETTERS.contains(&c.as_str()))
            .then(|| (base.to_owned(), letters))
    };
    let base_ok = |b: &str| unknown.is_none_or(|u| u == b);
    match e {
        Expr::Derivative(..) => {
            let mut letters = Vec::new();
            let mut at = e;
            while let Expr::Derivative(v, body) = at {
                letters.push(v.clone());
                at = body;
            }
            if !letters.iter().all(|l| LETTERS.contains(&l.as_str())) {
                return None;
            }
            let (base, more) = match at {
                Expr::Var(v) => match subscripted(v) {
                    Some((b, more)) => (b, more),
                    None => (v.clone(), Vec::new()),
                },
                Expr::Apply(u, args) if args.iter().all(|a| matches!(a, Expr::Var(_))) => {
                    (u.clone(), Vec::new())
                }
                _ => return None,
            };
            if LETTERS.contains(&base.as_str()) || !base_ok(&base) {
                return None;
            }
            letters.extend(more);
            Some((base, sorted(letters)))
        }
        Expr::Var(v) => {
            if let Some((b, letters)) = subscripted(v) {
                return base_ok(&b).then(|| (b, sorted(letters)));
            }
            (unknown == Some(v.as_str())).then(|| (v.clone(), String::new()))
        }
        Expr::Apply(u, args)
            if unknown == Some(u.as_str())
                && !args.is_empty()
                && args
                    .iter()
                    .all(|a| matches!(a, Expr::Var(v) if LETTERS.contains(&v.as_str()))) =>
        {
            Some((u.clone(), String::new()))
        }
        _ => None,
    }
}

/// The grid axis a polar letter runs along: r along x, θ along y.
fn polar_axis(letter: &str) -> Option<&'static str> {
    match letter {
        "r" => Some("x"),
        "theta" => Some("y"),
        "t" => Some("t"),
        _ => None,
    }
}

/// The letters of a product of single letters, as θθ in u_{θθ}.
fn product_letters(e: &Expr, out: &mut Vec<String>) -> bool {
    match e {
        Expr::Var(v) => {
            out.push(v.clone());
            true
        }
        Expr::Mul(a, b) => product_letters(a, out) && product_letters(b, out),
        _ => false,
    }
}

/// The letters a derivative of `unknown` is taken in, as written: u_{rr},
/// u_{θθ} (which reads as u_ of θθ), ∂²u/∂r∂θ or u_r(1,t).
fn written_letters(e: &Expr, unknown: &str) -> Option<Vec<String>> {
    let sub = |f: &str| {
        f.strip_prefix(unknown)?
            .strip_prefix('_')
            .map(str::to_owned)
    };
    match e {
        Expr::Var(v) => {
            let s = sub(v)?;
            (!s.is_empty()).then(|| s.chars().map(|c| c.to_string()).collect())
        }
        Expr::Apply(f, args) => {
            let s = sub(f)?;
            if s.is_empty() {
                let mut out = Vec::new();
                (args.len() == 1 && product_letters(&args[0], &mut out)).then_some(out)
            } else {
                Some(s.chars().map(|c| c.to_string()).collect())
            }
        }
        Expr::Derivative(..) => {
            let mut letters = Vec::new();
            let mut at = e;
            while let Expr::Derivative(v, body) = at {
                letters.push(v.clone());
                at = body;
            }
            match at {
                Expr::Var(v) | Expr::Apply(v, _) if v == unknown => Some(letters),
                _ => {
                    letters.extend(written_letters(at, unknown)?);
                    Some(letters)
                }
            }
        }
        _ => None,
    }
}

/// Whether the PDE `l = r` for `unknown` is in polar coordinates: it
/// reads derivatives in r or θ, or reads none in x or y and its
/// conditions are given at r or θ.
fn polar_form(l: &Expr, r: &Expr, unknown: &str, others: &[&RowInput]) -> Result<bool, String> {
    let (mut polar, mut plane) = (false, false);
    let mut look = |e: &Expr| {
        for letter in written_letters(e, unknown).unwrap_or_default() {
            match letter.as_str() {
                "r" | "theta" => polar = true,
                "x" | "y" => plane = true,
                _ => {}
            }
        }
    };
    l.walk(&mut look);
    r.walk(&mut look);
    if polar && plane {
        return Err(
            "A simulation reads derivatives in x and y, or in r and θ, not both at once".into(),
        );
    }
    if polar || plane {
        return Ok(polar);
    }
    let prefix = format!("{unknown}_");
    Ok(others.iter().any(|o| {
        matches!(
            parse_row(&o.latex),
            Some(Statement::Relation(Expr::Apply(f, args), Relation::Eq, _))
                if (f == unknown || f.starts_with(&prefix))
                    && args.iter().any(|a| matches!(a, Expr::Var(v) if v == "r" || v == "theta"))
        )
    }))
}

/// A polar row with r and θ moved to x's and y's places: u_{rr} is
/// u_{xx}, ∂/∂θ is ∂/∂y, and x and y themselves are r cos θ and r sin θ.
fn to_grid(e: Expr, unknown: &str) -> Expr {
    let prefix = format!("{unknown}_");
    let renamed = |letters: &[String]| -> Option<String> {
        letters
            .iter()
            .map(|l| polar_axis(l))
            .collect::<Option<Vec<_>>>()
            .map(|v| v.concat())
    };
    let var = |n: &str| Expr::Var(n.into());
    let mut swap = |e: Expr| -> Result<Expr, Expr> {
        match &e {
            Expr::Var(v) if v == "r" => Ok(var("x")),
            Expr::Var(v) if v == "theta" => Ok(var("y")),
            Expr::Var(v) if v == "x" || v == "y" => {
                let f = if v == "x" { Builtin::Cos } else { Builtin::Sin };
                Ok(Expr::Mul(
                    Box::new(var("x")),
                    Box::new(Expr::Call(f, vec![var("y")])),
                ))
            }
            Expr::Var(_) => match written_letters(&e, unknown).and_then(|l| renamed(&l)) {
                Some(k) => Ok(Expr::Var(format!("{prefix}{k}"))),
                None => Err(e),
            },
            Expr::Apply(f, args) if f.starts_with(&prefix) => {
                match written_letters(&e, unknown).and_then(|l| renamed(&l)) {
                    // u_{θθ}: a subscript read as u_ of θθ.
                    Some(k) if f == &prefix => Ok(Expr::Var(format!("{prefix}{k}"))),
                    // u_r(1,t): the slope at an edge.
                    Some(k) => Ok(Expr::Apply(
                        format!("{prefix}{k}"),
                        args.iter().map(|a| to_grid(a.clone(), unknown)).collect(),
                    )),
                    None => Err(e),
                }
            }
            Expr::Derivative(v, body) => match polar_axis(v) {
                Some(n) => Ok(Expr::Derivative(
                    n.into(),
                    Box::new(to_grid((**body).clone(), unknown)),
                )),
                None => Err(e),
            },
            _ => Err(e),
        }
    };
    units::rewrite(e, &mut swap)
}

/// Parses a row, reading ∇² as the Laplacian when the row has one.
fn parse_row(latex: &str) -> Option<Statement> {
    let statement =
        if latex.contains("nabla") && !latex.contains("\\cdot") && !latex.contains("\\times") {
            crate::lexer::with_vector_ops(|| parse(latex))
        } else {
            parse(latex)
        };
    statement.ok()
}

/// A row read as the rest of the analysis reads it: special functions
/// written with letters are calls, and in degree mode trig takes degrees.
fn prepared(env: &Env, latex: &str, defined: &HashSet<String>) -> Option<Statement> {
    let mut statement = parse_row(latex)?;
    special_calls(&mut statement, defined);
    if env.degrees {
        degree_calls(&mut statement);
    }
    Some(statement)
}

/// The unknown whose time derivative `l = r` sets, when it is one.
fn time_unknown(l: &Expr, r: &Expr, defined: &HashSet<String>, env: &Env) -> Option<String> {
    let mut found = None;
    let mut look = |e: &Expr| {
        if found.is_some() {
            return;
        }
        if let Some((u, key)) = key_of(e, None) {
            if key.contains('t') && !defined.contains(&u) && !env.funcs.contains_key(&u) {
                found = Some(u);
            }
        }
    };
    l.walk(&mut look);
    r.walk(&mut look);
    found
}

/// Whether a row's LaTeX could take a derivative in t: ∂ anywhere, or a
/// subscript of x, y and t letters with a t in it, as u_t or u_{xt}.
fn maybe_in_time(latex: &str) -> bool {
    if latex.contains("partial") {
        return true;
    }
    let b = latex.as_bytes();
    let mut i = 0;
    while let Some(at) = latex[i..].find('_') {
        let mut k = i + at + 1;
        if b.get(k) == Some(&b'{') {
            k += 1;
        }
        let mut t = false;
        while let Some(c) = b.get(k) {
            match c {
                b't' => t = true,
                b'x' | b'y' => {}
                _ => break,
            }
            k += 1;
        }
        if t {
            return true;
        }
        i += at + 1;
    }
    false
}

/// Names that rows define with `name = …`, other than `skip`.
fn defined_names(rows: &[RowInput], skip: u64) -> HashSet<String> {
    rows.iter()
        .filter(|r| r.id != skip)
        .filter_map(|r| match parse_row(&r.latex)? {
            Statement::Relation(Expr::Var(n), Relation::Eq, _) => Some(n),
            _ => None,
        })
        .collect()
}

/// Rows that are PDEs to simulate, finished here, with the rows that set
/// their starts and edges. Rows with nothing to do with one are left out.
pub(super) fn rows(env: &mut Env, rows: &[RowInput]) -> HashMap<u64, RowAnalysis> {
    let mut out = HashMap::new();
    // Only rows that could hold a time derivative are read, as this runs
    // on every edit.
    let candidates: Vec<&RowInput> = rows.iter().filter(|r| maybe_in_time(&r.latex)).collect();
    if candidates.is_empty() {
        return out;
    }
    let none = HashSet::new();
    let all_defined = defined_names(rows, u64::MAX);
    for row in candidates {
        if out.contains_key(&row.id) {
            continue;
        }
        let Some(Statement::Relation(l, Relation::Eq, r)) = prepared(env, &row.latex, &all_defined)
        else {
            continue;
        };
        if time_unknown(&l, &r, &none, env).is_none() {
            continue;
        }
        let defined = defined_names(rows, row.id);
        let Some(unknown) = time_unknown(&l, &r, &defined, env) else {
            continue;
        };
        let others: Vec<&RowInput> = rows.iter().filter(|o| o.id != row.id).collect();
        let polar = match polar_form(&l, &r, &unknown, &others) {
            Ok(p) => p,
            Err(m) => {
                out.insert(row.id, RowAnalysis::error(row.id, m));
                continue;
            }
        };
        let (l, r) = if polar {
            (to_grid(l, &unknown), to_grid(r, &unknown))
        } else {
            (l, r)
        };
        // A row defining u_t itself, as `u_t = 3`, is a variable when
        // nothing else makes it a PDE: it must read some u.
        let mut reads_u = false;
        let mut look = |e: &Expr| {
            reads_u |= key_of(e, Some(&unknown)).is_some_and(|(_, k)| !k.contains('t'));
        };
        l.walk(&mut look);
        r.walk(&mut look);
        let laplacian = format!("{l:?}{r:?}").contains(crate::parser::LAPLACIAN);
        if !reads_u && !laplacian {
            continue;
        }
        match read(env, &l, &r, &unknown, polar, &others, &all_defined) {
            Ok((sim, notes, missing)) => {
                let mut a = RowAnalysis::new(row.id, RowKind::Curve);
                a.missing = missing;
                a.pde = Some(sim);
                out.insert(row.id, a);
                for (id, note) in notes {
                    out.insert(
                        id,
                        RowAnalysis {
                            kind: RowKind::NotYet,
                            ..RowAnalysis::error(id, note)
                        },
                    );
                }
            }
            Err((message, missing)) => {
                let mut a = RowAnalysis::error(row.id, message);
                a.missing = missing;
                out.insert(row.id, a);
            }
        }
    }
    out
}

type Failure = (String, Vec<String>);

/// Lowers `e` to a program, with `names` bound to what they read.
fn program(
    env: &mut Env,
    e: &Expr,
    names: &[(String, Arg)],
    missing: &mut Vec<String>,
) -> Result<Program, String> {
    let bindings: HashMap<String, Val> = names
        .iter()
        .map(|(n, a)| (n.clone(), Val::num(Low::Arg(*a))))
        .collect();
    let mut problems = Problems::default();
    let val = env.lower(e, &bindings, NO_FREE, &mut problems);
    for m in &problems.missing {
        if !missing.contains(m) {
            missing.push(m.clone());
        }
    }
    if let Some(message) = problems.first_message() {
        return Err(message);
    }
    let low = match val.items.as_slice() {
        [Item::Num(l)] if !val.list => l.clone(),
        _ => {
            return Err(if val.list {
                "A simulation needs single numbers here, not lists".into()
            } else {
                "Each side must be a number".into()
            })
        }
    };
    Program::compile(&low.fold())
}

/// A number written in a condition, such as the 0 of u(0,t).
fn number(env: &mut Env, e: &Expr, missing: &mut Vec<String>) -> Option<f64> {
    let p = program(env, e, &[], missing).ok()?;
    if p.uses_arg() {
        return None;
    }
    let v = p.eval(0.0);
    v.is_finite().then_some(v)
}

fn read(
    env: &mut Env,
    l: &Expr,
    r: &Expr,
    unknown: &str,
    polar: bool,
    others: &[&RowInput],
    defined: &HashSet<String>,
) -> Result<(PdeSim, Vec<(u64, String)>, Vec<String>), Failure> {
    // How the letters are written: r and θ in polar form.
    let (lx, ly) = if polar { ("r", "θ") } else { ("x", "y") };
    let shown_key = |k: &str| -> String {
        if polar {
            k.replace('x', "r").replace('y', "θ")
        } else {
            k.to_owned()
        }
    };
    let shown = crate::symbolic::latex::name(unknown);
    let mut missing = Vec::new();
    // Every derivative of u it reads, by its letters.
    let mut keys: Vec<String> = Vec::new();
    let mut note = |e: &Expr| {
        if let Some((_, k)) = key_of(e, Some(unknown)) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    };
    l.walk(&mut note);
    r.walk(&mut note);
    let order = keys
        .iter()
        .map(|k| k.matches('t').count())
        .max()
        .unwrap_or(0);
    let fail = |m: String| (m, Vec::new());
    if order > 2 {
        return Err(fail(
            "Simulations can step equations of first or second order in time, as u_t or u_{tt}"
                .into(),
        ));
    }
    for k in &keys {
        let space = k.matches(['x', 'y']).count();
        if space > MAX_SPACE_ORDER {
            return Err(fail(format!(
                "Simulations differentiate up to {MAX_SPACE_ORDER} times in space, not {unknown}_{{{}}}",
                shown_key(k)
            )));
        }
    }
    let laplacian = format!("{l:?}{r:?}").contains(crate::parser::LAPLACIAN);
    // u(x,y,t) in the plane when anything reads y.
    let mut dims = 1;
    // (In polar form ∇² reads θ only when something else does.)
    if (laplacian && !polar)
        || keys.iter().any(|k| k.contains('y'))
        || l.mentions("y")
        || r.mentions("y")
    {
        dims = 2;
    }
    let condition_dims = others.iter().find_map(|o| match parse_row(&o.latex)? {
        Statement::Relation(Expr::Apply(f, args), Relation::Eq, _)
            if f == unknown && args.len() == 3 =>
        {
            Some(2)
        }
        _ => None,
    });
    dims = dims.max(condition_dims.unwrap_or(1));

    // The equation with u and its derivatives as placeholders.
    let mut swap = |e: Expr| {
        if let Expr::Apply(f, args) = &e {
            if f == crate::parser::LAPLACIAN && args.len() == 1 {
                if key_of(&args[0], Some(unknown)).is_some_and(|(_, k)| k.is_empty()) {
                    let xx = Expr::Var(mark("xx"));
                    if polar {
                        // u_rr + u_r/r + u_θθ/r².
                        let r = || Box::new(Expr::Var("x".into()));
                        let mut sum = Expr::Add(
                            Box::new(xx),
                            Box::new(Expr::Div(Box::new(Expr::Var(mark("x"))), r())),
                        );
                        if dims == 2 {
                            let r2 = Expr::Pow(r(), Box::new(Expr::Num(2.0)));
                            sum = Expr::Add(
                                Box::new(sum),
                                Box::new(Expr::Div(Box::new(Expr::Var(mark("yy"))), Box::new(r2))),
                            );
                        }
                        return Ok(sum);
                    }
                    return Ok(if dims == 2 {
                        Expr::Add(Box::new(xx), Box::new(Expr::Var(mark("yy"))))
                    } else {
                        xx
                    });
                }
            }
        }
        match key_of(&e, Some(unknown)) {
            Some((_, k)) => Ok(Expr::Var(mark(&k))),
            None => Err(e),
        }
    };
    let l = crate::units::rewrite(l.clone(), &mut swap);
    let r = crate::units::rewrite(r.clone(), &mut swap);
    // Every derivative read, the top time derivative first.
    let deriv_of = |k: &str| {
        let c = k.matches('t').count();
        let field = if c == order {
            Field::Top
        } else if c == 1 {
            Field::Ut
        } else {
            Field::U
        };
        Deriv {
            field,
            x: k.matches('x').count() as u8,
            y: k.matches('y').count() as u8,
        }
    };
    let key_of_deriv = |d: &Deriv| -> String {
        let c = match d.field {
            Field::Top => order,
            Field::Ut => 1,
            Field::U => 0,
        };
        format!(
            "{}{}{}",
            "x".repeat(d.x as usize),
            "y".repeat(d.y as usize),
            "t".repeat(c)
        )
    };
    let top = Deriv {
        field: Field::Top,
        x: 0,
        y: 0,
    };
    let mut reads = vec![top];
    let mut more: Vec<Deriv> = keys.iter().map(|k| deriv_of(k)).collect();
    if laplacian {
        more.push(deriv_of("xx"));
        if dims == 2 {
            more.push(deriv_of("yy"));
        }
        if polar {
            more.push(deriv_of("x"));
        }
    }
    more.sort();
    more.dedup();
    reads.extend(more.into_iter().filter(|d| *d != top));
    if dims == 1 && reads.iter().any(|d| d.y > 0) {
        return Err(fail(if polar {
            "Derivatives in θ need u(r,θ,t)".into()
        } else {
            "Derivatives in y need u(x,y,t) in the plane".into()
        }));
    }
    if reads.len() > crate::compile::MAX_EXTRA {
        return Err(fail(format!(
            "A simulation can read at most {} different derivatives of {unknown}",
            crate::compile::MAX_EXTRA
        )));
    }
    let mut names: Vec<(String, Arg)> = vec![
        ("x".into(), slot::X),
        ("y".into(), slot::Y),
        ("t".into(), slot::T),
    ];
    for (k, d) in reads.iter().enumerate() {
        names.push((mark(&key_of_deriv(d)), Arg::Extra(k as u8)));
    }
    let both = Expr::Sub(Box::new(l), Box::new(r));
    let equation = match program(env, &both, &names, &mut missing) {
        Ok(p) => p,
        Err(m) => return Err((m, missing)),
    };

    // The other rows' conditions.
    let mut says = Vec::new();
    let mut notes = Vec::new();
    for o in others {
        let Some(Statement::Relation(lhs @ Expr::Apply(..), Relation::Eq, rhs)) =
            prepared(env, &o.latex, defined)
        else {
            continue;
        };
        let (lhs, rhs) = if polar {
            (to_grid(lhs, unknown), to_grid(rhs, unknown))
        } else {
            (lhs, rhs)
        };
        let Expr::Apply(f, args) = lhs else { continue };
        let key = if f == unknown {
            String::new()
        } else {
            match f.strip_prefix(unknown).and_then(|s| s.strip_prefix('_')) {
                Some(k) if k.len() == 1 && LETTERS.contains(&k) => k.to_owned(),
                _ => continue,
            }
        };
        if args.len() != dims + 1 {
            notes.push((
                o.id,
                format!(
                    "A condition for the simulation needs {} values, as {}",
                    dims + 1,
                    if dims == 1 {
                        format!("u({lx},0)")
                    } else {
                        format!("u({lx},{ly},0)")
                    }
                ),
            ));
            continue;
        }
        let letters: Vec<&str> = if dims == 1 {
            vec!["x", "t"]
        } else {
            vec!["x", "y", "t"]
        };
        // Each place holds its own letter, or a number.
        let mut fixed: Vec<(usize, f64)> = Vec::new();
        let mut bad = false;
        for (i, a) in args.iter().enumerate() {
            if matches!(a, Expr::Var(v) if v == letters[i]) {
                continue;
            }
            match number(env, a, &mut missing) {
                Some(v) => fixed.push((i, v)),
                None => bad = true,
            }
        }
        if bad || fixed.len() != 1 {
            notes.push((
                o.id,
                format!(
                    "The simulation reads conditions like {unknown}({lx},0)=… for the start and {unknown}({},t)=… for an end",
                    if polar { "1" } else { "0" }
                ),
            ));
            continue;
        }
        let (place, at) = fixed[0];
        let time = place == dims;
        // u(-π,t) = u(π,t): the ends are joined.
        if !time && key.is_empty() {
            if let Expr::Apply(g, args2) = &rhs {
                if g == unknown && args2.len() == args.len() {
                    if let Some(b) = number(env, &args2[place], &mut missing) {
                        says.push((
                            o.id,
                            Says::Joined {
                                axis: place,
                                a: at,
                                b,
                            },
                        ));
                        continue;
                    }
                }
            }
        }
        let p = match program(
            env,
            &rhs,
            &[
                ("x".into(), slot::X),
                ("y".into(), slot::Y),
                ("t".into(), slot::T),
            ],
            &mut missing,
        ) {
            Ok(p) => p,
            Err(m) => {
                notes.push((o.id, m));
                continue;
            }
        };
        let said = match (time, key.as_str()) {
            (true, "") => Says::Start(p, at),
            (true, "t") if order == 2 => Says::Velocity(p),
            (false, "") => Says::Edge {
                axis: place,
                at,
                side: Side::Fixed(p),
            },
            (false, k) if k == letters[place] => Says::Edge {
                axis: place,
                at,
                side: Side::Slope(p),
            },
            _ => {
                notes.push((
                    o.id,
                    format!(
                        "The simulation can use {unknown}_t({lx},0) for the start's velocity and the slope {unknown}_{lx}(a,t) at an end"
                    ),
                ));
                continue;
            }
        };
        says.push((o.id, said));
    }

    let mut start = None;
    let mut velocity = None;
    let mut t0 = 0.0;
    let mut sides = [Side::Free, Side::Free, Side::Free, Side::Free];
    let mut domain = [[-10.0, 10.0], [-10.0, 10.0]];
    let mut ends: [Vec<(f64, Side, u64)>; 2] = [Vec::new(), Vec::new()];
    let mut joined: [Option<(f64, f64)>; 2] = [None, None];
    for (id, s) in says {
        match s {
            Says::Start(..) if start.is_some() => {
                notes.push((id, UNUSED_START.into()));
            }
            Says::Start(p, at) => {
                t0 = at;
                notes.push((id, format!("Where the simulation of {unknown} starts")));
                start = Some(p);
            }
            Says::Velocity(_) if velocity.is_some() => {
                notes.push((id, UNUSED_VELOCITY.into()));
            }
            Says::Velocity(p) => {
                notes.push((id, format!("How fast {unknown} is changing at the start")));
                velocity = Some(p);
            }
            Says::Edge { axis, at, .. } if ends[axis].iter().any(|e| e.0 == at) => {
                notes.push((id, UNUSED_EDGE.into()));
            }
            Says::Edge { axis, at, side } => {
                notes.push((id, format!("An edge of the simulation of {unknown}")));
                ends[axis].push((at, side, id));
            }
            Says::Joined { axis, a, b } => {
                notes.push((id, "The simulation's two ends are joined".into()));
                joined[axis] = Some((a.min(b), a.max(b)));
            }
        }
    }
    if polar {
        polar_region(&mut ends, joined, dims, &mut domain, &mut sides).map_err(fail)?;
    }
    for axis in 0..if polar { 0 } else { dims } {
        if let Some((a, b)) = joined[axis] {
            if b - a <= 0.0 {
                return Err(fail(
                    "The joined ends must be at two different places".into(),
                ));
            }
            domain[axis] = [a, b];
            sides[2 * axis] = Side::Periodic;
            sides[2 * axis + 1] = Side::Periodic;
            continue;
        }
        let list = &mut ends[axis];
        list.sort_by(|p, q| p.0.total_cmp(&q.0));
        match list.len() {
            0 => {}
            1 => {
                let (at, side, _) = list.remove(0);
                domain[axis] = [at, at + 10.0];
                sides[2 * axis] = side;
            }
            2 => {
                let (hi, high, _) = list.remove(1);
                let (lo, low, _) = list.remove(0);
                domain[axis] = [lo, hi];
                sides[2 * axis] = low;
                sides[2 * axis + 1] = high;
            }
            _ => {
                return Err(fail(
                    "The simulation's region has two ends on each axis; more conditions are given"
                        .into(),
                ))
            }
        }
    }
    let no_start = start.is_none();
    let zero = || Program::compile(&Low::Const(0.0)).expect("a constant");
    let sim = PdeSim {
        unknown: shown.clone(),
        plain: unknown.to_owned(),
        dims,
        polar,
        order,
        equation,
        start: start.unwrap_or_else(zero),
        velocity,
        t0,
        domain,
        sides,
        reads,
        no_start,
    };
    if let Err(m) = sim.check_linear() {
        return Err((m, missing));
    }
    Ok((sim, notes, missing))
}

/// A polar simulation's region: r from the center (or an inner edge) to
/// the edge given, and θ all the way round.
fn polar_region(
    ends: &mut [Vec<(f64, Side, u64)>; 2],
    joined: [Option<(f64, f64)>; 2],
    dims: usize,
    domain: &mut [[f64; 2]; 2],
    sides: &mut [Side; 4],
) -> Result<(), String> {
    if joined[0].is_some() {
        return Err("The two edges of a polar simulation can't be joined".into());
    }
    let list = &mut ends[0];
    list.sort_by(|p, q| p.0.total_cmp(&q.0));
    if list.iter().any(|e| e.0 <= 0.0) {
        return Err(
            "r = 0 is the center of the disk, which needs no condition: give the outer edge, as u(1,t)=0"
                .into(),
        );
    }
    match list.len() {
        0 => {
            domain[0] = [0.0, 10.0];
            sides[0] = Side::Center;
        }
        1 => {
            let (at, side, _) = list.remove(0);
            domain[0] = [0.0, at];
            sides[0] = Side::Center;
            sides[1] = side;
        }
        2 => {
            // A ring between two circles.
            let (hi, high, _) = list.remove(1);
            let (lo, low, _) = list.remove(0);
            domain[0] = [lo, hi];
            sides[0] = low;
            sides[1] = high;
        }
        _ => {
            return Err(
                "A polar simulation has at most two edges, an inner and an outer circle".into(),
            )
        }
    }
    if dims == 2 && !ends[1].is_empty() {
        return Err(
            "Polar simulations run all the way round in θ, so they take no edges in θ".into(),
        );
    }
    domain[1] = match joined[1] {
        Some((a, b)) if b > a => [a, b],
        _ => [0.0, std::f64::consts::TAU],
    };
    sides[2] = Side::Periodic;
    sides[3] = Side::Periodic;
    Ok(())
}

impl PdeSim {
    /// The values `equation` reads at a point: y, t, then the extras.
    pub fn values(y: f64, t: f64) -> [f64; VALUES] {
        let mut v = [0.0; VALUES];
        v[0] = y;
        v[1] = t;
        v
    }

    /// Where `d` sits in the values the equation reads, if it reads it.
    pub fn slot(&self, d: Deriv) -> Option<usize> {
        self.reads.iter().position(|r| *r == d).map(|k| 2 + k)
    }

    /// Where u's derivative `x` times in x and `y` in y sits, if read.
    pub fn u_slot(&self, x: u8, y: u8) -> Option<usize> {
        self.slot(Deriv {
            field: Field::U,
            x,
            y,
        })
    }

    /// Where the top time derivative's own values sit: the top time
    /// derivative itself, then each of its space derivatives read.
    pub fn top_slots(&self) -> Vec<(usize, Deriv)> {
        self.reads
            .iter()
            .enumerate()
            .filter(|(_, d)| d.field == Field::Top)
            .map(|(k, d)| (2 + k, *d))
            .collect()
    }

    /// Whether the equation reads space derivatives of the top time
    /// derivative, as u_t - u_{xxt} = …, so each step solves for it over
    /// the whole grid at once rather than point by point.
    pub fn implicit(&self) -> bool {
        self.reads
            .iter()
            .any(|d| d.field == Field::Top && d.x + d.y > 0)
    }

    /// The top time derivative where the equation holds, given the other
    /// values (its own place in `values` is overwritten). For an equation
    /// that isn't [`implicit`](Self::implicit).
    pub fn top(&self, x: f64, values: &mut [f64; VALUES]) -> f64 {
        const AT: usize = 2;
        values[AT] = 0.0;
        let f0 = self.equation.eval_n(x, values);
        values[AT] = 1.0;
        let f1 = self.equation.eval_n(x, values);
        -f0 / (f1 - f0)
    }

    /// [`top`](Self::top) at [`LANES`](crate::compile::LANES) points at
    /// once: `values[k]` holds value k at each point.
    pub fn top_lanes(
        &self,
        x: &[f64; crate::compile::LANES],
        values: &mut [[f64; crate::compile::LANES]; VALUES],
    ) -> [f64; crate::compile::LANES] {
        const AT: usize = 2;
        values[AT] = [0.0; crate::compile::LANES];
        let f0 = self.equation.eval_lanes(x, values);
        values[AT] = [1.0; crate::compile::LANES];
        let f1 = self.equation.eval_lanes(x, values);
        std::array::from_fn(|l| -f0[l] / (f1[l] - f0[l]))
    }

    /// The equation as c₀ + Σ cₖ·(top derivative k): c₀ with each of the
    /// top derivatives at 0, then each cₖ, given the other values (the top
    /// places in `values` are overwritten). `out` holds one cₖ per entry
    /// of [`top_slots`](Self::top_slots).
    pub fn affine(
        &self,
        x: f64,
        values: &mut [f64; VALUES],
        tops: &[usize],
        out: &mut [f64],
    ) -> f64 {
        for &k in tops {
            values[k] = 0.0;
        }
        let f0 = self.equation.eval_n(x, values);
        for (n, &k) in tops.iter().enumerate() {
            values[k] = 1.0;
            out[n] = self.equation.eval_n(x, values) - f0;
            values[k] = 0.0;
        }
        f0
    }

    /// Fails when the equation can't be solved for its time derivative:
    /// it must appear on its own, not squared or inside a function.
    fn check_linear(&self) -> Result<(), String> {
        let tops: Vec<usize> = self.top_slots().iter().map(|(k, _)| *k).collect();
        let end = 2 + self.reads.len();
        let mut seen = false;
        for trial in 0..6 {
            let s = |k: usize| ((trial * 7 + k * 13) % 17) as f64 / 17.0 * 1.6 - 0.8;
            let mut v = Self::values(
                self.domain[1][0]
                    + (self.domain[1][1] - self.domain[1][0]) * (0.2 + 0.1 * trial as f64),
                self.t0,
            );
            for (k, item) in v.iter_mut().enumerate().take(end).skip(2) {
                *item = s(k);
            }
            let x = self.domain[0][0]
                + (self.domain[0][1] - self.domain[0][0]) * (0.3 + 0.07 * trial as f64);
            // Along a line through the top derivatives' values it must be
            // a straight line.
            let at = |w: f64, v: &mut [f64; VALUES]| {
                for (n, &k) in tops.iter().enumerate() {
                    v[k] = w * (1.0 + 0.37 * n as f64);
                }
                self.equation.eval_n(x, v)
            };
            let (f0, f1, f2) = (at(0.0, &mut v), at(1.0, &mut v), at(2.0, &mut v));
            if !(f0.is_finite() && f1.is_finite() && f2.is_finite()) {
                continue;
            }
            if (f1 - f0).abs() > 1e-12 {
                seen = true;
            }
            if (f2 - 2.0 * f1 + f0).abs() > 1e-6 * (1.0 + f0.abs() + f1.abs() + f2.abs()) {
                let d = if self.order == 2 { "_tt" } else { "_t" };
                return Err(format!(
                    "The simulation needs {0}{d} on its own, as {0}{d} = …, not squared or inside a function",
                    self.plain
                ));
            }
        }
        if !seen {
            return Err("This equation doesn't say how anything changes in time".into());
        }
        Ok(())
    }
}
