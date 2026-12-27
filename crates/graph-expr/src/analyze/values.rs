//! Looking up defined values, tracking what they read, and the quick float
//! path for constant expressions.

use super::*;

impl Env {
    pub(super) fn missing_in(&mut self, expr: &Expr) -> Vec<String> {
        let mut problems = Problems::default();
        self.lower(expr, &HashMap::new(), NO_FREE, &mut problems);
        slider_names(&problems.missing)
    }

    /// The value of a variable, evaluated once and remembered.
    pub(super) fn value_of(
        &mut self,
        name: &str,
        visiting: &mut HashSet<String>,
    ) -> Result<Value, String> {
        self.value_of_ref(name, visiting)?;
        self.values[name].clone()
    }

    /// Makes sure the variable's value is worked out and remembered.
    pub(super) fn value_of_ref(
        &mut self,
        name: &str,
        visiting: &mut HashSet<String>,
    ) -> Result<(), String> {
        if let Some(v) = self.values.get(name) {
            return v.as_ref().map(|_| ()).map_err(Clone::clone);
        }
        if self.actions.contains(name) {
            return Err(format!("'{name}' is an action; it can only be run"));
        }
        if !visiting.insert(name.to_owned()) {
            return Err(format!("'{name}' is defined in terms of itself"));
        }
        let expr = self
            .vars
            .get(name)
            .cloned()
            .expect("caller checked the variable exists");
        // Reuse the last analysis's value if the definition and everything
        // it read are unchanged.
        let reused = match self.old.vars.remove(name) {
            Some(c) if c.expr == expr && self.still_valid(&c.deps, visiting) => Some(c),
            _ => None,
        };
        let (result, deps) = match reused {
            Some(c) => (c.value, c.deps),
            None => {
                self.recording.push(Vec::new());
                let mut problems = Problems::default();
                let salt = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
                });
                let draws = self.draw_for(salt);
                let val =
                    self.lower_with(&expr, &HashMap::new(), NO_FREE, 0, &mut problems, visiting);
                self.restore_draws(draws);
                let reads = self.recording.pop().unwrap_or_default();
                let deps = self.deps_of(&reads);
                let result = match (problems.first_message(), val.constant()) {
                    (Some(e), _) => Err(e),
                    (None, Some(v)) => Ok(v),
                    (None, None) => Err("Variables can't depend on x or y".into()),
                };
                (result, deps)
            }
        };
        visiting.remove(name);
        self.new.vars.insert(
            name.to_owned(),
            Cached {
                expr,
                deps,
                value: result.clone(),
            },
        );
        let out = result.as_ref().map(|_| ()).map_err(Clone::clone);
        self.values.insert(name.to_owned(), result);
        out
    }

    /// The reads of a value just worked out, with the values they saw, to
    /// remember it by.
    pub(super) fn deps_of(&mut self, reads: &[Read]) -> Vec<Dep> {
        reads
            .iter()
            .map(|r| match r {
                Read::Var(n) => {
                    if !self.snapshots.contains_key(n) {
                        let v = self.values.get(n).cloned();
                        let v = Rc::new(v.unwrap_or_else(|| Err(String::new())));
                        self.snapshots.insert(n.clone(), v);
                    }
                    Dep::Var(n.clone(), Rc::clone(&self.snapshots[n]))
                }
                Read::Func(n, f) => Dep::Func(n.clone(), Rc::clone(f)),
                Read::Missing(n) => Dep::Missing(n.clone()),
            })
            .collect()
    }

    /// Whether everything a remembered value read is as it was.
    pub(super) fn still_valid(&mut self, deps: &[Dep], visiting: &mut HashSet<String>) -> bool {
        deps.iter().all(|d| match d {
            Dep::Var(n, v) => {
                // Everything remembered saw the same value of each variable
                // (the last analysis's), so each is compared only once.
                if let Some(&same) = self.checked.get(n) {
                    return same;
                }
                if !self.vars.contains_key(n) {
                    return false;
                }
                match self.value_of_ref(n, visiting) {
                    Ok(()) => {
                        let same = same_value(&self.values[n], v);
                        self.checked.insert(n.clone(), same);
                        same
                    }
                    Err(e) => matches!(&**v, Err(old) if *old == e),
                }
            }
            Dep::Func(n, f) => self
                .funcs
                .get(n)
                .is_some_and(|g| Rc::ptr_eq(g, f) || g == f),
            Dep::Missing(n) => !self.vars.contains_key(n) && !self.funcs.contains_key(n),
        })
    }

    /// Notes that the value being worked out read `dep`.
    pub(super) fn record(&mut self, read: Read) {
        if let Some(frame) = self.recording.last_mut() {
            if !frame.contains(&read) {
                frame.push(read);
            }
        }
    }

    /// Notes that the value being worked out read all of `reads`.
    pub(super) fn record_all(&mut self, reads: &[Read]) {
        record_into(&mut self.recording, reads);
    }

    /// Works out `e` straight to a number when everything it uses is a
    /// plain constant number: sums and function calls over numbers, the
    /// common case in heavy graphs such as Fourier drawings. None means some
    /// part needs the general path (a list, a point, x or y, an error), which
    /// then lowers `e` as usual and gives the same result, only slower.
    /// `scope` holds the names bound here, None for any that is not a
    /// constant number.
    pub(super) fn quick(
        &mut self,
        e: &Expr,
        scope: &[(&str, Option<Scalar>)],
        free: Free,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Option<Scalar> {
        macro_rules! go {
            ($e:expr) => {
                self.quick($e, scope, free, depth, visiting)?
            };
        }
        let real = |(a, b): Scalar| (b == 0.0).then_some(a);
        Some(match e {
            Expr::Num(v) => (*v, 0.0),
            Expr::Var(name) => {
                if let Some((_, v)) = scope.iter().rev().find(|(n, _)| n == name) {
                    return *v;
                }
                if free.iter().any(|(n, _)| n == name) {
                    return None;
                }
                if let Some((_, v)) = CONSTANTS.iter().find(|(c, _)| c == name) {
                    return Some((*v, 0.0));
                }
                if !self.values.contains_key(name) && self.vars.contains_key(name) {
                    self.value_of_ref(name, visiting).ok()?;
                }
                if let Some(v) = self.values.get(name) {
                    let v = match v.as_ref().ok()? {
                        Value::Number(n) => (*n, 0.0),
                        Value::Complex(a, b) => (*a, *b),
                        _ => return None,
                    };
                    self.note_var(name);
                    return Some(v);
                }
                if name == "i" && !self.vars.contains_key(name) && !self.funcs.contains_key(name) {
                    self.note_missing(name);
                    return Some((0.0, 1.0));
                }
                return None;
            }
            Expr::Neg(a) => match go!(a) {
                (a, 0.0) => (-a, 0.0),
                (a, b) => (-a, -b),
            },
            Expr::Add(a, b) => scalar_op(BinOp::Add, go!(a), go!(b))?,
            Expr::Sub(a, b) => scalar_op(BinOp::Sub, go!(a), go!(b))?,
            Expr::Mul(a, b) => scalar_op(BinOp::Mul, go!(a), go!(b))?,
            Expr::Div(a, b) => scalar_op(BinOp::Div, go!(a), go!(b))?,
            Expr::Pow(a, b) => scalar_op(BinOp::Pow, go!(a), go!(b))?,
            Expr::Factorial(a) => {
                let a = real(go!(a))?;
                scalar_item(&Item::Num(call1(Builtin::Factorial, Low::Const(a))))?
            }
            Expr::Call(f, args) => {
                if *f == Builtin::Length {
                    return None;
                }
                let mut parts = Vec::with_capacity(args.len());
                for a in args {
                    parts.push(go!(a));
                }
                scalar_call(*f, &parts)?
            }
            Expr::Index(base, index) => {
                let Expr::Var(name) = &**base else {
                    return None;
                };
                let global = !scope.iter().any(|(n, _)| n == name)
                    && !free.iter().any(|(n, _)| n == name)
                    && self.vars.contains_key(name);
                if !global {
                    return None;
                }
                let n = real(go!(index))?.round();
                self.value_of_ref(name, visiting).ok()?;
                self.note_var(name);
                let value = self.values.get(name)?.as_ref().ok()?;
                let len = match value {
                    Value::Numbers(v) => v.len(),
                    Value::Complexes(v) => v.len(),
                    _ => return None,
                };
                if n < 1.0 || n as usize > len {
                    return Some((f64::NAN, 0.0));
                }
                let k = n as usize - 1;
                match value {
                    Value::Numbers(v) => (v[k], 0.0),
                    Value::Complexes(v) => {
                        scalar_item(&Item::complex(Low::Const(v[k][0]), Low::Const(v[k][1])))?
                    }
                    _ => return None,
                }
            }
            Expr::Shape(
                f @ (ShapeFn::Real | ShapeFn::Imag | ShapeFn::Conj | ShapeFn::Arg),
                args,
            ) => {
                let [a] = &args[..] else {
                    return None;
                };
                let (a, b) = go!(a);
                match f {
                    ShapeFn::Real => (a, 0.0),
                    ShapeFn::Imag => (b, 0.0),
                    ShapeFn::Conj if b == 0.0 => (a, 0.0),
                    ShapeFn::Conj => (a, -b),
                    _ => scalar_item(&Item::Num(shallow(Low::Call(
                        Builtin::Arctan,
                        vec![Low::Const(b), Low::Const(a)],
                    ))))?,
                }
            }
            Expr::Apply(name, args) => {
                if scope.iter().any(|(n, _)| n == name)
                    || depth >= MAX_INLINE_DEPTH
                    || self.recursive.contains(name)
                {
                    return None;
                }
                let f = Rc::clone(self.funcs.get(name)?);
                if f.params.len() != args.len() {
                    return None;
                }
                self.note_func(name, &f);
                let mut inner = Vec::with_capacity(args.len());
                // The key Env::lower_with gives these arguments, so results
                // are shared with it.
                let mut key = Vec::with_capacity(3 * args.len());
                for (p, a) in f.params.iter().zip(args) {
                    let (re, im) = go!(a);
                    key.push(0);
                    if im == 0.0 {
                        key.extend([0, re.to_bits()]);
                    } else {
                        key.extend([2, re.to_bits(), im.to_bits()]);
                    }
                    inner.push((p.as_str(), Some((re, im))));
                }
                let key = (name.clone(), key);
                if let Some((v, used)) = self.remembered_call([Some(&key), None], free, visiting) {
                    if !used.is_empty() {
                        return None;
                    }
                    return scalar_of(&v);
                }
                // Inside the body only its parameters are in scope.
                self.recording.push(Vec::new());
                self.note_func(name, &f);
                let result = self.quick(&f.body, &inner, free, depth + 1, visiting);
                let reads = self.recording.pop().unwrap_or_default();
                self.record_all(&reads);
                let (re, im) = result?;
                let v = Val {
                    items: vec![Item::complex(Low::Const(re), Low::Const(im))],
                    list: false,
                };
                self.remember_call(key, v, Vec::new(), reads);
                (re, im)
            }
            Expr::Repeat(kind, var, lo, hi, body) => {
                let (lo_v, hi_v) = (real(go!(lo))?, real(go!(hi))?);
                if lo_v.is_infinite() || hi_v.is_infinite() {
                    let v = self.infinite_repeat(
                        *kind, var, lo_v, hi_v, body, scope, free, depth, visiting,
                    )?;
                    crate::series::record(v);
                    return Some((v.number(), 0.0));
                }
                let bound = |v: f64| Some(v).filter(|n| n.is_finite()).map(f64::round);
                let a = bound(lo_v)?;
                let b = bound(hi_v)?;
                let (op, empty) = match kind {
                    Repeat::Sum => (BinOp::Add, 0.0),
                    Repeat::Product => (BinOp::Mul, 1.0),
                };
                if b < a {
                    return Some((empty, 0.0));
                }
                if b - a >= MAX_TERMS as f64 {
                    return None;
                }
                // A long sum is compiled once rather than read for every term.
                if b - a >= FAST_SUM_TERMS {
                    if let Some(v) =
                        self.fast_repeat(*kind, var, a, b, body, scope, free, depth, visiting)
                    {
                        return Some(v);
                    }
                }
                let mut inner = scope.to_vec();
                inner.push((var.as_str(), None));
                let last = inner.len() - 1;
                let mut total: Option<Scalar> = None;
                let mut k = a;
                while k <= b {
                    inner[last].1 = Some((k, 0.0));
                    let term = self.quick(body, &inner, free, depth, visiting)?;
                    total = Some(match total {
                        None => term,
                        Some(acc) => scalar_op(op, acc, term)?,
                    });
                    k += 1.0;
                }
                total.unwrap_or((empty, 0.0))
            }
            _ => return None,
        })
    }
}
