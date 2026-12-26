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
                        let vars = self.vars_of(&args[0], &[f.clone()]);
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
                let vars = self.vars_of(&args[0], &[f.clone()]);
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
        Some("laplacian" | "hessian" | "critical" | "lagrange" | "dirderiv")
    );
    if !ctx.vector && !scalar_op {
        return None;
    }
    match value {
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
            if op == Some("critical")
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
            Some(scalar_ops(source, s, &vars, op, others, defs))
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

// ---- Vector results ---------------------------------------------------------

fn vector_ops(
    source: &str,
    expr: &Expr,
    c: Vec<Sym>,
    vars: &[String],
    form: Form,
    op: Option<&str>,
    ctx: &mut Ctx,
) -> Report {
    let field = c.iter().any(|s| vars.iter().any(|v| s.has(v)));
    let mut choices = vec![choice("vcalc", "Work it out")];
    if field {
        choices.push(choice("div", "Divergence $\\nabla\\cdot F$"));
        choices.push(choice("curl", "Curl $\\nabla\\times F$"));
        choices.push(choice("jacobian", "Jacobian matrix"));
        choices.push(choice("potential", "Is it conservative? (potential)"));
        choices.push(choice("laplacian", "Laplacian of each component"));
    } else {
        choices.push(choice("norm", "Length $\\left|v\\right|$"));
        choices.push(choice("unit", "Unit vector"));
        if c.len() == 2 {
            choices.push(choice("polar", "Polar coordinates"));
        } else {
            choices.push(choice("cylindrical", "Cylindrical coordinates"));
            choices.push(choice("spherical", "Spherical coordinates"));
        }
    }
    if let Expr::Apply(o, args) = expr {
        if (o == DOT || o == CROSS) && args.len() == 2 {
            choices.insert(1, choice("angle", "Angle between the vectors"));
        }
    }
    let op = op
        .filter(|o| choices.iter().any(|c| c.op == *o))
        .unwrap_or("vcalc");
    let mut st = Steps::new();
    let done = match op {
        "div" => {
            field_steps("div", &c, vars, &mut st);
            let d = tidy_sym(&divergence(&pad_to(&c, vars.len()), vars));
            Ok((format!("\\nabla\\cdot F={}", latex(&d)), Some(latex(&d))))
        }
        "curl" => {
            field_steps("curl", &c, vars, &mut st);
            let k = tidy_all(&curl(&pad_to(&c, vars.len()), vars));
            if k.len() == 1 {
                Ok((
                    format!("\\nabla\\times F={}", latex(&k[0])),
                    Some(latex(&k[0])),
                ))
            } else {
                Ok((
                    format!("\\nabla\\times F={}", vec_latex(&k, form)),
                    Some(vec_row(&k)),
                ))
            }
        }
        "jacobian" => {
            let f = pad_to(&c, vars.len());
            let rows: Vec<Vec<Sym>> = f
                .iter()
                .map(|c| {
                    vars.iter()
                        .map(|v| tidy_sym(&diff::derivative(c, v)))
                        .collect()
                })
                .collect();
            st.push(
                format!(
                    "Each row holds one component's partial derivatives in ${}$",
                    names_text(vars)
                ),
                format!("J={}", matrix_latex(&rows)),
            );
            match (rows.len() == vars.len()).then(|| det(&rows)).flatten() {
                Some(d) => {
                    let d = tidy_sym(&d);
                    st.push("Its determinant", format!("\\det J={}", latex(&d)));
                    Ok((
                        format!("J={},\\ \\det J={}", matrix_latex(&rows), latex(&d)),
                        None,
                    ))
                }
                None => Ok((format!("J={}", matrix_latex(&rows)), None)),
            }
        }
        "potential" => potential_op(&c, vars, &mut st).map(|(r, a)| (r, Some(a))),
        "laplacian" => {
            let l: Vec<Sym> = c.iter().map(|f| tidy_sym(&laplacian(f, vars))).collect();
            st.push(
                "Take the Laplacian of each component",
                format!("\\nabla^{{2}}F={}", vec_latex(&l, form)),
            );
            Ok((
                format!("\\nabla^{{2}}F={}", vec_latex(&l, form)),
                Some(vec_row(&l)),
            ))
        }
        "norm" => {
            let sq = tidy_sym(&dot(&c, &c));
            st.push(
                "The length is the square root of the sum of the squares",
                format!("\\left|v\\right|=\\sqrt{{{}}}", latex(&sq)),
            );
            let l = tidy_sym(&sqrt(sq));
            Ok((
                format!("\\left|v\\right|={}", scalar_shown(&l)),
                Some(latex(&l)),
            ))
        }
        "unit" => {
            let l = tidy_sym(&norm(&c));
            if l.is_zero() {
                return report(
                    Err("The zero vector has no direction".into()),
                    op,
                    choices,
                    st,
                );
            }
            st.push(
                "Divide by the length",
                format!("\\left|v\\right|={}", latex(&l)),
            );
            let u = tidy_all(&scale(&div(n(1), l), &c));
            Ok((
                format!("\\hat{{v}}={}", vec_shown(&u, form)),
                Some(vec_row(&u)),
            ))
        }
        "angle" => angle_op(expr, ctx, &mut st),
        "polar" | "cylindrical" | "spherical" => coords_op(&c, op, &mut st),
        _ => vcalc(source, expr, &c, form, &mut st, ctx),
    };
    report(done, op, choices, st)
}

fn vcalc(source: &str, expr: &Expr, c: &[Sym], form: Form, st: &mut Steps, ctx: &mut Ctx) -> Done {
    st.push("Start with", source.to_owned());
    explain(expr, st, ctx, form);
    let c = tidy_all(c);
    Ok((vec_shown(&c, form), Some(vec_row(&c))))
}

/// A line of working for the top operation: the formula it uses.
fn explain(expr: &Expr, st: &mut Steps, ctx: &mut Ctx, form: Form) {
    if let Expr::Call(Builtin::Abs, args) = expr {
        if let Some(Ok(v)) = args.first().map(|a| ctx.vector(a)) {
            let v = tidy_all(&v);
            st.push(
                "The length is the square root of the sum of the squares",
                format!(
                    "\\sqrt{{{}}}",
                    v.iter()
                        .map(|c| format!("{}^{{2}}", paren(c)))
                        .collect::<Vec<_>>()
                        .join("+")
                ),
            );
        }
        return;
    }
    // ∇f: a point of partial derivatives.
    let comps: Vec<&Expr> = match expr {
        Expr::Point(a, b) => vec![a.as_ref(), b.as_ref()],
        Expr::Point3(a, b, c) => vec![a.as_ref(), b.as_ref(), c.as_ref()],
        _ => Vec::new(),
    };
    let parts: Option<Vec<(&String, &Expr)>> = (!comps.is_empty())
        .then(|| {
            comps
                .iter()
                .map(|e| match e {
                    Expr::Derivative(v, body) => Some((v, body.as_ref())),
                    _ => None,
                })
                .collect()
        })
        .flatten();
    if let Some(parts) = parts {
        if let Ok(V::S(f)) = ctx.ev(parts[0].1) {
            st.push(
                "The gradient holds the partial derivative in each letter",
                format!("f={}", latex(&f)),
            );
            for (v, _) in &parts {
                let mut inner = Steps::new();
                let d = diff::derivative_steps(&f, v, &mut inner);
                st.push(
                    format!("Partial derivative in ${}$", name(v)),
                    format!(
                        "\\frac{{\\partial f}}{{\\partial {}}}={}",
                        name(v),
                        latex(&tidy_sym(&d))
                    ),
                );
            }
        }
        return;
    }
    let Expr::Apply(op, args) = expr else {
        return;
    };
    if (op == "div" || op == "curl") && args.len() == 1 {
        if let Ok((f, vars)) = ctx.field(&args[0]) {
            field_steps(op, &f, &vars, st);
        }
        return;
    }
    if op == LAPLACIAN && args.len() == 1 {
        if let Ok(V::S(f)) = ctx.ev(&args[0]) {
            let vars = ctx.vars_of(&args[0], std::slice::from_ref(&f));
            st.push(
                "The Laplacian adds the second partial derivatives",
                vars.iter()
                    .map(|v| tidy_sym(&diff::derivative(&diff::derivative(&f, v), v)))
                    .map(|d| paren(&d))
                    .collect::<Vec<_>>()
                    .join("+"),
            );
        }
        return;
    }
    let two = |ctx: &mut Ctx| -> Option<(Vec<Sym>, Vec<Sym>)> {
        let a = ctx.vector(args.first()?).ok()?;
        let b = ctx.vector(args.get(1)?).ok()?;
        Some((tidy_all(&a), tidy_all(&b)))
    };
    if op == CROSS {
        if let Some((a, b)) = two(ctx) {
            let (a, b) = (pad(&a), pad(&b));
            let m = |x: &Sym, y: &Sym| format!("{}\\cdot {}", paren(x), paren(y));
            st.push(
                "The cross product: each component is a 2×2 determinant of the other two",
                format!(
                    "\\left({}-{},\\ {}-{},\\ {}-{}\\right)",
                    m(&a[1], &b[2]),
                    m(&a[2], &b[1]),
                    m(&a[2], &b[0]),
                    m(&a[0], &b[2]),
                    m(&a[0], &b[1]),
                    m(&a[1], &b[0])
                ),
            );
        }
    } else if op == DOT {
        if let Some((a, b)) = two(ctx) {
            let len = a.len().max(b.len());
            let (a, b) = (pad_to(&a, len), pad_to(&b, len));
            st.push(
                "The dot product multiplies matching components and adds",
                a.iter()
                    .zip(&b)
                    .map(|(x, y)| format!("{}\\cdot {}", paren(x), paren(y)))
                    .collect::<Vec<_>>()
                    .join("+"),
            );
        }
    } else if op == "proj" {
        if let Some((a, b)) = two(ctx) {
            let ab = tidy_sym(&dot(&a, &b));
            let bb = tidy_sym(&dot(&b, &b));
            st.push(
                "Project with (a·b / b·b) b",
                format!(
                    "\\operatorname{{proj}}_{{b}}a=\\frac{{{}}}{{{}}}{}",
                    latex(&ab),
                    latex(&bb),
                    vec_latex(&b, form)
                ),
            );
        }
    } else if op == "comp" {
        if let Some((a, b)) = two(ctx) {
            let ab = tidy_sym(&dot(&a, &b));
            let bl = tidy_sym(&norm(&b));
            st.push(
                "The scalar component is a·b / |b|",
                format!(
                    "\\operatorname{{comp}}_{{b}}a=\\frac{{{}}}{{{}}}",
                    latex(&ab),
                    latex(&bl)
                ),
            );
        }
    }
}

/// The working for ∇·F or ∇×F: the formula, then each partial derivative.
fn field_steps(op: &str, f: &[Sym], vars: &[String], st: &mut Steps) {
    let f = pad_to(f, vars.len());
    let d = |c: &Sym, v: &str| tidy_sym(&diff::derivative(c, v));
    if op == "div" {
        st.push(
            "The divergence adds the partial derivative of each component in its own letter",
            format!(
                "\\nabla\\cdot F={}",
                f.iter()
                    .zip(vars)
                    .map(|(c, v)| format!(
                        "\\frac{{\\partial}}{{\\partial {}}}\\left[{}\\right]",
                        name(v),
                        latex(c)
                    ))
                    .collect::<Vec<_>>()
                    .join("+")
            ),
        );
        st.push(
            "Differentiate each component",
            f.iter()
                .zip(vars)
                .map(|(c, v)| paren(&d(c, v)))
                .collect::<Vec<_>>()
                .join("+"),
        );
        return;
    }
    if vars.len() == 2 {
        st.push(
            "In the plane the curl is the one number Q_x − P_y",
            format!(
                "{}-{}",
                paren(&d(&f[1], &vars[0])),
                paren(&d(&f[0], &vars[1]))
            ),
        );
        return;
    }
    let (x, y, z) = (&vars[0], &vars[1], &vars[2]);
    st.push(
        "The curl is the determinant with î, ĵ, k̂ on top, the partial derivatives in the middle and F below",
        format!(
            "\\nabla\\times F=\\left(R_{{{y}}}-Q_{{{z}}},P_{{{z}}}-R_{{{x}}},Q_{{{x}}}-P_{{{y}}}\\right)",
            x = name(x),
            y = name(y),
            z = name(z)
        ),
    );
    st.push(
        "Take the partial derivatives",
        format!(
            "\\left({}-{},{}-{},{}-{}\\right)",
            paren(&d(&f[2], y)),
            paren(&d(&f[1], z)),
            paren(&d(&f[0], z)),
            paren(&d(&f[2], x)),
            paren(&d(&f[1], x)),
            paren(&d(&f[0], y))
        ),
    );
}

fn paren(s: &Sym) -> String {
    if matches!(s, Sym::Add(_)) || s.is_negative() {
        format!("\\left({}\\right)", latex(s))
    } else {
        latex(s)
    }
}

fn angle_op(expr: &Expr, ctx: &mut Ctx, st: &mut Steps) -> Done {
    let Expr::Apply(_, args) = expr else {
        return Err("Type two vectors with · between them".into());
    };
    let a = tidy_all(&ctx.vector(&args[0])?);
    let b = tidy_all(&ctx.vector(&args[1])?);
    let ab = tidy_sym(&dot(&a, &b));
    let la = tidy_sym(&norm(&a));
    let lb = tidy_sym(&norm(&b));
    if la.is_zero() || lb.is_zero() {
        return Err("The zero vector makes no angle".into());
    }
    st.push(
        "The angle comes from a·b = |a||b|cos θ",
        format!(
            "\\cos\\theta=\\frac{{{}}}{{{}\\cdot {}}}",
            latex(&ab),
            paren(&la),
            paren(&lb)
        ),
    );
    let cos = tidy_sym(&div(ab, mul2(la, lb)));
    let theta = tidy_sym(&func(Func::Acos, cos.clone()));
    let deg = theta.value().to_degrees();
    Ok((
        format!(
            "\\theta={}\\approx {}^{{\\circ}}",
            super::with_approx(&theta),
            (deg * 100.0).round() / 100.0
        ),
        Some(latex(&theta)),
    ))
}

fn atan2_exact(x: &Sym, y: &Sym) -> Sym {
    let t = y.value().atan2(x.value());
    for d in [1, 2, 3, 4, 6, 12] {
        let k = t / std::f64::consts::PI * d as f64;
        if (k - k.round()).abs() < 1e-9 {
            return mul2(frac(k.round() as i128, d), pi());
        }
    }
    if x.value() > 0.0 {
        tidy_sym(&func(Func::Atan, div(y.clone(), x.clone())))
    } else {
        num_f64(t)
    }
}

fn coords_op(c: &[Sym], op: &str, st: &mut Steps) -> Done {
    let (x, y) = (c[0].clone(), c[1].clone());
    let r = tidy_sym(&sqrt(add2(powi(x.clone(), 2), powi(y.clone(), 2))));
    let theta = atan2_exact(&x, &y);
    st.push(
        if c.len() == 2 {
            "The distance from the origin and the angle from the positive x-axis"
        } else {
            "The distance from the z-axis and the angle around it"
        },
        format!(
            "r=\\sqrt{{x^{{2}}+y^{{2}}}}={},\\ \\theta={}",
            latex(&r),
            latex(&theta)
        ),
    );
    match op {
        "polar" => Ok((
            format!(
                "\\left(r,\\theta\\right)=\\left({},{}\\right)",
                latex(&r),
                latex(&theta)
            ),
            None,
        )),
        "cylindrical" => Ok((
            format!(
                "\\left(r,\\theta,z\\right)=\\left({},{},{}\\right)",
                latex(&r),
                latex(&theta),
                latex(&c[2])
            ),
            None,
        )),
        _ => {
            let z = c[2].clone();
            let rho = tidy_sym(&sqrt(add2(powi(r.clone(), 2), powi(z.clone(), 2))));
            if rho.is_zero() {
                return Ok((
                    "\\left(\\rho,\\phi,\\theta\\right)=\\left(0,0,0\\right)".into(),
                    None,
                ));
            }
            let phi = atan2_exact(&z, &r);
            st.push(
                "The distance from the origin and the angle down from the z-axis",
                format!(
                    "\\rho=\\sqrt{{x^{{2}}+y^{{2}}+z^{{2}}}}={},\\ \\phi=\\arccos\\frac{{z}}{{\\rho}}={}",
                    latex(&rho),
                    latex(&phi)
                ),
            );
            Ok((
                format!(
                    "\\left(\\rho,\\phi,\\theta\\right)=\\left({},{},{}\\right)",
                    latex(&rho),
                    latex(&phi),
                    latex(&theta)
                ),
                None,
            ))
        }
    }
}

/// φ with ∇φ = F, found one letter at a time, or why there is none.
fn potential(c: &[Sym], vars: &[String], st: &mut Steps) -> Result<Option<Sym>, String> {
    let f = pad_to(c, vars.len());
    let k = curl(&f, vars);
    if !k.iter().all(|s| tidy::same(&tidy_sym(s), &n(0))) {
        return Ok(None);
    }
    let mut phi = n(0);
    for (i, v) in vars.iter().enumerate() {
        // What is still missing in this letter's component.
        let rest = tidy_sym(&sub(f[i].clone(), diff::derivative(&phi, v)));
        if rest.is_zero() {
            continue;
        }
        if vars[..i].iter().any(|u| rest.has(u)) {
            return Err("Solve couldn't integrate this field back to a potential".into());
        }
        let g = integrate::antiderivative(&rest, v, &mut Steps::quiet())
            .ok_or("Solve couldn't integrate this field back to a potential")?;
        st.push(
            format!("Integrate in ${}$ what is still missing", name(v)),
            format!(
                "\\int {}\\ d{}={}",
                paren(&rest),
                name(v),
                latex(&tidy_sym(&g))
            ),
        );
        phi = add2(phi, g);
    }
    let phi = tidy_sym(&phi);
    // Never give a potential whose gradient isn't F.
    for (i, v) in vars.iter().enumerate() {
        if !tidy::same(&diff::derivative(&phi, v), &f[i]) {
            return Err("Solve couldn't integrate this field back to a potential".into());
        }
    }
    Ok(Some(phi))
}

fn potential_op(c: &[Sym], vars: &[String], st: &mut Steps) -> Result<(String, String), String> {
    let f = pad_to(c, vars.len());
    let k = tidy_all(&curl(&f, vars));
    st.push(
        "A field is conservative when its curl is zero (on a simply connected region)",
        if k.len() == 1 {
            format!("Q_{{x}}-P_{{y}}={}", latex(&k[0]))
        } else {
            format!("\\nabla\\times F={}", vec_latex(&k, Form::Paren))
        },
    );
    match potential(c, vars, st)? {
        None => Ok((
            "\\text{not conservative:}\\ \\nabla\\times F\\ne 0".into(),
            "0".into(),
        )),
        Some(phi) => {
            st.push("Check: the gradient of φ is F", format!("\\nabla\\phi=F"));
            Ok((
                format!(
                    "\\text{{conservative,}}\\ \\phi\\left({}\\right)={}+C",
                    names_text(vars),
                    latex(&phi)
                ),
                latex(&phi),
            ))
        }
    }
}

// ---- Scalar functions of several letters ------------------------------------

fn scalar_ops(
    source: &str,
    f: Sym,
    vars: &[String],
    op: Option<&str>,
    others: &[String],
    defs: &Defs,
) -> Report {
    let mut choices = vec![choice("vcalc", "Work it out")];
    choices.extend(scalar_choices(vars));
    let op = op.unwrap_or("vcalc");
    let mut st = Steps::new();
    let done = match op {
        "laplacian" => {
            let parts: Vec<Sym> = vars
                .iter()
                .map(|v| tidy_sym(&diff::derivative(&diff::derivative(&f, v), v)))
                .collect();
            st.push(
                "The Laplacian adds the second partial derivatives",
                format!(
                    "\\nabla^{{2}}f={}",
                    vars.iter()
                        .map(|v| format!("f_{{{0}{0}}}", name(v)))
                        .collect::<Vec<_>>()
                        .join("+")
                ),
            );
            st.push(
                "Differentiate twice in each letter",
                format!(
                    "\\nabla^{{2}}f={}",
                    parts.iter().map(latex).collect::<Vec<_>>().join("+")
                ),
            );
            let l = tidy_sym(&add(parts));
            Ok((format!("\\nabla^{{2}}f={}", latex(&l)), Some(latex(&l))))
        }
        "hessian" => {
            let h = hessian(&f, vars);
            st.push(
                "Each entry is a second partial derivative, f in row letter then column letter",
                format!("H={}", matrix_latex(&h)),
            );
            let d = det(&h).map(|d| tidy_sym(&d));
            match d {
                Some(d) => {
                    st.push("Its determinant", format!("\\det H={}", latex(&d)));
                    Ok((
                        format!("H={},\\ \\det H={}", matrix_latex(&h), latex(&d)),
                        None,
                    ))
                }
                None => Ok((format!("H={}", matrix_latex(&h)), None)),
            }
        }
        "critical" => critical(&f, vars, &mut st),
        "lagrange" => {
            // A constraint on another row: g(x, y) = c.
            let constraint = others.iter().find_map(|o| {
                let (body, _) = split_restrictions(o);
                match crate::parse(&body).ok()? {
                    Statement::Relation(l, Relation::Eq, r) => {
                        let g = sub(to_sym(&l, defs).ok()?, to_sym(&r, defs).ok()?);
                        g.names()
                            .iter()
                            .all(|n| vars.contains(n) || is_constant_name(n))
                            .then_some(g)
                    }
                    _ => None,
                }
            });
            match constraint {
                Some(g) => lagrange_solve(&f, &g, vars, &mut st),
                None => Err("Lagrange multipliers need a constraint: type it as f, g = c, like xy, x^2+y^2=1".into()),
            }
        }
        _ => {
            st.push("Start with", source.to_owned());
            let s = tidy_sym(&f);
            Ok((scalar_shown(&s), Some(latex(&s))))
        }
    };
    report(done, op, choices, st)
}

fn hessian(f: &Sym, vars: &[String]) -> Vec<Vec<Sym>> {
    vars.iter()
        .map(|a| {
            let fa = diff::derivative(f, a);
            vars.iter()
                .map(|b| tidy_sym(&diff::derivative(&fa, b)))
                .collect()
        })
        .collect()
}

/// Points where ∇f = 0, each classified by the second derivative test.
fn critical(f: &Sym, vars: &[String], st: &mut Steps) -> Done {
    if let [v] = vars {
        return super::extrema::extrema(f, v, "f", super::extrema::Want::Both, st);
    }
    let grad: Vec<Sym> = vars
        .iter()
        .map(|v| tidy_sym(&diff::derivative(f, v)))
        .collect();
    st.push(
        "Critical points are where every partial derivative is zero",
        grad.iter()
            .map(|g| format!("{}=0", latex(g)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let points = roots_of(&grad, vars, &[]);
    if points.is_empty() {
        return Ok(("\\text{no critical points found}".into(), None));
    }
    let h = hessian(f, vars);
    st.push("The Hessian matrix", format!("H={}", matrix_latex(&h)));
    let mut lines = Vec::new();
    for p in &points {
        let at = |s: &Sym| -> Sym {
            let mut s = s.clone();
            for (v, x) in vars.iter().zip(p) {
                s = s.subs_var(v, x);
            }
            tidy_sym(&s)
        };
        let hp: Vec<Vec<Sym>> = h.iter().map(|r| r.iter().map(at).collect()).collect();
        let kind = classify(&hp);
        let fp = at(f);
        let shown = vec_latex(p, Form::Paren);
        st.push(
            format!("At ${shown}$ the Hessian is ${}$", matrix_latex(&hp)),
            format!("\\text{{{kind}}},\\ f={}", latex(&fp)),
        );
        lines.push(format!("{shown}\\ \\text{{{kind}}}"));
    }
    Ok((lines.join(",\\ "), None))
}

/// The second derivative test from the Hessian at a point.
fn classify(h: &[Vec<Sym>]) -> &'static str {
    let v = |s: &Sym| s.value();
    let d1 = v(&h[0][0]);
    let d2 = det(&h[..2].iter().map(|r| r[..2].to_vec()).collect::<Vec<_>>())
        .map(|d| d.value())
        .unwrap_or(f64::NAN);
    if h.len() == 2 {
        return if d2 > 1e-12 && d1 > 0.0 {
            "local minimum"
        } else if d2 > 1e-12 && d1 < 0.0 {
            "local maximum"
        } else if d2 < -1e-12 {
            "saddle point"
        } else {
            "test fails"
        };
    }
    let d3 = det(h).map(|d| d.value()).unwrap_or(f64::NAN);
    if d1 > 0.0 && d2 > 1e-12 && d3 > 1e-12 {
        "local minimum"
    } else if d1 < 0.0 && d2 > 1e-12 && d3 < -1e-12 {
        "local maximum"
    } else if d3.abs() > 1e-12 {
        "saddle point"
    } else {
        "test fails"
    }
}

/// Exact-looking roots of a system: Newton's method from a grid of starts,
/// each answer made exact where it can be, and kept only if it checks.
pub(super) fn roots_of(eqs: &[Sym], vars: &[String], extra: &[String]) -> Vec<Vec<Sym>> {
    let all: Vec<String> = vars.iter().chain(extra).cloned().collect();
    let k = all.len();
    let jac: Vec<Vec<Sym>> = eqs
        .iter()
        .map(|e| all.iter().map(|v| diff::derivative(e, v)).collect())
        .collect();
    let eval = |s: &Sym, x: &[f64]| s.eval(&|n| all.iter().position(|v| v == n).map(|i| x[i]));
    let mut found: Vec<Vec<f64>> = Vec::new();
    let seeds = [-2.3, -1.1, -0.4, 0.3, 0.9, 1.7, 2.9];
    let mut starts: Vec<Vec<f64>> = vec![vec![]];
    for _ in 0..k {
        starts = starts
            .into_iter()
            .flat_map(|s| {
                seeds.iter().map(move |&v| {
                    let mut s = s.clone();
                    s.push(v);
                    s
                })
            })
            .collect();
    }
    let starts: Vec<Vec<f64>> = starts.into_iter().take(3000).collect();
    for mut x in starts {
        let mut ok = false;
        for _ in 0..60 {
            let fx: Vec<f64> = eqs.iter().map(|e| eval(e, &x)).collect();
            if fx.iter().any(|v| !v.is_finite()) {
                break;
            }
            if fx.iter().all(|v| v.abs() < 1e-12) {
                ok = true;
                break;
            }
            let j: Vec<Vec<f64>> = jac
                .iter()
                .map(|r| r.iter().map(|s| eval(s, &x)).collect())
                .collect();
            let Some(step) = solve_linear(j, fx) else {
                break;
            };
            for (xi, si) in x.iter_mut().zip(step) {
                *xi -= si;
            }
        }
        if !ok {
            let fx: Vec<f64> = eqs.iter().map(|e| eval(e, &x)).collect();
            ok = fx.iter().all(|v| v.abs() < 1e-9);
        }
        if ok
            && !found
                .iter()
                .any(|p| p.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-6))
        {
            found.push(x);
        }
        if found.len() > 12 {
            break;
        }
    }
    found.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    found
        .into_iter()
        .map(|p| p.iter().take(vars.len()).map(|&v| exact(v)).collect())
        .collect()
}

/// A number as an exact value when one is close enough.
pub(super) fn exact(v: f64) -> Sym {
    if v.abs() < 1e-10 {
        return n(0);
    }
    if let Some(q) = Q::from_f64(v) {
        if (q.to_f64() - v).abs() < 1e-9 && q.d <= 1000 {
            return Sym::Num(q);
        }
    }
    match identify(v) {
        Some(s) if (s.value() - v).abs() < 1e-9 => s,
        _ => num_f64(v),
    }
}

fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let k = b.len();
    for c in 0..k {
        let p = (c..k).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in 0..k {
            if r != c {
                let m = a[r][c] / a[c][c];
                for j in c..k {
                    a[r][j] -= m * a[c][j];
                }
                b[r] -= m * b[c];
            }
        }
    }
    Some((0..k).map(|i| b[i] / a[i][i]).collect())
}

// ---- Lagrange multipliers -----------------------------------------------------

/// `f, g = c` typed in one row.
fn lagrange_parts(source: &str) -> Option<(String, String)> {
    let mut depth = 0i32;
    let bytes = source.as_bytes();
    let mut at = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'{' | b'[' => depth += 1,
            b')' | b'}' | b']' => depth -= 1,
            b',' if depth == 0 => {
                at = Some(i);
                break;
            }
            _ => {}
        }
    }
    let at = at?;
    let (f, g) = (&source[..at], source[at + 1..].trim_start_matches("\\ "));
    if f.contains('=') || !g.contains('=') || g.contains("\\in") {
        return None;
    }
    Some((f.trim().to_owned(), g.trim().to_owned()))
}

