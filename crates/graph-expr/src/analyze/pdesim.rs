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
//! The ends on each axis give the region simulated. An axis with no ends
//! runs from -10 to 10 with free (zero-slope) ends.

use super::*;

/// What a simulation's equation reads: x, y and t as the graph variables,
/// then u and its derivatives as extra values. [`TOP`] holds the time
/// derivative the equation is solved for (u_t, or u_tt for second order).
pub mod slot {
    use crate::compile::Arg;
    pub const X: Arg = Arg::X;
    pub const Y: Arg = Arg::Y;
    pub const T: Arg = Arg::Z;
    pub const U: Arg = Arg::Extra(0);
    pub const UT: Arg = Arg::Extra(1);
    pub const UX: Arg = Arg::Extra(2);
    pub const UXX: Arg = Arg::Extra(3);
    pub const UY: Arg = Arg::Extra(4);
    pub const UYY: Arg = Arg::Extra(5);
    pub const UXY: Arg = Arg::Extra(6);
    pub const UXXX: Arg = Arg::Extra(7);
    pub const UXXXX: Arg = Arg::Extra(8);
    pub const UYYY: Arg = Arg::Extra(9);
    pub const UYYYY: Arg = Arg::Extra(10);
    pub const TOP: Arg = Arg::Extra(11);
}

/// The space derivatives a simulation can read, by the letters
/// differentiated by (sorted), with the extra value each is in. The
/// values passed to [`Program::eval_n`] are y, t, then these in order of
/// their slots: u, u_t, u_x, u_xx, u_y, u_yy, u_xy, u_xxx, u_xxxx, u_yyy,
/// u_yyyy, then the top time derivative.
pub const SPACE_KEYS: [(&str, Arg); 10] = [
    ("x", slot::UX),
    ("xx", slot::UXX),
    ("y", slot::UY),
    ("yy", slot::UYY),
    ("xy", slot::UXY),
    ("xxx", slot::UXXX),
    ("xxxx", slot::UXXXX),
    ("yyy", slot::UYYY),
    ("yyyy", slot::UYYYY),
    ("", slot::U),
];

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
    /// Which space derivatives the equation reads, by [`SPACE_KEYS`].
    pub needs: [bool; 10],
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
        let others: Vec<&RowInput> = rows.iter().filter(|o| o.id != row.id).collect();
        match read(env, &l, &r, &unknown, &others, &all_defined) {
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
    others: &[&RowInput],
    defined: &HashSet<String>,
) -> Result<(PdeSim, Vec<(u64, String)>, Vec<String>), Failure> {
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
        if k.contains('t') && k.len() > k.matches('t').count() {
            return Err(fail(format!(
                "Simulations can't step mixed derivatives in time and space, like {unknown}_{k}"
            )));
        }
        let space = k.replace('t', "");
        if !space.is_empty() && !SPACE_KEYS.iter().any(|(s, _)| *s == space) {
            return Err(fail(format!(
                "Simulations can read u_x to u_xxxx, u_y to u_yyyy and u_xy, not {unknown}_{k}"
            )));
        }
    }
    let laplacian = format!("{l:?}{r:?}").contains(crate::parser::LAPLACIAN);
    // u(x,y,t) in the plane when anything reads y.
    let mut dims = 1;
    if laplacian || keys.iter().any(|k| k.contains('y')) || l.mentions("y") || r.mentions("y") {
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
    let top = if order == 2 { "tt" } else { "t" };
    let mut names: Vec<(String, Arg)> = vec![
        ("x".into(), slot::X),
        ("y".into(), slot::Y),
        ("t".into(), slot::T),
        (mark(top), slot::TOP),
    ];
    if order == 2 {
        names.push((mark("t"), slot::UT));
    }
    for (k, a) in SPACE_KEYS {
        names.push((mark(k), a));
    }
    let both = Expr::Sub(Box::new(l), Box::new(r));
    let equation = match program(env, &both, &names, &mut missing) {
        Ok(p) => p,
        Err(m) => return Err((m, missing)),
    };
    let mut needs = [false; 10];
    for (i, (k, _)) in SPACE_KEYS.iter().enumerate() {
        needs[i] = keys.iter().any(|key| key == k);
    }
    if laplacian {
        needs[1] = true;
        needs[3] = dims == 2;
    }
    if dims == 1 && needs[2..5].iter().chain(&needs[7..9]).any(|n| *n) {
        return Err(fail("Derivatives in y need u(x,y,t) in the plane".into()));
    }

    // The other rows' conditions.
    let mut says = Vec::new();
    let mut notes = Vec::new();
    for o in others {
        let Some(Statement::Relation(Expr::Apply(f, args), Relation::Eq, rhs)) =
            prepared(env, &o.latex, defined)
        else {
            continue;
        };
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
                    if dims == 1 { "u(x,0)" } else { "u(x,y,0)" }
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
                    "The simulation reads conditions like {unknown}(x,0)=… for the start and {unknown}(0,t)=… for an end"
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
                        "The simulation can use {unknown}_t(x,0) for the start's velocity and the slope {unknown}_x(a,t) at an end"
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
    for axis in 0..dims {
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
        order,
        equation,
        start: start.unwrap_or_else(zero),
        velocity,
        t0,
        domain,
        sides,
        needs,
        no_start,
    };
    if let Err(m) = sim.check_linear() {
        return Err((m, missing));
    }
    Ok((sim, notes, missing))
}

impl PdeSim {
    /// The values `equation` reads at a point: y, t, then the extras.
    pub fn values(y: f64, t: f64) -> [f64; VALUES] {
        let mut v = [0.0; VALUES];
        v[0] = y;
        v[1] = t;
        v
    }

    /// The top time derivative where the equation holds, given the other
    /// values (its own place in `values` is overwritten).
    pub fn top(&self, x: f64, values: &mut [f64; VALUES]) -> f64 {
        const AT: usize = VALUES - 1;
        values[AT] = 0.0;
        let f0 = self.equation.eval_n(x, values);
        values[AT] = 1.0;
        let f1 = self.equation.eval_n(x, values);
        -f0 / (f1 - f0)
    }

    /// Fails when the equation can't be solved for its time derivative:
    /// it must appear on its own, not squared or inside a function.
    fn check_linear(&self) -> Result<(), String> {
        const AT: usize = VALUES - 1;
        let mut seen = false;
        for trial in 0..6 {
            let s = |k: usize| ((trial * 7 + k * 13) % 17) as f64 / 17.0 * 1.6 - 0.8;
            let mut v = Self::values(
                self.domain[1][0]
                    + (self.domain[1][1] - self.domain[1][0]) * (0.2 + 0.1 * trial as f64),
                self.t0,
            );
            for (k, item) in v.iter_mut().enumerate().take(AT).skip(2) {
                *item = s(k);
            }
            let x = self.domain[0][0]
                + (self.domain[0][1] - self.domain[0][0]) * (0.3 + 0.07 * trial as f64);
            let at = |w: f64, v: &mut [f64; VALUES]| {
                v[AT] = w;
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
