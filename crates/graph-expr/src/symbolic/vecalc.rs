//! Vectors and multivariable calculus in Solve. Vectors are typed as
//! (a, b, c), ⟨a, b, c⟩ or aî + bĵ + ck̂, and answers come back in the
//! form typed. Solve works out dot and cross products, projections,
//! lengths and unit vectors, the gradient, divergence, curl and Laplacian,
//! Jacobians and Hessians, potentials of conservative fields, directional
//! derivatives, Lagrange multipliers and changes of coordinates. Line
//! integrals ∮_C F·dr and flux integrals ∬_S F·dS take their curve or
//! surface from another row, and are worked out a second way by the
//! fundamental theorem, Green's or Stokes' theorem, or the divergence
//! theorem.

use std::collections::HashMap;

use super::convert::{to_sym, Defs};
use super::latex::{latex, name};
use super::sym::*;
use super::{diff, identify, integrate, nice, tidy, Choice, Report, Steps};
use crate::ast::{Expr, Relation, Statement};
use crate::builtins::Builtin;
use crate::lexer::{with_vector_ops, HAT, VEC};
use crate::parser::{CROSS, DOT, LAPLACIAN};
mod directional;
mod lagrange;
mod line_flux;
mod several;
mod vectors;
use directional::*;
use lagrange::*;
use line_flux::*;
use several::*;
pub(super) use several::{exact, roots_of};
use vectors::*;

type Done = Result<(String, Option<String>), String>;

/// How the vectors were typed, so the answer is written the same way.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    Paren,
    Angle,
    Hat,
}

#[derive(Clone, Debug)]
enum V {
    S(Sym),
    Vc(Vec<Sym>),
}

/// What other rows define: v⃗ = (1, 2, 3) and F(x, y) = (y, −x).
struct Ctx<'a> {
    defs: &'a Defs,
    values: HashMap<String, Expr>,
    funcs: HashMap<String, (Vec<String>, Expr)>,
    /// A vector turned up, so this is vector Solve's to do.
    vector: bool,
    /// Something was in 3D (a third component or k̂).
    three: bool,
    depth: usize,
}

fn vparse(src: &str) -> Result<Statement, String> {
    with_vector_ops(|| crate::parse(src))
}

/// The row with `\mathbf{F}` read as F and `\operatorname{grad}` as ∇.
fn prepare(src: &str) -> String {
    let mut s = src.replace("\\operatorname{grad}", "\\nabla ");
    while let Some(at) = s.find("\\mathbf{") {
        let rest = &s[at + 8..];
        match rest.find('}') {
            Some(end) => s = format!("{}{}{}", &s[..at], &rest[..end], &rest[end + 1..]),
            None => break,
        }
    }
    s
}

/// Whether a row is f(x, y) = … (two or more letters) with restrictions at
/// its end.
pub fn restricted_several(row: &str) -> bool {
    let (body, region) = split_restrictions(&prepare(row));
    !region.is_empty()
        && matches!(
            vparse(&body),
            Ok(Statement::Relation(Expr::Apply(_, ps), Relation::Eq, _))
                if ps.len() >= 2 && ps.iter().all(|p| matches!(p, Expr::Var(_)))
        )
}

/// A row's restriction at its end, `{0 ≤ t ≤ 2π}` (or several), split off.
fn split_restrictions(row: &str) -> (String, Vec<String>) {
    let mut body = row.trim().to_owned();
    let mut found = Vec::new();
    loop {
        let mut done = true;
        for (open, close) in [("\\left\\{", "\\right\\}"), ("\\{", "\\}")] {
            if let Some(inner) = body.strip_suffix(close) {
                if let Some(at) = inner.rfind(open) {
                    found.insert(0, inner[at + open.len()..].to_owned());
                    body = inner[..at].trim_end().to_owned();
                    done = false;
                    break;
                }
            }
        }
        if done {
            return (body, found);
        }
    }
}

