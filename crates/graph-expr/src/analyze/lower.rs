//! Lowering expressions into programs: arithmetic, broadcasting and
//! recursive calls.

use super::*;

impl Env {
    pub(super) fn lower(
        &mut self,
        e: &Expr,
        bindings: &HashMap<String, Val>,
        free: Free,
        problems: &mut Problems,
    ) -> Val {
        self.lower_with(e, bindings, free, 0, problems, &mut HashSet::new())
    }

    /// Applies `f` to matching items of each value: element by element
    /// when any is a list (to the shortest list's length, as in Desmos),
    /// or once when none is.
    pub(super) fn broadcast(
        &self,
        vals: &[Val],
        problems: &mut Problems,
        f: impl Fn(&[&Item]) -> Result<Item, String>,
    ) -> Val {
        let list = vals.iter().any(|v| v.list);
        let len = vals
            .iter()
            .filter(|v| v.list)
            .map(|v| v.items.len())
            .min()
            .unwrap_or(1);
        let items = (0..len)
            .map(|i| {
                let args: Vec<&Item> = vals.iter().map(|v| v.item(i)).collect();
                f(&args).unwrap_or_else(|e| {
                    problems.error(e);
                    Item::Num(Low::Const(f64::NAN))
                })
            })
            .collect();
        Val { items, list }
    }

    /// Angles used as numbers: their measure, in degrees in degree mode.
    pub(super) fn numeric(&self, v: Val) -> Val {
        if !v.items.iter().any(|i| matches!(i, Item::Geo(_))) {
            return v;
        }
        let unit = if self.degrees {
            std::f64::consts::PI / 180.0
        } else {
            1.0
        };
        Val {
            items: v
                .items
                .into_iter()
                .map(|i| match i {
                    Item::Geo(g) => match g.measure() {
                        Some(m) => Item::Num(Low::Const(m / unit)),
                        None => Item::Geo(g),
                    },
                    other => other,
                })
                .collect(),
            list: v.list,
        }
    }

    pub(super) fn arithmetic(&self, op: BinOp, a: Val, b: Val, problems: &mut Problems) -> Val {
        let (a, b) = (self.numeric(a), self.numeric(b));
        self.broadcast(&[a, b], problems, |items| {
            use Item::*;
            let op2 = |a: &Low, b: &Low| bin(op, a.clone(), b.clone());
            let polygon = |i: &Item| matches!(i, Polygon(_) | Polygon3(_));
            if polygon(items[0]) || polygon(items[1]) {
                return Err("Polygons can't be used in arithmetic".into());
            }
            if matches!(items[0], Geo(_)) || matches!(items[1], Geo(_)) {
                return Err(GEO_ARITHMETIC.into());
            }
            if matches!(items[0], Dist(..)) || matches!(items[1], Dist(..)) {
                return Err(DIST_ARITHMETIC.into());
            }
            if matches!(items[0], Complex(..)) || matches!(items[1], Complex(..)) {
                return match (items[0].parts(), items[1].parts()) {
                    (Some(z), Some(w)) => complex_op(op, z, w),
                    _ => Err("Points and complex numbers can't be combined".into()),
                };
            }
            Ok(match (op, items[0], items[1]) {
                (_, Num(a), Num(b)) => Num(op2(a, b)),
                (BinOp::Add | BinOp::Sub, Point(a, b), Point(c, d)) => Point(op2(a, c), op2(b, d)),
                (BinOp::Mul, Point(a, b), Num(k)) | (BinOp::Div, Point(a, b), Num(k)) => {
                    Point(op2(a, k), op2(b, k))
                }
                (BinOp::Mul, Num(k), Point(a, b)) => Point(op2(k, a), op2(k, b)),
                (BinOp::Add | BinOp::Sub, Point3(a, b, c), Point3(d, e, f)) => {
                    Point3(op2(a, d), op2(b, e), op2(c, f))
                }
                (BinOp::Mul | BinOp::Div, Point3(a, b, c), Num(k)) => {
                    Point3(op2(a, k), op2(b, k), op2(c, k))
                }
                (BinOp::Mul, Num(k), Point3(a, b, c)) => Point3(op2(k, a), op2(k, b), op2(k, c)),
                (BinOp::Add | BinOp::Sub, _, _) => {
                    return Err("Points can't be added to numbers".into())
                }
                // `p · q`: the dot product, as in Desmos.
                (BinOp::Mul, Point(a, b), Point(c, d)) => {
                    Num(bin(BinOp::Add, op2(a, c), op2(b, d)))
                }
                (BinOp::Mul, Point3(a, b, c), Point3(d, e, f)) => Num(bin(
                    BinOp::Add,
                    bin(BinOp::Add, op2(a, d), op2(b, e)),
                    op2(c, f),
                )),
                (BinOp::Mul, _, _) => return Err("Points can't be multiplied together".into()),
                (BinOp::Div, _, _) => return Err("Can't divide by a point".into()),
                (BinOp::Pow, p @ Point3(..), d) => {
                    return fractal3::point_power(p, d).expect("a 3D point")
                }
                (BinOp::Pow, _, _) => return Err("Points can't be raised to powers".into()),
                _ => return Err("Points can't be compared".into()),
            })
        })
    }