fn lagrange(f: &str, g: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let Ok(Statement::Expr(fe)) = crate::parse(f) else {
        return None;
    };
    let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(g) else {
        return None;
    };
    let _ = others;
    let f = to_sym(&fe, defs).ok()?;
    let g = sub(to_sym(&l, defs).ok()?, to_sym(&r, defs).ok()?);
    let mut vars: Vec<String> = Vec::new();
    for n in f.names().into_iter().chain(g.names()) {
        if !is_constant_name(&n) && !vars.contains(&n) {
            vars.push(n);
        }
    }
    vars.sort_by_key(|v| match v.as_str() {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => 3,
    });
    if !(2..=3).contains(&vars.len()) {
        return None;
    }
    let mut st = Steps::new();
    let done = lagrange_solve(&f, &g, &vars, &mut st);
    Some(report(
        done,
        "lagrange",
        vec![choice("lagrange", "Lagrange multipliers")],
        st,
    ))
}

fn lagrange_solve(f: &Sym, g: &Sym, vars: &[String], st: &mut Steps) -> Done {
    let lambda = "lambda".to_string();
    let grad = |s: &Sym| -> Vec<Sym> {
        vars.iter()
            .map(|v| tidy_sym(&diff::derivative(s, v)))
            .collect()
    };
    let (gf, gg) = (grad(f), grad(g));
    st.push(
        "At an extreme point on the constraint, ∇f is a multiple of ∇g",
        format!("\\nabla f=\\lambda\\nabla g,\\ {}=0", latex(&tidy_sym(g))),
    );
    let mut eqs: Vec<Sym> = gf
        .iter()
        .zip(&gg)
        .map(|(a, b)| sub(a.clone(), mul2(var(&lambda), b.clone())))
        .collect();
    for ((a, b), v) in gf.iter().zip(&gg).zip(vars) {
        st.push(
            format!("The ${}$ parts", name(v)),
            format!("{}={}", latex(a), latex(&mul2(var("lambda"), b.clone()))),
        );
    }
    eqs.push(g.clone());
    let points = roots_of(&eqs, vars, std::slice::from_ref(&lambda));
    if points.is_empty() {
        return Err("Solve found no points where ∇f = λ∇g on the constraint".into());
    }
    let mut values: Vec<(Vec<Sym>, Sym)> = Vec::new();
    for p in points {
        let mut v = f.clone();
        for (x, at) in vars.iter().zip(&p) {
            v = v.subs_var(x, at);
        }
        let v = tidy_sym(&v);
        let v = if v.is_constant() && v.as_q().is_none() {
            exact(v.value())
        } else {
            v
        };
        st.push(
            format!("At ${}$", vec_latex(&p, Form::Paren)),
            format!("f={}", super::with_approx(&v)),
        );
        values.push((p, v));
    }
    let max = values
        .iter()
        .map(|(_, v)| v.value())
        .fold(f64::NEG_INFINITY, f64::max);
    let min = values
        .iter()
        .map(|(_, v)| v.value())
        .fold(f64::INFINITY, f64::min);
    let at = |target: f64| -> String {
        values
            .iter()
            .filter(|(_, v)| (v.value() - target).abs() < 1e-9)
            .map(|(p, _)| vec_latex(p, Form::Paren))
            .collect::<Vec<_>>()
            .join(",")
    };
    let value_of = |target: f64| -> String {
        let s = &values
            .iter()
            .find(|(_, v)| (v.value() - target).abs() < 1e-9)
            .unwrap()
            .1;
        latex(s)
    };
    if (max - min).abs() < 1e-9 {
        return Ok((
            format!(
                "f={}\\ \\text{{at}}\\ {}\\text{{, the only value where}}\\ \\nabla f=\\lambda\\nabla g",
                value_of(max),
                at(max)
            ),
            None,
        ));
    }
    Ok((
        format!(
            "\\max f={}\\ \\text{{at}}\\ {},\\ \\min f={}\\ \\text{{at}}\\ {}",
            value_of(max),
            at(max),
            value_of(min),
            at(min)
        ),
        None,
    ))
}

