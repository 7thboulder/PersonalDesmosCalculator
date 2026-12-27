//! Recursive-descent parser following Desmos's reading of math:
//! implicit multiplication, `\sin x` without brackets, `\sin^2 x`,
//! `\sin^{-1}x`, `\log_2 x`, subscripted names and so on.

use crate::ast::{Condition, Coord, Expr, Relation, Repeat, ShapeFn, Statement};
use crate::builtins::{self, Builtin};
use crate::lexer::{tokenize, Tok};
use crate::logic::{NumSet, Prop, Quant, SetExpr, SetOp};
mod forms;
mod functions;
mod primary;
mod props;
mod terms;

/// `a + b with a = 2, b = [1...3]`: each name before `with` stands for
/// its value, as Desmos reads it.
fn with_values(toks: Vec<Tok>) -> Result<Vec<Tok>, String> {
    let depth_change = |t: &Tok| match t {
        Tok::LParen | Tok::LBrace | Tok::LBracket | Tok::LCurly | Tok::AbsOpen => 1,
        Tok::RParen | Tok::RBrace | Tok::RBracket | Tok::RCurly | Tok::AbsClose => -1,
        _ => 0,
    };
    let mut depth = 0;
    let mut at = None;
    for (i, t) in toks.iter().enumerate() {
        depth += depth_change(t);
        if depth == 0 && matches!(t, Tok::OpName(n) if n == "with") {
            at = Some(i);
            break;
        }
    }
    let Some(at) = at else {
        return Ok(toks);
    };
    let (body, rest) = (&toks[..at], &toks[at + 1..]);
    // The assignments, split at top-level commas.
    let mut parts: Vec<&[Tok]> = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, t) in rest.iter().enumerate() {
        depth += depth_change(t);
        if depth == 0 && *t == Tok::Comma {
            parts.push(&rest[start..i]);
            start = i + 1;
        }
    }
    parts.push(&rest[start..]);
    let hint = "After 'with', give each value as name = value, like a + 1 with a = 2";
    let mut out = body.to_vec();
    for part in parts {
        let eq = part.iter().position(|t| *t == Tok::Eq).ok_or(hint)?;
        let (name, value) = (&part[..eq], &part[eq + 1..]);
        if name.is_empty() || value.is_empty() || !matches!(name[0], Tok::Letter(_)) {
            return Err(hint.into());
        }
        let mut next = Vec::with_capacity(out.len());
        let mut i = 0;
        while i < out.len() {
            let after_sub = i > 0 && out[i - 1] == Tok::Underscore;
            let followed = matches!(out.get(i + name.len()), Some(Tok::Underscore));
            if !after_sub && !followed && out[i..].starts_with(name) {
                next.push(Tok::LParen);
                next.extend(value.iter().cloned());
                next.push(Tok::RParen);
                i += name.len();
            } else {
                next.push(out[i].clone());
                i += 1;
            }
        }
        out = next;
    }
    Ok(out)
}

pub fn parse(latex: &str) -> Result<Statement, String> {
    parse_with_units(latex).map(crate::units::lower_statement)
}

