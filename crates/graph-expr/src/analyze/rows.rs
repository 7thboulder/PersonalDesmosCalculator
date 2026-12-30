//! Row analysis for actions, variables, functions, ODEs and 3D rows.

use super::*;

impl Env {
    pub(super) fn action_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Action);
        let mut problems = Problems::default();
        match self.run(e, &mut problems, &mut HashSet::new()) {
            Some(updates) if problems.errors.is_empty() && problems.missing.is_empty() => {
                row.updates = updates
            }
            _ => {
                row.error = problems.first_message();
                row.missing = slider_names(&problems.missing);
            }
        }
        row
    }

    /// What running the action `e` would set each variable to, from the
    /// current values. Every new value is worked out before any is set, as
    /// in Desmos, so `a \to b, b \to a` swaps them.
    pub(super) fn run(
        &mut self,
        e: &Expr,
        problems: &mut Problems,
        visiting: &mut HashSet<String>,
    ) -> Option<Vec<(String, NewValue)>> {
        match e {
            // The matrix layer has already worked the new matrix out.
            Expr::Update(name, value) if self.matrices.contains(name) => {
                match matrix::literal(value) {
                    Some(m) => Some(vec![(name.clone(), NewValue::Matrix(m))]),
                    None => {
                        problems.error(format!(
                            "'{name}' is a matrix, so an action sets it to a matrix"
                        ));
                        None
                    }
                }
            }
            Expr::Update(name, value) => {
                if !self.vars.contains_key(name) || self.actions.contains(name) {
                    if self.actions.contains(name) || self.funcs.contains_key(name) {
                        problems.error(format!("'{name}' can't be updated by an action"));
                    } else if definable(name) {
                        problems.missing(name);
                    } else {
                        problems.error(format!("'{name}' can't be updated by an action"));
                    }
                    return None;
                }
                let val = self.lower_with(value, &HashMap::new(), NO_FREE, 0, problems, visiting);
                if !problems.errors.is_empty() || !problems.missing.is_empty() {
                    return None;
                }
                match val.constant() {
                    Some(v) => Some(vec![(name.clone(), NewValue::Value(v))]),
                    None => {
                        problems.error("An action's new value can't depend on x or y");
                        None
                    }
                }
            }
            Expr::Actions(items) => {
                let mut all: Vec<(String, NewValue)> = Vec::new();
                for item in items {
                    for (name, v) in self.run(item, problems, visiting)? {
                        if all.iter().any(|(n, _)| *n == name) {
                            problems.error(format!("'{name}' is updated twice by one action"));
                            return None;
                        }
                        all.push((name, v));
                    }
                }
                Some(all)
            }
            Expr::Var(name) if self.actions.contains(name) => {
                if !visiting.insert(name.clone()) {
                    problems.error(format!("'{name}' is defined in terms of itself"));
                    return None;
                }
                let body = self.vars[name].clone();
                let out = self.run(&body, problems, visiting);
                visiting.remove(name);
                out
            }
            Expr::Piecewise(branches, otherwise) => {
                for (condition, value) in branches {
                    let c =
                        self.condition(condition, &HashMap::new(), NO_FREE, 0, problems, visiting);
                    let holds = match c.constant() {
                        Some(Value::Number(v)) => v != 0.0 && !v.is_nan(),
                        _ => {
                            problems.error("An action's conditions can't depend on x or y");
                            return None;
                        }
                    };
                    if holds {
                        return self.run(value, problems, visiting);
                    }
                }
                match otherwise {
                    Some(o) => self.run(o, problems, visiting),
                    None => Some(Vec::new()),
                }
            }
            _ => {
                problems.error("This isn't an action; an action looks like a \\to a+1");
                None
            }
        }
    }

    /// Draws a row's geometric objects, and shows under it what they
    /// measure: an angle's size and a segment's or vector's length.
    pub(super) fn geo_row(&self, row: &mut RowAnalysis, value: &Value) {
        let geos = match value {
            Value::Geo(g) => vec![g.clone()],
            Value::Geos(gs) => gs.clone(),
            _ => return,
        };
        let unit = if self.degrees {
            std::f64::consts::PI / 180.0
        } else {
            1.0
        };
        let measure = |g: &crate::geometry::Geo| match g {
            crate::geometry::Geo::Angle { .. } => g.measure().map(|m| m / unit),
            crate::geometry::Geo::Segment(..) | crate::geometry::Geo::Vector(..) => g.length(),
            _ => None,
        };
        let measures: Option<Vec<f64>> = geos.iter().map(measure).collect();
        row.value = match (value, measures) {
            (Value::Geo(_), Some(m)) => Some(Value::Number(m[0])),
            (Value::Geos(_), Some(m)) if !m.is_empty() => Some(Value::Numbers(m)),
            _ => None,
        };
        row.geo = geos;
    }

    pub(super) fn variable_row(&mut self, id: u64, name: &str, expr: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Variable(name.to_owned()));
        match self.value_of(name, &mut HashSet::new()) {
            Ok(value) => {
                match (&value, expr.as_literal()) {
                    (Value::Number(_), Some(literal)) => row.slider = Some(literal),
                    // A list or point written out in full needs no echo.
                    (_, _) if is_literal(expr) => {}
                    _ => row.value = Some(value.clone()),
                }
                if let Value::Number(n) = value {
                    if !n.is_finite() {
                        row.undefined_as = self.undefined_form(expr);
                    }
                }
                // A point or polygon variable is drawn, as in Desmos.
                row.points = points_of(&value);
                row.points3 = points3_of(&value);
                row.polygons = polygons_of(&value);
                row.polygons3 = polygons3_of(&value);
                if !row.polygons.is_empty() || !row.polygons3.is_empty() {
                    row.value = None;
                }
                self.geo_row(&mut row, &value);
            }
            Err(e) => {
                // `H_n = …` with no n of its own defines H at any
                // subscript, so it is a definition, not a missing n: only
                // its other letters can be missing.
                let indexed = crate::subscripts::indexed(name).and_then(|(key, param)| {
                    let f = self.funcs.get(&key)?;
                    (f.params == [param.clone()]).then(|| (param, Rc::clone(f)))
                });
                if let Some((param, f)) = indexed {
                    let bindings: HashMap<String, Val> =
                        [(param, Val::num(Low::Const(1.0)))].into_iter().collect();
                    let mut problems = Problems::default();
                    self.lower(&f.body, &bindings, PARAM_ONLY, &mut problems);
                    row.missing = slider_names(&problems.missing);
                    row.error = problems.first_message();
                    return row;
                }
                row.error = Some(e);
                row.missing = self.missing_in(expr);
            }
        }
        row
    }

    pub(super) fn function_row(
        &mut self,
        input: &RowInput,
        name: &str,
        f: &FuncDef,
    ) -> RowAnalysis {
        let id = input.id;
        let mut row = RowAnalysis::new(id, RowKind::Function(name.to_owned()));
        if self.mode == Mode::ThreeD && f.params == ["x", "y", "z"] && f.body.is_point_like() {
            return self.vector_field_3d_row(id, &f.body, Some(RowKind::Function(name.to_owned())));
        }
        // In a 3D graph, f(x, y) = … is also drawn as the surface z = f(x, y).
        let surface = self.mode == Mode::ThreeD && f.params == ["x", "y"];
        if surface {
            let bindings: HashMap<String, Val> = [
                ("x".to_owned(), Val::num(Low::Arg(Arg::X))),
                ("y".to_owned(), Val::num(Low::Arg(Arg::Y))),
            ]
            .into_iter()
            .collect();
            let mut problems = Problems::default();
            let val = self.lower(&f.body, &bindings, PARAM_ONLY, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            if row.error.is_none() && !val.has_points() {
                row.surfaces = compile_all(&val, &mut row.error, |program| Surface { program });
            }
            return row;
        }
        // F(x, y) = (P, Q) is a vector field, and F(x, y, z) = (P, Q, R) one
        // in space.
        if self.mode == Mode::Flat && f.params == ["x", "y"] && f.body.is_point_like() {
            return self.vector_field_row(input, &f.body, Some(RowKind::Function(name.to_owned())));
        }
        let graph_param = f.params.len() == 1 && f.params[0] == "x";
        let mut problems = Problems::default();
        let bindings: HashMap<String, Val> = f
            .params
            .iter()
            .map(|p| {
                (
                    p.clone(),
                    Val::num(if graph_param {
                        Low::Arg(Arg::X)
                    } else {
                        Low::Const(1.0)
                    }),
                )
            })
            .collect();
        // x is free inside a function only when it is the parameter.
        let val = self.lower(&f.body, &bindings, PARAM_ONLY, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && graph_param && !val.has_points() {
            row.curves = curves_of(&val, Axis::X, &mut row.error);
        }
        row
    }

    /// As `other_row`, reusing the last analysis's result when the row and
    /// everything it read are unchanged.
    pub(super) fn other_row_cached(
        &mut self,
        input: &RowInput,
        statement: Statement,
    ) -> RowAnalysis {
        let key = RowKey::of(input);
        let mut visiting = HashSet::new();
        let (out, deps) = match self.old.rows.remove(&input.id) {
            Some(c)
                if c.statement == statement
                    && c.input == key
                    && self.still_valid(&c.deps, &mut visiting) =>
            {
                (c.out, c.deps)
            }
            _ => {
                self.recording.push(Vec::new());
                let out = self.other_row(input, &statement);
                let reads = self.recording.pop().unwrap_or_default();
                (out, self.deps_of(&reads))
            }
        };
        self.new.rows.insert(
            input.id,
            CachedRow {
                statement,
                input: key,
                deps,
                out: out.clone(),
            },
        );
        out
    }

    pub(super) fn other_row(&mut self, input: &RowInput, statement: &Statement) -> RowAnalysis {
        let id = input.id;
        if let Some(order) = ode_order(statement) {
            if self.mode == Mode::ThreeD && !is_system3_statement(statement) {
                return RowAnalysis::error(
                    id,
                    "In 3D, differential equations are systems in x, y and z, like x'=y, y'=-x, z'=1",
                );
            }
            return self.ode_row(input, statement, order);
        }
        if self.mode == Mode::ThreeD {
            return self.other_row_3d(input, statement);
        }
        match statement {
            Statement::Relation(lhs, Relation::Eq, rhs) => {
                let (lhs_x, lhs_y) = (lhs.mentions("x"), lhs.mentions("y"));
                let (rhs_x, rhs_y) = (rhs.mentions("x"), rhs.mentions("y"));
                let xy = |e: &Expr| e.mentions("x") || e.mentions("y") || e.mentions("r");
                if is_var(lhs, "y") && !rhs_y {
                    self.curve_row(id, rhs, Axis::X)
                } else if is_var(rhs, "y") && !lhs_y {
                    self.curve_row(id, lhs, Axis::X)
                } else if is_var(lhs, "x") && !rhs_x {
                    self.curve_row(id, rhs, Axis::Y)
                } else if is_var(rhs, "x") && !lhs_x {
                    self.curve_row(id, lhs, Axis::Y)
                } else if is_var(lhs, "r") && !xy(rhs) {
                    self.polar_row(input, rhs)
                } else if is_var(rhs, "r") && !xy(lhs) {
                    self.polar_row(input, lhs)
                } else {
                    // Implicit equations, and constant ones such as 1 = 2.
                    self.region_row(id, lhs, rhs, Compare::Eq)
                }
            }
            Statement::Relation(lhs, rel, rhs) => {
                let compare = match rel {
                    Relation::Lt => Compare::Lt,
                    Relation::Le => Compare::Le,
                    Relation::Gt => Compare::Gt,
                    Relation::Ge => Compare::Ge,
                    Relation::Eq => Compare::Eq,
                };
                self.region_row(id, lhs, rhs, compare)
            }
            Statement::Chain(condition) => self.chain_row(id, condition),
            Statement::Regression(..) => unreachable!("regressions have their own rows"),
            Statement::Expr(e) => self.expression_row(input, e),
        }
    }

    /// A differential equation: `y⁽ⁿ⁾ = f(x, y, …)`, an equation in x, y
    /// and its derivatives not solved for the highest, or a system
    /// `(x', y') = (f, g)`. `order` is the highest derivative of y, or 0
    /// for a system.
    pub(super) fn ode_row(
        &mut self,
        input: &RowInput,
        statement: &Statement,
        order: usize,
    ) -> RowAnalysis {
        let id = input.id;
        let Statement::Relation(lhs, rel, rhs) = statement else {
            return RowAnalysis::error(id, "Write a differential equation like y' = x - y");
        };
        if *rel != Relation::Eq {
            return RowAnalysis::error(id, "Differential equations are written with =");
        }
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let is_system =
            |e: &Expr| matches!(e, Expr::Point(a, b) if is_var(a, "x'") && is_var(b, "y'"));
        if is_system3(lhs) || is_system3(rhs) {
            let f = if is_system3(lhs) { rhs } else { lhs };
            if ode_order(&Statement::Expr(f.clone())).is_some() {
                return RowAnalysis::error(id, "x', y' and z' can't depend on x', y' or z'");
            }
            row.ode = Some(1);
            let val = self.lower(f, &HashMap::new(), SYSTEM3_FREE, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            for item in &val.items {
                if row.error.is_some() {
                    break;
                }
                let Item::Point3(a, b, c) = item else {
                    row.error =
                        Some("A system in x, y and z needs three slopes, like (y, -x, 1)".into());
                    break;
                };
                match (
                    Program::compile(a),
                    Program::compile(b),
                    Program::compile(c),
                ) {
                    (Ok(f), Ok(g), Ok(h)) => row.odes.push(Ode::System3 { f: [f, g, h] }),
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => row.error = Some(e),
                }
            }
            row.ode_names = ["t", "x", "y", "z"].map(String::from).to_vec();
            row.ode_axes = [1, 2];
            if self.mode == Mode::ThreeD {
                row.parameter = Some(self.parameter(input, "t", ODE_TIME));
            }
        } else if is_system(lhs) || is_system(rhs) {
            let f = if is_system(lhs) { rhs } else { lhs };
            if ode_order(&Statement::Expr(f.clone())).is_some() {
                return RowAnalysis::error(id, "x' and y' can't depend on x' or y'");
            }
            row.ode = Some(1);
            let val = self.lower(f, &HashMap::new(), SYSTEM_FREE, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            for item in &val.items {
                if row.error.is_some() {
                    break;
                }
                let Item::Point(a, b) = item else {
                    row.error = Some("A system needs a point of slopes, like (y, -x)".into());
                    break;
                };
                match (Program::compile(a), Program::compile(b)) {
                    (Ok(f), Ok(g)) => row.odes.push(Ode::System { f, g }),
                    (Err(e), _) | (_, Err(e)) => row.error = Some(e),
                }
            }
            row.ode_names = ["t", "x", "y"].map(String::from).to_vec();
            row.ode_axes = [1, 2];
        } else {
            let mentions_x = |e: &Expr| {
                let mut found = false;
                e.visit_names(&mut |n, _| found |= n.starts_with("x'"));
                found
            };
            if mentions_x(lhs) || mentions_x(rhs) {
                return RowAnalysis::error(id, "x' belongs in a system, like (x', y') = (y, -x)");
            }
            let mentions_z = |e: &Expr| {
                let mut found = false;
                e.visit_names(&mut |n, _| found |= n.starts_with("z'"));
                found
            };
            if mentions_z(lhs) || mentions_z(rhs) {
                return RowAnalysis::error(id, "z' belongs in a system, like x'=y, y'=-x, z'=1");
            }
            if order > MAX_ODE_ORDER {
                return RowAnalysis::error(
                    id,
                    format!("Differential equations go up to order {MAX_ODE_ORDER}"),
                );
            }
            row.ode = Some(order);
            let top = format!("y{}", "'".repeat(order));
            let explicit = if is_var(lhs, &top) && !rhs.mentions(&top) {
                Some(rhs)
            } else if is_var(rhs, &top) && !lhs.mentions(&top) {
                Some(lhs)
            } else {
                None
            };
            let (e, free) = match explicit {
                Some(f) => (f.clone(), &ODE_FREE[..order + 1]),
                None => (
                    Expr::bin(Expr::Sub, lhs.clone(), rhs.clone()),
                    &ODE_FREE[..order + 2],
                ),
            };
            let val = self.lower(&e, &HashMap::new(), free, &mut problems);
            row.missing = slider_names(&problems.missing);
            row.error = problems.first_message();
            if row.error.is_none() && val.has_points() {
                row.error = Some(format!("{top} can't equal a point"));
            }
            if row.error.is_none() {
                row.odes = compile_all(&val, &mut row.error, |f| match explicit {
                    Some(_) => Ode::Explicit { order, f },
                    None => Ode::Implicit { order, f },
                });
            }
            // θ'' = -sin θ is read as y'' = -sin y, in t, and shown as typed.
            let (unknown, var) = match crate::parser::greek_unknown_of(&input.latex) {
                Some((g, var)) => (format!("\\{g}"), var),
                None => ("y".to_owned(), "x".to_owned()),
            };
            row.ode_names = std::iter::once(var)
                .chain((0..order).map(|k| format!("{unknown}{}", "'".repeat(k))))
                .collect();
        }
        row.ode_autonomous = row.odes.iter().all(|o| match o {
            Ode::Explicit { f, .. } | Ode::Implicit { f, .. } => !f.uses_x(),
            Ode::System { f, g } => !(f.uses_z() || g.uses_z()),
            Ode::System3 { f } => !f.iter().any(|p| p.reads_extra(0)),
        });
        let m = row.ode_names.len();
        if let Some([a, b]) = input.axes {
            if a != b && a < m && b < m {
                row.ode_axes = [a, b];
            }
        }
        self.read_seeds(input, &mut row);
        self.read_section(input, &mut row);
        if self.mode == Mode::ThreeD {
            self.trajectories_3d(&mut row);
        }
        row
    }

    /// A differential equation's initial points and derivatives.
    pub(super) fn read_seeds(&mut self, input: &RowInput, row: &mut RowAnalysis) {
        let latex = input.seeds.as_deref().unwrap_or("").trim();
        if latex.is_empty() {
            row.seeds_fixed = true;
            return;
        }
        let mut missing = Vec::new();
        let mut value_of = |env: &mut Env, latex: &str| -> Result<(Expr, Option<Value>), String> {
            let e = match parse(latex)? {
                Statement::Expr(e) => e,
                _ => return Err(SEEDS_HINT.into()),
            };
            let mut problems = Problems::default();
            let val = env.lower(&e, &HashMap::new(), NO_FREE, &mut problems);
            missing.extend(slider_names(&problems.missing));
            match problems.first_message() {
                Some(m) => Err(m),
                None => Ok((e, val.constant())),
            }
        };
        // In space, a system's starts are points (x, y, z).
        let space = self.mode == Mode::ThreeD && row.ode_names.len() == 4;
        let mut heights: Vec<f64> = Vec::new();
        let (seeds, at) = match value_of(self, latex) {
            Ok((e, Some(Value::Point3(p)))) if space => {
                heights.push(p[2]);
                (e, vec![[p[0], p[1]]])
            }
            Ok((e, Some(Value::Points3(ps)))) if space => {
                heights = ps.iter().map(|p| p[2]).collect();
                (e, ps.iter().map(|p| [p[0], p[1]]).collect())
            }
            Ok(_) if space => {
                row.seeds_error =
                    Some("Starting points in space are written like (1, 1, 1)".into());
                (Expr::List(Vec::new()), Vec::new())
            }
            Ok((e, Some(Value::Point(x, y)))) => (e, vec![[x, y]]),
            Ok((e, Some(Value::Points(ps)))) => (e, ps),
            Ok((e, Some(Value::Numbers(ns)))) if ns.is_empty() => (e, Vec::new()),
            Ok(_) => {
                row.seeds_error = Some(SEEDS_HINT.into());
                (Expr::List(Vec::new()), Vec::new())
            }
            Err(e) => {
                row.seeds_error = Some(e);
                (Expr::List(Vec::new()), Vec::new())
            }
        };
        // Every quantity the points leave off: x₀ or t₀, y'(x₀), y''(x₀), …
        // A number for every point, or a list with one for each.
        let quantities = row.ode_names.len();
        let axes = row.ode_axes;
        let mut others: Vec<Vec<f64>> = Vec::new();
        for k in 0..quantities {
            if axes.contains(&k) {
                others.push(Vec::new());
                continue;
            }
            let latex = if k < 2 {
                input.start[k].trim()
            } else {
                input.derivs.get(k - 2).map_or("", |l| l.trim())
            };
            let values = if latex.is_empty() {
                Ok(vec![0.0])
            } else {
                match value_of(self, latex) {
                    Ok((_, Some(Value::Number(v)))) => Ok(vec![v]),
                    Ok((_, Some(Value::Numbers(vs)))) if !vs.is_empty() => Ok(vs),
                    Ok(_) => Err("Initial values are numbers, or a list of them".into()),
                    Err(e) => Err(e),
                }
            };
            match values {
                Ok(vs) => others.push(vs),
                Err(e) => {
                    row.derivs_error.get_or_insert(e);
                    others.push(vec![f64::NAN]);
                }
            }
        }
        for name in missing {
            if !row.missing.contains(&name) {
                row.missing.push(name);
            }
        }
        let drags: Vec<Option<[Option<String>; 2]>> = match &seeds {
            Expr::List(items) if items.len() == at.len() => {
                items.iter().map(|e| self.drag_of(e)).collect()
            }
            e if at.len() == 1 => vec![self.drag_of(e)],
            _ => vec![None; at.len()],
        };
        row.seeds_fixed = row.seeds_error.is_none() && is_literal(&seeds);
        row.seeds = at
            .into_iter()
            .zip(drags)
            .enumerate()
            .map(|(i, (at, drag))| {
                let state: Vec<f64> = (0..quantities)
                    .map(|k| {
                        if k == axes[0] {
                            at[0]
                        } else if k == axes[1] {
                            at[1]
                        } else {
                            let vs = &others[k];
                            match vs.len() {
                                1 => vs[0],
                                _ => vs.get(i).copied().unwrap_or(f64::NAN),
                            }
                        }
                    })
                    .collect();
                Seed { at, drag, state }
            })
            .collect();
        if space {
            for (seed, z) in row.seeds.iter_mut().zip(heights) {
                seed.state[3] = z;
                seed.drag = None;
            }
        }
    }

    /// A row of a 3D graph that defines nothing: `z = f(x, y)` (either way
    /// round) or a bare expression in x and y is a surface, and anything
    /// without a graph variable is a value or points as in 2D.
    pub(super) fn other_row_3d(&mut self, input: &RowInput, statement: &Statement) -> RowAnalysis {
        let id = input.id;
        let spherical = |e: &Expr| e.mentions("rho") || e.mentions("phi");
        let spatial = |e: &Expr| ["x", "y", "z", "r", "theta"].iter().any(|v| e.mentions(v));
        match statement {
            Statement::Relation(lhs, Relation::Eq, rhs)
                if is_var(lhs, "z") && !rhs.mentions("z") && !spherical(rhs) =>
            {
                self.surface_row(id, rhs)
            }
            Statement::Relation(lhs, Relation::Eq, rhs)
                if is_var(rhs, "z") && !lhs.mentions("z") && !spherical(lhs) =>
            {
                self.surface_row(id, lhs)
            }
            Statement::Relation(lhs, Relation::Eq, rhs) => self.implicit3_row(id, lhs, rhs),
            Statement::Expr(e)
                if e.is_point3_like()
                    && !e.mentions("t")
                    && ["x", "y", "z"].iter().any(|v| e.mentions(v)) =>
            {
                self.vector_field_3d_row(id, e, None)
            }
            // div F of a field in space: colored on a movable slice plane.
            Statement::Expr(e)
                if e.mentions("z")
                    && !spherical(e)
                    && !e.is_point3_like()
                    && input.latex.contains("operatorname{div}") =>
            {
                self.slice_row(id, e)
            }
            Statement::Expr(e) if e.mentions("z") || spherical(e) => RowAnalysis {
                kind: RowKind::NotYet,
                ..RowAnalysis::error(id, "Try writing this as an equation, such as z = …")
            },
            Statement::Expr(e) if self.uses_uv(e) => self.param_surface_row(id, e),
            Statement::Expr(e) if spatial(e) && !self.is_parametric(e) => self.surface_row(id, e),
            Statement::Expr(e) => self.expression_row(input, e),
            Statement::Relation(lhs, rel, rhs) => {
                let condition = Condition {
                    operands: vec![lhs.clone(), rhs.clone()],
                    relations: vec![*rel],
                };
                self.solid_row(id, &condition)
            }
            Statement::Chain(condition) => self.solid_row(id, condition),
            Statement::Regression(..) => unreachable!("regressions have their own rows"),
        }
    }

    /// Lowers one side of an equation in space: x, y and z, with r and θ
    /// measured around the z axis and ρ and φ from the origin and the z
    /// axis, as in Desmos 3D.
    pub(super) fn lower_space(&mut self, e: &Expr, problems: &mut Problems) -> Val {
        let x = || Low::Arg(Arg::X);
        let y = || Low::Arg(Arg::Y);
        let z = || Low::Arg(Arg::Z);
        let sq = |a: Low| bin(BinOp::Mul, a.clone(), a);
        let r = Low::Call(Builtin::Sqrt, vec![bin(BinOp::Add, sq(x()), sq(y()))]);
        let rho = Low::Call(
            Builtin::Sqrt,
            vec![bin(BinOp::Add, bin(BinOp::Add, sq(x()), sq(y())), sq(z()))],
        );
        let theta = Low::Call(
            Builtin::Mod,
            vec![
                Low::Call(Builtin::Arctan, vec![y(), x()]),
                Low::Const(std::f64::consts::TAU),
            ],
        );
        let phi = Low::Call(Builtin::Arccos, vec![bin(BinOp::Div, z(), rho.clone())]);
        let bindings: HashMap<String, Val> = [
            ("r".to_owned(), Val::num(r)),
            ("theta".to_owned(), Val::num(theta)),
            ("rho".to_owned(), Val::num(rho)),
            ("phi".to_owned(), Val::num(phi)),
        ]
        .into_iter()
        .collect();
        self.lower(
            e,
            &bindings,
            &[("x", Arg::X), ("y", Arg::Y), ("z", Arg::Z)],
            problems,
        )
    }

    /// An equation in space, drawn where the left side equals the right.
    pub(super) fn implicit3_row(&mut self, id: u64, lhs: &Expr, rhs: &Expr) -> RowAnalysis {
        let mut problems = Problems::default();
        let left = self.lower_space(lhs, &mut problems);
        let right = self.lower_space(rhs, &mut problems);
        let difference = self.broadcast(&[left, right], &mut problems, |items| {
            match (items[0], items[1]) {
                (Item::Num(a), Item::Num(b)) => {
                    Ok(Item::Num(bin(BinOp::Sub, a.clone(), b.clone())))
                }
                _ => Err("Points can't be compared".into()),
            }
        });
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        let mut constants = Vec::new();
        for item in &difference.items {
            let Item::Num(low) = item else { continue };
            match Program::compile(low) {
                Ok(program) if !program.uses_arg() => constants.push(program.constant()),
                Ok(program) => row.implicits3.push(Implicit3 {
                    program,
                    shade: None,
                }),
                Err(e) => row.error = Some(e),
            }
        }
        if row.implicits3.is_empty() && row.error.is_none() {
            row.kind = RowKind::Value;
            row.verdict = Some(truth_latex(&constants, Compare::Eq));
        }
        row
    }

    /// Whether a bare expression is a 3D point that reads u or v (unless a
    /// row defines them), which makes it a surface.
    pub(super) fn uses_uv(&mut self, e: &Expr) -> bool {
        if !(e.mentions("u") || e.mentions("v")) {
            return false;
        }
        let mut free = Vec::new();
        for (name, arg) in [("u", Arg::X), ("v", Arg::Y)] {
            if !self.vars.contains_key(name) {
                free.push((name, arg));
            }
        }
        let mut probe = Problems::default();
        let val = self.lower(e, &HashMap::new(), &free, &mut probe);
        val.has_points3() && (probe.uses("u") || probe.uses("v"))
    }

    /// `(f(u, v), g(u, v), h(u, v))`, one surface per point in a list,
    /// over Desmos 3D's 0 ≤ u ≤ 1 and 0 ≤ v ≤ 1.
    pub(super) fn param_surface_row(&mut self, id: u64, e: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let mut free = Vec::new();
        for (name, arg) in [("u", Arg::X), ("v", Arg::Y)] {
            if !self.vars.contains_key(name) {
                free.push((name, arg));
            }
        }
        let val = self.lower(e, &HashMap::new(), &free, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        for item in &val.items {
            let compiled = match item {
                Item::Point3(a, b, c) => (|| {
                    let compile = |l: &Low| Program::compile(l);
                    row.param_surfaces.push(ParamSurface {
                        x: compile(a)?,
                        y: compile(b)?,
                        z: compile(c)?,
                        u: UV_DOMAIN,
                        v: UV_DOMAIN,
                    });
                    Ok(())
                })(),
                _ => Err("A surface needs points with three coordinates".to_string()),
            };
            if let Err(e) = compiled {
                row.error = Some(e);
                row.param_surfaces.clear();
                break;
            }
        }
        row
    }

    /// Whether a bare expression is a point that moves with t.
    pub(super) fn is_parametric(&mut self, e: &Expr) -> bool {
        let mut probe = Problems::default();
        let val = self.lower(e, &HashMap::new(), &[("t", Arg::X)], &mut probe);
        val.has_points()
    }

    /// `z = f(x, y)`, one surface per list element. r and θ are measured
    /// around the z axis, so `z = r` is a cone.
    pub(super) fn surface_row(&mut self, id: u64, expr: &Expr) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let val = self.lower_plane(expr, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_none() && val.has_points() {
            row.error = Some("z can't equal a point".into());
        }
        if row.error.is_none() {
            row.surfaces = compile_all(&val, &mut row.error, |program| Surface { program });
        }
        row
    }

    /// A bare expression: a curve in x, a point or list of points, a
    /// parametric curve in t, or a value.
    pub(super) fn expression_row(&mut self, input: &RowInput, e: &Expr) -> RowAnalysis {
        let id = input.id;
        if let Expr::Shape(f, args) = e {
            if fractal::draws_row(*f) {
                return self.fractal_row(id, *f, args);
            }
            if tools::draws_row(*f) {
                return self.tool_row(input, *f, args);
            }
            if curvefit::draws_row(*f) {
                return self.curve_fit_row(input, *f, args);
            }
            if nbody::draws_row(*f) {
                return self.gravity_row(id, args);
            }
            if chaos::draws_row(*f) {
                return self.chaos_row(id, *f, args);
            }
            if let ShapeFn::Optics(o) = f {
                return self.optics_row(id, *o, args);
            }
            if let ShapeFn::StatRow(r) = f {
                return self.stat_row(input, *r, args);
            }
        }
        if self.mode == Mode::Flat && e.mentions("z") && !self.vars.contains_key("z") {
            if let Some(row) = self.complex_row(id, e) {
                return row;
            }
        }
        // First see what the expression is and which graph variables it
        // reads, with t free unless a row defines it.
        let t_free = !self.vars.contains_key("t");
        let mut probe_free = vec![("x", Arg::X), ("y", Arg::Y)];
        if t_free {
            probe_free.push(("t", Arg::X));
        }
        let mut probe = Problems::default();
        let val = self.lower(e, &HashMap::new(), &probe_free, &mut probe);
        if val.has_points() && probe.errors.is_empty() {
            if probe.uses("x") || probe.uses("y") {
                if probe.uses("t") {
                    return RowAnalysis::error(
                        id,
                        "A vector field reads x and y only; for a curve use t alone",
                    );
                }
                return self.vector_field_row(input, e, None);
            }
            if probe.uses("t") {
                return self.parametric_row(input, e);
            }
        }
        // A number at every point of the plane, such as div(F): a heat map.
        if !val.has_points() && probe.errors.is_empty() && probe.uses("y") && probe.uses("x") {
            return self.heat_row(id, e);
        }
        if !val.has_points() && probe.uses("y") && !probe.uses("x") {
            return RowAnalysis::error(id, "Try writing this as x = …");
        }
        if probe.uses("x") || probe.uses("y") {
            return self.curve_row(id, e, Axis::X);
        }
        self.value_row(id, e)
    }
}