// ---- Jacobians of a change of coordinates -----------------------------------

/// `\frac{\partial(x,y)}{\partial(r,\theta)}`, with x and y from other rows
/// or the usual polar, cylindrical or spherical formulas.
fn jacobian_fraction(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let s: String = source
        .replace("\\left", "")
        .replace("\\right", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let rest = s.strip_prefix("\\frac{\\partial(")?;
    let (top, rest) = rest.split_once(")}{\\partial(")?;
    let bottom = rest.strip_suffix(")}")?;
    let read = |list: &str| -> Option<Vec<String>> {
        list.split(',')
            .map(|p| match crate::parse(p).ok()? {
                Statement::Expr(Expr::Var(v)) => Some(v),
                _ => None,
            })
            .collect()
    };
    let (top, bottom) = (read(top)?, read(bottom)?);
    if top.len() != bottom.len() || !(2..=3).contains(&top.len()) {
        return None;
    }
    let mut st = Steps::new();
    let ctx = Ctx::new(others, defs);
    let standard = |v: &str| -> Option<Sym> {
        let b: Vec<&str> = bottom.iter().map(String::as_str).collect();
        let (r, t) = (var("r"), var("theta"));
        let cos = |a: Sym| func(Func::Cos, a);
        let sin = |a: Sym| func(Func::Sin, a);
        Some(match (b.as_slice(), v) {
            (["r", "theta"] | ["r", "theta", "z"], "x") => mul2(r, cos(t)),
            (["r", "theta"] | ["r", "theta", "z"], "y") => mul2(r, sin(t)),
            (["r", "theta", "z"], "z") => var("z"),
            (["rho", "phi", "theta"], "x") => mul(vec![var("rho"), sin(var("phi")), cos(t)]),
            (["rho", "phi", "theta"], "y") => mul(vec![var("rho"), sin(var("phi")), sin(t)]),
            (["rho", "phi", "theta"], "z") => mul2(var("rho"), cos(var("phi"))),
            _ => return None,
        })
    };
    let mut maps = Vec::new();
    for v in &top {
        let m = match ctx.values.get(v) {
            Some(e) => to_sym(e, defs).ok()?,
            None => standard(v)?,
        };
        maps.push(m);
    }
    st.push(
        "The change of coordinates",
        top.iter()
            .zip(&maps)
            .map(|(v, m)| format!("{}={}", name(v), latex(m)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let rows: Vec<Vec<Sym>> = maps
        .iter()
        .map(|m| {
            bottom
                .iter()
                .map(|b| tidy_sym(&diff::derivative(m, b)))
                .collect()
        })
        .collect();
    st.push(
        "Each row holds one new letter's partial derivatives",
        matrix_latex(&rows),
    );
    let d = tidy_sym(&det(&rows)?);
    let d = simplify_trig(&d);
    st.push("Take the determinant", latex(&d));
    Some(report(
        Ok((
            format!(
                "\\frac{{\\partial\\left({}\\right)}}{{\\partial\\left({}\\right)}}={}",
                names_text(&top),
                names_text(&bottom),
                latex(&d)
            ),
            Some(latex(&d)),
        )),
        "jacobian",
        vec![choice("jacobian", "Jacobian determinant")],
        st,
    ))
}

/// sin² + cos² = 1 where it makes the answer shorter.
fn simplify_trig(s: &Sym) -> Sym {
    let mut best = s.clone();
    for a in ["theta", "phi"] {
        let c2 = powi(func(Func::Cos, var(a)), 2);
        let s2 = powi(func(Func::Sin, var(a)), 2);
        let swapped = tidy_sym(&replace_power(&best, &c2, &sub(n(1), s2.clone())));
        if latex(&swapped).len() < latex(&best).len() && tidy::same(&swapped, s) {
            best = swapped;
        }
        let swapped = tidy_sym(&replace_power(&best, &s2, &sub(n(1), c2)));
        if latex(&swapped).len() < latex(&best).len() && tidy::same(&swapped, s) {
            best = swapped;
        }
    }
    best
}

// ---- Directional derivatives --------------------------------------------------

/// `D_{\vec u} f` or `D_{u} f(1, 2)`: ∇f · û, at a point when one is given.
fn directional(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let rest = source.trim().strip_prefix("D_")?;
    let (sub_text, body) = if let Some(r) = rest.strip_prefix('{') {
        let mut depth = 1;
        let mut end = None;
        for (i, ch) in r.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        (r[..end].to_owned(), r[end + 1..].to_owned())
    } else {
        let mut chars = rest.chars();
        let c = chars.next()?;
        (c.to_string(), chars.as_str().to_owned())
    };
    let mut ctx = Ctx::new(others, defs);
    let u = match vparse(&sub_text).ok()? {
        Statement::Expr(e) => ctx.vector(&e).ok()?,
        _ => return None,
    };
    let body_e = match vparse(body.trim()).ok()? {
        Statement::Expr(e) => e,
        _ => return None,
    };
    // f(1, 2): f at a point.
    let (f, point, vars) = match &body_e {
        Expr::Apply(name, args) if ctx.funcs.contains_key(name) => {
            let (params, fbody) = ctx.funcs[name].clone();
            let f = ctx.scalar(&fbody).ok()?;
            let at: Option<Vec<Sym>> = args.iter().map(|a| ctx.scalar(a).ok()).collect();
            let at = at?;
            let at = if at.iter().all(|s| s.is_constant()) {
                Some(at)
            } else {
                None
            };
            (f, at, params)
        }
        Expr::Var(name) if ctx.funcs.contains_key(name) => {
            let (params, fbody) = ctx.funcs[name].clone();
            (ctx.scalar(&fbody).ok()?, None, params)
        }
        e => {
            let f = ctx.scalar(e).ok()?;
            let vars = default_vars(&[f.clone()]);
            (f, None, vars)
        }
    };
    let mut st = Steps::new();
    let u = pad_to(&u, vars.len());
    let l = tidy_sym(&norm(&u));
    if l.is_zero() {
        return Some(report(
            Err("The direction can't be the zero vector".into()),
            "dirderiv",
            vec![],
            st,
        ));
    }
    let unit = tidy_all(&scale(&div(n(1), l.clone()), &u));
    st.push(
        "Make the direction a unit vector",
        format!("\\hat{{u}}={}", vec_latex(&unit, Form::Paren)),
    );
    let grad: Vec<Sym> = vars
        .iter()
        .map(|v| tidy_sym(&diff::derivative(&f, v)))
        .collect();
    st.push(
        "The gradient",
        format!("\\nabla f={}", vec_latex(&grad, Form::Paren)),
    );
    let mut d = dot(&grad, &unit);
    if let Some(p) = &point {
        for (v, x) in vars.iter().zip(p) {
            d = d.subs_var(v, x);
        }
        st.push(
            format!("At ${}$", vec_latex(p, Form::Paren)),
            format!(
                "\\nabla f={}",
                vec_latex(
                    &grad
                        .iter()
                        .map(|g| {
                            let mut g = g.clone();
                            for (v, x) in vars.iter().zip(p) {
                                g = g.subs_var(v, x);
                            }
                            tidy_sym(&g)
                        })
                        .collect::<Vec<_>>(),
                    Form::Paren
                )
            ),
        );
    }
    let d = tidy_sym(&d);
    st.push(
        "Dot the gradient with the unit direction",
        format!("D_{{u}}f={}", latex(&d)),
    );
    Some(report(
        Ok((format!("D_{{u}}f={}", scalar_shown(&d)), Some(latex(&d)))),
        "dirderiv",
        vec![choice("dirderiv", "Directional derivative")],
        st,
    ))
}

// ---- Line and flux integrals ----------------------------------------------------

/// A curve or surface from another row: its components and parameters
/// with their ranges.
struct Param {
    comps: Vec<Sym>,
    ranges: Vec<(String, Sym, Sym)>,
}

fn param_row(name_: &str, others: &[String], defs: &Defs, count: usize) -> Option<Param> {
    for row in others {
        let (body, restrictions) = split_restrictions(&prepare(row));
        let Ok(Statement::Relation(Expr::Apply(f, params), Relation::Eq, value)) = vparse(&body)
        else {
            continue;
        };
        if f != name_ && f.trim_end_matches(VEC) != name_ {
            continue;
        }
        let params: Option<Vec<String>> = params
            .iter()
            .map(|p| match p {
                Expr::Var(v) => Some(v.clone()),
                _ => None,
            })
            .collect();
        let params = params?;
        if params.len() != count {
            continue;
        }
        let mut ctx = Ctx::new(others, defs);
        let comps = ctx.vector(&value).ok()?;
        let mut ranges = Vec::new();
        for p in &params {
            let found = restrictions
                .iter()
                .filter_map(|r| range_of(r, defs))
                .find(|(v, _, _)| v == p);
            let (a, b) = match found {
                Some((_, a, b)) => (a, b),
                None if count == 1 => (n(0), mul2(n(2), pi())),
                None => (n(0), n(1)),
            };
            ranges.push((p.clone(), a, b));
        }
        return Some(Param { comps, ranges });
    }
    None
}

/// The integral sign, its subscript and the rest: `\oint_{C}` …
fn integral_head(source: &str) -> Option<(usize, String, String)> {
    let s = source.trim();
    let (count, rest) = if let Some(r) = s.strip_prefix("\\oiint") {
        (2, r)
    } else if let Some(r) = s.strip_prefix("\\iint") {
        (2, r)
    } else if let Some(r) = s.strip_prefix("\\oint") {
        (1, r)
    } else if let Some(r) = s.strip_prefix("\\int") {
        (1, r)
    } else {
        return None;
    };
    let rest = rest.trim_start().strip_prefix('_')?;
    let (sub_text, rest) = group(rest)?;
    // An empty upper bound MathQuill leaves: ^{ }.
    let rest = rest.trim_start();
    let rest = match rest.strip_prefix('^') {
        Some(r) => {
            let (upper, r) = group(r)?;
            if !upper.trim().is_empty() {
                return None;
            }
            r
        }
        None => rest,
    };
    let sub_text = sub_text
        .trim()
        .trim_start_matches("\\vec")
        .trim()
        .to_owned();
    let sub_text = sub_text.trim_matches(|c| c == '{' || c == '}').to_owned();
    if sub_text.is_empty() || !sub_text.chars().all(|c| c.is_alphabetic()) {
        return None;
    }
    Some((count, sub_text, rest.trim().to_owned()))
}

fn group(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if let Some(body) = s.strip_prefix('{') {
        let mut depth = 1;
        for (i, ch) in body.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((body[..i].to_owned(), &body[i + 1..]));
                    }
                }
                _ => {}
            }
        }
        None
    } else {
        let c = s.chars().next()?;
        Some((c.to_string(), &s[c.len_utf8()..]))
    }
}

