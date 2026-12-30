//! Turns a resolved expression into a flat stack program that evaluates
//! quickly for many x values.

use crate::builtins::{self, Builtin};
use crate::calculus::integrate;

/// What a `Low::Integral` node adds up over its hole: the integral, or
/// (with an infinite bound) the sum or product of the values at whole
/// numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accum {
    Integral,
    Sum,
    Product,
    /// The impulses of a Dirac delta δ⁽ⁿ⁾(g) inside an integral, n the
    /// order: the body is `Call(Dirac, [g, c])`, and each zero r of g
    /// between the bounds adds (−1)ⁿ c⁽ⁿ⁾(r) / (|g'(r)| g'(r)ⁿ).
    Dirac(u8),
}

/// Most terms an infinite sum looks at for each point of a graph.
const GRAPH_TERMS: usize = 1 << 12;

/// `f` integrated from `lo` to `hi`, or summed or multiplied over the
/// whole numbers between them, numerically.
pub fn accumulate(
    how: Accum,
    f: &mut dyn FnMut(f64) -> f64,
    lo: f64,
    hi: f64,
    terms: usize,
) -> f64 {
    let mut term = |k: f64| Some(f(k));
    // Finite bounds here come from bounds that vary (Σ_{k=1}^{x}); a range
    // too long to add up quickly is left undefined.
    if how != Accum::Integral && lo.is_finite() && hi.is_finite() && hi - lo > 1e6 {
        return f64::NAN;
    }
    match how {
        Accum::Integral => integrate(f, lo, hi),
        // Worked out by `dirac_sum`, which reads two functions.
        Accum::Dirac(_) => f64::NAN,
        Accum::Sum => crate::series::sum(&mut term, lo, hi, terms).map_or(f64::NAN, |o| o.number()),
        Accum::Product => {
            crate::series::product(&mut term, lo, hi, terms).map_or(f64::NAN, |o| o.number())
        }
    }
}
/// How many points `dirac_sum` looks at for the zeros of a delta's
/// argument.
const DIRAC_SAMPLES: usize = 4096;

/// The integral of δ⁽ⁿ⁾(g(t)) c(t) from `lo` to `hi`: `f(0, t)` is g(t)
/// and `f(1, t)` is c(t). A zero at an end counts half, and the sum
/// changes sign when the bounds run backwards.
pub fn dirac_sum(f: &mut dyn FnMut(usize, f64) -> f64, lo: f64, hi: f64, order: u8) -> f64 {
    if lo.is_nan() || hi.is_nan() {
        return f64::NAN;
    }
    if lo == hi {
        return 0.0;
    }
    let (lo, hi, sign) = if lo < hi {
        (lo, hi, 1.0)
    } else {
        (hi, lo, -1.0)
    };
    match impulses(f, lo, hi, order) {
        Some(found) => {
            sign * found
                .iter()
                .map(|&(r, w)| if r <= lo || r >= hi { 0.5 * w } else { w })
                .sum::<f64>()
        }
        None => f64::NAN,
    }
}

/// Where δ⁽ⁿ⁾(g(t)) c(t) has its impulses for lo ≤ t ≤ hi, and the weight
/// of each: (−1)ⁿ c⁽ⁿ⁾(r) / (|g'(r)| g'(r)ⁿ) at each zero r of g. None
/// when g only touches 0, as in δ(x²), which has no weight.
pub fn impulses(
    f: &mut dyn FnMut(usize, f64) -> f64,
    lo: f64,
    hi: f64,
    order: u8,
) -> Option<Vec<(f64, f64)>> {
    // Infinite bounds are looked over through t = tan u.
    let finite = lo.is_finite() && hi.is_finite();
    let (ua, ub) = if finite {
        (lo, hi)
    } else {
        (lo.atan(), hi.atan())
    };
    let at = |u: f64| if finite { u } else { u.tan() };
    let mut roots: Vec<f64> = Vec::new();
    let push = |r: f64, roots: &mut Vec<f64>| {
        if !roots
            .iter()
            .any(|q| (q - r).abs() <= 1e-9 * (1.0 + r.abs()))
        {
            roots.push(r);
        }
    };
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..=DIRAC_SAMPLES {
        let t = if i == 0 {
            lo
        } else if i == DIRAC_SAMPLES {
            hi
        } else {
            at(ua + (ub - ua) * i as f64 / DIRAC_SAMPLES as f64)
        };
        if !t.is_finite() {
            prev = None;
            continue;
        }
        let g = f(0, t);
        if g == 0.0 {
            push(t, &mut roots);
        } else if let Some((pt, pg)) = prev {
            if g.is_finite() && pg.is_finite() && pg != 0.0 && (g < 0.0) != (pg < 0.0) {
                // Bisect to the crossing; a jump (a pole) is not a zero.
                let (mut a, mut b, mut ga) = (pt, t, pg);
                for _ in 0..200 {
                    let m = 0.5 * (a + b);
                    if m <= a || m >= b {
                        break;
                    }
                    let gm = f(0, m);
                    if gm == 0.0 {
                        a = m;
                        b = m;
                        break;
                    }
                    if (gm < 0.0) == (ga < 0.0) {
                        a = m;
                        ga = gm;
                    } else {
                        b = m;
                    }
                }
                let r = 0.5 * (a + b);
                let scale = pg.abs().max(g.abs());
                if f(0, r).abs() <= 1e-6 * scale.max(1e-300) || a == b {
                    push(r, &mut roots);
                }
            }
        }
        prev = g.is_finite().then_some((t, g));
    }
    let mut found = Vec::new();
    for r in roots {
        let h = 1e-3 * (1.0 + r.abs());
        let slope = (8.0 * (f(0, r + h) - f(0, r - h)) - (f(0, r + 2.0 * h) - f(0, r - 2.0 * h)))
            / (12.0 * h);
        if slope == 0.0 || !slope.is_finite() {
            return None;
        }
        let c = match order {
            0 => f(1, r),
            n => {
                // The n-th derivative of c at r, by central differences.
                let n = n as i32;
                if n > 4 {
                    return None;
                }
                let mut diff = |h: f64| {
                    let mut d = 0.0;
                    for k in 0..=n {
                        let binom = (1..=k).fold(1.0, |acc, i| acc * (n - i + 1) as f64 / i as f64);
                        let s = if k % 2 == 0 { 1.0 } else { -1.0 };
                        d += s * binom * f(1, r + (n as f64 / 2.0 - k as f64) * h);
                    }
                    d / h.powi(n)
                };
                // Richardson: two step sizes cancel the h² error.
                let h = 2e-2 * (1.0 + r.abs());
                let d = (4.0 * diff(0.5 * h) - diff(h)) / 3.0;
                if n % 2 == 1 {
                    -d / slope.powi(n)
                } else {
                    d / slope.powi(n)
                }
            }
        };
        found.push((r, c / slope.abs()));
    }
    Some(found)
}

