//! Regressions, conditions and builtin function calls.

use super::*;

impl Env {
    /// Fits `lhs \sim rhs`: the names nothing defines become parameters,
    /// set by least squares (Levenberg-Marquardt) so the two sides agree as
    /// closely as they can. Also gives the residuals.
    pub(super) fn fit(&mut self, lhs: &Expr, rhs: &Expr) -> Result<(Fit, Vec<f64>), String> {
        let mut params: Vec<String> = Vec::new();
        for side in [lhs, rhs] {
            side.visit_names(&mut |n, applied| {
                let free = !self.vars.contains_key(n)
                    && !self.funcs.contains_key(n)
                    && definable(n)
                    && !(applied && self.funcs.contains_key(n))
                    && n != "i"
                    && !params.iter().any(|p| p == n);
                if free {
                    params.push(n.to_owned());
                }
            });
        }
        let holes: Vec<u32> = params.iter().map(|_| self.hole()).collect();
        let bindings: HashMap<String, Val> = params
            .iter()
            .zip(&holes)
            .map(|(p, h)| (p.clone(), Val::num(Low::Hole(*h))))
            .collect();
        let mut problems = Problems::default();
        let observed = self.lower(lhs, &HashMap::new(), NO_FREE, &mut problems);
        let diff = Expr::Sub(Box::new(lhs.clone()), Box::new(rhs.clone()));
        let diff = self.lower(&diff, &bindings, NO_FREE, &mut problems);
        if let Some(e) = problems.first_message() {
            return Err(e);
        }
        let terms: Vec<Low> = diff
            .items
            .iter()
            .map(|i| match i {
                Item::Num(l) => Ok(l.clone()),
                _ => Err("Regressions fit numbers, not points".to_owned()),
            })
            .collect::<Result<_, _>>()?;
        let residuals = |p: &[f64]| -> Vec<f64> {
            terms
                .iter()
                .map(|t| {
                    let filled = t.map_leaves(&|leaf| match leaf {
                        Low::Hole(h) => holes.iter().position(|k| k == h).map(|k| Low::Const(p[k])),
                        _ => None,
                    });
                    match filled.fold() {
                        Low::Const(v) => v,
                        _ => f64::NAN,
                    }
                })
                .collect()
        };
        let values = least_squares(&residuals, params.len())
            .ok_or("These points can't be fitted to this model")?;
        let left_over = residuals(&values);
        let observed: Vec<f64> = observed
            .constant()
            .map(|v| match v {
                Value::Number(n) => vec![n],
                Value::Numbers(ns) => ns,
                _ => Vec::new(),
            })
            .unwrap_or_default();
        let r2 = (observed.len() == left_over.len() && observed.len() > 1)
            .then(|| {
                let mean = observed.iter().sum::<f64>() / observed.len() as f64;
                let total: f64 = observed.iter().map(|v| (v - mean).powi(2)).sum();
                let unexplained: f64 = left_over.iter().map(|r| r * r).sum();
                (total > 0.0).then(|| 1.0 - unexplained / total)
            })
            .flatten();
        let residuals = (1..)
            .map(|n| format!("e_{n}"))
            .find(|n| !self.vars.contains_key(n) && !self.funcs.contains_key(n));
        let fit = Fit {
            params: params.into_iter().zip(values).collect(),
            r2,
            residuals: diff.list.then_some(residuals).flatten(),
        };
        Ok((fit, left_over))
    }