/// The integrand before `\cdot d\vec r` (or `d\vec S`, `\hat{n}\,dS`, `ds`).
fn split_differential(body: &str) -> Option<(String, Kind)> {
    let b = body.replace("\\,", " ").replace("\\ ", " ");
    let flat: String = b.split_whitespace().collect::<Vec<_>>().join(" ");
    let ends: [(&str, Kind); 16] = [
        // Typed dvecr, the arrow lands on the d.
        ("\\cdot \\vec{d}r", Kind::Work),
        ("\\cdot \\vec{d}S", Kind::Flux),
        ("\\cdot d\\vec{r}", Kind::Work),
        ("\\cdot d\\vec r", Kind::Work),
        ("\\cdot dr", Kind::Work),
        ("\\cdot d\\vec{s}", Kind::Work),
        ("\\cdot d\\vec{S}", Kind::Flux),
        ("\\cdot d\\vec S", Kind::Flux),
        ("\\cdot dS", Kind::Flux),
        ("\\cdot \\hat{n} dS", Kind::Flux),
        ("\\cdot\\hat{n} dS", Kind::Flux),
        ("\\cdot \\hat{n}dS", Kind::Flux),
        ("\\cdot\\hat{n}dS", Kind::Flux),
        ("\\cdot d\\vec{A}", Kind::Flux),
        ("dS", Kind::ScalarSurface),
        ("ds", Kind::Arc),
    ];
    for (end, kind) in ends {
        let compact = flat.replace(' ', "");
        let end_c = end.replace(' ', "");
        if let Some(f) = compact.strip_suffix(&end_c) {
            return Some((f.to_owned(), kind));
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Work,
    Flux,
    Arc,
    ScalarSurface,
}

fn integrals(source: &str, others: &[String], defs: &Defs) -> Option<Report> {
    let (count, curve_name, body) = integral_head(source)?;
    let (integrand, kind) = split_differential(&body)?;
    let curve_kinds = matches!(kind, Kind::Work | Kind::Arc);
    if curve_kinds != (count == 1) {
        return None;
    }
    let mut st = Steps::new();
    let param = param_row(&curve_name, others, defs, count).or_else(|| {
        // ∮ F·dr with r(t) on another row.
        if count == 1 {
            param_row("r", others, defs, 1)
        } else {
            None
        }
    });
    let op = match kind {
        Kind::Work | Kind::Arc => "lineint",
        _ => "flux",
    };
    let label = match kind {
        Kind::Work => "Work out the line integral",
        Kind::Arc => "Line integral in arc length",
        Kind::Flux => "Work out the flux",
        Kind::ScalarSurface => "Surface integral",
    };
    let choices = vec![choice(op, label)];
    let Some(param) = param else {
        let what = if count == 1 {
            format!("{curve_name}(t)=\\left(\\cos t,\\sin t\\right)\\left\\{{0\\le t\\le 2\\pi\\right\\}}")
        } else {
            format!("{curve_name}(u,v)=\\left(u,v,1-u-v\\right)\\left\\{{0\\le u\\le 1\\right\\}}\\left\\{{0\\le v\\le 1\\right\\}}")
        };
        return Some(report(
            Err(format!("Define {curve_name} on another row, like ${what}$")),
            op,
            choices,
            st,
        ));
    };
    let mut ctx = Ctx::new(others, defs);
    let e = match vparse(&integrand) {
        Ok(Statement::Expr(e)) => e,
        Ok(_) => return None,
        Err(err) => return Some(report(Err(err), op, choices, st)),
    };
    let done = match kind {
        Kind::Work => {
            let (f, vars) = match ctx.field(&e) {
                Ok(fv) => fv,
                Err(err) => return Some(report(Err(err), op, choices, st)),
            };
            line_integral(&f, &vars, &param, &mut st)
        }
        Kind::Arc => match ctx.scalar(&e) {
            Ok(f) => arc_integral(&f, &param, &mut st),
            Err(err) => Err(err),
        },
        Kind::Flux => {
            let (f, vars) = match ctx.field(&e) {
                Ok(fv) => fv,
                Err(err) => return Some(report(Err(err), op, choices, st)),
            };
            flux(&f, &vars, &param, &mut st)
        }
        Kind::ScalarSurface => match ctx.scalar(&e) {
            Ok(f) => surface_integral(&f, &param, &mut st),
            Err(err) => Err(err),
        },
    };
    Some(report(done, op, choices, st))
}

/// F with the curve or surface put in for x, y and z.
fn on(f: &[Sym], vars: &[String], at: &[Sym]) -> Vec<Sym> {
    let at = pad_to(at, vars.len());
    f.iter()
        .map(|c| super::convert::substitute(c, vars, &at[..vars.len()]))
        .collect()
}

fn on_scalar(f: &Sym, at: &[Sym]) -> Sym {
    let vars: Vec<String> = ["x", "y", "z"].iter().map(|s| s.to_string()).collect();
    let at = pad_to(at, 3);
    super::convert::substitute(f, &vars, &at)
}

/// ∫_a^b g dv: exactly when an antiderivative is found and checks, else a
/// number (made exact where a simple value matches).
fn definite(g: &Sym, v: &str, a: &Sym, b: &Sym) -> (Sym, bool) {
    let g = tidy_sym(g);
    if g.is_zero() {
        return (n(0), true);
    }
    if let Some(big) = integrate::antiderivative(&g, v, &mut Steps::quiet()) {
        let value = tidy_sym(&sub(big.subs_var(v, b), big.subs_var(v, a)));
        if value.is_constant() {
            let numeric = super::settled_integral(&g, v, a.value(), b.value());
            if (value.value() - numeric).abs() <= 1e-7 * numeric.abs().max(1.0) {
                return (value, true);
            }
        } else {
            return (value, true);
        }
    }
    if !g.names().iter().all(|n| n == v || is_constant_name(n)) {
        return (n(0), false);
    }
    let numeric = super::settled_integral(&g, v, a.value(), b.value());
    (exact(numeric), true)
}

/// ∫∫ g over the parameter box: inner variable first; numeric if the
/// inner integral can't be done exactly.
fn double(g: &Sym, ranges: &[(String, Sym, Sym)], st: &mut Steps) -> Sym {
    let (u, a, b) = &ranges[0];
    let (v, c, d) = &ranges[1];
    let (inner, ok) = definite(g, u, a, b);
    if ok {
        if inner.names().iter().all(|n| n == v || is_constant_name(n)) {
            st.push(
                format!(
                    "Integrate in ${}$ from ${}$ to ${}$",
                    name(u),
                    latex(a),
                    latex(b)
                ),
                latex(&inner),
            );
            let (outer, ok2) = definite(&inner, v, c, d);
            if ok2 {
                st.push(
                    format!(
                        "Then in ${}$ from ${}$ to ${}$",
                        name(v),
                        latex(c),
                        latex(d)
                    ),
                    latex(&outer),
                );
                return outer;
            }
        }
    }
    let value = simpson2(g, ranges);
    st.push(
        "Work the double integral out numerically",
        format!("\\approx {}", value),
    );
    exact(value)
}

fn simpson2(g: &Sym, ranges: &[(String, Sym, Sym)]) -> f64 {
    let (u, a, b) = (&ranges[0].0, ranges[0].1.value(), ranges[0].2.value());
    let (v, c, d) = (&ranges[1].0, ranges[1].1.value(), ranges[1].2.value());
    let k = 200;
    let w = |i: usize| -> f64 {
        if i == 0 || i == k {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        }
    };
    let (hu, hv) = ((b - a) / k as f64, (d - c) / k as f64);
    let mut total = 0.0;
    for i in 0..=k {
        for j in 0..=k {
            let (x, y) = (a + hu * i as f64, c + hv * j as f64);
            let val = g.eval(&|n| {
                if n == u {
                    Some(x)
                } else if n == v {
                    Some(y)
                } else {
                    None
                }
            });
            if val.is_finite() {
                total += w(i) * w(j) * val;
            }
        }
    }
    total * hu * hv / 9.0
}

fn result_text(s: &Sym) -> String {
    scalar_shown(s)
}

fn line_integral(f: &[Sym], vars: &[String], c: &Param, st: &mut Steps) -> Done {
    let (t, a, b) = &c.ranges[0];
    let r = pad_to(&c.comps, vars.len());
    st.push(
        format!(
            "Parametrize the curve for ${}$ from ${}$ to ${}$",
            name(t),
            latex(a),
            latex(b)
        ),
        format!(
            "\\vec{{r}}\\left({}\\right)={}",
            name(t),
            vec_latex(&r, Form::Paren)
        ),
    );
    let dr: Vec<Sym> = r
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, t)))
        .collect();
    st.push(
        "Differentiate it",
        format!(
            "\\vec{{r}}'\\left({}\\right)={}",
            name(t),
            vec_latex(&dr, Form::Paren)
        ),
    );
    let fr = tidy_all(&on(f, vars, &r));
    st.push(
        "Put the curve into F",
        format!("F\\left(\\vec{{r}}\\right)={}", vec_latex(&fr, Form::Paren)),
    );
    let g = tidy_sym(&dot(&fr, &dr));
    st.push(
        "Dot them",
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}",
            latex(a),
            latex(b),
            paren(&g),
            name(t)
        ),
    );
    let (value, ok) = definite(&g, t, a, b);
    if !ok {
        return Err("Solve couldn't work this integral out".into());
    }
    st.push("Integrate", latex(&value));
    // Second method.
    let mut second = Steps::new();
    if let Some(other) = line_by_theorem(f, vars, c, &mut second) {
        if tidy::same(&other, &value) {
            let mut list = second.into_steps();
            for s in list.drain(..) {
                st.push(s.note, s.latex);
            }
        }
    }
    Ok((result_text(&value), Some(latex(&value))))
}