/// The Dirac deltas in `body` whose argument reads what `test` looks
/// for, outside integrals inside it: each call once.
fn dirac_calls(body: &Low, test: &dyn Fn(&Low) -> bool, out: &mut Vec<Low>) {
    match body {
        Low::Call(Builtin::Dirac, args) if !args.is_empty() && test(&args[0]) => {
            if !out.contains(body) {
                out.push(body.clone());
            }
        }
        Low::Neg(a) => dirac_calls(a, test, out),
        Low::Bin(_, a, b) => {
            dirac_calls(a, test, out);
            dirac_calls(b, test, out);
        }
        Low::Call(_, args) | Low::Recur(_, _, args) | Low::SelfCall(_, args) => {
            args.iter().for_each(|a| dirac_calls(a, test, out))
        }
        Low::Select(c, a, b) => {
            dirac_calls(c, test, out);
            dirac_calls(a, test, out);
            dirac_calls(b, test, out);
        }
        Low::Const(_) | Low::Arg(_) | Low::Hole(_) | Low::Integral { .. } => {}
    }
}

/// `body` with each node `with` gives a replacement for replaced.
fn replace_nodes(body: &Low, with: &dyn Fn(&Low) -> Option<Low>) -> Low {
    if let Some(l) = with(body) {
        return l;
    }
    let b = |l: &Low| Box::new(replace_nodes(l, with));
    let all = |args: &[Low]| args.iter().map(|a| replace_nodes(a, with)).collect();
    match body {
        Low::Neg(a) => Low::Neg(b(a)),
        Low::Bin(op, x, y) => Low::Bin(*op, b(x), b(y)),
        Low::Call(f, args) => Low::Call(*f, all(args)),
        Low::Select(c, x, y) => Low::Select(b(c), b(x), b(y)),
        Low::Recur(r, i, args) => Low::Recur(Arc::clone(r), *i, all(args)),
        Low::SelfCall(i, args) => Low::SelfCall(*i, all(args)),
        other => other.clone(),
    }
}

/// One impulse family of an expression with deltas in it: δ⁽ⁿ⁾(g) times
/// the coefficient c.
#[derive(Clone, Debug, PartialEq)]
pub struct DiracPart {
    pub g: Low,
    pub coef: Low,
    pub order: u8,
}

/// Splits `body` into its ordinary part, every delta (of an argument
/// `test` accepts) set to 0, and its impulses. The coefficient of each
/// delta is what the body gains when that delta alone is 1, which is
/// exact when the body is linear in its deltas, as a sum of terms
/// c(t)·δ(g(t)) is.
pub fn dirac_parts(body: &Low, test: &dyn Fn(&Low) -> bool) -> (Low, Vec<DiracPart>) {
    let mut deltas = Vec::new();
    dirac_calls(body, test, &mut deltas);
    if deltas.is_empty() {
        return (body.clone(), Vec::new());
    }
    let set = |one: Option<&Low>| {
        replace_nodes(body, &|l| {
            deltas
                .contains(l)
                .then(|| Low::Const(if Some(l) == one { 1.0 } else { 0.0 }))
        })
    };
    let smooth = set(None);
    let parts = deltas
        .iter()
        .map(|d| {
            let Low::Call(_, args) = d else {
                unreachable!()
            };
            let order = match args.get(1) {
                Some(Low::Const(n)) if *n >= 0.0 && n.fract() == 0.0 && *n < 8.0 => *n as u8,
                _ => 0,
            };
            DiracPart {
                g: args[0].clone(),
                coef: Low::Bin(BinOp::Sub, Box::new(set(Some(d))), Box::new(smooth.clone())),
                order,
            }
        })
        .collect();
    (smooth, parts)
}