/// As `parse`, keeping units and conversions as written, for checking them.
pub fn parse_with_units(latex: &str) -> Result<Statement, String> {
    let toks = derivatives(crate::dots::rewrite(with_values(tokenize(latex)?)?)?);
    let mut p = Parser {
        toks,
        pos: 0,
        pipe_depth: 0,
        integral_depth: 0,
    };
    let mut statement = p.statement()?;
    // `a \to 1, b \to 2` runs both actions, as does `A, B` for actions
    // with names.
    if let Statement::Expr(first) = &statement {
        if p.peek() == Some(&Tok::Comma) {
            let mut actions = vec![first.clone()];
            while p.eat(&Tok::Comma) {
                actions.push(p.expr()?);
            }
            statement = Statement::Expr(Expr::Actions(actions));
        }
    }
    // `x' = f, y' = g` is a system, as `(x', y') = (f, g)`, and
    // `x' = f, y' = g, z' = h` one in three unknowns, `(x', y', z') = (f, g, h)`.
    if let Statement::Relation(Expr::Var(a), Relation::Eq, f) = &statement {
        if (a == "x'" || a == "y'" || a == "z'") && p.peek() == Some(&Tok::Comma) {
            let mut parts: Vec<(String, Expr)> = vec![(a.clone(), f.clone())];
            while p.eat(&Tok::Comma) {
                let Statement::Relation(Expr::Var(b), Relation::Eq, g) = p.statement()? else {
                    return Err(SYSTEM_HINT.into());
                };
                parts.push((b, g));
            }
            let find = |name: &str| {
                parts
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, e)| e.clone())
            };
            let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
            let v = |n: &str| Expr::Var(n.into());
            let distinct = names
                .iter()
                .enumerate()
                .all(|(i, n)| !names[..i].contains(n));
            statement = match (parts.len(), find("x'"), find("y'"), find("z'")) {
                (2, Some(f), Some(g), None) if distinct => Statement::Relation(
                    Expr::bin(Expr::Point, v("x'"), v("y'")),
                    Relation::Eq,
                    Expr::bin(Expr::Point, f, g),
                ),
                (3, Some(f), Some(g), Some(h)) if distinct => Statement::Relation(
                    Expr::Point3(Box::new(v("x'")), Box::new(v("y'")), Box::new(v("z'"))),
                    Relation::Eq,
                    Expr::Point3(Box::new(f), Box::new(g), Box::new(h)),
                ),
                _ => return Err(SYSTEM_HINT.into()),
            };
        }
    }
    // `5 m/s · 3 h \text{in km}` shows the answer in km.
    if let Some(Tok::UnitTarget(text)) = p.peek().cloned() {
        p.pos += 1;
        let target = Box::new(crate::units::parse_unit(&text)?);
        statement = match statement {
            Statement::Expr(e) => Statement::Expr(Expr::Convert(Box::new(e), target)),
            Statement::Relation(lhs, Relation::Eq, rhs) => {
                Statement::Relation(lhs, Relation::Eq, Expr::Convert(Box::new(rhs), target))
            }
            _ => return Err("Only a value can be converted, like 5 km in mi".into()),
        };
    }
    if let Some(tok) = p.peek() {
        return Err(unexpected(tok));
    }
    // ∂ belongs only in the fraction of a partial derivative.
    if format!("{statement:?}").contains("Var(\"partial\")") {
        return Err("Write a partial derivative as a fraction, like ∂/∂x (type partial)".into());
    }
    Ok(statement)
}

/// The cross product, `a \times b` while Solve reads vectors.
pub const CROSS: &str = "×";
/// The dot product, `a \cdot b` while Solve reads vectors.
pub const DOT: &str = "·";
/// ∇²f, the Laplacian, while Solve reads vectors.
pub const LAPLACIAN: &str = "∇²";
/// `\frac{\partial F}{\partial x}(a, b)` and `\nabla F(a, b, c)`: a
/// partial derivative of the function F taken first, then at the point.
/// Applied to the derivative (of the bare name F) and then the point.
pub const PARTIAL_AT: &str = "∂@";

/// `\nabla f`: the partial derivatives of `f` as a point: in x and y (and
/// z when it reads z), or else in the two or three letters it reads.
fn gradient(body: Expr) -> Expr {
    // ∇F(a, b, c) at a point: F's partial derivatives there.
    if let Expr::Apply(f, args) = &body {
        let mut reads_var = false;
        for a in args {
            a.visit_names(&mut |n, _| reads_var |= matches!(n, "x" | "y" | "z"));
        }
        if !reads_var && (2..=3).contains(&args.len()) {
            let vars = ["x", "y", "z"];
            let at = |v: &str| {
                let mut all = vec![Expr::Derivative(v.into(), Box::new(Expr::Var(f.clone())))];
                all.extend(args.iter().cloned());
                Box::new(Expr::Apply(PARTIAL_AT.into(), all))
            };
            return match args.len() {
                3 => Expr::Point3(at(vars[0]), at(vars[1]), at(vars[2])),
                _ => Expr::Point(at(vars[0]), at(vars[1])),
            };
        }
    }
    let mut names: Vec<String> = Vec::new();
    body.visit_names(&mut |n, applied| {
        let constant = matches!(n, "e" | "pi" | "tau" | "infty" | "i");
        if !applied && !constant && !names.iter().any(|m| m == n) {
            names.push(n.to_owned());
        }
    });
    let has = |v: &str| names.iter().any(|n| n == v);
    let vars: Vec<String> = if has("z") {
        vec!["x".into(), "y".into(), "z".into()]
    } else if has("x") || has("y") || !(2..=3).contains(&names.len()) {
        vec!["x".into(), "y".into()]
    } else {
        names
    };
    let d = |v: &String| Box::new(Expr::Derivative(v.clone(), Box::new(body.clone())));
    match vars.as_slice() {
        [a, b, c] => Expr::Point3(d(a), d(b), d(c)),
        [a, b] => Expr::Point(d(a), d(b)),
        _ => unreachable!(),
    }
}

/// One expression from tokens already read, as Solve's n-fold integrals
/// rebuild their parts.
pub(crate) fn parse_tokens(toks: Vec<Tok>) -> Result<Expr, String> {
    let mut p = Parser {
        toks: derivatives(toks),
        pos: 0,
        pipe_depth: 0,
        integral_depth: 0,
    };
    let e = p.expr()?;
    if let Some(tok) = p.peek() {
        return Err(unexpected(tok));
    }
    match crate::units::lower_statement(Statement::Expr(e)) {
        Statement::Expr(e) => Ok(e),
        _ => Err("Expected an expression".into()),
    }
}