fn closed(c: &Param) -> bool {
    let (t, a, b) = &c.ranges[0];
    c.comps
        .iter()
        .all(|x| (x.at(t, a.value()) - x.at(t, b.value())).abs() < 1e-9)
}

/// The fundamental theorem for a conservative field, or else Green's or
/// Stokes' theorem over the surface swept from the curve's centre.
fn line_by_theorem(f: &[Sym], vars: &[String], c: &Param, st: &mut Steps) -> Option<Sym> {
    let (t, a, b) = &c.ranges[0];
    let r = pad_to(&c.comps, vars.len());
    if let Ok(Some(phi)) = potential(f, vars, &mut Steps::quiet()) {
        st.push(
            "Second method: F is conservative, so the fundamental theorem of line integrals applies",
            format!(
                "\\phi={},\\ \\int_{{C}}F\\cdot d\\vec{{r}}=\\phi\\left(\\vec{{r}}\\left({}\\right)\\right)-\\phi\\left(\\vec{{r}}\\left({}\\right)\\right)",
                latex(&phi),
                latex(b),
                latex(a)
            ),
        );
        let at = |p: &Sym| -> Sym {
            let point: Vec<Sym> = r.iter().map(|x| tidy_sym(&x.subs_var(t, p))).collect();
            super::convert::substitute(&phi, vars, &point)
        };
        let value = tidy_sym(&sub(at(b), at(a)));
        if closed(c) {
            st.push(
                "The curve is closed, so it ends where it starts",
                "0".to_owned(),
            );
        } else {
            st.push("Put in the ends", latex(&value));
        }
        return Some(value);
    }
    if !closed(c) {
        return None;
    }
    // The centre of the curve, from samples.
    let k = 64;
    let centre: Vec<Sym> = r
        .iter()
        .map(|x| {
            let mean = (0..k)
                .map(|i| x.at(t, a.value() + (b.value() - a.value()) * i as f64 / k as f64))
                .sum::<f64>()
                / k as f64;
            exact(mean)
        })
        .collect();
    let s = "s".to_string();
    let surface: Vec<Sym> = pad(&r)
        .iter()
        .zip(pad(&centre))
        .map(|(x, c0)| tidy_sym(&add2(c0.clone(), mul2(var(&s), sub(x.clone(), c0)))))
        .collect();
    let (f3, vars3) = if vars.len() == 2 {
        (
            pad(f),
            vec![vars[0].clone(), vars[1].clone(), "z".to_string()],
        )
    } else {
        (f.to_vec(), vars.to_vec())
    };
    let k3 = curl(&f3, &vars3);
    let su: Vec<Sym> = surface.iter().map(|x| diff::derivative(x, &s)).collect();
    let sv: Vec<Sym> = surface.iter().map(|x| diff::derivative(x, t)).collect();
    let normal = tidy_all(&cross(&su, &sv));
    let integrand = tidy_sym(&dot(&on(&k3, &vars3, &surface), &normal));
    let theorem = if vars.len() == 2 {
        "Green's"
    } else {
        "Stokes'"
    };
    st.push(
        format!("Second method: {theorem} theorem turns it into the curl over the region inside"),
        if vars.len() == 2 {
            format!(
                "\\iint_{{D}}\\left({}\\right)dA",
                latex(&tidy_sym(&curl(f, vars)[0]))
            )
        } else {
            format!(
                "\\iint_{{S}}\\left(\\nabla\\times F\\right)\\cdot d\\vec{{S}},\\ \\nabla\\times F={}",
                vec_latex(&tidy_all(&k3), Form::Paren)
            )
        },
    );
    st.push(
        format!(
            "Sweep the region from ${}$ out to the curve, s from 0 to 1",
            vec_latex(&centre, Form::Paren)
        ),
        format!("\\iint {}\\ ds\\ d{}", paren(&integrand), name(t)),
    );
    let ranges = vec![(s, n(0), n(1)), (t.clone(), a.clone(), b.clone())];
    let value = double(&integrand, &ranges, st);
    Some(value)
}

