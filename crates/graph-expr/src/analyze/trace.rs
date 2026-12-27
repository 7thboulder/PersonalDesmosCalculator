//! Explaining why a number came out undefined.

use super::*;

/// A number worked out while explaining an undefined answer, with the form
/// that first made it undefined, such as `\frac{1}{0}`.
pub(super) type Traced = (f64, Option<String>);

/// How deep `Env::trace` follows function calls and variables.
pub(super) const TRACE_DEPTH: usize = 32;

/// `\frac{n}{0}`.
pub(super) fn over_zero(n: f64) -> String {
    let sign = if n < 0.0 { "-" } else { "" };
    format!(
        "{sign}\\frac{{{}}}{{0}}",
        crate::format::value_latex(n.abs())
    )
}

/// A call to a built-in function written as LaTeX, as in `\ln\left(0\right)`.
pub(super) fn call_latex(f: Builtin, args: &[f64]) -> String {
    let parts: Vec<String> = args
        .iter()
        .map(|a| crate::format::value_latex(*a))
        .collect();
    let joined = parts.join(",");
    match f {
        Builtin::Sqrt => return format!("\\sqrt{{{joined}}}"),
        Builtin::Factorial => return format!("\\left({joined}\\right)!"),
        _ => {}
    }
    const COMMANDS: &[&str] = &[
        "sin", "cos", "tan", "csc", "sec", "cot", "arcsin", "arccos", "arctan", "sinh", "cosh",
        "tanh", "csch", "sech", "coth", "ln", "log", "exp",
    ];
    let name = f.name();
    let head = match name {
        "Γ" => "\\Gamma".to_owned(),
        "ψ" => "\\psi".to_owned(),
        "ζ" => "\\zeta".to_owned(),
        n if COMMANDS.contains(&n) => format!("\\{n}"),
        n if n.chars().count() == 1 => n.to_owned(),
        n => format!("\\operatorname{{{n}}}"),
    };
    format!("{head}\\left({joined}\\right)")
}

/// The form that makes a built-in function undefined at `args`, all of them
/// finite numbers, when its answer `v` is not a finite number. None when the
/// answer only overflowed, as e^1000 does.
pub(super) fn call_form(f: Builtin, args: &[f64], v: f64) -> Option<String> {
    let x = args.first().copied().unwrap_or(f64::NAN);
    match f {
        // tan = sin/cos and cot = cos/sin, so at a pole they are ±1/0.
        Builtin::Tan => Some(over_zero(crate::builtins::sin(x))),
        Builtin::Cot => Some(over_zero(crate::builtins::cos(x))),
        Builtin::Sec | Builtin::Csc => Some(over_zero(1.0)),
        Builtin::Exp | Builtin::Sinh | Builtin::Cosh if v.is_infinite() => None,
        Builtin::Factorial | Builtin::Gamma if v.is_infinite() && x > 0.0 => None,
        _ => Some(call_latex(f, args)),
    }
}

/// A binary operation on traced numbers: the first form that went
/// undefined is carried along until the answer is a number again.
pub(super) fn trace_op(op: BinOp, a: Traced, b: Traced) -> Traced {
    let v = op.apply(a.0, b.0);
    if v.is_finite() {
        return (v, None);
    }
    if let Some(form) = a.1.or(b.1) {
        return (v, Some(form));
    }
    if !(a.0.is_finite() && b.0.is_finite()) {
        return (v, None);
    }
    let form = match op {
        BinOp::Div if b.0 == 0.0 => Some(over_zero(a.0)),
        // 0^-n is 1/0^n.
        BinOp::Pow if a.0 == 0.0 && b.0 < 0.0 => Some(over_zero(1.0)),
        BinOp::Pow if v.is_nan() => Some(format!(
            "\\left({}\\right)^{{{}}}",
            crate::format::value_latex(a.0),
            crate::format::value_latex(b.0)
        )),
        _ => None,
    };
    (v, form)
}

impl Env {
    /// Why a row's number came out undefined: the form where it first went
    /// undefined, such as `\frac{1}{0}` for tan(π/2). None when the number
    /// only overflowed, or the row uses something this can't follow.
    pub(super) fn undefined_form(&mut self, e: &Expr) -> Option<String> {
        let (v, form) = self.trace(e, &[], 0)?;
        if v.is_finite() {
            return None;
        }
        form
    }