/// A row that is a statement, such as `\forall n\in\mathbb{N}: n>0` or
/// `3\in A`: None when the row is ordinary math (logic symbols inside a
/// restriction's braces don't count).
pub fn parse_statement(latex: &str) -> Option<Result<Prop, String>> {
    let toks = tokenize(latex).ok()?;
    let mut depth = 0i32;
    let mut found = false;
    for t in &toks {
        match t {
            Tok::LCurly | Tok::LBrace => depth += 1,
            Tok::RCurly | Tok::RBrace => depth -= 1,
            t if depth == 0 && crate::logic::is_statement_token(t) => found = true,
            _ => {}
        }
    }
    if !found {
        return None;
    }
    let toks = match crate::dots::rewrite(toks) {
        Ok(t) => t,
        Err(e) => return Some(Err(e)),
    };
    let mut p = Parser {
        toks: derivatives(toks),
        pos: 0,
        pipe_depth: 0,
        integral_depth: 0,
    };
    Some(p.prop().and_then(|prop| match p.peek() {
        None => Ok(prop),
        Some(tok) => Err(unexpected(tok)),
    }))
}

const SYSTEM_HINT: &str =
    "A system is written x'=f, y'=g or (x',y')=(f,g), and in three unknowns x'=f, y'=g, z'=h";

/// Reads derivatives in differential equations as names of their own:
/// `y'`, `y''` and `\frac{dy}{dx}`, `\frac{d^2y}{dx^2}` become `y'` and
/// `y''`, and `x'` or `\frac{dx}{dt}` becomes `x'`. A prime followed by
/// brackets, as in `f'(x)`, is still a function's derivative.
fn derivatives(toks: Vec<Tok>) -> Vec<Tok> {
    derivatives_info(toks).0
}