fn arc_integral(f: &Sym, c: &Param, st: &mut Steps) -> Done {
    let (t, a, b) = &c.ranges[0];
    let dr: Vec<Sym> = c
        .comps
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, t)))
        .collect();
    let speed = tidy_sym(&norm(&dr));
    st.push(
        "ds is the speed along the curve",
        format!("\\left|\\vec{{r}}'\\right|={}", latex(&speed)),
    );
    let g = tidy_sym(&mul2(on_scalar(f, &c.comps), speed));
    st.push(
        "Put the curve into f and multiply",
        format!(
            "\\int_{{{}}}^{{{}}}{}\\ d{}",
            latex(a),
            latex(b),
            paren(&g),
            name(t)
        ),
    );
    let (value, ok) = definite(&g, t, a, b);
    if !ok {
        return Err("Solve couldn't work this integral out".into());
    }
    Ok((result_text(&value), Some(latex(&value))))
}

fn surface_parts(c: &Param, st: &mut Steps) -> Vec<Sym> {
    let (u, v) = (&c.ranges[0].0, &c.ranges[1].0);
    let s = pad(&c.comps);
    st.push(
        format!(
            "Parametrize the surface for ${}$ in $[{},{}]$ and ${}$ in $[{},{}]$",
            name(u),
            latex(&c.ranges[0].1),
            latex(&c.ranges[0].2),
            name(v),
            latex(&c.ranges[1].1),
            latex(&c.ranges[1].2)
        ),
        format!(
            "S\\left({},{}\\right)={}",
            name(u),
            name(v),
            vec_latex(&s, Form::Paren)
        ),
    );
    let su: Vec<Sym> = s
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, u)))
        .collect();
    let sv: Vec<Sym> = s
        .iter()
        .map(|x| tidy_sym(&diff::derivative(x, v)))
        .collect();
    let normal = tidy_all(&cross(&su, &sv));
    st.push(
        "Differentiate in each letter",
        format!(
            "S_{{{}}}={},\\ S_{{{}}}={}",
            name(u),
            vec_latex(&su, Form::Paren),
            name(v),
            vec_latex(&sv, Form::Paren)
        ),
    );
    st.push(
        format!("The normal is $S_{{{}}}\\times S_{{{}}}$", name(u), name(v)),
        format!(
            "S_{{{}}}\\times S_{{{}}}={}",
            name(u),
            name(v),
            vec_latex(&normal, Form::Paren)
        ),
    );
    normal
}