    /// A regression's row: its fit, and the model drawn as a curve when the
    /// right side reads one list, which then stands for x (y_1 \sim m x_1 + b
    /// draws y = m x + b).
    pub(super) fn regression_row(
        &mut self,
        id: u64,
        rhs: &Expr,
        fit: Result<Fit, String>,
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Regression);
        let fit = match fit {
            Ok(fit) => fit,
            Err(e) => {
                row.error = Some(e);
                return row;
            }
        };
        let mut lists: Vec<String> = Vec::new();
        rhs.visit_names(&mut |n, applied| {
            if !applied && !lists.iter().any(|l| l == n) && self.vars.contains_key(n) {
                lists.push(n.to_owned());
            }
        });
        let mut visiting = HashSet::new();
        lists.retain(|n| {
            self.value_of_ref(n, &mut visiting).is_ok()
                && matches!(self.values.get(n), Some(Ok(Value::Numbers(_))))
        });
        if let [list] = &lists[..] {
            let mut bindings = HashMap::new();
            bindings.insert(list.clone(), Val::num(Low::Arg(Arg::X)));
            let mut problems = Problems::default();
            let val = self.lower(rhs, &bindings, &[("x", Arg::X)], &mut problems);
            if problems.first_message().is_none() && !val.list && !val.has_points() {
                let mut error = None;
                row.curves = curves_of(&val, Axis::X, &mut error);
            }
        }
        row.fit = Some(fit);
        row
    }

    pub(super) fn hole(&mut self) -> u32 {
        self.next_hole += 1;
        self.next_hole
    }

    /// A condition such as `0 < x \le 2` as a value that is 1 where every
    /// comparison holds and 0 where one fails.
    pub(super) fn condition(
        &mut self,
        c: &Condition,
        bindings: &HashMap<String, Val>,
        free: Free,
        depth: usize,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Val {
        let operands: Vec<Val> = c
            .operands
            .iter()
            .map(|e| self.lower_with(e, bindings, free, depth, problems, visiting))
            .collect();
        let mut result: Option<Val> = None;
        for (i, rel) in c.relations.iter().enumerate() {
            let op = match rel {
                Relation::Lt => BinOp::Lt,
                Relation::Le => BinOp::Le,
                Relation::Gt => BinOp::Gt,
                Relation::Ge => BinOp::Ge,
                Relation::Eq => BinOp::Eq,
            };
            let cmp = self.arithmetic(op, operands[i].clone(), operands[i + 1].clone(), problems);
            result = Some(match result {
                None => cmp,
                // Both must hold: the second comparison where the first
                // does, false where it does not.
                Some(acc) => {
                    self.broadcast(&[acc, cmp], problems, |items| match (items[0], items[1]) {
                        (Item::Num(a), Item::Num(b)) => Ok(Item::Num(shallow(Low::Select(
                            Box::new(a.clone()),
                            Box::new(b.clone()),
                            Box::new(Low::Const(0.0)),
                        )))),
                        _ => Err("Points can't be compared".into()),
                    })
                }
            });
        }
        result.unwrap_or_else(Val::nan)
    }

    pub(super) fn call(&self, f: Builtin, args: Vec<Val>, problems: &mut Problems) -> Val {
        let point_error = || format!("Function '{}' can't take a point", f.name());
        // length(segment) is how long it is, as in Desmos.
        if f == Builtin::Length
            && args.len() == 1
            && args[0].items.iter().any(|i| matches!(i, Item::Geo(_)))
        {
            return self.broadcast(&args, problems, |items| match items[0] {
                Item::Geo(g) => g
                    .length()
                    .map(|l| Item::Num(Low::Const(l)))
                    .ok_or_else(|| format!("A {} has no length", g.kind())),
                _ => Err("length takes a segment, vector, arc or circle".into()),
            });
        }
        let args: Vec<Val> = args.into_iter().map(|v| self.numeric(v)).collect();
        // |p|: how far the point is from the origin, as in Desmos.
        if f == Builtin::Abs
            && args.len() == 1
            && args[0]
                .items
                .iter()
                .any(|i| matches!(i, Item::Point(..) | Item::Point3(..)))
        {
            return self.broadcast(&args, problems, |items| {
                let sq = |x: &Low| bin(BinOp::Mul, x.clone(), x.clone());
                let sum = match items[0] {
                    Item::Point(a, b) => bin(BinOp::Add, sq(a), sq(b)),
                    Item::Point3(a, b, c) => bin(BinOp::Add, bin(BinOp::Add, sq(a), sq(b)), sq(c)),
                    _ => return Err("|...| takes numbers or points, not both at once".into()),
                };
                Ok(Item::Num(Low::Call(Builtin::Sqrt, vec![sum])))
            });
        }
        if f == Builtin::Length {
            // Counts points and polygons as well as numbers.
            let n: usize = args.iter().map(|v| v.items.len()).sum();
            return Val::num(Low::Const(n as f64));
        }
        if args
            .iter()
            .any(|v| v.items.iter().any(|i| matches!(i, Item::Dist(..))))
        {
            return self.call_on_dist(f, args, problems);
        }
        if matches!(
            f,
            Builtin::Cov | Builtin::Covp | Builtin::Corr | Builtin::Spearman
        ) || (matches!(f, Builtin::Quantile | Builtin::Quartile | Builtin::TScore)
            && !args.is_empty())
        {
            return self.call_on_lists(f, args, problems);
        }
        let complex = args.iter().any(Val::has_complex);
        if complex && matches!(f, Builtin::Total | Builtin::Mean) {
            // Sums and means of complex numbers add up each part.
            let (mut res, mut ims) = (Vec::new(), Vec::new());
            for item in args.iter().flat_map(|v| &v.items) {
                match item.parts() {
                    Some((a, b)) => {
                        res.push(a);
                        ims.push(b);
                    }
                    None => {
                        problems.error(point_error());
                        return Val::nan();
                    }
                }
            }
            return Val {
                items: vec![Item::complex(
                    shallow(Low::Call(f, res)),
                    shallow(Low::Call(f, ims)),
                )],
                list: false,
            };
        }
        if complex && args.len() == 1 && has_complex_form(f) {
            return self.broadcast(&args, problems, |items| {
                let (a, b) = items[0].parts().ok_or_else(point_error)?;
                complex_call(f, a, b).expect("has a complex form")
            });
        }
        if complex {
            problems.error(format!(
                "Function '{}' doesn't take complex numbers yet",
                f.name()
            ));
            return Val::nan();
        }
        if f.takes_list() {
            // total([1, 2, 3]) and max(a, b) both reduce every element.
            let mut flat = Vec::new();
            for v in &args {
                for item in &v.items {
                    match item {
                        Item::Num(l) => flat.push(l.clone()),
                        _ => {
                            problems.error(point_error());
                            return Val::nan();
                        }
                    }
                }
            }
            if flat.is_empty() {
                return Val::num(Low::Const(f.eval(&[])));
            }
            return Val::num(shallow(Low::Call(f, flat)));
        }
        self.broadcast(&args, problems, |items| {
            let mut lows = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Item::Num(l) => lows.push(l.clone()),
                    _ => return Err(point_error()),
                }
            }
            Ok(Item::Num(shallow(Low::Call(f, lows))))
        })
    }

    pub(super) fn resolve_name(
        &mut self,
        name: &str,
        bindings: &HashMap<String, Val>,
        free: Free,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Val {
        if let Some(v) = bindings.get(name) {
            // r and θ in a relation stand for expressions of x and y; a
            // function's parameter named x holding a number does not count.
            let reads_plane = v.items.iter().any(|i| match i {
                Item::Num(l) => l.uses_arg(),
                Item::Point(a, b) | Item::Complex(a, b) => a.uses_arg() || b.uses_arg(),
                Item::Point3(a, b, c) => a.uses_arg() || b.uses_arg() || c.uses_arg(),
                Item::Dist(_, ps) => ps.iter().any(Low::uses_arg),
                Item::Polygon(_) | Item::Polygon3(_) | Item::Geo(_) => false,
            });
            if let Some(g) = GRAPH_VARIABLES.iter().find(|g| **g == name) {
                if reads_plane {
                    problems.used.push(g);
                }
            }
            return v.clone();
        }
        if let Some((n, arg)) = free.iter().find(|(n, _)| *n == name) {
            problems.used.push(n);
            return Val::num(Low::Arg(*arg));
        }
        if let Some((_, v)) = CONSTANTS.iter().find(|(c, _)| *c == name) {
            return Val::num(Low::Const(*v));
        }
        if self.vars.contains_key(name) {
            let value = self.value_of(name, visiting);
            self.record(Read::Var(name.to_owned()));
            return match value {
                Ok(v) => Val::from_value(&v),
                Err(e) => {
                    problems.error(e);
                    Val::nan()
                }
            };
        }
        if let Some(f) = self.funcs.get(name).cloned() {
            // Worked out again if f stops being a function.
            self.record(Read::Func(name.to_owned(), f));
            problems.error(format!("'{name}' is a function; give it an argument"));
            return Val::nan();
        }
        self.record(Read::Missing(name.to_owned()));
        // i is the imaginary unit unless a row defines it.
        if name == "i" {
            return Val {
                items: vec![Item::Complex(Low::Const(0.0), Low::Const(1.0))],
                list: false,
            };
        }
        if GRAPH_VARIABLES.contains(&name) {
            problems.error(match name {
                "x" | "y" => "Variables can't depend on x or y".to_owned(),
                _ => format!("'{name}' can only be used in polar graphs, like r = 2θ"),
            });
            return Val::nan();
        }
        problems.missing(name);
        Val::nan()
    }
}