/// As `derivatives`, saying too which Greek letter was read as y (see
/// [`greek_ode`]).
fn derivatives_info(toks: Vec<Tok>) -> (Vec<Tok>, Option<(String, bool)>) {
    let letter = |t: Option<&Tok>, names: &[&str]| match t {
        Some(Tok::Letter(l)) if names.contains(&l.as_str()) => Some(l.clone()),
        _ => None,
    };
    // `^2` or `^{2}` at `toks[i]`: the power and how many tokens it took.
    let power = |toks: &[Tok], i: usize| -> Option<(usize, usize)> {
        let whole = |v: &f64| (v.fract() == 0.0 && *v >= 1.0 && *v <= 9.0).then_some(*v as usize);
        match (
            toks.get(i),
            toks.get(i + 1),
            toks.get(i + 2),
            toks.get(i + 3),
        ) {
            (Some(Tok::Caret), Some(Tok::Num(v)), _, _) => Some((whole(v)?, 2)),
            (Some(Tok::Caret), Some(Tok::LBrace), Some(Tok::Num(v)), Some(Tok::RBrace)) => {
                Some((whole(v)?, 4))
            }
            _ => None,
        }
    };
    // A Greek letter can be the unknown too, as θ in θ'' = -sin θ.
    let unknown = |t: Option<&Tok>| match t {
        // t too, as in (t')² = 2x⁹t' − x⁴ (bare t' is an error otherwise).
        // Any other single Latin letter too, as A in A' = A(1 − A), but
        // not e, i or the d of dx.
        Some(Tok::Letter(l))
            if greek_unknown(l)
                || (l.len() == 1
                    && l.chars().all(|c| c.is_ascii_alphabetic())
                    && !matches!(l.as_str(), "e" | "i" | "d")) =>
        {
            Some(l.clone())
        }
        _ => None,
    };
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let Some(v) = unknown(toks.get(i)) {
            let primes = toks[i + 1..]
                .iter()
                .take_while(|t| **t == Tok::Prime)
                .count();
            if primes > 0 && toks.get(i + 1 + primes) != Some(&Tok::LParen) {
                out.push(Tok::Letter(format!("{v}{}", "'".repeat(primes))));
                i += 1 + primes;
                continue;
            }
        }
        // \frac{d^n v}{d u^n}
        if toks[i] == Tok::Frac && toks.get(i + 1) == Some(&Tok::LBrace) {
            let mut j = i + 2;
            let d = |j: usize| letter(toks.get(j), &["d"]).is_some();
            let leibniz = (|| {
                if !d(j) {
                    return None;
                }
                j += 1;
                let (top, used) = power(&toks, j).unwrap_or((1, 0));
                j += used;
                // dA/dt, but df/dt stays the derivative of a function f.
                let v = unknown(toks.get(j)).filter(|l| {
                    matches!(l.as_str(), "x" | "y" | "z" | "t")
                        || greek_unknown(l)
                        || l.chars().all(|c| c.is_ascii_uppercase())
                })?;
                j += 1;
                if toks.get(j) != Some(&Tok::RBrace) || toks.get(j + 1) != Some(&Tok::LBrace) {
                    return None;
                }
                j += 2;
                if !d(j) {
                    return None;
                }
                let u = letter(toks.get(j + 1), &["x", "t"])?;
                j += 2;
                let (bottom, used) = power(&toks, j).unwrap_or((1, 0));
                j += used;
                if toks.get(j) != Some(&Tok::RBrace) || u == v || top != bottom {
                    return None;
                }
                Some((v, top, j + 1))
            })();
            if let Some((v, order, next)) = leibniz {
                out.push(Tok::Letter(format!("{v}{}", "'".repeat(order))));
                i = next;
                continue;
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    greek_ode(out)
}

/// Greek letters that can be a differential equation's unknown: all but
/// the constants.
fn greek_unknown(name: &str) -> bool {
    crate::lexer::GREEK.contains(&name) && !matches!(name, "pi" | "tau")
}

/// An equation in a Greek letter and its derivatives, as θ'' = -sin θ, is
/// read as one in y: θ becomes y, θ' becomes y' and so on, and t (the
/// usual name of time) becomes x when x is not used. Returns the tokens,
/// and the letter and whether t was renamed when it is such an equation.
/// Anything that also uses y, or derivatives of two letters, is left as
/// it is.
fn greek_ode(toks: Vec<Tok>) -> (Vec<Tok>, Option<(String, bool)>) {
    let base = |name: &str| -> Option<(String, usize)> {
        let primes = name.len() - name.trim_end_matches('\'').len();
        let stem = &name[..name.len() - primes];
        (primes > 0).then(|| (stem.to_owned(), primes))
    };
    let mut greek: Option<String> = None;
    for t in &toks {
        let Tok::Letter(l) = t else { continue };
        if l == "y" {
            return (toks, None);
        }
        if let Some((stem, _)) = base(l) {
            if stem == "x" || stem == "y" {
                return (toks, None);
            }
            if greek_unknown(&stem) {
                match &greek {
                    Some(g) if *g != stem => return (toks, None),
                    _ => greek = Some(stem),
                }
            }
        }
    }
    let Some(g) = greek else {
        return (toks, None);
    };
    let has = |name: &str| {
        toks.iter()
            .any(|t| matches!(t, Tok::Letter(l) if l == name))
    };
    let time = has("t") && !has("x");
    let toks = toks
        .into_iter()
        .map(|t| match t {
            Tok::Letter(l) if l == g => Tok::Letter("y".into()),
            Tok::Letter(l) if time && l == "t" => Tok::Letter("x".into()),
            Tok::Letter(l) => match base(&l) {
                Some((stem, primes)) if stem == g => {
                    Tok::Letter(format!("y{}", "'".repeat(primes)))
                }
                _ => Tok::Letter(l),
            },
            t => t,
        })
        .collect();
    (toks, Some((g, time)))
}

/// For a differential equation written in a Greek letter, as
/// θ'' = -(g/L) sin θ: the letter (`theta`) and the name of the variable
/// it depends on (t, or x when x is used instead).
pub(crate) fn greek_unknown_of(latex: &str) -> Option<(String, String)> {
    let toks = crate::dots::rewrite(tokenize(latex).ok()?).ok()?;
    let (g, time) = derivatives_info(toks).1?;
    let toks = tokenize(latex).ok()?;
    let uses_x = toks.iter().any(|t| matches!(t, Tok::Letter(l) if l == "x"));
    Some((g, if time || !uses_x { "t" } else { "x" }.to_owned()))
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    /// How many bare `|` absolute values are open, so a closing `|` is not
    /// mistaken for the start of another factor.
    pipe_depth: usize,
    /// How many integrals are open, so the `dx` that ends one is not read
    /// as a product.
    integral_depth: usize,
}

fn unexpected(tok: &Tok) -> String {
    match tok {
        Tok::RParen | Tok::RBrace | Tok::AbsClose | Tok::RBracket | Tok::RCurly => {
            "Unbalanced brackets".into()
        }
        Tok::Comma => "Points are written with brackets, like (1, 2)".into(),
        Tok::Colon => "A ':' only belongs inside a piecewise definition like {x<0: 1}".into(),
        Tok::Dots => "A '...' only belongs inside a list like [1...10]".into(),
        Tok::MatrixClose | Tok::Amp | Tok::RowBreak => "This only belongs inside a matrix".into(),
        Tok::Eq | Tok::Lt | Tok::Gt | Tok::Le | Tok::Ge => "Unexpected comparison".into(),
        other => format!("Unexpected {}", describe(other)),
    }
}

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Num(v) => format!("number {v}"),
        Tok::Letter(l) => format!("'{l}'"),
        Tok::OpName(n) => format!("'{n}'"),
        Tok::Unsupported(n) => format!("'\\{n}'"),
        Tok::Unit(t) => format!("'{t}'"),
        Tok::UnitTarget(t) => format!("'in {t}': a conversion goes at the end, like 5 km in mi"),
        other => format!("{other:?}").to_lowercase(),
    }
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let tok = self.toks.get(self.pos).cloned();
        self.pos += 1;
        tok
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        if self.peek() == Some(tok) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, tok: &Tok) -> Result<(), String> {
        match self.next() {
            Some(ref t) if t == tok => Ok(()),
            Some(t) => Err(unexpected(&t)),
            None => Err("Incomplete expression".into()),
        }
    }

    fn statement(&mut self) -> Result<Statement, String> {
        let mut condition = self.comparison()?;
        match condition.relations.len() {
            0 if self.eat(&Tok::Tilde) => {
                let lhs = condition.operands.remove(0);
                Ok(Statement::Regression(lhs, self.expr()?))
            }
            0 => Ok(Statement::Expr(condition.operands.remove(0))),
            1 => {
                let rhs = condition.operands.pop().expect("two operands");
                let lhs = condition.operands.pop().expect("two operands");
                Ok(Statement::Relation(lhs, condition.relations[0], rhs))
            }
            _ => {
                if condition.relations.contains(&Relation::Eq) {
                    return Err("Equations can't be chained; try an inequality like 0<y<x".into());
                }
                Ok(Statement::Chain(condition))
            }
        }
    }

    fn relation(&self) -> Option<Relation> {
        Some(match self.peek()? {
            Tok::Eq => Relation::Eq,
            Tok::Lt => Relation::Lt,
            Tok::Gt => Relation::Gt,
            Tok::Le => Relation::Le,
            Tok::Ge => Relation::Ge,
            _ => return None,
        })
    }

    /// An expression followed by any number of comparisons: `x`, `x < 2`,
    /// `0 < x \le 2`.
    fn comparison(&mut self) -> Result<Condition, String> {
        let mut operands = vec![self.expr()?];
        let mut relations = Vec::new();
        while let Some(rel) = self.relation() {
            self.pos += 1;
            if self.peek().is_none() {
                return Err("Incomplete expression".into());
            }
            relations.push(rel);
            operands.push(self.expr()?);
        }
        Ok(Condition {
            operands,
            relations,
        })
    }

    fn expr(&mut self) -> Result<Expr, String> {
        let e = self.set_ops()?;
        // `n^2 for n = [1...5]`, with or without brackets around it.
        if matches!(self.peek(), Some(Tok::OpName(n)) if n == "for") {
            self.pos += 1;
            return Ok(Expr::Comprehension(Box::new(e), self.generators()?));
        }
        if !self.eat(&Tok::Arrow) {
            return Ok(e);
        }
        let Expr::Var(name) = e else {
            return Err("Only a variable can be updated by an action, as in a \\to a+1".into());
        };
        if self.peek().is_none() {
            return Err("Incomplete expression".into());
        }
        Ok(Expr::Update(name, Box::new(self.sum()?)))
    }

    /// `A ∪ B`, `A ∩ B` and `A ∖ B` between lists, looser than `+`.
    fn set_ops(&mut self) -> Result<Expr, String> {
        let mut e = self.sum()?;
        loop {
            let f = match self.peek() {
                Some(Tok::Cup) => ShapeFn::Union,
                Some(Tok::Cap) => ShapeFn::Intersect,
                Some(Tok::SetMinus) => ShapeFn::SetMinus,
                _ => return Ok(e),
            };
            self.pos += 1;
            if self.peek().is_none() {
                return Err("Incomplete expression".into());
            }
            e = Expr::Shape(f, vec![e, self.sum()?]);
        }
    }

    // ---- Statements: logic, quantifiers and sets -----------------------------
}