    /// Works `e` out again as a plain number, noting the form of anything
    /// that goes undefined on the way. Only run on a row whose answer is
    /// already known to be undefined, so it favours being simple over fast.
    pub(super) fn trace(
        &mut self,
        e: &Expr,
        scope: &[(String, Traced)],
        depth: usize,
    ) -> Option<Traced> {
        if depth > TRACE_DEPTH {
            return None;
        }
        if let Some(m) =
            e.product_power(&|n| self.funcs.contains_key(n) && !scope.iter().any(|(s, _)| s == n))
        {
            return self.trace(&m, scope, depth);
        }
        Some(match e {
            Expr::Num(v) => (*v, None),
            Expr::Var(name) => {
                if let Some((_, v)) = scope.iter().rev().find(|(n, _)| n == name) {
                    return Some(v.clone());
                }
                if let Some((_, v)) = CONSTANTS.iter().find(|(c, _)| c == name) {
                    return Some((*v, None));
                }
                if !self.vars.contains_key(name) {
                    return None;
                }
                let n = match self.value_of(name, &mut HashSet::new()).ok()? {
                    Value::Number(n) => n,
                    _ => return None,
                };
                if n.is_finite() {
                    (n, None)
                } else {
                    let body = self.vars.get(name)?.clone();
                    let form = self.trace(&body, &[], depth + 1).and_then(|t| t.1);
                    (n, form)
                }
            }
            Expr::Neg(a) => {
                let (v, form) = self.trace(a, scope, depth)?;
                (-v, form)
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b) => {
                let op = match e {
                    Expr::Add(..) => BinOp::Add,
                    Expr::Sub(..) => BinOp::Sub,
                    Expr::Mul(..) => BinOp::Mul,
                    Expr::Div(..) => BinOp::Div,
                    _ => BinOp::Pow,
                };
                let a = self.trace(a, scope, depth)?;
                let b = self.trace(b, scope, depth)?;
                trace_op(op, a, b)
            }
            Expr::Factorial(a) => {
                let a = self.trace(a, scope, depth)?;
                self.trace_call(Builtin::Factorial, vec![a])
            }
            Expr::Call(f, args) => {
                if f.reads_whole_list() {
                    return None;
                }
                let mut traced = Vec::with_capacity(args.len());
                for a in args {
                    traced.push(self.trace(a, scope, depth)?);
                }
                self.trace_call(*f, traced)
            }
            // A recursive function's calls aren't followed.
            Expr::Apply(name, _) if self.recursive.contains(name) => return None,
            Expr::Apply(name, args) => {
                if let Some(f) = self.funcs.get(name).cloned() {
                    if f.params.len() != args.len() {
                        return None;
                    }
                    let mut inner = Vec::with_capacity(args.len());
                    for (p, a) in f.params.iter().zip(args) {
                        inner.push((p.clone(), self.trace(a, scope, depth)?));
                    }
                    return self.trace(&f.body, &inner, depth + 1);
                }
                // `a(x+1)` with no function a is a product.
                let [arg] = &args[..] else {
                    return None;
                };
                let a = self.trace(&Expr::Var(name.clone()), scope, depth)?;
                let b = self.trace(arg, scope, depth)?;
                trace_op(BinOp::Mul, a, b)
            }
            Expr::Piecewise(branches, otherwise) => {
                for (condition, value) in branches {
                    let mut operands = Vec::with_capacity(condition.operands.len());
                    for o in &condition.operands {
                        operands.push(self.trace(o, scope, depth)?);
                    }
                    if let Some(bad) = operands.iter().find(|o| o.0.is_nan()) {
                        return Some((f64::NAN, bad.1.clone()));
                    }
                    let holds = condition.relations.iter().enumerate().all(|(i, r)| {
                        let op = match r {
                            Relation::Eq => BinOp::Eq,
                            Relation::Lt => BinOp::Lt,
                            Relation::Gt => BinOp::Gt,
                            Relation::Le => BinOp::Le,
                            Relation::Ge => BinOp::Ge,
                        };
                        op.apply(operands[i].0, operands[i + 1].0) == 1.0
                    });
                    if holds {
                        return self.trace(value, scope, depth);
                    }
                }
                match otherwise {
                    Some(o) => self.trace(o, scope, depth)?,
                    None => (f64::NAN, None),
                }
            }
            _ => return None,
        })
    }

    pub(super) fn trace_call(&self, f: Builtin, args: Vec<Traced>) -> Traced {
        let values: Vec<f64> = args.iter().map(|a| a.0).collect();
        let v = f.eval(&values);
        if v.is_finite() {
            return (v, None);
        }
        if let Some(form) = args.into_iter().find_map(|a| a.1) {
            return (v, Some(form));
        }
        if !values.iter().all(|a| a.is_finite()) {
            return (v, None);
        }
        (v, call_form(f, &values, v))
    }
}
/// `e` with each `f(a)` whose `f` isn't a function (`is_product`) read as
/// the product f·a, as Desmos does.
pub(super) fn products(e: &Expr, is_product: &dyn Fn(&str) -> bool) -> Expr {
    let b = |x: &Expr| Box::new(products(x, is_product));
    if let Some(m) = e.product_power(&|n| !is_product(n)) {
        return products(&m, is_product);
    }
    match e {
        Expr::Apply(name, args) if args.len() == 1 && is_product(name) => {
            Expr::Mul(Box::new(Expr::Var(name.clone())), b(&args[0]))
        }
        Expr::Apply(name, args) => Expr::Apply(
            name.clone(),
            args.iter().map(|a| products(a, is_product)).collect(),
        ),
        Expr::Neg(a) => Expr::Neg(b(a)),
        Expr::Factorial(a) => Expr::Factorial(b(a)),
        Expr::Add(x, y) => Expr::Add(b(x), b(y)),
        Expr::Sub(x, y) => Expr::Sub(b(x), b(y)),
        Expr::Mul(x, y) => Expr::Mul(b(x), b(y)),
        Expr::Div(x, y) => Expr::Div(b(x), b(y)),
        Expr::Pow(x, y) => Expr::Pow(b(x), b(y)),
        Expr::Call(f, args) => {
            Expr::Call(*f, args.iter().map(|a| products(a, is_product)).collect())
        }
        other => other.clone(),
    }
}
