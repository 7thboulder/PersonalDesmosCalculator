//! List indexing and filters, geometry functions and shapes.

use super::*;

impl Env {
    /// `base[index]`: elements of a list, or a product when `base` is not
    /// one.
    pub(super) fn index(&self, base: Val, index: Val, problems: &mut Problems) -> Val {
        if !base.list {
            // `a[1, 2]` with `a` a number is a product.
            return self.arithmetic(BinOp::Mul, base, index, problems);
        }
        let pick = |i: &Item| -> Result<Item, String> {
            let Item::Num(low) = i else {
                return Err("List indices must be numbers".into());
            };
            match low.clone().fold() {
                Low::Const(n) => {
                    let n = n.round();
                    if n >= 1.0 && (n as usize) <= base.items.len() {
                        Ok(base.items[n as usize - 1].clone())
                    } else {
                        Ok(Item::Num(Low::Const(f64::NAN)))
                    }
                }
                _ => Err("List indices can't depend on x or y yet".into()),
            }
        };
        let mut out = Vec::new();
        for i in &index.items {
            match pick(i) {
                Ok(item) => out.push(item),
                Err(e) => {
                    problems.error(e);
                    return Val::nan();
                }
            }
        }
        Val {
            items: out,
            list: index.list,
        }
    }

    /// The elements of `base` where `mask`, a condition worth 1 where it
    /// holds, is defined. A single condition keeps all or nothing; lists of
    /// different lengths stop at the shorter, as in Desmos.
    pub(super) fn filter(&self, base: Val, mask: Val, problems: &mut Problems) -> Val {
        if !base.list {
            problems.error("Only lists can be filtered, like L[L > 0]");
            return Val::nan();
        }
        let n = if mask.list {
            base.items.len().min(mask.items.len())
        } else {
            base.items.len()
        };
        let mut out = Vec::new();
        for (i, item) in base.items.iter().take(n).enumerate() {
            let m = &mask.items[if mask.list { i } else { 0 }];
            let Item::Num(low) = m else {
                problems.error("A filter needs a condition, like L[L > 0]");
                return Val::nan();
            };
            match low.clone().fold() {
                Low::Const(v) if v.is_nan() => {}
                Low::Const(_) => out.push(item.clone()),
                _ => {
                    problems.error("Filters can't depend on x or y yet");
                    return Val::nan();
                }
            }
        }
        Val::list(out)
    }