fn flux(f: &[Sym], vars: &[String], c: &Param, st: &mut Steps) -> Done {
    if c.ranges.len() != 2 {
        return Err("A surface needs two letters, like S(u,v)".into());
    }
    let f3 = pad(f);
    let vars3: Vec<String> = if vars.len() == 3 {
        vars.to_vec()
    } else {
        vec!["x".into(), "y".into(), "z".into()]
    };
    let s = pad(&c.comps);
    let normal = surface_parts(c, st);
    let fs = tidy_all(&on(&f3, &vars3, &s));
    st.push(
        "Put the surface into F",
        format!("F\\left(S\\right)={}", vec_latex(&fs, Form::Paren)),
    );
    let g = tidy_sym(&dot(&fs, &normal));
    st.push(
        "Dot with the normal",
        format!(
            "\\iint {}\\ d{}\\ d{}",
            paren(&g),
            name(&c.ranges[0].0),
            name(&c.ranges[1].0)
        ),
    );
    let value = double(&g, &c.ranges, st);
    // Second method: the divergence theorem for a closed surface.
    let mut second = Steps::new();
    if let Some(other) = flux_by_divergence(&f3, &vars3, c, &mut second) {
        if tidy::same(&other, &value) {
            for s in second.into_steps() {
                st.push(s.note, s.latex);
            }
        }
    }
    Ok((result_text(&value), Some(latex(&value))))
}

