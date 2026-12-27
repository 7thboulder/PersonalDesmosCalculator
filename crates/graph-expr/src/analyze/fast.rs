//! Compiled fast paths for long sums, repeats and list broadcasts, and the
//! memo of function calls.

use super::*;

impl Env {
    /// `\sum_{var=a}^{\infty} body` (or a product, or from -∞), worked out
    /// numerically with a check that it converges. Through a compiled
    /// program when the body allows, so a million terms take moments;
    /// term by term otherwise, with fewer terms. None when a term isn't a
    /// real number.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn infinite_repeat(
        &mut self,
        kind: Repeat,
        var: &str,
        lo: f64,
        hi: f64,
        body: &Expr,
        scope: &[(&str, Option<Scalar>)],
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<crate::series::Outcome> {
        // `n(n+1)` multiplies when n is the sum's own variable.
        let bound: Vec<&str> = scope.iter().map(|(n, _)| *n).chain([var]).collect();
        let body = &products(body, &|n| bound.contains(&n) || !self.funcs.contains_key(n));
        let mut names: Vec<(String, Bind)> = scope
            .iter()
            .map(|(n, v)| (n.to_string(), Bind::Value(*v)))
            .collect();
        names.push((var.to_owned(), Bind::Slot(0)));
        let mut c = FastCompile {
            prog: fastsum::Program {
                slots: 1,
                ..Default::default()
            },
            lists: Vec::new(),
            free,
        };
        let mut ops = Vec::new();
        let compiled = self
            .compile_fast(body, &names, &mut ops, &mut c, depth, visiting)
            .is_some();
        let run = |term: &mut dyn FnMut(f64) -> Option<f64>, budget: usize| match kind {
            Repeat::Sum => crate::series::sum(term, lo, hi, budget),
            Repeat::Product => crate::series::product(term, lo, hi, budget),
        };
        let real = |(a, b): Scalar| (b == 0.0 || !a.is_finite()).then_some(a);
        if compiled {
            c.prog.ops = ops;
            let mut slots = vec![(f64::NAN, 0.0); c.prog.slots.max(1)];
            let mut stack = Vec::with_capacity(32);
            let prog = &c.prog;
            let mut term = |k: f64| {
                slots[0] = (k, 0.0);
                prog.run(&prog.ops, &mut slots, &mut stack).and_then(real)
            };
            return run(&mut term, crate::series::MAX_TERMS);
        }
        let mut inner = scope.to_vec();
        inner.push((var, None));
        let last = inner.len() - 1;
        let mut term = |k: f64| {
            inner[last].1 = Some((k, 0.0));
            self.quick(body, &inner, free, depth, visiting)
                .and_then(real)
        };
        run(&mut term, 1 << 14)
    }

    /// `\sum_{var=a}^{b} body` (or a product) through a compiled program,
    /// with what it reads recorded as `quick` would. None when the body
    /// holds something the program cannot do, or a term fails; the caller
    /// then works the sum out term by term.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fast_repeat(
        &mut self,
        kind: Repeat,
        var: &str,
        a: f64,
        b: f64,
        body: &Expr,
        scope: &[(&str, Option<Scalar>)],
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<Scalar> {
        let mut names: Vec<(String, Bind)> = scope
            .iter()
            .map(|(n, v)| (n.to_string(), Bind::Value(*v)))
            .collect();
        names.push((var.to_owned(), Bind::Slot(0)));
        let mut c = FastCompile {
            prog: fastsum::Program {
                slots: 1,
                ..Default::default()
            },
            lists: Vec::new(),
            free,
        };
        let mut ops = Vec::new();
        self.compile_fast(body, &names, &mut ops, &mut c, depth, visiting)?;
        c.prog.ops = ops;
        c.prog.repeat(kind == Repeat::Product, 0, a, b)
    }