    /// The elements of variable `name` at constant `index` positions, read
    /// without copying the variable's whole value. None when that shortcut
    /// does not apply.
    pub(super) fn element_of(
        &mut self,
        name: &str,
        index: &Val,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Option<Val> {
        let positions = index
            .items
            .iter()
            .map(|i| match i {
                Item::Num(Low::Const(n)) => Some(n.round()),
                _ => None,
            })
            .collect::<Option<Vec<f64>>>()?;
        let read = self.value_of_ref(name, visiting);
        self.record(Read::Var(name.to_owned()));
        if let Err(e) = read {
            problems.error(e);
            return Some(Val::nan());
        }
        let value = self.values.get(name)?.as_ref().ok()?;
        let c = |v: f64| Low::Const(v);
        let len = match value {
            Value::Numbers(v) => v.len(),
            Value::Points(v) => v.len(),
            Value::Complexes(v) => v.len(),
            Value::Polygons(v) => v.len(),
            Value::Polygons3(v) => v.len(),
            _ => return None,
        };
        let items = positions
            .iter()
            .map(|&n| {
                if n < 1.0 || n as usize > len {
                    return Item::Num(c(f64::NAN));
                }
                let k = n as usize - 1;
                match value {
                    Value::Numbers(v) => Item::Num(c(v[k])),
                    Value::Points(v) => Item::Point(c(v[k][0]), c(v[k][1])),
                    Value::Complexes(v) => Item::complex(c(v[k][0]), c(v[k][1])),
                    Value::Polygons(v) => Item::Polygon(v[k].clone()),
                    Value::Polygons3(v) => Item::Polygon3(v[k].clone()),
                    _ => unreachable!("checked above"),
                }
            })
            .collect();
        Some(Val {
            items,
            list: index.list,
        })
    }

    /// `segment(A, B)`, `circle(C, r)`, `intersection(l, m)` and the
    /// other geometry functions, element by element over lists.
    pub(super) fn geometry(
        &self,
        f: crate::geometry::GeoFn,
        args: Vec<Val>,
        problems: &mut Problems,
    ) -> Val {
        use crate::geometry::{apply, Arg, Out};
        let constant = |l: &Low| match l.clone().fold() {
            Low::Const(v) => Some(v),
            _ => None,
        };
        let fixed = "Geometry is built from points that don't depend on x, y or t";
        let arg = |i: &Item| -> Result<Arg, String> {
            Ok(match i {
                Item::Num(l) => Arg::Num(constant(l).ok_or(fixed)?),
                Item::Point(a, b) => {
                    Arg::Point([constant(a).ok_or(fixed)?, constant(b).ok_or(fixed)?])
                }
                Item::Geo(g) => Arg::Geo(g.clone()),
                Item::Polygon(p) => Arg::Polygon(p.clone()),
                _ => {
                    return Err(format!(
                        "Function '{}' takes points, numbers and geometric objects",
                        f.name()
                    ))
                }
            })
        };
        fn item(o: Out) -> Result<Item, String> {
            Ok(match o {
                Out::Num(v) => Item::Num(Low::Const(v)),
                Out::Point(p) => Item::Point(Low::Const(p[0]), Low::Const(p[1])),
                Out::Geo(g) => Item::Geo(g),
                Out::Polygon(p) => Item::Polygon(p),
                Out::List(_) => return Err("Lists of lists aren't supported".into()),
            })
        }
        let degrees = self.degrees;
        // A function that gives a list, or a list of meeting points, works
        // on single objects only.
        if !args.iter().any(|v| v.list) {
            let one: Result<Vec<Arg>, String> = args.iter().map(|v| arg(&v.items[0])).collect();
            let out = one.and_then(|a| apply(f, &a, degrees));
            return match out {
                Ok(Out::List(items)) => match items.into_iter().map(item).collect() {
                    Ok(items) => Val::list(items),
                    Err(e) => {
                        problems.error(e);
                        Val::nan()
                    }
                },
                Ok(o) => match item(o) {
                    Ok(i) => Val {
                        items: vec![i],
                        list: false,
                    },
                    Err(e) => {
                        problems.error(e);
                        Val::nan()
                    }
                },
                Err(e) => {
                    problems.error(e);
                    Val::nan()
                }
            };
        }
        self.broadcast(&args, problems, |items| {
            let a = items
                .iter()
                .map(|i| arg(i))
                .collect::<Result<Vec<_>, _>>()?;
            match apply(f, &a, degrees)? {
                // Meeting points of each pair: the first, as a list holds
                // one item per element.
                Out::List(l) => item(l.into_iter().next().unwrap_or(Out::Point([f64::NAN; 2]))),
                o => item(o),
            }
        })
    }

    /// `polygon`, `join`, `sort` and the other functions of whole lists
    /// and points.
    pub(super) fn shape(&self, f: ShapeFn, args: Vec<Val>, problems: &mut Problems) -> Val {
        let constant = |l: &Low| match l.clone().fold() {
            Low::Const(v) => Some(v),
            _ => None,
        };
        let point_of = |item: &Item| match item {
            Item::Point(a, b) => Some([constant(a)?, constant(b)?]),
            _ => None,
        };
        let point3_of = |item: &Item| match item {
            Item::Point3(a, b, c) => Some([constant(a)?, constant(b)?, constant(c)?]),
            _ => None,
        };
        // A polygon from 3D points has 3D corners.
        let polygon_of = |items: &[&Item]| -> Option<Item> {
            if items.iter().any(|i| matches!(i, Item::Point3(..))) {
                items
                    .iter()
                    .map(|i| point3_of(i))
                    .collect::<Option<Vec<_>>>()
                    .map(Item::Polygon3)
            } else {
                items
                    .iter()
                    .map(|i| point_of(i))
                    .collect::<Option<Vec<_>>>()
                    .map(Item::Polygon)
            }
        };
        match f {
            ShapeFn::Join => {
                let items = args.into_iter().flat_map(|v| v.items).collect::<Vec<_>>();
                Val::list(items)
            }
            ShapeFn::Union | ShapeFn::Intersect | ShapeFn::SetMinus => {
                let symbol = match f {
                    ShapeFn::Union => "∪",
                    ShapeFn::Intersect => "∩",
                    _ => "∖",
                };
                let numbers = |v: &Val| {
                    v.items
                        .iter()
                        .map(|i| match i {
                            Item::Num(l) => constant(l),
                            _ => None,
                        })
                        .collect::<Option<Vec<f64>>>()
                };
                let (Some(a), Some(b)) = (
                    args.first().and_then(numbers),
                    args.get(1).and_then(numbers),
                ) else {
                    problems.error(format!(
                        "{symbol} works on lists of numbers that don't depend on x or y"
                    ));
                    return Val::nan();
                };
                let has = |l: &[f64], x: f64| l.contains(&x);
                let mut out: Vec<f64> = match f {
                    ShapeFn::Union => a.iter().chain(&b).copied().collect(),
                    ShapeFn::Intersect => a.iter().copied().filter(|x| has(&b, *x)).collect(),
                    _ => a.iter().copied().filter(|x| !has(&b, *x)).collect(),
                };
                out.retain(|x| !x.is_nan());
                out.sort_by(|x, y| x.total_cmp(y));
                out.dedup();
                Val::list(out.into_iter().map(|v| Item::Num(Low::Const(v))).collect())
            }
            ShapeFn::Member => {
                let [x, list] = args.as_slice() else {
                    problems.error("∈ needs a value and a list");
                    return Val::nan();
                };
                let Some(items) = list
                    .items
                    .iter()
                    .map(|i| match i {
                        Item::Num(l) => constant(l),
                        _ => None,
                    })
                    .collect::<Option<Vec<f64>>>()
                else {
                    problems.error("∈ needs a list of numbers that don't depend on x or y");
                    return Val::nan();
                };
                let one = |item: &Item| -> Item {
                    let Item::Num(l) = item else {
                        return Item::Num(Low::Const(f64::NAN));
                    };
                    match constant(l) {
                        Some(v) if v.is_nan() => Item::Num(Low::Const(f64::NAN)),
                        Some(v) => {
                            Item::Num(Low::Const(if items.contains(&v) { 1.0 } else { 0.0 }))
                        }
                        // x varies: 1 where it equals some element.
                        None => {
                            let mut sum = Low::Const(0.0);
                            for v in &items {
                                let eq = Low::Bin(
                                    BinOp::Eq,
                                    Box::new(l.clone()),
                                    Box::new(Low::Const(*v)),
                                );
                                sum = Low::Bin(BinOp::Add, Box::new(sum), Box::new(eq));
                            }
                            let any = Low::Bin(BinOp::Gt, Box::new(sum), Box::new(Low::Const(0.0)));
                            Item::Num(any)
                        }
                    }
                };
                Val {
                    items: x.items.iter().map(one).collect(),
                    list: x.list,
                }
            }
            ShapeFn::Polygon => {
                let polygon_error =
                    "A polygon's vertices must be points that don't depend on x, y or t";
                // polygon(xs, ys) pairs up two lists of numbers.
                let numbers = |v: &Val| v.items.iter().all(|i| matches!(i, Item::Num(_)));
                if args.len() == 2 && numbers(&args[0]) && numbers(&args[1]) {
                    let paired =
                        self.broadcast(&args, problems, |items| match (items[0], items[1]) {
                            (Item::Num(a), Item::Num(b)) => Ok(Item::Point(a.clone(), b.clone())),
                            _ => Err(polygon_error.into()),
                        });
                    return self.shape(ShapeFn::Polygon, vec![paired], problems);
                }
                // A single list is the vertices of one polygon.
                if args.len() == 1 {
                    let vertices: Vec<&Item> = args[0].items.iter().collect();
                    return match polygon_of(&vertices) {
                        Some(polygon) => Val {
                            items: vec![polygon],
                            list: false,
                        },
                        None => {
                            problems.error(polygon_error);
                            Val::nan()
                        }
                    };
                }
                // Several points, any of them lists, make one polygon per
                // element.
                self.broadcast(&args, problems, |items| {
                    polygon_of(items).ok_or_else(|| polygon_error.to_owned())
                })
            }
            ShapeFn::Sort | ShapeFn::Unique => {
                let name = if f == ShapeFn::Sort { "sort" } else { "unique" };
                let keys_given = f == ShapeFn::Sort && args.len() == 2;
                if args.is_empty() || args.len() > if f == ShapeFn::Sort { 2 } else { 1 } {
                    problems.error(format!("Function '{name}' takes a list"));
                    return Val::nan();
                }
                let list = &args[0];
                if f == ShapeFn::Unique {
                    let mut seen: Vec<Item> = Vec::new();
                    for item in &list.items {
                        let key = |i: &Item| match i {
                            Item::Num(l) => constant(l).map(|v| vec![v]),
                            Item::Point(..) => point_of(i).map(|p| p.to_vec()),
                            Item::Point3(a, b, c) => {
                                Some(vec![constant(a)?, constant(b)?, constant(c)?])
                            }
                            Item::Complex(a, b) => Some(vec![constant(a)?, constant(b)?]),
                            Item::Geo(g) => Some(g.numbers()),
                            Item::Polygon(_) | Item::Polygon3(_) | Item::Dist(..) => None,
                        };
                        let Some(k) = key(item) else {
                            problems.error("Function 'unique' needs numbers or points that don't depend on x or y");
                            return Val::nan();
                        };
                        let same = |a: &[f64], b: &[f64]| {
                            a.iter()
                                .zip(b)
                                .all(|(x, y)| x == y || (x.is_nan() && y.is_nan()))
                        };
                        if !seen.iter().any(|s| key(s).is_some_and(|sk| same(&sk, &k))) {
                            seen.push(item.clone());
                        }
                    }
                    return Val::list(seen);
                }
                let keys_val = if keys_given { &args[1] } else { list };
                let keys = keys_val
                    .items
                    .iter()
                    .map(|i| match i {
                        Item::Num(l) => constant(l),
                        _ => None,
                    })
                    .collect::<Option<Vec<f64>>>();
                let Some(keys) = keys else {
                    problems.error("Function 'sort' needs numbers that don't depend on x or y");
                    return Val::nan();
                };
                let n = list.items.len().min(keys.len());
                let mut order: Vec<usize> = (0..n).collect();
                // Undefined keys go last, and equal keys keep their order.
                order.sort_by(|&a, &b| match (keys[a].is_nan(), keys[b].is_nan()) {
                    (false, false) => keys[a].total_cmp(&keys[b]),
                    (x, y) => x.cmp(&y),
                });
                Val::list(order.into_iter().map(|i| list.items[i].clone()).collect())
            }
            ShapeFn::Real | ShapeFn::Imag | ShapeFn::Conj | ShapeFn::Arg => {
                if args.len() != 1 {
                    problems.error("This function takes 1 argument");
                    return Val::nan();
                }
                self.broadcast(&args, problems, |items| {
                    let (a, b) = items[0]
                        .parts()
                        .ok_or_else(|| "This function takes a number".to_owned())?;
                    Ok(match f {
                        ShapeFn::Real => Item::Num(a),
                        ShapeFn::Imag => Item::Num(b),
                        ShapeFn::Conj => Item::complex(a, shallow(Low::Neg(Box::new(b)))),
                        _ => Item::Num(shallow(Low::Call(Builtin::Arctan, vec![b, a]))),
                    })
                })
            }
            ShapeFn::Distance | ShapeFn::Midpoint => {
                let name = if f == ShapeFn::Distance {
                    "distance"
                } else {
                    "midpoint"
                };
                // midpoint(segment), as in Desmos.
                if args.len() == 1 {
                    return self.broadcast(&args, problems, |items| match items[0] {
                        Item::Geo(crate::geometry::Geo::Segment(p, q)) => {
                            Ok(if f == ShapeFn::Distance {
                                Item::Num(Low::Const((p[0] - q[0]).hypot(p[1] - q[1])))
                            } else {
                                Item::Point(
                                    Low::Const((p[0] + q[0]) / 2.0),
                                    Low::Const((p[1] + q[1]) / 2.0),
                                )
                            })
                        }
                        _ => Err(format!("Function '{name}' takes 2 points or a segment")),
                    });
                }
                if args.len() != 2 {
                    problems.error(format!("Function '{name}' takes 2 points"));
                    return Val::nan();
                }
                self.broadcast(&args, problems, |items| match (items[0], items[1]) {
                    (Item::Point(a, b), Item::Point(c, d)) => Ok(if f == ShapeFn::Distance {
                        let dx = bin(BinOp::Sub, a.clone(), c.clone());
                        let dy = bin(BinOp::Sub, b.clone(), d.clone());
                        let sq = |l: Low| bin(BinOp::Mul, l.clone(), l);
                        Item::Num(shallow(Low::Call(
                            Builtin::Sqrt,
                            vec![bin(BinOp::Add, sq(dx), sq(dy))],
                        )))
                    } else {
                        let half = |p: &Low, q: &Low| {
                            bin(
                                BinOp::Div,
                                bin(BinOp::Add, p.clone(), q.clone()),
                                Low::Const(2.0),
                            )
                        };
                        Item::Point(half(a, c), half(b, d))
                    }),
                    _ => Err(format!("Function '{name}' takes 2 points")),
                })
            }
            ShapeFn::Geo(g) => self.geometry(g, args, problems),
            ShapeFn::Mandelbrot | ShapeFn::Julia | ShapeFn::Cobweb | ShapeFn::Bifurcation => {
                problems.error(fractal::whole_row(f));
                Val::nan()
            }
            ShapeFn::Lyapunov | ShapeFn::Orbit => {
                problems.error(format!("'{}' draws on a row of its own", chaos::name(f)));
                Val::nan()
            }
            ShapeFn::Dist(kind) => self.distribution(kind, args, problems),
            ShapeFn::Method(m) => self.method(m, args, problems),
            ShapeFn::Random => self.random(args, problems),
            ShapeFn::Shuffle => self.shuffle(args, problems),
            ShapeFn::RandomWalk => self.random_walk(false, args, problems),
            ShapeFn::PlaneWalk => self.random_walk(true, args, problems),
            ShapeFn::WalkEnds => self.walk_ends(args, problems),
            ShapeFn::Markov => self.markov(args, problems),
            ShapeFn::Stationary => self.stationary(args, problems),
            ShapeFn::SampleMeans => self.sample_means(args, problems),
            ShapeFn::Freq => self.freq(args, problems),
            ShapeFn::StatRow(r) => {
                problems.error(format!("'{}' draws on a row of its own", r.name()));
                Val::nan()
            }
            // Read in `lower`, from the test's own expressions.
            ShapeFn::TestValue(_) => {
                problems.error("Try T.p, T.score or T.conf(0.95).lower, with T a test");
                Val::nan()
            }
            ShapeFn::Taylor
            | ShapeFn::Riemann
            | ShapeFn::Secant
            | ShapeFn::Newton
            | ShapeFn::EpsilonDelta
            | ShapeFn::Revolve => {
                problems.error(format!("'{}' draws on a row of its own", tools::name(f)));
                Val::nan()
            }
            ShapeFn::Optics(o) => {
                problems.error(format!("'{}' draws on a row of its own", o.name()));
                Val::nan()
            }
            ShapeFn::Spline | ShapeFn::CurveFit => {
                problems.error(format!("'{}' draws on a row of its own", curvefit::name(f)));
                Val::nan()
            }
            ShapeFn::BoxFold | ShapeFn::SphereFold | ShapeFn::QPow => {
                self.fold_move(f, args, problems)
            }
        }
    }
}