/// The integral of `body` over `Hole(hole)` from `lo` to `hi`, with each
/// Dirac delta of the variable worked out as its impulses.
pub fn integral(hole: u32, body: Low, lo: Low, hi: Low) -> Low {
    let (smooth, parts) = dirac_parts(&body, &|g| g.uses_hole(hole));
    let mut total = Low::Integral {
        how: Accum::Integral,
        hole,
        body: Box::new(smooth),
        lo: Box::new(lo.clone()),
        hi: Box::new(hi.clone()),
    };
    for p in parts {
        let spikes = Low::Integral {
            how: Accum::Dirac(p.order),
            hole,
            body: Box::new(Low::Call(Builtin::Dirac, vec![p.g, p.coef])),
            lo: Box::new(lo.clone()),
            hi: Box::new(hi.clone()),
        };
        total = Low::Bin(BinOp::Add, Box::new(total), Box::new(spikes));
    }
    total
}

use crate::interval::Interval;
use crate::recursion::Recursion;
use std::sync::Arc;

/// Which variable a leaf reads. Curves of one variable use only `Arg::X`,
/// whichever axis they run along; implicit relations use both. `Local`
/// slots hold the variable of an integral being evaluated, one slot per
/// level of nesting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    X,
    Y,
    /// The third coordinate, for relations in 3D.
    Z,
    Local(u8),
    /// A further value the program reads, after x, y and z: a
    /// differential equation's y'' and up.
    Extra(u8),
}

/// How deeply integrals may nest.
pub const MAX_LOCALS: usize = 4;
/// How many further values a program can read, as [`Arg::Extra`].
pub const MAX_EXTRA: usize = 12;
/// Locals first, then the extra values.
const SLOTS: usize = MAX_LOCALS + MAX_EXTRA;

/// An expression with every name resolved: variables are numbers, functions
/// are inlined and the graph variables are `Arg`s.
#[derive(Clone, Debug, PartialEq)]
pub enum Low {
    Const(f64),
    Arg(Arg),
    Neg(Box<Low>),
    Bin(BinOp, Box<Low>, Box<Low>),
    Call(Builtin, Vec<Low>),
    /// The second value where the first is 1 (true), the third where it is
    /// 0 (false), and undefined where the condition is.
    Select(Box<Low>, Box<Low>, Box<Low>),
    /// A stand-in for a variable while an expression is differentiated or
    /// integrated over it. Replaced before compiling, except as the variable
    /// of an integral.
    Hole(u32),
    /// The integral of `body` over `Hole(hole)` from `lo` to `hi`, or its
    /// infinite sum or product, as `how` says.
    Integral {
        how: Accum,
        hole: u32,
        body: Box<Low>,
        lo: Box<Low>,
        hi: Box<Low>,
    },
    /// A call to function `.1` of a group of functions that call
    /// themselves, worked out when the program runs.
    Recur(Arc<Recursion>, u16, Vec<Low>),
    /// Inside a recursive function's body: a call to function `.0` of its
    /// own group.
    SelfCall(u16, Vec<Low>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    /// Comparisons give 1 for true and 0 for false, or undefined when
    /// either side is.
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
}

impl BinOp {
    fn apply_interval(self, a: Interval, b: Interval) -> Interval {
        match self {
            BinOp::Add => a.add(b),
            BinOp::Sub => a.sub(b),
            BinOp::Mul => a.mul(b),
            BinOp::Div => a.div(b),
            BinOp::Pow => a.pow(b),
            BinOp::Lt => a.compare(b, |x, y| x < y),
            BinOp::Le => a.compare(b, |x, y| x <= y),
            BinOp::Gt => a.compare(b, |x, y| x > y),
            BinOp::Ge => a.compare(b, |x, y| x >= y),
            BinOp::Eq => a.compare(b, |x, y| x == y),
        }
    }

    pub fn apply(self, a: f64, b: f64) -> f64 {
        match self {
            BinOp::Add => a + b,
            BinOp::Sub => a - b,
            BinOp::Mul => a * b,
            BinOp::Div => a / b,
            BinOp::Pow => builtins::pow(a, b),
            BinOp::Lt => truth(a, b, a < b),
            BinOp::Le => truth(a, b, a <= b),
            BinOp::Gt => truth(a, b, a > b),
            BinOp::Ge => truth(a, b, a >= b),
            BinOp::Eq => truth(a, b, a == b),
        }
    }
}

fn truth(a: f64, b: f64, holds: bool) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if holds {
        1.0
    } else {
        0.0
    }
}

/// What a piecewise branch gives for condition `c`.
fn select(c: f64, then: f64, otherwise: f64) -> f64 {
    if c.is_nan() {
        f64::NAN
    } else if c != 0.0 {
        then
    } else {
        otherwise
    }
}

impl Low {
    pub fn uses(&self, arg: Arg) -> bool {
        self.any(&|l| matches!(l, Low::Arg(a) if *a == arg))
    }

    pub fn uses_arg(&self) -> bool {
        self.uses(Arg::X) || self.uses(Arg::Y) || self.uses(Arg::Z)
    }

    pub fn uses_hole(&self, hole: u32) -> bool {
        self.any(&|l| matches!(l, Low::Hole(h) if *h == hole))
    }