/// Whether `[...]` straight after `e` indexes it (`L[2]`) rather than
/// starting a new factor.
fn indexable(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Var(_)
            | Expr::List(_)
            | Expr::Range(..)
            | Expr::Comprehension(..)
            | Expr::Index(..)
            | Expr::Filter(..)
            | Expr::Apply(..)
    )
}

/// The variables of a derivative written as a fraction, in the order they
/// are written: `\frac{d}{dx}` gives x, `\frac{d^2}{dx^2}` gives x, x and
/// `\frac{\partial^2}{\partial x\partial y}` gives x, y. None when the
/// fraction isn't a derivative; Err when it looks like one whose orders
/// don't add up.
/// `∂f`, `∂²u` or `d f`: the d (with its power) and what follows it.
fn leading_d(num: &Expr) -> Option<(Expr, Expr)> {
    fn factors(e: &Expr, out: &mut Vec<Expr>) {
        match e {
            Expr::Mul(a, b) => {
                factors(a, out);
                factors(b, out);
            }
            other => out.push(other.clone()),
        }
    }
    let mut fs = Vec::new();
    factors(num, &mut fs);
    let is_d = |e: &Expr| matches!(e, Expr::Var(d) if d == "d" || d == "partial");
    let d = fs.first()?.clone();
    let ok = is_d(&d) || matches!(&d, Expr::Pow(b, _) if is_d(b));
    if !ok || fs.len() < 2 {
        return None;
    }
    let body = fs[1..]
        .iter()
        .cloned()
        .reduce(|a, b| Expr::bin(Expr::Mul, a, b))?;
    Some((d, body))
}

