//! Row analysis for fields, slices, complex plots, curves, regions, solids,
//! tables and plain values.

use super::*;

impl Env {
    /// A vector field: `e` is a point (or list of points) in x and y, the
    /// arrow at each point of the plane. Drawn as the autonomous system
    /// x' = P, y' = Q, whose solutions are the flow lines. `bindings` maps
    /// a definition's parameters to x and y.
    pub(super) fn vector_field_row(
        &mut self,
        input: &RowInput,
        e: &Expr,
        kind: Option<RowKind>,
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, kind.unwrap_or(RowKind::Curve));
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        for item in &val.items {
            if row.error.is_some() {
                break;
            }
            let Item::Point(a, b) = item else {
                row.error = Some("A vector field is a point at each (x, y), like (y, -x)".into());
                break;
            };
            match (Program::compile(a), Program::compile(b)) {
                (Ok(f), Ok(g)) => row.odes.push(Ode::System { f, g }),
                (Err(e), _) | (_, Err(e)) => row.error = Some(e),
            }
        }
        if row.error.is_some() {
            row.odes.clear();
        }
        row.vector_field = true;
        row.ode = Some(1);
        row.ode_names = ["t", "x", "y"].map(String::from).to_vec();
        row.ode_axes = [1, 2];
        row.ode_autonomous = true;
        self.read_seeds(input, &mut row);
        row
    }

    /// A vector field in space, `(P, Q, R)` in x, y and z.
    pub(super) fn vector_field_3d_row(
        &mut self,
        id: u64,
        e: &Expr,
        kind: Option<RowKind>,
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, kind.unwrap_or(RowKind::Curve));
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y), ("z", Arg::Z)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        for item in &val.items {
            if row.error.is_some() {
                break;
            }
            let Item::Point3(a, b, c) = item else {
                row.error = Some(
                    "A vector field in space is a point at each (x, y, z), like (-y, x, z)".into(),
                );
                break;
            };
            match (
                Program::compile(a),
                Program::compile(b),
                Program::compile(c),
            ) {
                (Ok(p), Ok(q), Ok(r)) => row.fields3.push([p, q, r]),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => row.error = Some(e),
            }
        }
        if row.error.is_some() {
            row.fields3.clear();
        }
        row.vector_field = true;
        row
    }

    /// A number at every point of space, colored on a slice plane.
    pub(super) fn slice_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y), ("z", Arg::Z)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() {
            row.slices = compile_all(&val, &mut row.error, |p| p);
        }
        row
    }

    /// A number at every point of the plane, colored blue below 0 and red
    /// above it.
    pub(super) fn heat_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let free = [("x", Arg::X), ("y", Arg::Y)];
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() {
            row.heat = compile_all(&val, &mut row.error, |p| p);
        }
        row
    }

    /// A bare expression in z, such as `z^2 + 1`, colors the plane by its
    /// value at z = x + iy. `None` when z turns out not to be free, as in
    /// `[z^2 for z = [1...3]]`, so the row is read as usual.
    pub(super) fn complex_row(&mut self, id: u64, e: &Expr) -> Option<RowAnalysis> {
        let z = Val {
            items: vec![Item::Complex(Low::Arg(Arg::X), Low::Arg(Arg::Y))],
            list: false,
        };
        let bindings: HashMap<String, Val> = [("z".to_owned(), z)].into_iter().collect();
        let mut problems = Problems::default();
        let val = self.lower(e, &bindings, &[("x", Arg::X), ("y", Arg::Y)], &mut problems);
        let reads_z = val.items.iter().any(|i| match i {
            Item::Num(l) => l.uses_arg(),
            Item::Complex(a, b) | Item::Point(a, b) => a.uses_arg() || b.uses_arg(),
            _ => false,
        });
        if !reads_z && problems.errors.is_empty() {
            return None;
        }
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && (problems.uses("x") || problems.uses("y")) {
            row.error = Some("A complex plot reads only z; write x + iy as z".into());
        }
        if row.error.is_some() {
            return Some(row);
        }
        for item in &val.items {
            let Some((re, im)) = item.parts() else {
                row.error = Some("A complex plot needs a number, not a point".into());
                row.complex.clear();
                break;
            };
            match (Program::compile(&re), Program::compile(&im)) {
                (Ok(re), Ok(im)) => row.complex.push(ComplexPlot { re, im }),
                (Err(e), _) | (_, Err(e)) => {
                    row.error = Some(e);
                    row.complex.clear();
                    break;
                }
            }
        }
        Some(row)
    }

    pub(super) fn curve_row(&mut self, id: u64, expr: &Expr, axis: Axis) -> RowAnalysis {
        let free: Free = match axis {
            Axis::X => &[("x", Arg::X)],
            Axis::Y => &[("y", Arg::X)],
        };
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower(expr, &HashMap::new(), free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && val.has_points() {
            row.error = Some(format!(
                "{} can't equal a point",
                if axis == Axis::X { "y" } else { "x" }
            ));
        }
        if row.error.is_none() {
            row.curves = curves_of(&val, axis, &mut row.error);
        }
        row
    }

    /// `(f(t), g(t))`, one curve per point in a list.
    pub(super) fn parametric_row(&mut self, input: &RowInput, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower(e, &HashMap::new(), &[("t", Arg::X)], &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        let parameter = self.parameter(input, "t", T_DOMAIN);
        if row.error.is_none() {
            for item in &val.items {
                let compile = |l: &Low| Program::compile(l);
                let compiled = match item {
                    Item::Point(a, b) => (|| {
                        let (x, y) = (compile(a)?, compile(b)?);
                        row.parametrics.push(Parametric {
                            x,
                            y,
                            domain: parameter.domain,
                        });
                        Ok(())
                    })(),
                    Item::Point3(a, b, c) => (|| {
                        let (x, y, z) = (compile(a)?, compile(b)?, compile(c)?);
                        row.curves3.push(Curve3 {
                            x,
                            y,
                            z,
                            domain: parameter.domain,
                        });
                        Ok(())
                    })(),
                    _ => Err("A list mixing points and numbers can't be graphed".into()),
                };
                if let Err(e) = compiled {
                    row.error = Some(e);
                    break;
                }
            }
        }
        row.parameter = Some(parameter);
        row
    }

    /// `r = f(θ)`, traced as the parametric curve (f(θ)cos θ, f(θ)sin θ).
    pub(super) fn polar_row(&mut self, input: &RowInput, rhs: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(input.id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower(rhs, &HashMap::new(), &[("theta", Arg::X)], &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && val.has_points() {
            row.error = Some("r can't equal a point".into());
        }
        let parameter = if self.degrees {
            self.parameter(input, "theta", THETA_DOMAIN_DEGREES)
        } else {
            self.parameter(input, "theta", THETA_DOMAIN)
        };
        if row.error.is_none() {
            let degrees = self.degrees;
            let theta = || {
                if degrees {
                    bin(
                        BinOp::Mul,
                        Low::Arg(Arg::X),
                        Low::Const(std::f64::consts::PI / 180.0),
                    )
                } else {
                    Low::Arg(Arg::X)
                }
            };
            for item in &val.items {
                let Item::Num(radius) = item else { continue };
                let x = bin(
                    BinOp::Mul,
                    radius.clone(),
                    Low::Call(Builtin::Cos, vec![theta()]),
                );
                let y = bin(
                    BinOp::Mul,
                    radius.clone(),
                    Low::Call(Builtin::Sin, vec![theta()]),
                );
                match (Program::compile(&x), Program::compile(&y)) {
                    (Ok(x), Ok(y)) => row.parametrics.push(Parametric {
                        x,
                        y,
                        domain: parameter.domain,
                    }),
                    (Err(e), _) | (_, Err(e)) => row.error = Some(e),
                }
            }
        }
        row.parameter = Some(parameter);
        row
    }

    /// The domain a parametric or polar row runs over: the person's bounds
    /// when they are numbers, otherwise Desmos's defaults.
    pub(super) fn parameter(
        &mut self,
        input: &RowInput,
        name: &'static str,
        default: (f64, f64),
    ) -> Parameter {
        let mut parameter = Parameter {
            name,
            domain: default,
            error: None,
        };
        let Some([lo, hi]) = &input.domain else {
            return parameter;
        };
        let mut bound = |latex: &str, fallback: f64| -> Result<f64, String> {
            if latex.trim().is_empty() {
                return Ok(fallback);
            }
            let Statement::Expr(e) = parse(latex)? else {
                return Err("A domain bound must be a number".into());
            };
            let mut problems = Problems::default();
            let val = self.lower(&e, &HashMap::new(), NO_FREE, &mut problems);
            if let Some(message) = problems.first_message() {
                return Err(message);
            }
            match val.constant() {
                Some(Value::Number(v)) if v.is_finite() => Ok(v),
                _ => Err("A domain bound must be a number".into()),
            }
        };
        match (bound(lo, default.0), bound(hi, default.1)) {
            (Ok(a), Ok(b)) => parameter.domain = (a, b),
            (Err(e), _) | (_, Err(e)) => parameter.error = Some(e),
        }
        parameter
    }

    /// An implicit equation or an inequality: both sides are lowered over x
    /// and y (and r and θ, measured from the origin), and what is plotted
    /// is the left minus the right.
    pub(super) fn region_row(
        &mut self,
        id: u64,
        lhs: &Expr,
        rhs: &Expr,
        compare: Compare,
    ) -> RowAnalysis {
        let mut problems = Problems::default();
        let left = self.lower_side(lhs, &mut problems);
        let right = self.lower_side(rhs, &mut problems);
        let difference = self.broadcast(&[left, right], &mut problems, |items| {
            match (items[0], items[1]) {
                (Item::Num(a), Item::Num(b)) => {
                    Ok(Item::Num(bin(BinOp::Sub, a.clone(), b.clone())))
                }
                _ => Err("Points can't be compared".into()),
            }
        });
        let mut row = self.region_from(id, difference, compare, problems);
        let polar = |e: &Expr| e.mentions("r") || e.mentions("theta") || e.mentions("\u{3b8}");
        if row.error.as_deref() == Some(EVERYWHERE) && (polar(lhs) || polar(rhs)) {
            row.error = Some(format!(
                "{EVERYWHERE} Here r is the distance from the origin (and \u{3b8} the angle), not a slider: use another letter, like a."
            ));
        }
        row
    }

    /// `a < b < c` is shaded where both comparisons hold, which is where
    /// the larger of `a - b` and `b - c` is negative. The boundary of that
    /// is exactly the boundary of the shaded region.
    pub(super) fn chain_row(&mut self, id: u64, c: &Condition) -> RowAnalysis {
        self.chains_row(id, std::slice::from_ref(c))
    }

    /// Where every chain in `conditions` holds, as [`Self::chain_row`].
    pub(super) fn chains_row(&mut self, id: u64, conditions: &[Condition]) -> RowAnalysis {
        let mut problems = Problems::default();
        let mut gaps: Vec<Val> = Vec::new();
        let mut strict = true;
        for c in conditions {
            let Some(ascending) = direction(c) else {
                return RowAnalysis::error(
                    id,
                    "A chain of inequalities must all point the same way",
                );
            };
            strict &= c
                .relations
                .iter()
                .all(|r| matches!(r, Relation::Lt | Relation::Gt));
            let operands: Vec<Val> = c
                .operands
                .iter()
                .map(|e| self.lower_side(e, &mut problems))
                .collect();
            for pair in operands.windows(2) {
                let (lo, hi) = if ascending { (0, 1) } else { (1, 0) };
                gaps.push(self.broadcast(
                    &[pair[lo].clone(), pair[hi].clone()],
                    &mut problems,
                    |items| match (items[0], items[1]) {
                        (Item::Num(a), Item::Num(b)) => {
                            Ok(Item::Num(bin(BinOp::Sub, a.clone(), b.clone())))
                        }
                        _ => Err("Points can't be compared".into()),
                    },
                ));
            }
        }
        let largest = self.broadcast(&gaps, &mut problems, |items| {
            let mut args = Vec::new();
            for item in items {
                match item {
                    Item::Num(l) => args.push(l.clone()),
                    _ => return Err("Points can't be compared".into()),
                }
            }
            // max skips undefined values, but a restriction on any operand
            // must leave the whole chain undefined there, so add 0 times
            // each gap.
            let undefined_where_any_is = args.iter().fold(Low::Const(0.0), |acc, a| {
                bin(BinOp::Add, acc, bin(BinOp::Mul, Low::Const(0.0), a.clone()))
            });
            Ok(Item::Num(shallow(bin(
                BinOp::Add,
                Low::Call(Builtin::Max, args),
                undefined_where_any_is,
            ))))
        });
        let compare = if strict { Compare::Lt } else { Compare::Le };
        self.region_from(id, largest, compare, problems)
    }

    pub(super) fn region_from(
        &mut self,
        id: u64,
        val: Val,
        compare: Compare,
        problems: Problems,
    ) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        let mut constants = Vec::new();
        for item in &val.items {
            let Item::Num(low) = item else { continue };
            match Program::compile(low) {
                Ok(program) if !program.uses_arg() => constants.push(program.constant()),
                Ok(program) if compare == Compare::Eq && zero_everywhere(&program) => {
                    row.error = Some(EVERYWHERE.into());
                }
                Ok(program) => row.regions.push(Region { program, compare }),
                Err(e) => row.error = Some(e),
            }
        }
        if row.regions.is_empty() && row.error.is_none() {
            // Something like 1 = 2 or 3 < 4: true or false everywhere.
            row.kind = RowKind::Value;
            row.verdict = Some(truth_latex(&constants, compare));
        }
        row
    }

    /// Lowers one side of a relation over the plane: x and y, plus r and θ
    /// measured from the origin.
    /// An inequality or chain in a 3D graph: a see-through solid, or
    /// exact boxes when every comparison bounds x, y or z by constants
    /// (as a 3D Riemann sum does). Restrictions such as
    /// `\{0 \le x \le 1\}` are part of the solid.
    pub(super) fn solid_row(&mut self, id: u64, condition: &Condition) -> RowAnalysis {
        let mut conditions = Vec::new();
        let main = Condition {
            operands: condition
                .operands
                .iter()
                .map(|e| peel_restrictions(e, &mut conditions))
                .collect(),
            relations: condition.relations.clone(),
        };
        conditions.insert(0, main);
        if let Some(row) = self.box_row(id, &conditions) {
            return row;
        }
        solids(self.chains_row(id, &conditions))
    }

    /// Boxes, when each condition is `a ≤ v ≤ b` (or one side of it) for v
    /// one of x, y and z, each at most once, and a and b don't depend on
    /// where in space. A list among the bounds makes one box per element.
    pub(super) fn box_row(&mut self, id: u64, conditions: &[Condition]) -> Option<RowAnalysis> {
        const SPATIAL: [&str; 7] = ["x", "y", "z", "r", "theta", "rho", "phi"];
        let mut bounds: [[Option<Val>; 2]; 3] = Default::default();
        let mut problems = Problems::default();
        for c in conditions {
            let ascending = direction(c)?;
            if c.operands.len() > 3 {
                return None;
            }
            let axes: Vec<(usize, usize)> = c
                .operands
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    ["x", "y", "z"]
                        .iter()
                        .position(|v| is_var(e, v))
                        .map(|a| (i, a))
                })
                .collect();
            let &[(at, axis)] = axes.as_slice() else {
                return None;
            };
            if bounds[axis].iter().any(Option::is_some) {
                return None;
            }
            for (i, e) in c.operands.iter().enumerate() {
                if i == at {
                    continue;
                }
                if SPATIAL.iter().any(|v| e.mentions(v)) {
                    return None;
                }
                let below = (i < at) == ascending;
                let side = if below { 0 } else { 1 };
                if bounds[axis][side].is_some() {
                    return None;
                }
                bounds[axis][side] = Some(self.lower_side(e, &mut problems));
            }
        }
        if !problems.errors.is_empty() || !problems.missing.is_empty() {
            return None;
        }
        let vals: Vec<&Val> = bounds.iter().flatten().flatten().collect();
        let n = vals
            .iter()
            .filter(|v| v.list)
            .map(|v| v.items.len())
            .min()
            .unwrap_or(1);
        let constant = |v: &Val, k: usize| match v.item(k) {
            Item::Num(low) => match low.clone().fold() {
                Low::Const(c) => Some(c),
                _ => None,
            },
            _ => None,
        };
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        for k in 0..n {
            let mut b = [[f64::NEG_INFINITY, f64::INFINITY]; 3];
            for (axis, ends) in bounds.iter().enumerate() {
                for (side, end) in ends.iter().enumerate() {
                    if let Some(v) = end {
                        b[axis][side] = constant(v, k)?;
                    }
                }
            }
            if b.iter().all(|[lo, hi]| lo <= hi) {
                row.boxes3.push(b);
            }
        }
        Some(row)
    }

    /// One side of an inequality: in the plane, or in space in a 3D graph.
    pub(super) fn lower_side(&mut self, e: &Expr, problems: &mut Problems) -> Val {
        if self.mode == Mode::ThreeD {
            self.lower_space(e, problems)
        } else {
            self.lower_plane(e, problems)
        }
    }

    pub(super) fn lower_plane(&mut self, e: &Expr, problems: &mut Problems) -> Val {
        let x = || Low::Arg(Arg::X);
        let y = || Low::Arg(Arg::Y);
        let r = Low::Call(
            Builtin::Sqrt,
            vec![bin(
                BinOp::Add,
                bin(BinOp::Mul, x(), x()),
                bin(BinOp::Mul, y(), y()),
            )],
        );
        // atan2 gives θ between -π and π; Desmos uses 0 to 2π for one turn.
        let theta = Low::Call(
            Builtin::Mod,
            vec![
                Low::Call(Builtin::Arctan, vec![y(), x()]),
                Low::Const(std::f64::consts::TAU),
            ],
        );
        let theta = if self.degrees {
            bin(BinOp::Mul, theta, Low::Const(180.0 / std::f64::consts::PI))
        } else {
            theta
        };
        let bindings: HashMap<String, Val> = [
            ("r".to_owned(), Val::num(r)),
            ("theta".to_owned(), Val::num(theta)),
        ]
        .into_iter()
        .collect();
        self.lower(e, &bindings, &[("x", Arg::X), ("y", Arg::Y)], problems)
    }

    /// A table: each column after the first is drawn as points against
    /// the first, and columns headed by a name define it as a list.
    pub(super) fn table_row(&mut self, id: u64, table: &Table) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Table);
        let mut columns: Vec<ColumnAnalysis> = Vec::new();
        let mut values: Vec<Option<Vec<f64>>> = Vec::new();
        for (i, column) in table.columns.iter().enumerate() {
            let mut out = ColumnAnalysis {
                cell_errors: column.cell_errors.clone(),
                ..ColumnAnalysis::default()
            };
            let mut problems = Problems::default();
            let numbers = match &column.header {
                Header::Blank => {
                    if column.filled {
                        out.error = Some("Give this column a header, like y_1".into());
                    }
                    None
                }
                Header::Bad(e) => {
                    out.error = Some(e.clone());
                    None
                }
                Header::Defines(name) => match self.value_of(name, &mut HashSet::new()) {
                    Ok(v) => numbers_of(&v, table.rows, &mut out.error),
                    Err(e) => {
                        out.error = Some(e);
                        out.missing = self.missing_in(&Expr::List(column.cells.clone()));
                        None
                    }
                },
                Header::Plain(_) => {
                    let val = self.lower(
                        &Expr::List(column.cells.clone()),
                        &HashMap::new(),
                        NO_FREE,
                        &mut problems,
                    );
                    self.column_numbers(&val, table.rows, &problems, &mut out)
                }
                Header::Formula(e) => {
                    // The formula reads the first column's name as its list,
                    // even when that name is x.
                    let mut bindings = HashMap::new();
                    if let (Some(first), Some(Some(xs))) = (table.columns.first(), values.first()) {
                        if let Header::Defines(n) | Header::Plain(n) = &first.header {
                            bindings
                                .insert(n.clone(), Val::from_value(&Value::Numbers(xs.clone())));
                        }
                    }
                    let val = self.lower(e, &bindings, NO_FREE, &mut problems);
                    let numbers = self.column_numbers(&val, table.rows, &problems, &mut out);
                    out.computed = numbers.clone();
                    numbers
                }
            };
            if i > 0 {
                if let (Some(Some(xs)), Some(ys)) = (values.first(), &numbers) {
                    out.points = xs
                        .iter()
                        .zip(ys)
                        .map(|(x, y)| [*x, *y])
                        .filter(|p| p[0].is_finite() && p[1].is_finite())
                        .collect();
                }
            }
            for m in &out.missing {
                if !row.missing.contains(m) {
                    row.missing.push(m.clone());
                }
            }
            values.push(numbers);
            columns.push(out);
        }
        row.columns = columns;
        row
    }

    /// A column's numbers from its lowered value, padded with NaN to the
    /// table's length, or None with the reason recorded.
    pub(super) fn column_numbers(
        &self,
        val: &Val,
        rows: usize,
        problems: &Problems,
        out: &mut ColumnAnalysis,
    ) -> Option<Vec<f64>> {
        out.missing = slider_names(&problems.missing);
        if let Some(e) = problems.first_message() {
            out.error = Some(e);
            return None;
        }
        match val.constant() {
            Some(v) => numbers_of(&v, rows, &mut out.error),
            None => {
                out.error = Some("Variables can't depend on x or y".into());
                None
            }
        }
    }

    /// A statement: true or false, checked numerically over infinite sets.
    pub(super) fn statement_row(&mut self, id: u64, prop: &crate::logic::Prop) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Value);
        match crate::logic::check(prop, self) {
            Ok(v) => row.verdict = Some(v.latex),
            Err(f) => {
                row.missing = slider_names(&f.missing);
                row.error = Some(f.message);
            }
        }
        row
    }

    pub(super) fn value_row(&mut self, id: u64, expr: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Value);
        let mut problems = Problems::default();
        let val = self.lower(expr, &HashMap::new(), NO_FREE, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() {
            row.value = val.constant();
            if let Some(Value::Number(n)) = row.value {
                if !n.is_finite() {
                    row.undefined_as = self.undefined_form(expr);
                }
            }
            if let Some(v) = &row.value {
                row.points = points_of(v);
                row.points3 = points3_of(v);
                row.polygons = polygons_of(v);
                row.polygons3 = polygons3_of(v);
                let v = v.clone();
                self.geo_row(&mut row, &v);
                if !row.geo.is_empty() {
                    row.kind = RowKind::Curve;
                }
                if !row.points.is_empty()
                    || !row.points3.is_empty()
                    || !row.polygons.is_empty()
                    || !row.polygons3.is_empty()
                    || matches!(v, Value::Point(..) | Value::Point3(_))
                {
                    // Points are shown on the graph, not echoed under the row.
                    row.kind = RowKind::Curve;
                    row.value = None;
                }
            }
        }
        row
    }
}