/// Whether the surface closes up: each edge of the parameter box is a
/// single point or lies on the opposite edge.
fn closed_surface(c: &Param) -> bool {
    let (u, a, b) = (&c.ranges[0].0, c.ranges[0].1.value(), c.ranges[0].2.value());
    let (v, cc, d) = (&c.ranges[1].0, c.ranges[1].1.value(), c.ranges[1].2.value());
    let s = pad(&c.comps);
    let at = |x: f64, y: f64| -> Vec<f64> {
        s.iter()
            .map(|k| {
                k.eval(&|n| {
                    if n == u {
                        Some(x)
                    } else if n == v {
                        Some(y)
                    } else {
                        None
                    }
                })
            })
            .collect()
    };
    let close = |p: &[f64], q: &[f64]| p.iter().zip(q).all(|(x, y)| (x - y).abs() < 1e-7);
    let samples = 9;
    let edge_ok = |fixed_u: bool, at_end: f64, other_end: f64| -> bool {
        let pts: Vec<Vec<f64>> = (0..=samples)
            .map(|i| {
                let w = i as f64 / samples as f64;
                if fixed_u {
                    at(at_end, cc + (d - cc) * w)
                } else {
                    at(a + (b - a) * w, at_end)
                }
            })
            .collect();
        let point = pts.iter().all(|p| close(p, &pts[0]));
        let matched = (0..=samples).all(|i| {
            let w = i as f64 / samples as f64;
            let q = if fixed_u {
                at(other_end, cc + (d - cc) * w)
            } else {
                at(a + (b - a) * w, other_end)
            };
            close(&pts[i], &q)
        });
        point || matched
    };
    edge_ok(true, a, b) && edge_ok(true, b, a) && edge_ok(false, cc, d) && edge_ok(false, d, cc)
}

fn flux_by_divergence(f: &[Sym], vars: &[String], c: &Param, st: &mut Steps) -> Option<Sym> {
    if !closed_surface(c) {
        return None;
    }
    let s = pad(&c.comps);
    let (u, v) = (&c.ranges[0].0, &c.ranges[1].0);
    let (ua, ub, va, vb) = (
        c.ranges[0].1.value(),
        c.ranges[0].2.value(),
        c.ranges[1].1.value(),
        c.ranges[1].2.value(),
    );
    // The centre, from samples over the parameter box.
    let k = 24;
    let centre: Vec<Sym> = s
        .iter()
        .map(|x| {
            let mut total = 0.0;
            for i in 0..k {
                for j in 0..k {
                    let (p, q) = (
                        ua + (ub - ua) * (i as f64 + 0.5) / k as f64,
                        va + (vb - va) * (j as f64 + 0.5) / k as f64,
                    );
                    total += x.eval(&|n| {
                        if n == u {
                            Some(p)
                        } else if n == v {
                            Some(q)
                        } else {
                            None
                        }
                    });
                }
            }
            exact(total / (k * k) as f64)
        })
        .collect();
    let rho = "rho".to_string();
    let solid: Vec<Sym> = s
        .iter()
        .zip(&centre)
        .map(|(x, c0)| {
            tidy_sym(&add2(
                c0.clone(),
                mul2(var(&rho), sub(x.clone(), c0.clone())),
            ))
        })
        .collect();
    let d = tidy_sym(&divergence(f, vars));
    st.push(
        "Second method: the surface is closed, so the divergence theorem gives the integral of ∇·F over the solid inside",
        format!("\\iiint_{{V}}\\left({}\\right)dV", latex(&d)),
    );
    let jac = det(&[
        solid.iter().map(|x| diff::derivative(x, &rho)).collect(),
        solid.iter().map(|x| diff::derivative(x, u)).collect(),
        solid.iter().map(|x| diff::derivative(x, v)).collect(),
    ])?;
    let integrand = tidy_sym(&mul2(on_scalar(&d, &solid), jac));
    let (inner, ok) = definite(&integrand, &rho, &n(0), &n(1));
    if !ok {
        return None;
    }
    st.push(
        format!(
            "Sweep the solid from ${}$ out to the surface, ρ from 0 to 1, and integrate in ρ",
            vec_latex(&centre, Form::Paren)
        ),
        latex(&inner),
    );
    Some(double(&inner, &c.ranges, st))
}

fn surface_integral(f: &Sym, c: &Param, st: &mut Steps) -> Done {
    if c.ranges.len() != 2 {
        return Err("A surface needs two letters, like S(u,v)".into());
    }
    let normal = surface_parts(c, st);
    let area = tidy_sym(&norm(&normal));
    st.push(
        "dS is the length of the normal",
        format!("\\left|S_{{u}}\\times S_{{v}}\\right|={}", latex(&area)),
    );
    let g = tidy_sym(&mul2(on_scalar(f, &pad(&c.comps)), area));
    let value = double(&g, &c.ranges, st);
    Ok((result_text(&value), Some(latex(&value))))
}