/// `0 \le t \le 2\pi` as (t, 0, 2π).
fn range_of(text: &str, defs: &Defs) -> Option<(String, Sym, Sym)> {
    let t = text
        .replace("\\leq", "\\le")
        .replace("\\lt", "<")
        .replace('≤', "\\le")
        .replace("\\le", "<");
    let parts: Vec<&str> = t.split('<').map(str::trim).collect();
    let [a, v, b] = parts.as_slice() else {
        return None;
    };
    let value = |s: &str| -> Option<Sym> {
        let s = s.trim_start_matches('=');
        match crate::parse(s).ok()? {
            Statement::Expr(e) => to_sym(&e, defs).ok().filter(|v| v.is_constant()),
            _ => None,
        }
    };
    let v = v.trim_start_matches('=').trim();
    let var = match crate::parse(v).ok()? {
        Statement::Expr(Expr::Var(n)) => n,
        _ => return None,
    };
    Some((var, value(a)?, value(b)?))
}

impl<'a> Ctx<'a> {
    fn new(others: &[String], defs: &'a Defs) -> Ctx<'a> {
        let mut values = HashMap::new();
        let mut funcs = HashMap::new();
        for row in others {
            let (body, _) = split_restrictions(&prepare(row));
            match vparse(&body) {
                Ok(Statement::Relation(Expr::Var(n), Relation::Eq, value)) => {
                    values.insert(n, value);
                }
                Ok(Statement::Relation(Expr::Apply(n, params), Relation::Eq, value)) => {
                    let names: Option<Vec<String>> = params
                        .iter()
                        .map(|p| match p {
                            Expr::Var(v) => Some(v.clone()),
                            _ => None,
                        })
                        .collect();
                    if let Some(names) = names {
                        funcs.insert(n, (names, value));
                    }
                }
                _ => {}
            }
        }
        Ctx {
            defs,
            values,
            funcs,
            vector: false,
            three: false,
            depth: 0,
        }
    }

    fn scalar(&mut self, e: &Expr) -> Result<Sym, String> {
        match self.ev(e)? {
            V::S(s) => Ok(s),
            V::Vc(_) => Err("A vector can't go here: use · or × to multiply vectors".into()),
        }
    }

    fn vector(&mut self, e: &Expr) -> Result<Vec<Sym>, String> {
        match self.ev(e)? {
            V::Vc(c) => Ok(c),
            V::S(_) => Err("This needs a vector".into()),
        }
    }

    fn ev(&mut self, e: &Expr) -> Result<V, String> {
        self.depth += 1;
        if self.depth > 60 {
            return Err("These definitions go round in a circle".into());
        }
        let out = self.ev_inner(e);
        self.depth -= 1;
        out
    }

    fn ev_inner(&mut self, e: &Expr) -> Result<V, String> {
        use Expr as E;
        Ok(match e {
            E::Point(a, b) => {
                self.vector = true;
                V::Vc(vec![self.scalar(a)?, self.scalar(b)?])
            }
            E::Point3(a, b, c) => {
                self.vector = true;
                self.three = true;
                V::Vc(vec![self.scalar(a)?, self.scalar(b)?, self.scalar(c)?])
            }
            E::Var(v) if unit_index(v).is_some() => {
                self.vector = true;
                let k = unit_index(v).unwrap();
                if k == 2 {
                    self.three = true;
                }
                let mut c = vec![n(0), n(0), n(0)];
                c[k] = n(1);
                V::Vc(c)
            }
            E::Var(v) if self.values.contains_key(v) => {
                let value = self.values[v].clone();
                self.ev(&value)?
            }
            E::Var(v) if self.funcs.contains_key(v) => {
                // F on its own: the field at its own variables.
                let body = self.funcs[v].1.clone();
                self.ev(&body)?
            }
            E::Apply(op, args) if op == CROSS => {
                let a = self.ev(&args[0])?;
                let b = self.ev(&args[1])?;
                match (a, b) {
                    (V::Vc(a), V::Vc(b)) => {
                        self.three = true;
                        V::Vc(cross(&pad(&a), &pad(&b)))
                    }
                    (V::S(a), V::S(b)) => V::S(mul2(a, b)),
                    (V::S(k), V::Vc(v)) | (V::Vc(v), V::S(k)) => V::Vc(scale(&k, &v)),
                }
            }
            E::Apply(op, args) if op == DOT => {
                let a = self.ev(&args[0])?;
                let b = self.ev(&args[1])?;
                match (a, b) {
                    (V::Vc(a), V::Vc(b)) => V::S(dot(&a, &b)),
                    (V::S(a), V::S(b)) => V::S(mul2(a, b)),
                    (V::S(k), V::Vc(v)) | (V::Vc(v), V::S(k)) => V::Vc(scale(&k, &v)),
                }
            }
            E::Apply(op, args) if op == "div" && args.len() == 1 => {
                let (f, vars) = self.field(&args[0])?;
                V::S(divergence(&f, &vars))
            }
            E::Apply(op, args) if op == "curl" && args.len() == 1 => {
                let (f, vars) = self.field(&args[0])?;
                self.vector = true;
                let c = curl(&f, &vars);
                if c.len() == 3 {
                    self.three = true;
                    V::Vc(c)
                } else {
                    V::S(c[0].clone())
                }
            }
            E::Apply(op, args) if op == LAPLACIAN && args.len() == 1 => {
                self.vector = true;
                match self.ev(&args[0])? {
                    V::S(f) => {
                        let vars = self.vars_of(&args[0], std::slice::from_ref(&f));
                        V::S(laplacian(&f, &vars))
                    }
                    V::Vc(c) => {
                        let vars = self.vars_of(&args[0], &c);
                        V::Vc(c.iter().map(|f| laplacian(f, &vars)).collect())
                    }
                }
            }
            E::Apply(op, args) if op == "grad" && args.len() == 1 => {
                let f = self.scalar(&args[0])?;
                let vars = self.vars_of(&args[0], std::slice::from_ref(&f));
                self.vector = true;
                if vars.len() == 3 {
                    self.three = true;
                }
                V::Vc(vars.iter().map(|v| diff::derivative(&f, v)).collect())
            }
            E::Apply(op, args) if (op == "proj" || op == "comp") && args.len() == 2 => {
                let a = self.vector(&args[0])?;
                let b = self.vector(&args[1])?;
                let bb = dot(&b, &b);
                if bb.is_zero() {
                    return Err("Can't project onto the zero vector".into());
                }
                if op == "proj" {
                    V::Vc(scale(&div(dot(&a, &b), bb), &b))
                } else {
                    V::S(div(dot(&a, &b), sqrt(bb)))
                }
            }
            E::Apply(f, args) if self.funcs.contains_key(f) => {
                let (params, body) = self.funcs[f].clone();
                if params.len() != args.len() {
                    return Err(format!("{f} takes {} inputs", params.len()));
                }
                let values: Vec<Sym> = args
                    .iter()
                    .map(|a| self.scalar(a))
                    .collect::<Result<_, _>>()?;
                let at = |s: &Sym| super::convert::substitute(s, &params, &values);
                match self.ev(&body)? {
                    V::S(s) => V::S(at(&s)),
                    V::Vc(c) => V::Vc(c.iter().map(at).collect()),
                }
            }
            E::Call(Builtin::Abs, args) if args.len() == 1 => match self.ev(&args[0])? {
                V::Vc(c) => V::S(norm(&c)),
                V::S(s) => V::S(func(Func::Abs, s)),
            },
            E::Neg(a) => match self.ev(a)? {
                V::S(s) => V::S(neg(s)),
                V::Vc(c) => V::Vc(c.into_iter().map(neg).collect()),
            },
            E::Add(a, b) | E::Sub(a, b) => {
                let minus = matches!(e, E::Sub(..));
                let a = self.ev(a)?;
                let b = self.ev(b)?;
                let b = if minus {
                    match b {
                        V::S(s) => V::S(neg(s)),
                        V::Vc(c) => V::Vc(c.into_iter().map(neg).collect()),
                    }
                } else {
                    b
                };
                match (a, b) {
                    (V::S(a), V::S(b)) => V::S(add2(a, b)),
                    (V::Vc(a), V::Vc(b)) => {
                        let len = a.len().max(b.len());
                        let (a, b) = (pad_to(&a, len), pad_to(&b, len));
                        V::Vc(a.into_iter().zip(b).map(|(x, y)| add2(x, y)).collect())
                    }
                    _ => return Err("Can't add a number to a vector".into()),
                }
            }
            E::Mul(a, b) => {
                let a = self.ev(a)?;
                let b = self.ev(b)?;
                match (a, b) {
                    (V::S(a), V::S(b)) => V::S(mul2(a, b)),
                    (V::S(k), V::Vc(v)) | (V::Vc(v), V::S(k)) => V::Vc(scale(&k, &v)),
                    (V::Vc(_), V::Vc(_)) => {
                        return Err(
                            "Multiply vectors with · (the dot product) or × (the cross product)"
                                .into(),
                        )
                    }
                }
            }
            E::Div(a, b) => {
                let a = self.ev(a)?;
                let b = self.scalar(b)?;
                match a {
                    V::S(a) => V::S(div(a, b)),
                    V::Vc(c) => V::Vc(c.into_iter().map(|x| div(x, b.clone())).collect()),
                }
            }
            E::Derivative(v, body) => match self.ev(body)? {
                V::S(s) => V::S(diff::derivative(&s, v)),
                V::Vc(c) => V::Vc(c.iter().map(|s| diff::derivative(s, v)).collect()),
            },
            E::Pow(base, power) => {
                let b = self.ev(base)?;
                match b {
                    V::S(s) => {
                        let p = self.scalar(power)?;
                        V::S(pow(s, p))
                    }
                    V::Vc(_) => return Err("Vectors have no powers: use |v| or v·v".into()),
                }
            }
            other => V::S(to_sym(other, self.defs)?),
        })
    }

    /// A vector field and the letters it is a function of: x, y (and z),
    /// or a named field's own inputs.
    fn field(&mut self, e: &Expr) -> Result<(Vec<Sym>, Vec<String>), String> {
        let c = self.vector(e)?;
        let vars = self.vars_of(e, &c);
        let c = pad_to(&c, vars.len());
        Ok((c, vars))
    }

    fn vars_of(&self, e: &Expr, comps: &[Sym]) -> Vec<String> {
        if let Expr::Var(f) = e {
            if let Some((params, _)) = self.funcs.get(f) {
                if (2..=3).contains(&params.len()) {
                    return params.clone();
                }
            }
        }
        default_vars(comps)
    }
}

/// x and y, with z when a component reads it or there are three.
fn default_vars(comps: &[Sym]) -> Vec<String> {
    let three = comps.len() == 3 || comps.iter().any(|c| c.has("z"));
    if three {
        vec!["x".into(), "y".into(), "z".into()]
    } else {
        vec!["x".into(), "y".into()]
    }
}

/// î, ĵ and k̂ as 0, 1 and 2.
fn unit_index(v: &str) -> Option<usize> {
    let letter = v.strip_suffix(HAT)?;
    ["i", "j", "k"].iter().position(|l| *l == letter)
}

fn pad(v: &[Sym]) -> Vec<Sym> {
    pad_to(v, 3)
}

fn pad_to(v: &[Sym], len: usize) -> Vec<Sym> {
    let mut v = v.to_vec();
    while v.len() < len {
        v.push(n(0));
    }
    v
}

fn scale(k: &Sym, v: &[Sym]) -> Vec<Sym> {
    v.iter().map(|x| mul2(k.clone(), x.clone())).collect()
}

fn dot(a: &[Sym], b: &[Sym]) -> Sym {
    let len = a.len().max(b.len());
    let (a, b) = (pad_to(a, len), pad_to(b, len));
    add(a.into_iter().zip(b).map(|(x, y)| mul2(x, y)).collect())
}

fn cross(a: &[Sym], b: &[Sym]) -> Vec<Sym> {
    let m = |x: &Sym, y: &Sym| mul2(x.clone(), y.clone());
    vec![
        sub(m(&a[1], &b[2]), m(&a[2], &b[1])),
        sub(m(&a[2], &b[0]), m(&a[0], &b[2])),
        sub(m(&a[0], &b[1]), m(&a[1], &b[0])),
    ]
}

fn norm(v: &[Sym]) -> Sym {
    sqrt(tidy_sym(&dot(v, v)))
}

fn divergence(f: &[Sym], vars: &[String]) -> Sym {
    add(f
        .iter()
        .zip(vars)
        .map(|(c, v)| diff::derivative(c, v))
        .collect())
}

/// ∇×F: three components in 3D, and the one (Q_x − P_y) in 2D.
fn curl(f: &[Sym], vars: &[String]) -> Vec<Sym> {
    let d = diff::derivative;
    if vars.len() == 2 {
        return vec![sub(d(&f[1], &vars[0]), d(&f[0], &vars[1]))];
    }
    let (x, y, z) = (&vars[0], &vars[1], &vars[2]);
    vec![
        sub(d(&f[2], y), d(&f[1], z)),
        sub(d(&f[0], z), d(&f[2], x)),
        sub(d(&f[1], x), d(&f[0], y)),
    ]
}

fn laplacian(f: &Sym, vars: &[String]) -> Sym {
    add(vars
        .iter()
        .map(|v| diff::derivative(&diff::derivative(f, v), v))
        .collect())
}

fn tidy_sym(s: &Sym) -> Sym {
    nice(&expand(s))
}

fn tidy_all(v: &[Sym]) -> Vec<Sym> {
    v.iter().map(tidy_sym).collect()
}

// ---- Writing vectors ------------------------------------------------------

fn vec_latex(v: &[Sym], form: Form) -> String {
    let parts: Vec<String> = v.iter().map(latex).collect();
    match form {
        Form::Paren => format!("\\left({}\\right)", parts.join(",")),
        Form::Angle => format!("\\left\\langle {}\\right\\rangle ", parts.join(",")),
        Form::Hat => {
            let units = ["\\hat{i}", "\\hat{j}", "\\hat{k}"];
            let mut out = String::new();
            for (c, u) in v.iter().zip(units) {
                if c.is_zero() {
                    continue;
                }
                let term = if c.is_one() {
                    u.to_owned()
                } else if c.is_int(-1) {
                    format!("-{u}")
                } else if matches!(c, Sym::Add(_)) {
                    format!("\\left({}\\right){u}", latex(c))
                } else {
                    format!("{}{u}", latex(c))
                };
                if !out.is_empty() && !term.starts_with('-') {
                    out.push('+');
                }
                out.push_str(&term);
            }
            if out.is_empty() {
                "\\vec{0}".into()
            } else {
                out
            }
        }
    }
}

/// The vector, with decimals after it when a component isn't a fraction.
fn vec_shown(v: &[Sym], form: Form) -> String {
    let exact = vec_latex(v, form);
    let needs = v
        .iter()
        .any(|c| c.is_constant() && c.as_q().is_none() && c.value().is_finite());
    if !needs || v.iter().any(|c| !c.is_constant()) {
        return exact;
    }
    let decimals: Vec<Sym> = v.iter().map(|c| num_f64(round(c.value()))).collect();
    format!("{exact}\\approx {}", vec_latex(&decimals, Form::Paren))
}

fn round(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn scalar_shown(s: &Sym) -> String {
    super::with_approx(s)
}

/// The answer as a row the graph can draw: a point.
fn vec_row(v: &[Sym]) -> String {
    vec_latex(v, Form::Paren)
}

fn form_of(source: &str) -> Form {
    if source.contains("langle") {
        Form::Angle
    } else if source.contains("\\hat{i}")
        || source.contains("\\hat{j}")
        || source.contains("\\hat{k}")
        || source.contains("\\hat i")
        || source.contains("\\hat j")
        || source.contains("\\hat k")
        || source.contains(&format!("i{HAT}"))
        || source.contains(&format!("j{HAT}"))
        || source.contains(&format!("k{HAT}"))
    {
        Form::Hat
    } else {
        Form::Paren
    }
}

fn choice(op: &str, label: &str) -> Choice {
    Choice {
        op: op.into(),
        label: label.into(),
    }
}

fn report(done: Done, op: &str, choices: Vec<Choice>, st: Steps) -> Report {
    let mut r = Report {
        op: op.into(),
        choices,
        steps: st.into_steps(),
        ..Default::default()
    };
    match done {
        Ok((result, answer)) => {
            r.result = Some(result);
            r.answer = answer;
        }
        Err(e) => r.error = Some(e),
    }
    r
}

fn matrix_latex(rows: &[Vec<Sym>]) -> String {
    let body: Vec<String> = rows
        .iter()
        .map(|r| r.iter().map(latex).collect::<Vec<_>>().join("&"))
        .collect();
    format!("\\begin{{bmatrix}}{}\\end{{bmatrix}}", body.join("\\\\"))
}

fn det(m: &[Vec<Sym>]) -> Option<Sym> {
    let x = |a: &Sym, b: &Sym| mul2(a.clone(), b.clone());
    Some(match m.len() {
        1 => m[0][0].clone(),
        2 => sub(x(&m[0][0], &m[1][1]), x(&m[0][1], &m[1][0])),
        3 => {
            let minor = |r: usize, c: usize| -> Sym {
                let rows: Vec<Vec<Sym>> = (0..3)
                    .filter(|&i| i != r)
                    .map(|i| {
                        (0..3)
                            .filter(|&j| j != c)
                            .map(|j| m[i][j].clone())
                            .collect()
                    })
                    .collect();
                sub(x(&rows[0][0], &rows[1][1]), x(&rows[0][1], &rows[1][0]))
            };
            add(vec![
                x(&m[0][0], &minor(0, 0)),
                neg(x(&m[0][1], &minor(0, 1))),
                x(&m[0][2], &minor(0, 2)),
            ])
        }
        _ => return None,
    })
}

fn names_text(vars: &[String]) -> String {
    vars.iter().map(|v| name(v)).collect::<Vec<_>>().join(",")
}

// ---- Entry ------------------------------------------------------------------

/// Whether vector Solve takes this row: vectors, ∇·, ∇×, ∇², line or
/// flux integrals, or one of its own operations.
pub fn run(source: &str, others: &[String], defs: &Defs, op: Option<&str>) -> Option<Report> {
    let source = prepare(source);
    let source = source.as_str();
    if let Some(r) = integrals(source, others, defs) {
        return Some(r);
    }
    if let Some(r) = jacobian_fraction(source, others, defs) {
        return Some(r);
    }
    if let Some(r) = directional(source, others, defs) {
        return Some(r);
    }
    if let Some((f, constraint)) = lagrange_parts(source) {
        if let Some(r) = lagrange(&f, &constraint, others, defs) {
            return Some(r);
        }
    }
    // f(x, y) = …{x > 0}{y > 0}: critical points and extremes only in
    // that region.
    let extreme_op = matches!(op, Some("critical" | "max" | "min"));
    let (body, region) = split_restrictions(source);
    // With no op chosen, only f(x, y) = …{…} rows: other rows with
    // restrictions are curves and pieces.
    let several = || {
        matches!(
            vparse(&body),
            Ok(Statement::Relation(Expr::Apply(_, ps), Relation::Eq, _)) if ps.len() >= 2
        )
    };
    let region = if extreme_op || (op.is_none() && !region.is_empty() && several()) {
        region
    } else {
        Vec::new()
    };
    let source = if region.is_empty() {
        source
    } else {
        body.as_str()
    };
    let statement = vparse(source).ok()?;
    let mut ctx = Ctx::new(others, defs);
    // F(x, y, z) = … or v⃗ = … defines a vector; work on its right side.
    let (expr, params) = match &statement {
        Statement::Expr(e) => (e.clone(), None),
        Statement::Relation(Expr::Var(_), Relation::Eq, r) => (r.clone(), None),
        Statement::Relation(Expr::Apply(_, ps), Relation::Eq, r) => {
            let names: Option<Vec<String>> = ps
                .iter()
                .map(|p| match p {
                    Expr::Var(v) => Some(v.clone()),
                    _ => None,
                })
                .collect();
            (r.clone(), names)
        }
        _ => return None,
    };
    let form = form_of(source);
    let value = match ctx.ev(&expr) {
        Ok(v) => v,
        Err(e) => {
            if ctx.vector {
                return Some(Report {
                    op: "vcalc".into(),
                    error: Some(e),
                    ..Default::default()
                });
            }
            return None;
        }
    };
    let scalar_op = matches!(
        op,
        Some("laplacian" | "hessian" | "critical" | "lagrange" | "dirderiv" | "max" | "min")
    );
    if !ctx.vector && !scalar_op && region.is_empty() {
        return None;
    }
    match value {
        V::Vc(_) if matches!(op, Some("max" | "min")) => None,
        V::Vc(c) => {
            let c = if ctx.three {
                pad(&c)
            } else if c.len() == 3 && c[2].is_zero() {
                // î and ĵ alone: a vector in the plane.
                c[..2].to_vec()
            } else {
                c
            };
            let vars = params
                .filter(|p| (2..=3).contains(&p.len()))
                .unwrap_or_else(|| default_vars(&c));
            Some(vector_ops(source, &expr, c, &vars, form, op, &mut ctx))
        }
        V::S(s) if ctx.vector && !scalar_op => {
            // a·b, |v|, ∇·F: a number or function from vectors.
            let mut choices = vec![choice("vcalc", "Work it out")];
            if let Expr::Apply(o, args) = &expr {
                if o == DOT && args.len() == 2 {
                    choices.push(choice("angle", "Angle between the vectors"));
                }
            }
            let mut st = Steps::new();
            let done = if op == Some("angle") && choices.len() > 1 {
                angle_op(&expr, &mut ctx, &mut st)
            } else {
                st.push("Start with", source.to_owned());
                explain(&expr, &mut st, &mut ctx, form);
                let s = tidy_sym(&s);
                Ok((scalar_shown(&s), Some(latex(&s))))
            };
            let op = if op == Some("angle") {
                "angle"
            } else {
                "vcalc"
            };
            Some(report(done, op, choices, st))
        }
        V::S(s)
            if matches!(op, Some("critical" | "max" | "min"))
                && !ctx.vector
                && s.names().iter().filter(|n| !is_constant_name(n)).count() == 1 =>
        {
            // One letter: the rest of Solve finds its maximum and minimum.
            None
        }
        V::S(s) => {
            let vars = params.unwrap_or_else(|| {
                let names = s.names();
                let mut vars: Vec<String> = ["x", "y", "z"]
                    .iter()
                    .filter(|v| names.iter().any(|n| n == *v))
                    .map(|v| v.to_string())
                    .collect();
                if vars.len() < 2 {
                    vars = names.into_iter().filter(|n| !is_constant_name(n)).collect();
                }
                vars
            });
            if matches!(op, Some("max" | "min")) && !(2..=3).contains(&vars.len()) {
                return None;
            }
            Some(scalar_ops(source, s, &vars, op, others, defs, &region))
        }
    }
}

/// Whether a report came from vector Solve, whose answers are its own.
pub fn is_vector_op(op: &str) -> bool {
    matches!(
        op,
        "vcalc"
            | "div"
            | "curl"
            | "jacobian"
            | "potential"
            | "laplacian"
            | "norm"
            | "unit"
            | "angle"
            | "polar"
            | "cylindrical"
            | "spherical"
            | "hessian"
            | "critical"
            | "lagrange"
            | "dirderiv"
            | "lineint"
            | "flux"
    )
}

/// The extra choices vector Solve adds for a function of two or three
/// letters, which the rest of Solve also works on.
pub fn scalar_choices(vars: &[String]) -> Vec<Choice> {
    if !(2..=3).contains(&vars.len()) {
        return Vec::new();
    }
    vec![
        choice("laplacian", "Laplacian $\\nabla^{2}f$"),
        choice("hessian", "Hessian matrix"),
        choice("critical", "Critical points (second derivative test)"),
    ]
}