    /// Resolves every name in `e`: function parameters, then the graph
    /// variables, then constants, then variables. Records anything undefined.
    pub(super) fn lower_with(
        &mut self,
        e: &Expr,
        bindings: &HashMap<String, Val>,
        free: Free,
        depth: usize,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Val {
        macro_rules! go {
            ($e:expr) => {
                self.lower_with($e, bindings, free, depth, problems, visiting)
            };
        }
        // `x(12-2x)^2` with x not a function is x·(12-2x)^2.
        if let Some(m) =
            e.product_power(&|n| self.funcs.contains_key(n) && !bindings.contains_key(n))
        {
            return go!(&m);
        }
        if bindings.is_empty() {
            if let Some(v) = self.fast_broadcast(e, free, depth, visiting) {
                return v;
            }
        }
        match e {
            Expr::Num(v) => Val::num(Low::Const(*v)),
            // Rows are read with units already lowered; these are for safety.
            Expr::Unit(q) => Val::num(Low::Const(q.factor)),
            Expr::Convert(a, _) => go!(a),
            Expr::Var(name) => self.resolve_name(name, bindings, free, problems, visiting),
            Expr::Neg(a) => {
                let a = go!(a);
                let a = self.numeric(a);
                self.broadcast(&[a], problems, |items| {
                    let neg = |l: &Low| shallow(Low::Neg(Box::new(l.clone())));
                    Ok(match items[0] {
                        Item::Num(a) => Item::Num(neg(a)),
                        Item::Point(a, b) => Item::Point(neg(a), neg(b)),
                        Item::Point3(a, b, c) => Item::Point3(neg(a), neg(b), neg(c)),
                        Item::Polygon(_) | Item::Polygon3(_) => {
                            return Err("Polygons can't be negated".into())
                        }
                        Item::Geo(_) => return Err(GEO_ARITHMETIC.into()),
                        Item::Dist(..) => return Err(DIST_ARITHMETIC.into()),
                        Item::Complex(a, b) => Item::Complex(neg(a), neg(b)),
                    })
                })
            }
            Expr::Add(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Add, a, b, problems)
            }
            Expr::Sub(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Sub, a, b, problems)
            }
            Expr::Mul(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Mul, a, b, problems)
            }
            Expr::Div(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Div, a, b, problems)
            }
            Expr::Pow(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.arithmetic(BinOp::Pow, a, b, problems)
            }
            Expr::Factorial(a) => {
                let a = go!(a);
                self.call(Builtin::Factorial, vec![a], problems)
            }
            Expr::Call(f, args) => {
                let args: Vec<Val> = args.iter().map(|a| go!(a)).collect();
                self.call(*f, args, problems)
            }
            Expr::Point(a, b) => {
                let (a, b) = (go!(a), go!(b));
                self.broadcast(&[a, b], problems, |items| match (items[0], items[1]) {
                    (Item::Num(a), Item::Num(b)) => Ok(Item::Point(a.clone(), b.clone())),
                    _ => Err("A point's coordinates must be numbers".into()),
                })
            }
            Expr::Point3(a, b, c) => {
                let (a, b, c) = (go!(a), go!(b), go!(c));
                self.broadcast(&[a, b, c], problems, |items| {
                    match (items[0], items[1], items[2]) {
                        (Item::Num(a), Item::Num(b), Item::Num(c)) => {
                            Ok(Item::Point3(a.clone(), b.clone(), c.clone()))
                        }
                        _ => Err("A point's coordinates must be numbers".into()),
                    }
                })
            }
            Expr::Coord(a, coord) => {
                let a = go!(a);
                self.broadcast(&[a], problems, |items| match (items[0], coord) {
                    (Item::Point(x, _) | Item::Point3(x, _, _), Coord::X) => {
                        Ok(Item::Num(x.clone()))
                    }
                    (Item::Point(_, y) | Item::Point3(_, y, _), Coord::Y) => {
                        Ok(Item::Num(y.clone()))
                    }
                    (Item::Point3(_, _, z), Coord::Z) => Ok(Item::Num(z.clone())),
                    (Item::Point(..), Coord::Z) => Err("Only 3D points have .z".into()),
                    _ => Err("Only points have .x and .y".into()),
                })
            }
            Expr::List(items) => {
                let mut out = Vec::new();
                for item in items {
                    let v = go!(item);
                    if v.list {
                        problems.error("Lists can't contain lists");
                        return Val::nan();
                    }
                    out.extend(v.items);
                }
                Val::list(out)
            }
            Expr::Range(start, second, end) => {
                let mut number = |e: &Expr, problems: &mut Problems| -> Option<f64> {
                    let v = self.lower_with(e, bindings, free, depth, problems, visiting);
                    match v.constant() {
                        Some(Value::Number(n)) if n.is_finite() => Some(n),
                        _ => None,
                    }
                };
                let (Some(a), Some(z)) = (number(start, problems), number(end, problems)) else {
                    problems.error("A range's ends must be numbers");
                    return Val::nan();
                };
                let step = match second {
                    Some(s) => match number(s, problems) {
                        Some(b) => b - a,
                        None => {
                            problems.error("A range's elements must be numbers");
                            return Val::nan();
                        }
                    },
                    None if z >= a => 1.0,
                    None => -1.0,
                };
                if step == 0.0 || (z - a) / step < 0.0 {
                    return Val::list(vec![Item::Num(Low::Const(a))]);
                }
                let count = ((z - a) / step + 1e-9).floor() + 1.0;
                let Some(mut out) = list_with_room(count, problems) else {
                    return Val::nan();
                };
                let count = count as usize;
                out.extend((0..count).map(|i| Item::Num(Low::Const(a + step * i as f64))));
                Val::list(out)
            }
            Expr::Index(base, index) => {
                // `L[n]` with L a variable reads the one element straight from
                // L's remembered value, without copying the whole list.
                if let Expr::Var(name) = &**base {
                    let global = !bindings.contains_key(name)
                        && !free.iter().any(|(n, _)| n == name)
                        && self.vars.contains_key(name);
                    if global {
                        let index_val = go!(index);
                        if let Some(v) = self.element_of(name, &index_val, problems, visiting) {
                            return v;
                        }
                        let base = self.resolve_name(name, bindings, free, problems, visiting);
                        return self.index(base, index_val, problems);
                    }
                }
                let base = go!(base);
                let index = go!(index);
                self.index(base, index, problems)
            }
            Expr::Filter(base, mask) => {
                let base = go!(base);
                let mask = go!(mask);
                self.filter(base, mask, problems)
            }
            Expr::Comprehension(body, generators) => {
                let mut lists = Vec::new();
                for (name, list) in generators {
                    let v = go!(list);
                    if !v.list {
                        problems.error(format!("'{name}' must range over a list"));
                        return Val::nan();
                    }
                    lists.push((name.clone(), v));
                }
                let total = lists.iter().map(|(_, v)| v.items.len() as f64).product();
                let Some(mut out) = list_with_room(total, problems) else {
                    return Val::nan();
                };
                let total = total as usize;
                for k in 0..total {
                    let mut inner = bindings.clone();
                    let mut rest = k;
                    // The last variable varies fastest.
                    for (name, v) in lists.iter().rev() {
                        let n = v.items.len();
                        inner.insert(
                            name.clone(),
                            Val {
                                items: vec![v.items[rest % n].clone()],
                                list: false,
                            },
                        );
                        rest /= n;
                    }
                    let item = self.lower_with(body, &inner, free, depth, problems, visiting);
                    if item.list {
                        problems.error("Lists can't contain lists");
                        return Val::nan();
                    }
                    out.extend(item.items);
                }
                Val::list(out)
            }
            Expr::Piecewise(branches, otherwise) => {
                let mut result = match otherwise {
                    Some(e) => go!(e),
                    None => Val::nan(),
                };
                for (condition, value) in branches.iter().rev() {
                    let c = self.condition(condition, bindings, free, depth, problems, visiting);
                    let v = go!(value);
                    result = self.broadcast(&[c, v, result], problems, |items| {
                        let sel = |c: &Low, a: &Low, b: &Low| {
                            shallow(Low::Select(
                                Box::new(c.clone()),
                                Box::new(a.clone()),
                                Box::new(b.clone()),
                            ))
                        };
                        let nan = Low::Const(f64::NAN);
                        Ok(match (items[0], items[1], items[2]) {
                            (Item::Num(c), Item::Num(a), Item::Num(b)) => Item::Num(sel(c, a, b)),
                            (Item::Num(c), Item::Point(a, b), Item::Point(p, q)) => {
                                Item::Point(sel(c, a, p), sel(c, b, q))
                            }
                            // No else: a point that is undefined elsewhere.
                            (Item::Num(c), Item::Point(a, b), Item::Num(_)) => {
                                Item::Point(sel(c, a, &nan), sel(c, b, &nan))
                            }
                            (
                                Item::Num(c),
                                a @ (Item::Num(_) | Item::Complex(..)),
                                b @ (Item::Num(_) | Item::Complex(..)),
                            ) => {
                                let ((ar, ai), (br, bi)) =
                                    (a.parts().expect("number"), b.parts().expect("number"));
                                Item::complex(sel(c, &ar, &br), sel(c, &ai, &bi))
                            }
                            _ => {
                                return Err(
                                    "A piecewise definition can't mix points and numbers".into()
                                )
                            }
                        })
                    });
                }
                result
            }
            Expr::Derivative(var, body) => {
                // `∂f/∂x` with f a function: f at its own variables.
                let called;
                let body = match &**body {
                    Expr::Var(n) if !bindings.contains_key(n) && self.funcs.contains_key(n) => {
                        let params = self.funcs[n].params.clone();
                        called =
                            Expr::Apply(n.clone(), params.into_iter().map(Expr::Var).collect());
                        &called
                    }
                    other => other,
                };
                // Differentiate with the variable as a placeholder, then
                // put the variable's own value back in.
                let hole = self.hole();
                let mut inner = bindings.clone();
                inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                let at = self.resolve_name(var, bindings, free, problems, visiting);
                self.broadcast(&[body, at], problems, |items| {
                    let slope = |l: &Low, a: &Low| derivative(l, &Low::Hole(hole)).fill(hole, a);
                    match (items[0], items[1]) {
                        (Item::Num(l), Item::Num(a)) => Ok(Item::Num(slope(l, a))),
                        (Item::Point(p, q), Item::Num(a)) => {
                            Ok(Item::Point(slope(p, a), slope(q, a)))
                        }
                        _ => Err("Can't differentiate with respect to a point".into()),
                    }
                })
            }
            Expr::Prime(name, order, args) => {
                let Some(f) = self
                    .funcs
                    .get(name)
                    .filter(|_| !bindings.contains_key(name))
                    .cloned()
                else {
                    // A cached value must be worked out again once f is
                    // defined.
                    if !bindings.contains_key(name) {
                        self.record(Read::Missing(name.clone()));
                    }
                    problems.error(format!(
                        "'{name}' is not a function, so {name}' has no meaning"
                    ));
                    return Val::nan();
                };
                self.record(Read::Func(name.clone(), Rc::clone(&f)));
                if f.params.len() != 1 || args.len() != 1 {
                    problems.error(format!("{name}' needs a function of one variable"));
                    return Val::nan();
                }
                if depth >= MAX_INLINE_DEPTH {
                    problems.error(format!("'{name}' is defined in terms of itself"));
                    return Val::nan();
                }
                let (param, body) = (f.params[0].clone(), f.body.clone());
                let hole = self.hole();
                let inner: HashMap<String, Val> =
                    [(param, Val::num(Low::Hole(hole)))].into_iter().collect();
                let body = self.lower_with(&body, &inner, free, depth + 1, problems, visiting);
                let at = go!(&args[0]);
                let order = *order;
                self.broadcast(&[body, at], problems, |items| {
                    let slope = |l: &Low, a: &Low| {
                        let mut d = l.clone();
                        for _ in 0..order {
                            d = derivative(&d, &Low::Hole(hole));
                        }
                        d.fill(hole, a)
                    };
                    match (items[0], items[1]) {
                        (Item::Num(l), Item::Num(a)) => Ok(Item::Num(slope(l, a))),
                        (Item::Point(p, q), Item::Num(a)) => {
                            Ok(Item::Point(slope(p, a), slope(q, a)))
                        }
                        _ => Err(format!("{name}' takes a number")),
                    }
                })
            }
            Expr::Repeat(kind, var, lo, hi, body) => {
                let scope: Vec<(&str, Option<Scalar>)> = bindings
                    .iter()
                    .map(|(n, v)| (n.as_str(), scalar_of(v)))
                    .collect();
                if let Some((re, im)) = self.quick(e, &scope, free, depth, visiting) {
                    return Val {
                        items: vec![Item::complex(Low::Const(re), Low::Const(im))],
                        list: false,
                    };
                }
                let what = if *kind == Repeat::Sum {
                    "sum"
                } else {
                    "product"
                };
                let mut bound = |e: &Expr, problems: &mut Problems| -> Option<f64> {
                    let v = self.lower_with(e, bindings, free, depth, problems, visiting);
                    match v.constant() {
                        Some(Value::Number(n)) if n.is_finite() => Some(n.round()),
                        _ => None,
                    }
                };
                let infinite = |e: &Expr| crate::symbolic::convert::infinity(e);
                if infinite(lo).is_some() || infinite(hi).is_some() {
                    // Out to ∞ and reading x: a sum (or product) worked
                    // out at each point of the graph.
                    let mut end = |e: &Expr, problems: &mut Problems| -> Option<f64> {
                        infinite(e).or_else(|| bound(e, problems))
                    };
                    let (Some(a), Some(b)) = (end(lo, problems), end(hi, problems)) else {
                        problems.error(format!("A {what}'s bounds must be whole numbers or ∞"));
                        return Val::nan();
                    };
                    let hole = self.hole();
                    let mut inner = bindings.clone();
                    inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                    let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                    let how = match kind {
                        Repeat::Sum => crate::compile::Accum::Sum,
                        Repeat::Product => crate::compile::Accum::Product,
                    };
                    return self.broadcast(&[body], problems, |items| match items[0] {
                        Item::Num(f) => Ok(Item::Num(Low::Integral {
                            how,
                            hole,
                            body: Box::new(f.clone()),
                            lo: Box::new(Low::Const(a)),
                            hi: Box::new(Low::Const(b)),
                        })),
                        _ => Err(format!("An infinite {what} of points isn't supported")),
                    });
                }
                let (Some(a), Some(b)) = (bound(lo, problems), bound(hi, problems)) else {
                    // Bounds that read x (or a quantified variable, as in
                    // ∀n∈ℕ: Σ_{k=1}^{n} k = …): added up at each point.
                    let ends = [
                        self.lower_with(lo, bindings, free, depth, problems, visiting),
                        self.lower_with(hi, bindings, free, depth, problems, visiting),
                    ];
                    let hole = self.hole();
                    let mut inner = bindings.clone();
                    inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                    let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                    let how = match kind {
                        Repeat::Sum => crate::compile::Accum::Sum,
                        Repeat::Product => crate::compile::Accum::Product,
                    };
                    let [a, b] = ends;
                    return self.broadcast(&[a, b, body], problems, |items| {
                        match (items[0], items[1], items[2]) {
                            (Item::Num(a), Item::Num(b), Item::Num(f)) => {
                                Ok(Item::Num(Low::Integral {
                                    how,
                                    hole,
                                    body: Box::new(f.clone()),
                                    lo: Box::new(a.clone()),
                                    hi: Box::new(b.clone()),
                                }))
                            }
                            _ => Err(format!("A {what}'s bounds must be numbers")),
                        }
                    });
                };
                let (op, empty) = match kind {
                    Repeat::Sum => (BinOp::Add, 0.0),
                    Repeat::Product => (BinOp::Mul, 1.0),
                };
                if b < a {
                    return Val::num(Low::Const(empty));
                }
                if b - a >= MAX_TERMS as f64 {
                    problems.error(format!("A {what} can have at most 10,000 terms"));
                    return Val::nan();
                }
                let mut total: Option<Val> = None;
                let mut k = a;
                while k <= b {
                    let mut inner = bindings.clone();
                    inner.insert(var.clone(), Val::num(Low::Const(k)));
                    let term = self.lower_with(body, &inner, free, depth, problems, visiting);
                    total = Some(match total {
                        None => term,
                        Some(acc) => self.arithmetic(op, acc, term, problems),
                    });
                    k += 1.0;
                }
                total.unwrap_or_else(|| Val::num(Low::Const(empty)))
            }
            Expr::Integral(var, lo, hi, body) => {
                let lo = go!(lo);
                let hi = go!(hi);
                let hole = self.hole();
                let mut inner = bindings.clone();
                inner.insert(var.clone(), Val::num(Low::Hole(hole)));
                let body = self.lower_with(body, &inner, free, depth, problems, visiting);
                self.broadcast(&[lo, hi, body], problems, |items| {
                    match (items[0], items[1], items[2]) {
                        (Item::Num(a), Item::Num(b), Item::Num(f)) => Ok(Item::Num(
                            crate::compile::integral(hole, f.clone(), a.clone(), b.clone()),
                        )),
                        _ => Err("Integrals of points aren't supported".into()),
                    }
                })
            }
            Expr::Shape(f, _) if fractal::draws_row(*f) => {
                problems.error(fractal::whole_row(*f));
                Val::nan()
            }
            // segment, vector, distance and midpoint of 3D points, as in
            // Desmos 3D. A segment or vector is the curve A + t(B − A).
            Expr::Shape(
                f @ (ShapeFn::Geo(crate::geometry::GeoFn::Segment)
                | ShapeFn::Geo(crate::geometry::GeoFn::Vector)
                | ShapeFn::Distance
                | ShapeFn::Midpoint),
                args,
            ) if self.mode == Mode::ThreeD
                && (args.len() == 2
                    || (args.len() == 1 && *f == ShapeFn::Geo(crate::geometry::GeoFn::Vector)))
                && args.iter().all(|a| {
                    let mut quiet = Problems::default();
                    let v = self.lower_with(a, bindings, free, depth, &mut quiet, visiting);
                    !v.list && matches!(v.items.as_slice(), [Item::Point3(..)])
                }) =>
            {
                let mut ends: Vec<[Low; 3]> = args
                    .iter()
                    .map(|a| match go!(a).items.remove(0) {
                        Item::Point3(x, y, z) => [x, y, z],
                        _ => unreachable!("checked above"),
                    })
                    .collect();
                if ends.len() == 1 {
                    ends.insert(0, [Low::Const(0.0), Low::Const(0.0), Low::Const(0.0)]);
                }
                let (a, b) = (ends[0].clone(), ends[1].clone());
                let sub = |i: usize| bin(BinOp::Sub, b[i].clone(), a[i].clone());
                match f {
                    ShapeFn::Distance => {
                        let sq = |i: usize| bin(BinOp::Mul, sub(i), sub(i));
                        let sum = bin(BinOp::Add, bin(BinOp::Add, sq(0), sq(1)), sq(2));
                        Val::num(Low::Call(Builtin::Sqrt, vec![sum]))
                    }
                    ShapeFn::Midpoint => {
                        let mid = |i: usize| {
                            bin(
                                BinOp::Div,
                                bin(BinOp::Add, a[i].clone(), b[i].clone()),
                                Low::Const(2.0),
                            )
                        };
                        Val {
                            items: vec![Item::Point3(mid(0), mid(1), mid(2))],
                            list: false,
                        }
                    }
                    _ => {
                        let t = go!(&Expr::Var("t".into()));
                        let Some(Item::Num(t)) = t.items.into_iter().next() else {
                            return Val::nan();
                        };
                        let at = |i: usize| {
                            bin(BinOp::Add, a[i].clone(), bin(BinOp::Mul, t.clone(), sub(i)))
                        };
                        Val {
                            items: vec![Item::Point3(at(0), at(1), at(2))],
                            list: false,
                        }
                    }
                }
            }
            Expr::Shape(ShapeFn::TestValue(prop), parts) => match self.test_call(*prop, parts) {
                Ok(call) => {
                    let values: Vec<Val> = call.args().map(|a| go!(a)).collect();
                    self.test_value(*prop, &call, values, problems)
                }
                Err(e) => {
                    problems.error(e);
                    Val::nan()
                }
            },
            Expr::Shape(f, args) => {
                let args: Vec<Val> = args.iter().map(|a| go!(a)).collect();
                self.shape(*f, args, problems)
            }
            Expr::Update(..) | Expr::Actions(_) => {
                problems.error("An action can only be run, not used in a calculation");
                Val::nan()
            }
            // `a × b`: the cross product of two 3D points, and plain
            // multiplication of anything else.
            Expr::Apply(name, args)
                if name == crate::parser::CROSS
                    && args.len() == 2
                    && !self.funcs.contains_key(name) =>
            {
                let (a, b) = (go!(&args[0]), go!(&args[1]));
                let both3 = |v: &Val| v.items.iter().all(|i| matches!(i, Item::Point3(..)));
                if both3(&a) && both3(&b) && !a.items.is_empty() && !b.items.is_empty() {
                    self.broadcast(&[a, b], problems, |items| match (items[0], items[1]) {
                        (Item::Point3(a1, a2, a3), Item::Point3(b1, b2, b3)) => {
                            let m = |x: &Low, y: &Low| bin(BinOp::Mul, x.clone(), y.clone());
                            let d = |x: Low, y: Low| bin(BinOp::Sub, x, y);
                            Ok(Item::Point3(
                                d(m(a2, b3), m(a3, b2)),
                                d(m(a3, b1), m(a1, b3)),
                                d(m(a1, b2), m(a2, b1)),
                            ))
                        }
                        _ => Err("× takes two 3D points".into()),
                    })
                } else {
                    self.arithmetic(BinOp::Mul, a, b, problems)
                }
            }
            Expr::Apply(name, all) if name == crate::parser::PARTIAL_AT && !all.is_empty() => {
                // ∂F/∂x(a, b): F's partial derivative with F's variables set
                // to the point.
                let mut vars = Vec::new();
                let mut inner_e = &all[0];
                while let Expr::Derivative(v, b) = inner_e {
                    vars.push(v.clone());
                    inner_e = b;
                }
                let f = match inner_e {
                    Expr::Var(f) if self.funcs.contains_key(f) => Rc::clone(&self.funcs[f]),
                    _ => {
                        problems.error("A partial derivative at a point needs a defined function");
                        return Val::nan();
                    }
                };
                let params = f.params.clone();
                if params.len() != all.len() - 1 {
                    problems.error(format!("This function takes {} arguments", params.len()));
                    return Val::nan();
                }
                let map = |v: &String| -> String {
                    if params.contains(v) {
                        return v.clone();
                    }
                    match ["x", "y", "z"].iter().position(|w| w == v) {
                        Some(k) if k < params.len() => params[k].clone(),
                        _ => v.clone(),
                    }
                };
                let rebuilt = vars.iter().rev().fold(inner_e.clone(), |b, v| {
                    Expr::Derivative(map(v), Box::new(b))
                });
                let mut inner = bindings.clone();
                for (p, a) in params.iter().zip(&all[1..]) {
                    let v = go!(a);
                    inner.insert(p.clone(), v);
                }
                self.lower_with(&rebuilt, &inner, free, depth, problems, visiting)
            }
            Expr::Apply(name, args) => {
                let is_function = self.funcs.contains_key(name) && !bindings.contains_key(name);
                if is_function {
                    let f = Rc::clone(&self.funcs[name]);
                    self.record(Read::Func(name.clone(), Rc::clone(&f)));
                    let (params, body) = (&f.params, &f.body);
                    if params.len() != args.len() {
                        problems.error(format!(
                            "Function '{}' takes {} argument{}",
                            name,
                            params.len(),
                            if params.len() == 1 { "" } else { "s" }
                        ));
                        return Val::nan();
                    }
                    if let Some(v) =
                        self.recursive_call(name, args, bindings, free, depth, problems, visiting)
                    {
                        return v;
                    }
                    if depth >= MAX_INLINE_DEPTH {
                        problems.error(format!("'{name}' is defined in terms of itself"));
                        return Val::nan();
                    }
                    let mut lowered: HashMap<String, Val> = HashMap::new();
                    let mut key = Some(Vec::new());
                    for (p, a) in params.iter().zip(args) {
                        let value = go!(a);
                        if let Some(k) = key.as_mut() {
                            if constant_key(&value, k).is_none() {
                                key = None;
                            }
                        }
                        lowered.insert(p.clone(), value);
                    }
                    // With constant arguments the result depends only on
                    // which graph variables are in scope, so it is kept. A
                    // result that read none of them is kept for every scope
                    // (under `any`), as long as no name it read is one of
                    // the graph variables where it is used again.
                    let any = key.clone().map(|k| (name.clone(), k));
                    let key = key.map(|mut k| {
                        k.push(u64::MAX);
                        k.extend(
                            free.iter()
                                .flat_map(|(n, _)| n.bytes().map(u64::from).chain([0])),
                        );
                        (name.clone(), k)
                    });
                    if let Some((v, used)) =
                        self.remembered_call([any.as_ref(), key.as_ref()], free, visiting)
                    {
                        problems.used.extend(used);
                        return v;
                    }
                    self.recording.push(Vec::new());
                    // The result is remembered by what it read, its own
                    // definition included.
                    self.record(Read::Func(name.clone(), Rc::clone(&f)));
                    // Inside the function body only its parameters (and the
                    // caller's graph variables) are in scope. Its problems
                    // are gathered apart: the caller may already hold the
                    // same message, and a call that had one must not be
                    // remembered as clean.
                    let mut inner = Problems::default();
                    let v = self.lower_with(body, &lowered, free, depth + 1, &mut inner, visiting);
                    // A parameter named x or y stands for its argument, whose
                    // own graph variables were counted as it was read: f(t)
                    // with f(x) = x² reads t, not x.
                    inner.used.retain(|u| !params.iter().any(|p| p == u));
                    let clean = inner.errors.is_empty() && inner.missing.is_empty();
                    let used = inner.used.clone();
                    for e in inner.errors {
                        problems.error(e);
                    }
                    for m in &inner.missing {
                        problems.missing(m);
                    }
                    problems.used.extend(inner.used);
                    let deps = self.recording.pop().unwrap_or_default();
                    self.record_all(&deps);
                    if let (Some(k), Some(any)) = (key, any) {
                        if clean {
                            let k = if used.is_empty() { any } else { k };
                            self.remember_call(k, v.clone(), used, deps);
                        }
                    }
                    v
                } else if name.ends_with('_') {
                    problems.error(crate::subscripts::undefined(name));
                    Val::nan()
                } else if args.len() <= 2 {
                    // `a(x+1)` with `a` not a function is multiplication, and
                    // `a(1, 2)` scales a point.
                    let factor = self.resolve_name(name, bindings, free, problems, visiting);
                    let operand = if args.len() == 1 {
                        go!(&args[0])
                    } else {
                        go!(&Expr::Point(
                            Box::new(args[0].clone()),
                            Box::new(args[1].clone())
                        ))
                    };
                    self.arithmetic(BinOp::Mul, factor, operand, problems)
                } else {
                    problems.error(format!("Function '{name}' is not defined"));
                    Val::nan()
                }
            }
        }
    }

    /// A call to a function that calls itself, which can't be inlined:
    /// None for any other function.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn recursive_call(
        &mut self,
        name: &str,
        args: &[Expr],
        bindings: &HashMap<String, Val>,
        free: Free,
        depth: usize,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Option<Val> {
        let own = self
            .building
            .last()
            .and_then(|g| g.iter().position(|n| n == name));
        if own.is_none() && !self.recursive.contains(name) {
            return None;
        }
        let vals: Vec<Val> = args
            .iter()
            .map(|a| self.lower_with(a, bindings, free, depth, problems, visiting))
            .collect();
        let numbers = |items: &[&Item]| -> Result<Vec<Low>, String> {
            items
                .iter()
                .map(|i| match i {
                    Item::Num(l) => Ok(l.clone()),
                    _ => Err(format!("'{name}' calls itself, so it takes numbers only")),
                })
                .collect()
        };
        // Inside its own group's bodies, a call is left for the group to
        // work out when it runs.
        if let Some(i) = own {
            return Some(self.broadcast(&vals, problems, |items| {
                Ok(Item::Num(Low::SelfCall(i as u16, numbers(items)?)))
            }));
        }
        let (rec, i) = match self.recursion(name, depth, visiting) {
            Ok(found) => found,
            Err(e) => {
                problems.error(e);
                return Some(Val::nan());
            }
        };
        Some(self.broadcast(&vals, problems, |items| {
            let args = numbers(items)?;
            match crate::compile::constants(&args) {
                Some(values) => match rec.call_checked(i, &values) {
                    Ok(v) => Ok(Item::Num(Low::Const(v))),
                    Err(limit) => Err(limit.message(name)),
                },
                None => Ok(Item::Num(Low::Recur(Arc::clone(&rec), i, args))),
            }
        }))
    }

    /// The group of recursive functions `name` belongs to, lowered once,
    /// and its place in the group.
    pub(super) fn recursion(
        &mut self,
        name: &str,
        depth: usize,
        visiting: &mut HashSet<String>,
    ) -> Result<(Arc<Recursion>, u16), String> {
        if let Some((rec, i, reads)) = self.recursions.get(name) {
            let (rec, i, reads) = (Arc::clone(rec), *i, Rc::clone(reads));
            self.record_all(&reads);
            return Ok((rec, i));
        }
        let group = recursive_group(name, &self.funcs);
        self.building.push(group.clone());
        self.recording.push(Vec::new());
        let mut problems = Problems::default();
        let mut bodies = Vec::new();
        let mut failed = None;
        for g in &group {
            let f = Rc::clone(&self.funcs[g]);
            self.record(Read::Func(g.clone(), Rc::clone(&f)));
            let holes: Vec<u32> = f.params.iter().map(|_| self.hole()).collect();
            let inner: HashMap<String, Val> = f
                .params
                .iter()
                .zip(&holes)
                .map(|(p, h)| (p.clone(), Val::num(Low::Hole(*h))))
                .collect();
            let v = self.lower_with(&f.body, &inner, NO_FREE, depth + 1, &mut problems, visiting);
            match (v.list, v.items.as_slice()) {
                (false, [Item::Num(low)]) => bodies.push(Body {
                    holes,
                    low: low.clone().fold(),
                }),
                _ => {
                    failed.get_or_insert(format!(
                        "'{g}' calls itself, so it must give a number, not a list or point"
                    ));
                }
            }
        }
        self.building.pop();
        let reads = Rc::new(self.recording.pop().unwrap_or_default());
        self.record_all(&reads);
        if let Some(e) = problems.first_message().or(failed) {
            return Err(e);
        }
        if let Some(i) = crate::recursion::without_base_case(&bodies) {
            return Err(crate::recursion::no_base_case_message(&group[i]));
        }
        let rec = Arc::new(Recursion::new(group.clone(), bodies));
        for (i, g) in group.iter().enumerate() {
            self.recursions
                .insert(g.clone(), (Arc::clone(&rec), i as u16, Rc::clone(&reads)));
        }
        let i = group.iter().position(|g| g == name).unwrap_or(0) as u16;
        Ok((rec, i))
    }
}