fn derivative_vars(num: &Expr, den: &Expr) -> Result<Option<Vec<String>>, String> {
    let is_d = |e: &Expr| matches!(e, Expr::Var(d) if d == "d" || d == "partial");
    let whole = |e: &Expr| match e {
        Expr::Num(k) if k.fract() == 0.0 && *k >= 1.0 && *k <= 20.0 => Some(*k as usize),
        _ => None,
    };
    let order = match num {
        e if is_d(e) => 1,
        Expr::Pow(d, k) if is_d(d) => match whole(k) {
            Some(k) => k,
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    // The bottom as a list of factors, left to right.
    fn factors(e: &Expr, out: &mut Vec<Expr>) {
        match e {
            Expr::Mul(a, b) => {
                factors(a, out);
                factors(b, out);
            }
            other => out.push(other.clone()),
        }
    }
    let mut fs = Vec::new();
    factors(den, &mut fs);
    if fs.len() < 2 || !is_d(&fs[0]) {
        return Ok(None);
    }
    let partial = matches!(num, Expr::Var(p) if p == "partial")
        || matches!(num, Expr::Pow(p, _) if **p == Expr::Var("partial".into()));
    let mut vars = Vec::new();
    let mut i = 0;
    while i < fs.len() {
        if !is_d(&fs[i]) {
            return Ok(None);
        }
        let (v, k) = match fs.get(i + 1) {
            Some(Expr::Var(v)) if !is_d(&Expr::Var(v.clone())) => (v.clone(), 1),
            Some(Expr::Pow(b, k)) => match (&**b, whole(k)) {
                (Expr::Var(v), Some(k)) if v != "d" && v != "partial" => (v.clone(), k),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        vars.extend(std::iter::repeat_n(v, k));
        i += 2;
    }
    if vars.len() != order {
        let d = if partial { "∂" } else { "d" };
        return Err(format!(
            "The orders don't match: {d}^{order} on top needs {order} variable{} below",
            if order == 1 { "" } else { "s" }
        ));
    }
    let distinct: std::collections::HashSet<&String> = vars.iter().collect();
    if !partial && distinct.len() > 1 {
        return Err("Use ∂ for a derivative in more than one variable".into());
    }
    Ok(Some(vars))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtins::Builtin::*;

    fn e(src: &str) -> Expr {
        match parse(src).unwrap() {
            Statement::Expr(e) => e,
            other => panic!("not an expression: {other:?}"),
        }
    }
    fn v(n: &str) -> Expr {
        Expr::Var(n.into())
    }
    fn n(x: f64) -> Expr {
        Expr::Num(x)
    }
    fn mul(a: Expr, b: Expr) -> Expr {
        Expr::bin(Expr::Mul, a, b)
    }
    fn pow(a: Expr, b: Expr) -> Expr {
        Expr::bin(Expr::Pow, a, b)
    }
    fn call(b: Builtin, args: Vec<Expr>) -> Expr {
        Expr::Call(b, args)
    }

    #[test]
    fn implicit_multiplication() {
        assert_eq!(e("2x"), mul(n(2.0), v("x")));
        assert_eq!(e("ab"), mul(v("a"), v("b")));
        assert_eq!(e("2\\pi r"), mul(mul(n(2.0), v("pi")), v("r")));
    }

    #[test]
    fn unary_minus_binds_looser_than_power() {
        assert_eq!(e("-x^2"), Expr::Neg(Box::new(pow(v("x"), n(2.0)))));
    }

    #[test]
    fn functions_without_brackets() {
        assert_eq!(e("\\sin x"), call(Sin, vec![v("x")]));
        assert_eq!(e("\\sin 2x"), call(Sin, vec![mul(n(2.0), v("x"))]));
        assert_eq!(
            e("\\sin x\\cos x"),
            mul(call(Sin, vec![v("x")]), call(Cos, vec![v("x")]))
        );
    }

    #[test]
    fn function_powers_and_inverses() {
        assert_eq!(e("\\sin^2x"), pow(call(Sin, vec![v("x")]), n(2.0)));
        assert_eq!(e("\\sin^{-1}x"), call(Arcsin, vec![v("x")]));
        assert_eq!(e("\\log_2x"), call(LogBase, vec![n(2.0), v("x")]));
    }

    #[test]
    fn subscripts_and_apply() {
        assert_eq!(e("a_1"), v("a_1"));
        assert_eq!(e("x_{12}"), v("x_12"));
        assert_eq!(
            e("f\\left(x+1\\right)"),
            Expr::Apply("f".into(), vec![Expr::bin(Expr::Add, v("x"), n(1.0))])
        );
    }

    #[test]
    fn differential_equations() {
        let ode = |src: &str| match parse(src).unwrap() {
            Statement::Relation(lhs, Relation::Eq, rhs) => (lhs, rhs),
            other => panic!("not an equation: {other:?}"),
        };
        let x_minus_y = Expr::bin(Expr::Sub, v("x"), v("y"));
        assert_eq!(ode("y'=x-y"), (v("y'"), x_minus_y.clone()));
        assert_eq!(ode("\\frac{dy}{dx}=x-y"), (v("y'"), x_minus_y.clone()));
        assert_eq!(ode("\\frac{d^2y}{dx^2}=-y").0, v("y''"));
        assert_eq!(ode("\\frac{d^{3}y}{dx^{3}}=y").0, v("y'''"));
        assert_eq!(ode("y''=-y'").1, Expr::Neg(Box::new(v("y'"))));
        assert_eq!(parse("y'="), Err("Incomplete expression".into()));
        // f'(x) is still a derivative, and d/dx still differentiates.
        assert!(matches!(ode("f'(x)=2").0, Expr::Prime(..)));
        assert!(matches!(e("\\frac{d}{dx}x^2"), Expr::Derivative(..)));
        // Partial and higher derivatives: the variable written last is
        // applied first.
        let d = |v: &str, b: Expr| Expr::Derivative(v.into(), Box::new(b));
        let x2y = Expr::bin(Expr::Mul, pow(v("x"), n(2.0)), v("y"));
        assert_eq!(e("\\frac{\\partial}{\\partial y}x^2y"), d("y", x2y.clone()));
        assert_eq!(e("\\frac{∂}{∂y}x^2y"), d("y", x2y.clone()));
        assert_eq!(
            e("\\frac{\\partial^2}{\\partial x\\partial y}x^2y"),
            d("x", d("y", x2y.clone()))
        );
        assert_eq!(
            e("\\frac{\\partial^{3}}{\\partial x^{2}\\partial y}x^2y"),
            d("x", d("x", d("y", x2y.clone())))
        );
        assert_eq!(e("\\frac{d^2}{dx^2}x^2y"), d("x", d("x", x2y.clone())));
        assert_eq!(
            e("\\nabla\\left(x^2y\\right)"),
            Expr::bin(Expr::Point, d("x", x2y.clone()), d("y", x2y))
        );
        assert!(parse("\\frac{d^2}{dx}x").is_err());
        assert!(parse("\\frac{d^2}{dxdy}x").is_err());
        assert!(parse("\\partial x").is_err());
        // Leibniz form, with what is differentiated on top.
        assert_eq!(e("\\frac{\\partial f}{\\partial x}"), d("x", v("f")));
        assert_eq!(
            e("\\frac{\\partial^{2}u}{\\partial x^{2}}"),
            d("x", d("x", v("u")))
        );
        assert_eq!(
            e("\\frac{\\partial^2f}{\\partial x\\partial y}"),
            d("x", d("y", v("f")))
        );
        assert_eq!(e("\\frac{df}{dt}"), d("t", v("f")));
        // Systems, either way round.
        let point = |a: Expr, b: Expr| Expr::bin(Expr::Point, a, b);
        let system = (
            point(v("x'"), v("y'")),
            point(v("y"), Expr::Neg(Box::new(v("x")))),
        );
        assert_eq!(ode("x'=y,y'=-x"), system);
        assert_eq!(ode("y'=-x,x'=y"), system);
        assert_eq!(ode("\\frac{dx}{dt}=y,\\frac{dy}{dt}=-x"), system);
        assert_eq!(ode("\\left(x',y'\\right)=\\left(y,-x\\right)"), system);
        assert!(parse("x'=y,x'=1").is_err());
    }

    #[test]
    fn roots_fractions_abs() {
        assert_eq!(e("\\sqrt[3]{x}"), call(Root, vec![n(3.0), v("x")]));
        assert_eq!(e("\\frac{1}{x}"), Expr::bin(Expr::Div, n(1.0), v("x")));
        assert_eq!(e("\\left|x\\right|"), call(Abs, vec![v("x")]));
        assert_eq!(e("|x|"), call(Abs, vec![v("x")]));
    }

    #[test]
    fn points_lists_and_ranges() {
        assert_eq!(
            e("\\left(1,a\\right)"),
            Expr::Point(Box::new(n(1.0)), Box::new(v("a")))
        );
        assert_eq!(e("\\left[1,2\\right]"), Expr::List(vec![n(1.0), n(2.0)]));
        assert_eq!(
            e("\\left[1...10\\right]"),
            Expr::Range(Box::new(n(1.0)), None, Box::new(n(10.0)))
        );
        assert_eq!(
            e("\\left[1,3,...,11\\right]"),
            Expr::Range(Box::new(n(1.0)), Some(Box::new(n(3.0))), Box::new(n(11.0)))
        );
        assert_eq!(
            e("L\\left[2\\right]"),
            Expr::Index(Box::new(v("L")), Box::new(n(2.0)))
        );
        assert_eq!(e("p.x"), Expr::Coord(Box::new(v("p")), Coord::X));
        assert!(matches!(
            e("\\left[n^2\\operatorname{for}n=\\left[1...5\\right]\\right]"),
            Expr::Comprehension(_, ref g) if g[0].0 == "n"
        ));
    }

    #[test]
    fn piecewise_and_chains() {
        let Expr::Piecewise(branches, otherwise) = e("\\left\\{x<0:-x,x\\right\\}") else {
            panic!()
        };
        assert_eq!(branches.len(), 1);
        assert_eq!(otherwise, Some(Box::new(v("x"))));
        // A restriction is worth 1 where it holds.
        let Expr::Mul(_, restriction) = e("x^2\\left\\{0<x<2\\right\\}") else {
            panic!()
        };
        let Expr::Piecewise(branches, None) = *restriction else {
            panic!()
        };
        assert_eq!(branches[0].0.relations, vec![Relation::Lt, Relation::Lt]);
        assert_eq!(branches[0].1, n(1.0));
        assert!(matches!(parse("-1<y<x").unwrap(), Statement::Chain(_)));
    }

    #[test]
    fn calculus() {
        assert_eq!(
            e("\\frac{d}{dx}x^2"),
            Expr::Derivative("x".into(), Box::new(pow(v("x"), n(2.0))))
        );
        assert_eq!(
            e("f''\\left(x\\right)"),
            Expr::Prime("f".into(), 2, vec![v("x")])
        );
        assert_eq!(
            e("\\sum_{n=1}^{10}n^2"),
            Expr::Repeat(
                Repeat::Sum,
                "n".into(),
                Box::new(n(1.0)),
                Box::new(n(10.0)),
                Box::new(pow(v("n"), n(2.0)))
            )
        );
        // The body of a sum stops at +.
        assert!(matches!(e("\\sum_{n=1}^{3}n+1"), Expr::Add(..)));
        // The body of an integral runs to the dx, + and all.
        let Expr::Integral(var, _, _, body) = e("\\int_{0}^{x}t^2+1dt") else {
            panic!()
        };
        assert_eq!(var, "t");
        assert!(matches!(*body, Expr::Add(..)));
        assert!(parse("\\int_{0}^{1}t^2").is_err(), "no dt");
    }

    #[test]
    fn matrices_typed_in_place() {
        let n = |v: f64| Expr::Num(v);
        let row = |items: Vec<Expr>| Expr::List(items);
        assert_eq!(
            parse("2\\begin{bmatrix}1&\\\\x&4\\end{bmatrix}").unwrap(),
            Statement::Expr(Expr::bin(
                Expr::Mul,
                n(2.0),
                row(vec![
                    row(vec![n(1.0), n(0.0)]),
                    row(vec![Expr::Var("x".into()), n(4.0)])
                ])
            ))
        );
        assert_eq!(
            parse("\\begin{bmatrix}1&2\\\\3\\end{bmatrix}").unwrap_err(),
            "Every row of a matrix needs the same number of entries"
        );
    }

    #[test]
    fn friendly_errors() {
        assert_eq!(parse("y=").unwrap_err(), "Incomplete expression");
        assert_eq!(
            parse("\\sin").unwrap_err(),
            "Function 'sin' needs an argument"
        );
        assert_eq!(
            parse("\\operatorname{mod}\\left(3\\right)").unwrap_err(),
            "Function 'mod' takes 2 arguments"
        );
    }
}