    /// Whether any leaf satisfies `test`.
    fn any(&self, test: &dyn Fn(&Low) -> bool) -> bool {
        match self {
            Low::Const(_) | Low::Arg(_) | Low::Hole(_) => test(self),
            Low::Neg(a) => a.any(test),
            Low::Bin(_, a, b) => a.any(test) || b.any(test),
            Low::Call(_, args) => args.iter().any(|a| a.any(test)),
            Low::Select(c, a, b) => c.any(test) || a.any(test) || b.any(test),
            Low::Integral { body, lo, hi, .. } => body.any(test) || lo.any(test) || hi.any(test),
            Low::Recur(_, _, args) | Low::SelfCall(_, args) => args.iter().any(|a| a.any(test)),
        }
    }

    /// Whether the expression reads a graph variable or a hole that is not
    /// in `bound` or bound by an integral inside it.
    fn reads_outside(&self, bound: &[u32]) -> bool {
        match self {
            Low::Const(_) => false,
            Low::Arg(_) => true,
            Low::Hole(h) => !bound.contains(h),
            Low::Neg(a) => a.reads_outside(bound),
            Low::Bin(_, a, b) => a.reads_outside(bound) || b.reads_outside(bound),
            Low::Call(_, args) => args.iter().any(|a| a.reads_outside(bound)),
            Low::Select(c, a, b) => {
                c.reads_outside(bound) || a.reads_outside(bound) || b.reads_outside(bound)
            }
            Low::Integral {
                hole, body, lo, hi, ..
            } => {
                let mut inner = bound.to_vec();
                inner.push(*hole);
                lo.reads_outside(bound) || hi.reads_outside(bound) || body.reads_outside(&inner)
            }
            Low::Recur(_, _, args) | Low::SelfCall(_, args) => {
                args.iter().any(|a| a.reads_outside(bound))
            }
        }
    }

    /// A copy with every leaf for which `f` gives a replacement replaced.
    pub fn map_leaves(&self, f: &dyn Fn(&Low) -> Option<Low>) -> Low {
        let b = |l: &Low| Box::new(l.map_leaves(f));
        match self {
            Low::Const(_) | Low::Arg(_) | Low::Hole(_) => f(self).unwrap_or_else(|| self.clone()),
            Low::Neg(a) => Low::Neg(b(a)),
            Low::Bin(op, x, y) => Low::Bin(*op, b(x), b(y)),
            Low::Call(g, args) => Low::Call(*g, args.iter().map(|a| a.map_leaves(f)).collect()),
            Low::Select(c, x, y) => Low::Select(b(c), b(x), b(y)),
            Low::Integral {
                how,
                hole,
                body,
                lo,
                hi,
            } => Low::Integral {
                how: *how,
                hole: *hole,
                body: b(body),
                lo: b(lo),
                hi: b(hi),
            },
            Low::Recur(r, i, args) => Low::Recur(
                Arc::clone(r),
                *i,
                args.iter().map(|a| a.map_leaves(f)).collect(),
            ),
            Low::SelfCall(i, args) => {
                Low::SelfCall(*i, args.iter().map(|a| a.map_leaves(f)).collect())
            }
        }
    }

    /// Replaces `Hole(hole)` with `with`.
    pub fn fill(&self, hole: u32, with: &Low) -> Low {
        self.map_leaves(&|l| match l {
            Low::Hole(h) if *h == hole => Some(with.clone()),
            _ => None,
        })
    }

    /// Folds every part that does not depend on the argument into a number.
    pub fn fold(self) -> Low {
        match self {
            Low::Neg(a) => match a.fold() {
                Low::Const(v) => Low::Const(-v),
                a => Low::Neg(Box::new(a)),
            },
            Low::Bin(op, a, b) => match (a.fold(), b.fold()) {
                (Low::Const(x), Low::Const(y)) => Low::Const(op.apply(x, y)),
                (a, b) => Low::Bin(op, Box::new(a), Box::new(b)),
            },
            Low::Call(f, args) => {
                let args: Vec<Low> = args.into_iter().map(Low::fold).collect();
                if args.iter().all(|a| matches!(a, Low::Const(_))) {
                    let values: Vec<f64> = args
                        .iter()
                        .map(|a| match a {
                            Low::Const(v) => *v,
                            _ => unreachable!(),
                        })
                        .collect();
                    Low::Const(f.eval(&values))
                } else {
                    Low::Call(f, args)
                }
            }
            Low::Select(c, a, b) => match c.fold() {
                Low::Const(v) if v.is_nan() => Low::Const(f64::NAN),
                Low::Const(v) if v != 0.0 => a.fold(),
                Low::Const(_) => b.fold(),
                c => Low::Select(Box::new(c), Box::new(a.fold()), Box::new(b.fold())),
            },
            Low::Integral {
                how,
                hole,
                body,
                lo,
                hi,
            } => {
                let (body, lo, hi) = (body.fold(), lo.fold(), hi.fold());
                // A definite integral of numbers alone is a number.
                let open = body.reads_outside(&[hole]);
                if let (Low::Const(a), Low::Const(b), false) = (&lo, &hi, open) {
                    let inner = body.fill(hole, &Low::Arg(Arg::Local(0))).fold();
                    if let (Accum::Dirac(order), Low::Call(Builtin::Dirac, parts)) = (how, &inner) {
                        let progs: Result<Vec<Program>, String> =
                            parts.iter().map(|p| Program::compile_at(p, 1)).collect();
                        if let Ok(progs) = progs {
                            let mut locals = [f64::NAN; SLOTS];
                            return Low::Const(dirac_sum(
                                &mut |which, t| {
                                    locals[0] = t;
                                    progs[which].run(f64::NAN, f64::NAN, f64::NAN, &mut locals)
                                },
                                *a,
                                *b,
                                order,
                            ));
                        }
                    }
                    // Slot 0 holds this integral's variable, so integrals
                    // inside it start at slot 1.
                    if let Ok(p) = Program::compile_at(&inner, 1) {
                        let mut locals = [f64::NAN; SLOTS];
                        return Low::Const(accumulate(
                            how,
                            &mut |t| {
                                locals[0] = t;
                                p.run(f64::NAN, f64::NAN, f64::NAN, &mut locals)
                            },
                            *a,
                            *b,
                            crate::series::MAX_TERMS,
                        ));
                    }
                }
                Low::Integral {
                    how,
                    hole,
                    body: Box::new(body),
                    lo: Box::new(lo),
                    hi: Box::new(hi),
                }
            }
            Low::Recur(r, i, args) => {
                let args: Vec<Low> = args.into_iter().map(Low::fold).collect();
                match constants(&args) {
                    Some(values) => Low::Const(r.call(i, &values)),
                    None => Low::Recur(r, i, args),
                }
            }
            Low::SelfCall(i, args) => Low::SelfCall(i, args.into_iter().map(Low::fold).collect()),
            other => other,
        }
    }
}