    /// Arithmetic on long lists of numbers, such as `(n/500 cos(an), ...)`
    /// for `n` in `[1...5000]`, worked out element by element by a compiled
    /// program rather than as one symbolic item per element. Gives the same
    /// numbers as the general path; None when the shortcut does not apply
    /// (no long list, points or complex numbers in play, or anything the
    /// compiler cannot express), and the general path takes over.
    pub(super) fn fast_broadcast(
        &mut self,
        e: &Expr,
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<Val> {
        let parts: Vec<&Expr> = match e {
            Expr::Point(a, b) => vec![a, b],
            Expr::Neg(_)
            | Expr::Add(..)
            | Expr::Sub(..)
            | Expr::Mul(..)
            | Expr::Div(..)
            | Expr::Pow(..)
            | Expr::Call(..)
            | Expr::Apply(..) => vec![e],
            _ => return None,
        };
        // Functions of whole lists, such as total(n), would see one element.
        if self.reads_whole_lists(e, 0) {
            return None;
        }
        let mut names: Vec<String> = Vec::new();
        e.visit_names(&mut |n, applied| {
            if !applied && !names.iter().any(|m| m == n) {
                names.push(n.to_owned());
            }
        });
        // `i` brings in complex numbers, whose items the general path keeps.
        if names.iter().any(|n| n == "i" && !self.vars.contains_key(n)) {
            return None;
        }
        let mut binds: Vec<(String, Bind)> = Vec::new();
        let mut columns: Vec<Rc<[Scalar]>> = Vec::new();
        for name in names {
            if free.iter().any(|(n, _)| *n == name) {
                return None;
            }
            if !self.vars.contains_key(&name) {
                continue;
            }
            self.value_of_ref(&name, visiting).ok()?;
            let Value::Numbers(v) = self.values.get(&name)?.as_ref().ok()? else {
                continue;
            };
            let column: Rc<[Scalar]> = match self.fast_lists.get(&name) {
                Some(list) => Rc::clone(list),
                None => {
                    let list: Rc<[Scalar]> = v.iter().map(|x| (*x, 0.0)).collect();
                    self.fast_lists.insert(name.clone(), Rc::clone(&list));
                    list
                }
            };
            binds.push((name, Bind::Slot(u16::try_from(columns.len()).ok()?)));
            columns.push(column);
        }
        let len = columns.iter().map(|c| c.len()).min()?;
        if len < FAST_BROADCAST_LEN {
            return None;
        }
        let mut c = FastCompile {
            prog: fastsum::Program {
                slots: columns.len(),
                ..Default::default()
            },
            lists: Vec::new(),
            free,
        };
        let mut programs = Vec::new();
        for part in &parts {
            let mut ops = Vec::new();
            self.compile_fast(part, &binds, &mut ops, &mut c, depth, visiting)?;
            programs.push(ops);
        }
        for (name, _) in &binds {
            self.note_var(name);
        }
        let values = c.prog.broadcast(&programs, &columns, len)?;
        let real = |v: &Scalar| (v.1 == 0.0).then_some(Low::Const(v.0));
        let items = match &values[..] {
            [xs, ys] => xs
                .iter()
                .zip(ys)
                .map(|(x, y)| Some(Item::Point(real(x)?, real(y)?)))
                .collect::<Option<Vec<_>>>()?,
            [vs] => vs
                .iter()
                .map(|v| real(v).map(Item::Num))
                .collect::<Option<Vec<_>>>()?,
            _ => return None,
        };
        Some(Val::list(items))
    }

    /// Whether `e`, or a function it calls, uses a function of whole lists.
    pub(super) fn reads_whole_lists(&self, e: &Expr, depth: usize) -> bool {
        if depth > MAX_INLINE_DEPTH {
            return true;
        }
        let mut found = false;
        let mut visit = |e: &Expr| match e {
            Expr::Call(f, _) => found |= f.reads_whole_list(),
            Expr::Apply(name, _) | Expr::Prime(name, ..) => {
                // A recursive function's calls are worked out one at a time.
                found |= !self.recursive.contains(name)
                    && self
                        .funcs
                        .get(name)
                        .is_some_and(|f| self.reads_whole_lists(&f.body, depth + 1))
            }
            _ => {}
        };
        e.walk(&mut visit);
        found
    }

    /// Appends ops for `e` to `ops`, returning which locals it reads as a
    /// bit mask (bit 63 standing for every local past 62).
    pub(super) fn compile_fast(
        &mut self,
        e: &Expr,
        names: &[(String, Bind)],
        ops: &mut Vec<fastsum::Op>,
        c: &mut FastCompile,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<u64> {
        use fastsum::Op;
        if ops.len() + c.prog.len() > fastsum::MAX_OPS {
            return None;
        }
        let bit = |s: u16| 1u64 << (s as u32).min(63);
        macro_rules! go {
            ($e:expr) => {
                self.compile_fast($e, names, ops, c, depth, visiting)?
            };
        }
        Some(match e {
            Expr::Num(v) => {
                ops.push(Op::Const((*v, 0.0)));
                0
            }
            Expr::Var(name) => {
                if let Some((_, bind)) = names.iter().rev().find(|(n, _)| n == name) {
                    return match bind {
                        Bind::Slot(s) => {
                            ops.push(Op::Slot(*s));
                            Some(bit(*s))
                        }
                        Bind::Value(v) => {
                            ops.push(Op::Const((*v)?));
                            Some(0)
                        }
                    };
                }
                let v = self.quick(e, &[], c.free, depth, visiting)?;
                ops.push(Op::Const(v));
                0
            }
            Expr::Neg(a) => {
                let m = go!(a);
                ops.push(Op::Neg);
                m
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b) => {
                let m = go!(a) | go!(b);
                ops.push(Op::Bin(match e {
                    Expr::Add(..) => BinOp::Add,
                    Expr::Sub(..) => BinOp::Sub,
                    Expr::Mul(..) => BinOp::Mul,
                    Expr::Div(..) => BinOp::Div,
                    _ => BinOp::Pow,
                }));
                m
            }
            Expr::Call(f, args) => {
                if *f == Builtin::Length || args.is_empty() || args.len() > 255 {
                    return None;
                }
                let mut m = 0;
                for a in args {
                    m |= go!(a);
                }
                ops.push(Op::Call(*f, args.len() as u8));
                m
            }
            Expr::Shape(
                f @ (ShapeFn::Real | ShapeFn::Imag | ShapeFn::Conj | ShapeFn::Arg),
                args,
            ) => {
                let [a] = &args[..] else {
                    return None;
                };
                let m = go!(a);
                ops.push(match f {
                    ShapeFn::Real => Op::Real,
                    ShapeFn::Imag => Op::Imag,
                    ShapeFn::Conj => Op::Conj,
                    _ => Op::Arg,
                });
                m
            }
            Expr::Index(base, index) => {
                let Expr::Var(name) = &**base else {
                    return None;
                };
                let global = !names.iter().any(|(n, _)| n == name)
                    && !c.free.iter().any(|(n, _)| n == name)
                    && self.vars.contains_key(name);
                if !global {
                    return None;
                }
                let m = go!(index);
                let id = match c.lists.iter().position(|n| n == name) {
                    Some(id) => id,
                    None => {
                        self.value_of_ref(name, visiting).ok()?;
                        self.note_var(name);
                        let list = match self.fast_lists.get(name) {
                            Some(list) => Rc::clone(list),
                            None => {
                                let list: Rc<[Scalar]> =
                                    match self.values.get(name)?.as_ref().ok()? {
                                        Value::Numbers(v) => v.iter().map(|x| (*x, 0.0)).collect(),
                                        Value::Complexes(v) => v
                                            .iter()
                                            .map(|[re, im]| {
                                                scalar_item(&Item::complex(
                                                    Low::Const(*re),
                                                    Low::Const(*im),
                                                ))
                                            })
                                            .collect::<Option<_>>()?,
                                        _ => return None,
                                    };
                                self.fast_lists.insert(name.clone(), Rc::clone(&list));
                                list
                            }
                        };
                        c.lists.push(name.clone());
                        c.prog.lists.push(list);
                        c.lists.len() - 1
                    }
                };
                ops.push(Op::Index(u16::try_from(id).ok()?));
                m
            }
            Expr::Apply(name, args) => {
                if names.iter().any(|(n, _)| n == name)
                    || depth >= MAX_INLINE_DEPTH
                    || self.recursive.contains(name)
                {
                    return None;
                }
                let f = Rc::clone(self.funcs.get(name)?);
                if f.params.len() != args.len() {
                    return None;
                }
                let start = ops.len();
                let mut m = 0;
                for a in args {
                    m |= go!(a);
                }
                if m == 0 {
                    // Constant arguments: worked out (and remembered) once,
                    // as quick would.
                    ops.truncate(start);
                    let scope: Vec<(&str, Option<Scalar>)> = names
                        .iter()
                        .filter_map(|(n, b)| match b {
                            Bind::Value(v) => Some((n.as_str(), *v)),
                            Bind::Slot(_) => None,
                        })
                        .collect();
                    let v = self.quick(e, &scope, c.free, depth, visiting)?;
                    ops.push(Op::Const(v));
                    return Some(0);
                }
                self.note_func(name, &f);
                // Inside the body only its parameters are in scope.
                let first = u16::try_from(c.prog.slots).ok()?;
                c.prog.slots += f.params.len();
                let inner: Vec<(String, Bind)> = f
                    .params
                    .iter()
                    .enumerate()
                    .map(|(i, p)| (p.clone(), Bind::Slot(first + i as u16)))
                    .collect();
                for i in (0..f.params.len()).rev() {
                    ops.push(Op::Store(first + i as u16));
                }
                self.compile_fast(&f.body, &inner, ops, c, depth + 1, visiting)?;
                m
            }
            Expr::Repeat(kind, var, lo, hi, body) => {
                let m = go!(lo) | go!(hi);
                let slot = u16::try_from(c.prog.slots).ok()?;
                c.prog.slots += 1;
                let mut inner = names.to_vec();
                inner.push((var.clone(), Bind::Slot(slot)));
                let mut sub = Vec::new();
                let mb = self.compile_fast(body, &inner, &mut sub, c, depth, visiting)?;
                c.prog.subs.push(sub);
                ops.push(Op::Repeat {
                    product: *kind == Repeat::Product,
                    slot,
                    sub: u16::try_from(c.prog.subs.len() - 1).ok()?,
                });
                m | (mb & !bit(slot))
            }
            _ => return None,
        })
    }

    /// A function result already worked out, in this analysis or (if
    /// nothing it read has changed) the last, under the first of `keys` that
    /// has one: with what it read recorded, and the graph variables it used.
    /// `keys` are the key for any scope, which serves only if the result
    /// read none of the graph variables in `free`, and the key for `free`.
    pub(super) fn remembered_call(
        &mut self,
        keys: [Option<&CallKey>; 2],
        free: Free,
        visiting: &mut HashSet<String>,
    ) -> Option<(Val, Vec<&'static str>)> {
        for k in keys.into_iter().flatten() {
            if self.calls.contains_key(k) {
                continue;
            }
            let Some(c) = self.old.calls.remove(k) else {
                continue;
            };
            if self.still_valid(&c.deps, visiting) {
                let kept = (c.val.clone(), c.used.clone(), c.reads.clone());
                self.calls.insert(k.clone(), kept);
                self.new.calls.insert(k.clone(), c);
            }
        }
        let reads_free = |reads: &[Read]| {
            reads.iter().any(|d| match d {
                Read::Var(n) | Read::Missing(n) => free.iter().any(|(f, _)| f == n),
                Read::Func(..) => false,
            })
        };
        let [any, key] = keys;
        let (v, used, reads) = any
            .and_then(|k| self.calls.get(k))
            .filter(|(_, _, reads)| !reads_free(reads))
            .or_else(|| key.and_then(|k| self.calls.get(k)))?;
        record_into(&mut self.recording, reads);
        Some((v.clone(), used.clone()))
    }

    /// Keeps a function result for the rest of this analysis, and when it
    /// is constant, for the next.
    pub(super) fn remember_call(
        &mut self,
        k: CallKey,
        v: Val,
        used: Vec<&'static str>,
        reads: Vec<Read>,
    ) {
        // Anything not constant may hold this analysis's numbered holes.
        if v.constant().is_some() {
            let call = CachedCall {
                val: v.clone(),
                used: used.clone(),
                deps: self.deps_of(&reads),
                reads: reads.clone(),
            };
            self.new.calls.insert(k.clone(), call);
        }
        self.calls.insert(k, (v, used, reads));
    }

    /// Records a read of variable `name`, without allocating when it was
    /// already recorded.
    pub(super) fn note_var(&mut self, name: &str) {
        if let Some(frame) = self.recording.last_mut() {
            if !frame.iter().any(|r| matches!(r, Read::Var(n) if n == name)) {
                frame.push(Read::Var(name.to_owned()));
            }
        }
    }

    pub(super) fn note_missing(&mut self, name: &str) {
        if let Some(frame) = self.recording.last_mut() {
            if !frame
                .iter()
                .any(|r| matches!(r, Read::Missing(n) if n == name))
            {
                frame.push(Read::Missing(name.to_owned()));
            }
        }
    }

    pub(super) fn note_func(&mut self, name: &str, f: &Rc<FuncDef>) {
        if let Some(frame) = self.recording.last_mut() {
            let seen = frame
                .iter()
                .any(|r| matches!(r, Read::Func(n, g) if n == name && Rc::ptr_eq(g, f)));
            if !seen {
                frame.push(Read::Func(name.to_owned(), Rc::clone(f)));
            }
        }
    }
}