/// The values of arguments that are all numbers.
pub(crate) fn constants(args: &[Low]) -> Option<Vec<f64>> {
    args.iter()
        .map(|a| match a {
            Low::Const(v) => Some(*v),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Const(f64),
    Arg(Arg),
    Neg,
    Bin(BinOp),
    Call(Builtin, u8),
    /// Pops the else value, the then value and the condition.
    Select,
    /// Pops the upper and lower bounds and integrates sub-program `sub`
    /// between them, its variable held in local slot `slot`.
    Integral {
        how: Accum,
        sub: u16,
        slot: u8,
    },
    /// Pops `n` arguments and calls function `f` of recursive group `rec`.
    Recur {
        rec: u16,
        f: u16,
        n: u8,
    },
}

/// How many points [`Program::eval_lanes`] evaluates at once.
pub const LANES: usize = 8;

/// Deepest evaluation stack a program may need.
const MAX_STACK: usize = 128;
/// The stack most programs fit in.
const SMALL_STACK: usize = 16;

/// A compiled expression of one variable.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    ops: Vec<Op>,
    /// The bodies of integrals, evaluated by `Op::Integral`.
    subs: Vec<Program>,
    /// The groups of recursive functions `Op::Recur` calls.
    recs: Vec<Arc<Recursion>>,
    /// Deepest the stack gets, so most programs run on a small one.
    depth: usize,
}

impl Program {
    pub fn compile(expr: &Low) -> Result<Program, String> {
        let folded = expr.clone().fold();
        Program::compile_at(&folded, 0)
    }

    /// Compiles with `slot` the first local slot free for integrals.
    fn compile_at(expr: &Low, slot: u8) -> Result<Program, String> {
        let mut program = Program {
            ops: Vec::new(),
            subs: Vec::new(),
            recs: Vec::new(),
            depth: 0,
        };
        let depth = program.emit(expr, slot)?;
        if depth > MAX_STACK {
            return Err("Expression is too deeply nested".into());
        }
        program.depth = depth;
        Ok(program)
    }

    /// The value when the program does not depend on its argument.
    pub fn constant(&self) -> Option<f64> {
        match self.ops.as_slice() {
            [Op::Const(v)] => Some(*v),
            _ => None,
        }
    }

    /// Evaluates a program of one variable.
    pub fn eval(&self, x: f64) -> f64 {
        self.eval2(x, f64::NAN)
    }

    /// A hash that changes whenever the program does, so drawn lines can
    /// be kept while it stays the same. Only stable within one run.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // Debug writes every float exactly, and says which op is which.
        format!("{self:?}").hash(&mut h);
        h.finish()
    }

    /// The program's instructions, for backends that compile them further.
    pub fn ops(&self) -> &[Op] {
        &self.ops
    }

    /// True when the program reads either graph variable.
    pub fn uses_arg(&self) -> bool {
        self.reads(&|a| matches!(a, Arg::X | Arg::Y | Arg::Z | Arg::Extra(_)))
    }

    /// True when the program reads x.
    pub fn uses_x(&self) -> bool {
        self.reads(&|a| a == Arg::X)
    }

    /// True when the program reads y, so it needs a two-dimensional plot.
    pub fn uses_y(&self) -> bool {
        self.reads(&|a| a == Arg::Y)
    }

    fn reads(&self, test: &dyn Fn(Arg) -> bool) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, Op::Arg(a) if test(*a)))
            || self.subs.iter().any(|s| s.reads(test))
    }

    /// The range the program can take over a rectangle of the plane. Never
    /// narrower than the true range, so an interval that excludes zero
    /// proves the relation has no solution inside the rectangle.
    pub fn eval_interval(&self, x: Interval, y: Interval) -> Interval {
        let mut stack = [Interval::ANY; MAX_STACK];
        let mut top = 0usize;
        for op in &self.ops {
            match *op {
                Op::Const(v) => {
                    stack[top] = Interval::point(v);
                    top += 1;
                }
                Op::Arg(a) => {
                    stack[top] = match a {
                        Arg::X => x,
                        Arg::Y => y,
                        Arg::Z | Arg::Local(_) | Arg::Extra(_) => Interval::ANY,
                    };
                    top += 1;
                }
                Op::Neg => stack[top - 1] = stack[top - 1].neg(),
                Op::Bin(op) => {
                    top -= 1;
                    stack[top - 1] = op.apply_interval(stack[top - 1], stack[top]);
                }
                Op::Call(f, n) => {
                    let n = n as usize;
                    let value = Interval::call(f, &stack[top - n..top]);
                    top -= n - 1;
                    stack[top - 1] = value;
                }
                Op::Select => {
                    top -= 2;
                    stack[top - 1] = Interval::select(stack[top - 1], stack[top], stack[top + 1]);
                }
                Op::Integral { .. } => {
                    top -= 1;
                    stack[top - 1] = Interval::ANY;
                }
                Op::Recur { n, .. } => {
                    top -= n as usize;
                    stack[top] = Interval::ANY;
                    top += 1;
                }
            }
        }
        stack[0]
    }

    /// Evaluates a program of x and y.
    pub fn eval2(&self, x: f64, y: f64) -> f64 {
        self.eval3(x, y, f64::NAN)
    }

    /// Evaluates a program of x, y and z.
    pub fn eval3(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut locals = [f64::NAN; SLOTS];
        self.run(x, y, z, &mut locals)
    }

    /// Evaluates a program of x and a list of further values: the first
    /// is read as y, the second as z and the rest as [`Arg::Extra`].
    pub fn eval_n(&self, x: f64, values: &[f64]) -> f64 {
        let mut locals = [f64::NAN; SLOTS];
        let at = |i: usize| values.get(i).copied().unwrap_or(f64::NAN);
        for (i, v) in values.iter().skip(2).take(MAX_EXTRA).enumerate() {
            locals[MAX_LOCALS + i] = *v;
        }
        self.run(x, at(0), at(1), &mut locals)
    }

    /// Evaluates the program at [`LANES`] points at once, as
    /// [`eval_n`](Self::eval_n) does at one: `values[k]` holds value k at
    /// each point. Each step of the program runs over all the points
    /// before the next, so the arithmetic is done side by side (and the
    /// program is read once, not once per point).
    pub fn eval_lanes(&self, x: &[f64; LANES], values: &[[f64; LANES]]) -> [f64; LANES] {
        let simple = self.depth <= SMALL_STACK
            && self
                .ops
                .iter()
                .all(|op| !matches!(op, Op::Integral { .. } | Op::Recur { .. }));
        if !simple {
            let mut out = [0.0; LANES];
            let mut one = vec![0.0; values.len()];
            for (l, o) in out.iter_mut().enumerate() {
                for (k, v) in values.iter().enumerate() {
                    one[k] = v[l];
                }
                *o = self.eval_n(x[l], &one);
            }
            return out;
        }
        let nan = [f64::NAN; LANES];
        let mut stack = [[0.0f64; LANES]; SMALL_STACK];
        let mut top = 0usize;
        for op in &self.ops {
            match *op {
                Op::Const(v) => {
                    stack[top] = [v; LANES];
                    top += 1;
                }
                Op::Arg(a) => {
                    stack[top] = match a {
                        Arg::X => *x,
                        Arg::Y => values.first().copied().unwrap_or(nan),
                        Arg::Z => values.get(1).copied().unwrap_or(nan),
                        Arg::Local(_) => nan,
                        Arg::Extra(i) if (i as usize) < MAX_EXTRA => {
                            values.get(2 + i as usize).copied().unwrap_or(nan)
                        }
                        Arg::Extra(_) => nan,
                    };
                    top += 1;
                }
                Op::Neg => {
                    for v in &mut stack[top - 1] {
                        *v = -*v;
                    }
                }
                Op::Bin(op) => {
                    top -= 1;
                    let b = stack[top];
                    let a = &mut stack[top - 1];
                    match op {
                        BinOp::Add => (0..LANES).for_each(|l| a[l] += b[l]),
                        BinOp::Sub => (0..LANES).for_each(|l| a[l] -= b[l]),
                        BinOp::Mul => (0..LANES).for_each(|l| a[l] *= b[l]),
                        BinOp::Div => (0..LANES).for_each(|l| a[l] /= b[l]),
                        _ => (0..LANES).for_each(|l| a[l] = op.apply(a[l], b[l])),
                    }
                }
                Op::Call(f, n) => {
                    let n = n as usize;
                    let mut out = [0.0; LANES];
                    let mut args = [0.0f64; MAX_STACK];
                    for (l, o) in out.iter_mut().enumerate() {
                        for q in 0..n {
                            args[q] = stack[top - n + q][l];
                        }
                        *o = f.eval(&args[..n]);
                    }
                    top -= n - 1;
                    stack[top - 1] = out;
                }
                Op::Select => {
                    top -= 2;
                    for l in 0..LANES {
                        stack[top - 1][l] =
                            select(stack[top - 1][l], stack[top][l], stack[top + 1][l]);
                    }
                }
                Op::Integral { .. } | Op::Recur { .. } => unreachable!("run one at a time"),
            }
        }
        stack[0]
    }

    /// True when the program reads the further value `Arg::Extra(k)`.
    pub fn reads_extra(&self, k: u8) -> bool {
        self.reads(&|a| a == Arg::Extra(k))
    }

    /// True when the program reads z, so it is a relation in space.
    pub fn uses_z(&self) -> bool {
        self.reads(&|a| a == Arg::Z)
    }

    fn run(&self, x: f64, y: f64, z: f64, locals: &mut [f64; SLOTS]) -> f64 {
        // Clearing a full-size stack on every call cost as much as running
        // a short program.
        if self.depth <= SMALL_STACK {
            self.run_on::<SMALL_STACK>(x, y, z, locals)
        } else {
            self.run_on::<MAX_STACK>(x, y, z, locals)
        }
    }

    fn run_on<const N: usize>(&self, x: f64, y: f64, z: f64, locals: &mut [f64; SLOTS]) -> f64 {
        let mut stack = [0.0f64; N];
        let mut top = 0usize;
        for op in &self.ops {
            match *op {
                Op::Const(v) => {
                    stack[top] = v;
                    top += 1;
                }
                Op::Arg(a) => {
                    stack[top] = match a {
                        Arg::X => x,
                        Arg::Y => y,
                        Arg::Z => z,
                        Arg::Local(s) => locals[s as usize],
                        Arg::Extra(i) => locals[MAX_LOCALS + i as usize],
                    };
                    top += 1;
                }
                Op::Neg => stack[top - 1] = -stack[top - 1],
                Op::Bin(op) => {
                    top -= 1;
                    stack[top - 1] = op.apply(stack[top - 1], stack[top]);
                }
                Op::Call(f, n) => {
                    let n = n as usize;
                    let value = f.eval(&stack[top - n..top]);
                    top -= n - 1;
                    stack[top - 1] = value;
                }
                Op::Select => {
                    top -= 2;
                    stack[top - 1] = select(stack[top - 1], stack[top], stack[top + 1]);
                }
                Op::Integral {
                    how: Accum::Dirac(order),
                    sub,
                    slot,
                } => {
                    top -= 1;
                    let (lo, hi) = (stack[top - 1], stack[top]);
                    let (g, c) = (&self.subs[sub as usize], &self.subs[sub as usize + 1]);
                    let slot = slot as usize;
                    let saved = locals[slot];
                    let value = dirac_sum(
                        &mut |which, t| {
                            locals[slot] = t;
                            if which == 0 { g } else { c }.run(x, y, z, locals)
                        },
                        lo,
                        hi,
                        order,
                    );
                    locals[slot] = saved;
                    stack[top - 1] = value;
                }
                Op::Integral { how, sub, slot } => {
                    top -= 1;
                    let (lo, hi) = (stack[top - 1], stack[top]);
                    let body = &self.subs[sub as usize];
                    let slot = slot as usize;
                    let saved = locals[slot];
                    let value = accumulate(
                        how,
                        &mut |t| {
                            locals[slot] = t;
                            body.run(x, y, z, locals)
                        },
                        lo,
                        hi,
                        GRAPH_TERMS,
                    );
                    locals[slot] = saved;
                    stack[top - 1] = value;
                }
                Op::Recur { rec, f, n } => {
                    let n = n as usize;
                    let value = self.recs[rec as usize].call(f, &stack[top - n..top]);
                    top -= n;
                    stack[top] = value;
                    top += 1;
                }
            }
        }
        stack[0]
    }

    /// Appends ops for `e` and returns the stack depth they need. `slot` is
    /// the next free local slot for an integral's variable.
    fn emit(&mut self, e: &Low, slot: u8) -> Result<usize, String> {
        Ok(match e {
            Low::Const(v) => {
                self.ops.push(Op::Const(*v));
                1
            }
            Low::Arg(a) => {
                self.ops.push(Op::Arg(*a));
                1
            }
            Low::Hole(_) => {
                // Every hole is filled before compiling; one left over is a
                // variable with no value here.
                self.ops.push(Op::Const(f64::NAN));
                1
            }
            Low::Neg(a) => {
                let d = self.emit(a, slot)?;
                self.ops.push(Op::Neg);
                d
            }
            Low::Bin(op, a, b) => {
                let da = self.emit(a, slot)?;
                let db = self.emit(b, slot)?;
                self.ops.push(Op::Bin(*op));
                da.max(db + 1)
            }
            Low::Call(f, args) => {
                let mut depth = 0;
                for (i, a) in args.iter().enumerate() {
                    depth = depth.max(self.emit(a, slot)? + i);
                }
                self.ops.push(Op::Call(*f, args.len() as u8));
                depth.max(1)
            }
            Low::Select(c, a, b) => {
                let dc = self.emit(c, slot)?;
                let da = self.emit(a, slot)?;
                let db = self.emit(b, slot)?;
                self.ops.push(Op::Select);
                dc.max(da + 1).max(db + 2)
            }
            Low::Integral {
                how,
                hole,
                body,
                lo,
                hi,
            } => {
                if slot as usize >= MAX_LOCALS {
                    return Err("Integrals can nest at most 4 deep".into());
                }
                let dl = self.emit(lo, slot)?;
                let dh = self.emit(hi, slot)?;
                let inner = body.fill(*hole, &Low::Arg(Arg::Local(slot)));
                let sub = match (how, &inner) {
                    // A delta's argument and coefficient, one after the other.
                    (Accum::Dirac(_), Low::Call(Builtin::Dirac, parts)) if parts.len() == 2 => {
                        self.subs.push(Program::compile_at(&parts[0], slot + 1)?);
                        self.subs.push(Program::compile_at(&parts[1], slot + 1)?);
                        self.subs.len() - 2
                    }
                    (Accum::Dirac(_), _) => return Err("A delta's impulses lost their form".into()),
                    _ => {
                        self.subs.push(Program::compile_at(&inner, slot + 1)?);
                        self.subs.len() - 1
                    }
                };
                self.ops.push(Op::Integral {
                    how: *how,
                    sub: sub as u16,
                    slot,
                });
                dl.max(dh + 1)
            }
            Low::Recur(r, f, args) => {
                let mut depth = 1;
                for (i, a) in args.iter().enumerate() {
                    depth = depth.max(self.emit(a, slot)? + i);
                }
                let rec = match self.recs.iter().position(|x| Arc::ptr_eq(x, r)) {
                    Some(k) => k,
                    None => {
                        self.recs.push(Arc::clone(r));
                        self.recs.len() - 1
                    }
                };
                self.ops.push(Op::Recur {
                    rec: rec as u16,
                    f: *f,
                    n: u8::try_from(args.len()).map_err(|_| "Too many arguments")?,
                });
                depth
            }
            Low::SelfCall(..) => {
                // Only a recursive function's own body calls itself this
                // way, and bodies are run by `Recursion`, not compiled.
                self.ops.push(Op::Const(f64::NAN));
                1
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_and_folds() {
        // 2*3 + x^2
        let e = Low::Bin(
            BinOp::Add,
            Box::new(Low::Bin(
                BinOp::Mul,
                Box::new(Low::Const(2.0)),
                Box::new(Low::Const(3.0)),
            )),
            Box::new(Low::Bin(
                BinOp::Pow,
                Box::new(Low::Arg(Arg::X)),
                Box::new(Low::Const(2.0)),
            )),
        );
        let p = Program::compile(&e).unwrap();
        assert_eq!(p.eval(4.0), 22.0);
        assert_eq!(p.ops.len(), 5, "2*3 should fold to one constant");
        assert_eq!(
            Program::compile(&Low::Const(5.0)).unwrap().constant(),
            Some(5.0)
        );
    }

    #[test]
    fn intervals_bound_every_sample() {
        // (x - 1)^2 + y^2 - 4
        let e = Low::Bin(
            BinOp::Sub,
            Box::new(Low::Bin(
                BinOp::Add,
                Box::new(Low::Bin(
                    BinOp::Pow,
                    Box::new(Low::Bin(
                        BinOp::Sub,
                        Box::new(Low::Arg(Arg::X)),
                        Box::new(Low::Const(1.0)),
                    )),
                    Box::new(Low::Const(2.0)),
                )),
                Box::new(Low::Bin(
                    BinOp::Pow,
                    Box::new(Low::Arg(Arg::Y)),
                    Box::new(Low::Const(2.0)),
                )),
            )),
            Box::new(Low::Const(4.0)),
        );
        let p = Program::compile(&e).unwrap();
        assert!(p.uses_y());
        assert_eq!(p.eval2(3.0, 0.0), 0.0);
        let (x, y) = (Interval::new(-1.0, 0.5), Interval::new(2.0, 3.0));
        let bound = p.eval_interval(x, y);
        for i in 0..=8 {
            for j in 0..=8 {
                let sx = -1.0 + 1.5 * i as f64 / 8.0;
                let sy = 2.0 + j as f64 / 8.0;
                assert!(bound.contains(p.eval2(sx, sy)), "{bound:?}");
            }
        }
        // That corner of the plane is outside the circle, provably.
        assert!(bound.excludes_zero());
        assert!(!p
            .eval_interval(Interval::new(0.0, 3.0), Interval::new(-2.0, 2.0))
            .excludes_zero());
    }

    #[test]
    fn piecewise_selects_and_restricts() {
        // {x < 0: -x, x}
        let x = || Box::new(Low::Arg(Arg::X));
        let e = Low::Select(
            Box::new(Low::Bin(BinOp::Lt, x(), Box::new(Low::Const(0.0)))),
            Box::new(Low::Neg(x())),
            x(),
        );
        let p = Program::compile(&e).unwrap();
        assert_eq!(p.eval(-3.0), 3.0);
        assert_eq!(p.eval(2.0), 2.0);
        assert!(p.eval(f64::NAN).is_nan());
        let bound = p.eval_interval(Interval::new(1.0, 2.0), Interval::ANY);
        assert_eq!((bound.lo, bound.hi), (1.0, 2.0), "only the else branch");
        let both = p.eval_interval(Interval::new(-1.0, 2.0), Interval::ANY);
        assert!(both.contains(1.0) && both.contains(2.0));
    }

    #[test]
    fn multi_argument_calls() {
        let e = Low::Call(
            Builtin::Max,
            vec![
                Low::Arg(Arg::X),
                Low::Const(1.0),
                Low::Neg(Box::new(Low::Arg(Arg::X))),
            ],
        );
        let p = Program::compile(&e).unwrap();
        assert_eq!(p.eval(-3.0), 3.0);
        assert_eq!(p.eval(0.5), 1.0);
    }
}
