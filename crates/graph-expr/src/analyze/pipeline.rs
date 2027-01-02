//! The analysis pass over all rows: parsing, definitions, ordering and the
//! rewrites applied to statements before they are lowered.

use super::*;

pub(super) fn analyze_rows_in(
    rows: &[RowInput],
    cache: &mut Cache,
    mode: Mode,
    degrees: bool,
    color_rows: &HashMap<u64, crate::colors::Space>,
) -> Vec<RowAnalysis> {
    // Statements (∀n∈ℕ: …, 3 ∈ A, A ⊆ B) show true or false; they define
    // nothing and draw nothing.
    let mut statements: HashMap<u64, Result<crate::logic::Prop, String>> = rows
        .iter()
        .filter(|r| r.table.is_none() && r.matrix.is_none())
        .filter_map(|r| crate::parser::parse_statement(&r.latex).map(|p| (r.id, p)))
        .collect();
    let written: Vec<Option<Result<Statement, String>>> = rows
        .iter()
        .map(|r| {
            (r.table.is_none()
                && r.matrix.is_none()
                && !r.latex.trim().is_empty()
                && !statements.contains_key(&r.id))
            .then(|| crate::lexer::with_graph_times(|| crate::parser::parse_with_units(&r.latex)))
        })
        .collect();
    // Units are checked as written, then become plain SI numbers.
    let shown: Vec<Result<Option<units::Shown>, String>> = {
        let defs = units::Defs::new(written.iter().flatten().flatten());
        written
            .iter()
            .map(|w| match w {
                Some(Ok(statement)) => units::row_units(statement, &defs),
                _ => Ok(None),
            })
            .collect()
    };
    // Integrals without bounds become their antiderivatives.
    let all_latex: Vec<String> = rows
        .iter()
        .find(|r| r.latex.contains("\\int"))
        .map(|_| rows.iter().map(|r| r.latex.clone()).collect())
        .unwrap_or_default();
    let mut parsed: Vec<Option<Result<Statement, String>>> = written
        .into_iter()
        .zip(rows)
        .map(|(w, row)| {
            w.map(|r| {
                r.map(units::lower_statement).and_then(|s| {
                    if row.latex.contains("\\int") {
                        crate::symbolic::resolve_indefinite(s, &all_latex)
                    } else {
                        Ok(s)
                    }
                })
            })
        })
        .collect();
    let grids: Vec<Option<Result<matrix::Grid, String>>> = rows
        .iter()
        .map(|r| r.matrix.as_ref().map(|cells| read_grid(&r.latex, cells)))
        .collect();
    let mut tables: Vec<Option<Table>> = rows
        .iter()
        .map(|r| r.table.as_deref().map(Table::read))
        .collect();

    // `f(0) = 1` beside a recursive `f(n) = … f(n-1) …` is a base case, as
    // Desmos's "Add base case" makes: it joins f's definition, and its own
    // row shows nothing.
    let base_rows = base_cases(&mut parsed, rows);

    // Special functions written as letters, Γ(x) or J_n(x), are calls
    // wherever the graph doesn't define the name itself.
    {
        let mut defined: HashSet<String> = parsed
            .iter()
            .filter_map(|p| match p {
                Some(Ok(statement)) => definition(statement),
                _ => None,
            })
            .flatten()
            .map(|d| def_name(&d).to_owned())
            .collect();
        for table in tables.iter().flatten() {
            defined.extend(table.defined_names().map(str::to_owned));
        }
        for grid in grids.iter().flatten().flatten() {
            defined.insert(grid.name.clone());
        }
        // div(F) and curl(F), with F's parameters known.
        let field_params: HashMap<String, usize> = parsed
            .iter()
            .filter_map(|p| match p {
                Some(Ok(statement)) => definition(statement),
                _ => None,
            })
            .flatten()
            .filter_map(|d| match d {
                Def::Func(name, f) => Some((name, f.params.len())),
                _ => None,
            })
            .collect();
        for statement in parsed.iter_mut().flatten().flatten() {
            let fix = |e: &mut Expr| {
                *e = vector_ops(std::mem::replace(e, Expr::Num(0.0)), &field_params);
            };
            match statement {
                Statement::Expr(e) => fix(e),
                Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
                    fix(a);
                    fix(b);
                }
                Statement::Chain(c) => c.operands.iter_mut().for_each(fix),
            }
        }
        // u(t − c) is the unit step only while no row uses u otherwise,
        // as a parametric surface's u or an unknown function does.
        let mut defined = defined;
        if mode == Mode::ThreeD || parsed.iter().flatten().flatten().any(uses_u_otherwise) {
            defined.insert("u".to_owned());
        }
        for statement in parsed.iter_mut().flatten().flatten() {
            special_calls(statement, &defined);
            if degrees {
                degree_calls(statement);
            }
            if mode != Mode::ThreeD {
                crate::logic::discrete_dots(statement);
            }
        }
        for prop in statements.values_mut().flatten() {
            let skip = |n: &str| defined.contains(n);
            prop.map_exprs(&mut |e| {
                let mut out = special_expr(std::mem::replace(e, Expr::Num(0.0)), &skip);
                if degrees {
                    out = degree_expr(out);
                }
                *e = out;
            });
        }
        // `H_5` and `H_m` with only `H_n = …` written are H at 5 and m.
        let indexed = crate::subscripts::functions(
            parsed
                .iter()
                .flatten()
                .flatten()
                .filter_map(crate::subscripts::var_definition),
        );
        if !indexed.is_empty() {
            let is_function = |n: &str| indexed.contains_key(n);
            let is_defined = |n: &str| defined.contains(n);
            for statement in parsed.iter_mut().flatten().flatten() {
                crate::subscripts::rewrite_statement(statement, &is_defined, &is_function);
            }
        }
    }

    // Collect definitions, refusing duplicates and reserved names.
    let define = |p: &Option<Result<Statement, String>>| match p {
        // In 3D, z = … is a surface rather than a variable, and ρ and φ
        // are spherical coordinates.
        Some(Ok(statement)) => definition(statement).filter(|d| {
            !(mode == Mode::ThreeD
                && matches!(d, Ok(Def::Var(n, _)) if SPACE_VARIABLES.contains(&n.as_str())))
        }),
        _ => None,
    };
    let mut defs: Vec<Option<Result<Def, String>>> = parsed.iter().map(define).collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for def in defs.iter().flatten().flatten() {
        *counts.entry(def_name(def).to_owned()).or_default() += 1;
    }
    for table in tables.iter().flatten() {
        for name in table.defined_names() {
            *counts.entry(name.to_owned()).or_default() += 1;
        }
    }
    for grid in grids.iter().flatten().flatten() {
        *counts.entry(grid.name.clone()).or_default() += 1;
    }
    let twice = |name: &str| format!("'{}' is defined more than once", name);
    for def in defs.iter_mut() {
        if let Some(Ok(d)) = def {
            let name = def_name(d).to_owned();
            if counts[&name] > 1 {
                *def = Some(Err(twice(&name)));
            }
        }
    }
    for table in tables.iter_mut().flatten() {
        for column in &mut table.columns {
            if let Header::Defines(name) = &column.header {
                if counts[name] > 1 {
                    column.header = Header::Bad(twice(name));
                }
            }
        }
    }

    let grids: Vec<Option<Result<matrix::Grid, String>>> = grids
        .into_iter()
        .map(|g| {
            g.map(|g| {
                g.and_then(|g| match counts[&g.name] {
                    1 => Ok(g),
                    _ => Err(twice(&g.name)),
                })
            })
        })
        .collect();

    let mut env = Env {
        vars: FastMap::default(),
        funcs: FastMap::default(),
        values: FastMap::default(),
        fast_lists: FastMap::default(),
        next_hole: 0,
        actions: HashSet::new(),
        matrices: HashSet::new(),
        calls: FastMap::default(),
        snapshots: FastMap::default(),
        checked: FastMap::default(),
        old: std::mem::take(cache),
        new: Cache::default(),
        recording: Vec::new(),
        mode,
        degrees,
        recursive: HashSet::new(),
        recursions: FastMap::default(),
        building: Vec::new(),
        salt: std::cell::Cell::new(0),
        draws: std::cell::Cell::new(0),
    };
    for table in tables.iter().flatten() {
        for column in &table.columns {
            if let Header::Defines(name) = &column.header {
                env.vars
                    .insert(name.clone(), Expr::List(column.cells.clone()));
            }
        }
    }
    for def in defs.iter().flatten().flatten() {
        match def {
            Def::Var(name, expr) => {
                env.vars.insert(name.clone(), expr.clone());
            }
            Def::Func(name, f) => {
                let def = match env.old.funcs.get(name) {
                    Some(old) if old.params == f.params && old.body == f.body => Rc::clone(old),
                    _ => Rc::new(FuncDef {
                        params: f.params.clone(),
                        body: f.body.clone(),
                    }),
                };
                env.funcs.insert(name.clone(), def);
            }
        }
    }
    // `H_n = …` also defines H with any subscript, as the function `H_`.
    let indexed =
        crate::subscripts::functions(defs.iter().flatten().flatten().filter_map(|d| match d {
            Def::Var(name, expr) => Some((name.as_str(), expr)),
            Def::Func(..) => None,
        }));
    for (name, (param, body)) in indexed {
        if env.funcs.contains_key(&name) {
            continue;
        }
        let def = match env.old.funcs.get(&name) {
            Some(old) if old.params == [param.clone()] && old.body == body => Rc::clone(old),
            _ => Rc::new(FuncDef {
                params: vec![param],
                body,
            }),
        };
        env.funcs.insert(name, def);
    }
    env.recursive = recursive_functions(&env.funcs);

    // Matrices are worked out first, and every row that mentions one is
    // rewritten without it, or finished here when its value is a matrix.
    let mut finished: HashMap<u64, RowAnalysis> = HashMap::new();
    // `proj(u, v)` rows, whose pictures are added once they are drawn.
    let mut projections: HashMap<u64, matrix::visuals::Projection> = HashMap::new();
    {
        let mut ok_grids = Vec::new();
        for (row, grid) in rows.iter().zip(&grids) {
            match grid {
                Some(Ok(g)) => ok_grids.push(matrix::Grid {
                    name: g.name.clone(),
                    cells: g.cells.clone(),
                }),
                Some(Err(e)) => {
                    finished.insert(row.id, RowAnalysis::error(row.id, e.clone()));
                }
                None => {}
            }
        }
        let vars: Vec<(String, Expr)> = defs
            .iter()
            .flatten()
            .flatten()
            .filter_map(|d| match d {
                Def::Var(n, e) => Some((n.clone(), e.clone())),
                Def::Func(..) => None,
            })
            .collect();
        let funcs: Vec<(String, Vec<String>, Expr)> = defs
            .iter()
            .flatten()
            .flatten()
            .filter_map(|d| match d {
                Def::Func(n, f) => Some((n.clone(), f.params.clone(), f.body.clone())),
                Def::Var(..) => None,
            })
            .collect();
        let mut layer = matrix::Layer::new(ok_grids, vars, funcs);
        if layer.active() || rows.iter().any(|r| matrix::may_mention(&r.latex)) {
            for (i, row) in rows.iter().enumerate() {
                if let Some(Ok(g)) = &grids[i] {
                    let out = match layer.grid(&g.name, &mut env) {
                        Ok(m) => matrix_row(row, Some(&g.name), m, matrix::Source::Plain, mode),
                        Err(f) => failed_row(row.id, f),
                    };
                    finished.insert(row.id, out);
                    continue;
                }
                if matches!(defs[i], Some(Err(_))) {
                    continue;
                }
                let Some(Ok(statement)) = &parsed[i] else {
                    continue;
                };
                match layer.row(statement, &mut env) {
                    None => {}
                    Some(matrix::Outcome::Rewritten(st)) => {
                        if let Some(p) = layer.projection_of(statement, &mut env) {
                            projections.insert(row.id, p);
                        }
                        parsed[i] = Some(Ok(st));
                        defs[i] = define(&parsed[i]);
                    }
                    Some(matrix::Outcome::Matrix { matrix, source }) => {
                        let name = match &defs[i] {
                            Some(Ok(Def::Var(n, _))) => Some(n.as_str()),
                            _ => None,
                        };
                        finished.insert(row.id, matrix_row(row, name, matrix, source, mode));
                    }
                    Some(matrix::Outcome::Failed(f)) => {
                        finished.insert(row.id, failed_row(row.id, f));
                    }
                }
            }
        }
        env.matrices = layer.matrices();
    }

    // Names of actions, including names for other names of actions.
    loop {
        let found: Vec<String> = env
            .vars
            .iter()
            .filter(|(n, e)| !env.actions.contains(*n) && env.is_action(e))
            .map(|(n, _)| n.clone())
            .collect();
        if found.is_empty() {
            break;
        }
        env.actions.extend(found);
    }

    // Regressions define their parameters and residuals for every other
    // row, so they are fitted before any row is worked out.
    let mut fits: HashMap<u64, Result<Fit, String>> = HashMap::new();
    for (row, statement) in rows.iter().zip(&parsed) {
        if let Some(Ok(Statement::Regression(lhs, rhs))) = statement {
            let fit = env.fit(lhs, rhs);
            if let Ok((fit, residuals)) = &fit {
                for (name, v) in &fit.params {
                    env.vars.insert(name.clone(), Expr::Num(*v));
                }
                if let Some(name) = &fit.residuals {
                    let cells = residuals.iter().map(|r| Expr::Num(*r)).collect();
                    env.vars.insert(name.clone(), Expr::List(cells));
                }
            }
            fits.insert(row.id, fit.map(|(fit, _)| fit));
        }
    }
    // Recursive functions lowered while fitting read the old parameters.
    env.recursions.clear();

    let names = env.names();
    if env.old.names != names {
        env.old.rows.clear();
    }
    env.new.names = names;

    // Partial differential equations in time are simulated live; the rows
    // setting their starts and edges say so.
    for (id, done) in pdesim::rows(&mut env, rows) {
        finished.insert(id, done);
    }
    // Other partial differential equations and their conditions: Solve's.
    let mut pde_notes = HashMap::new();
    if rows
        .iter()
        .any(|r| r.latex.contains("partial") || r.latex.contains('_'))
    {
        let latex: Vec<String> = rows.iter().map(|r| r.latex.clone()).collect();
        for (row, note) in rows.iter().zip(crate::symbolic::pde::graph_notes(&latex)) {
            if let Some(note) = note {
                pde_notes.insert(row.id, note);
            }
        }
    }
    // Fractals typed as recurrences, `z_{n+1} = …`, by letter; a row
    // `z_0 = …` says where they start.
    let recurrences: HashSet<String> = {
        parsed
            .iter()
            .filter_map(|p| match p {
                Some(Ok(Statement::Relation(lhs, Relation::Eq, _))) => {
                    fractal::recurrence_lhs(lhs).map(|(letter, _)| letter)
                }
                _ => None,
            })
            .collect()
    };
    let results = rows
        .iter()
        .zip(parsed)
        .zip(defs)
        .zip(tables)
        .zip(shown)
        .map(|((((row, parsed), def), table), shown)| {
            let mut point = None;
            if let Some(done) = finished.remove(&row.id) {
                return done;
            }
            env.draw_for(row.id);
            if let Some(note) = pde_notes.remove(&row.id) {
                return RowAnalysis {
                    kind: RowKind::NotYet,
                    ..RowAnalysis::error(row.id, note)
                };
            }
            if let Some(statement) = statements.remove(&row.id) {
                return match statement {
                    Ok(prop) => env.statement_row(row.id, &prop),
                    Err(e) => RowAnalysis::error(row.id, e),
                };
            }
            if let Some(Ok(Statement::Relation(lhs, Relation::Eq, rhs))) = &parsed {
                if let Some((letter, index)) = fractal::recurrence_lhs(lhs) {
                    if recurrences.contains(&letter) {
                        let start = env.vars.get(&format!("{letter}_0")).cloned();
                        return match mode {
                            Mode::ThreeD => {
                                env.recurrence3_row(row.id, &letter, &index, rhs, start.as_ref())
                            }
                            Mode::Flat => {
                                env.recurrence_row(row.id, &letter, &index, rhs, start.as_ref())
                            }
                        };
                    }
                }
            }
            if let Some(Ok(Def::Var(name, _))) = &def {
                if let Some(letter) = name.strip_suffix("_0") {
                    if recurrences.contains(letter) {
                        return RowAnalysis {
                            kind: RowKind::NotYet,
                            ..RowAnalysis::error(
                                row.id,
                                format!(
                                    "Where {letter} starts in the fractal {letter}_{{n+1}} = …"
                                ),
                            )
                        };
                    }
                }
            }
            let mut out = match (parsed, def) {
                _ if table.is_some() => env.table_row(row.id, &table.expect("checked")),
                _ if base_rows.contains(&row.id) => RowAnalysis::new(row.id, RowKind::NotYet),
                (None, _) => RowAnalysis::new(row.id, RowKind::Empty),
                (Some(Err(e)), _) if e == crate::dots::SYMBOLIC => {
                    // Dots of unknown length, such as an n-fold integral: fine
                    // as written, and Solve works with it.
                    RowAnalysis::new(row.id, RowKind::NotYet)
                }
                (Some(Err(e)), _) => RowAnalysis::error(row.id, e),
                (Some(Ok(_)), Some(Err(e))) => RowAnalysis::error(row.id, e),
                (Some(Ok(_)), Some(Ok(Def::Var(name, _)))) if env.actions.contains(&name) => {
                    let expr = env.vars[&name].clone();
                    env.action_row(row.id, &expr)
                }
                (Some(Ok(Statement::Expr(e))), None) if env.is_action(&e) => {
                    env.action_row(row.id, &e)
                }
                // `T = ttest(L)`: the test's own row, which T.p and the
                // rest read, as in Desmos.
                (Some(Ok(_)), Some(Ok(Def::Var(_, Expr::Shape(ShapeFn::StatRow(r), args)))))
                    if !matches!(
                        r,
                        crate::ast::StatRow::Histogram
                            | crate::ast::StatRow::Dotplot
                            | crate::ast::StatRow::Boxplot
                    ) =>
                {
                    env.stat_row(row, r, &args)
                }
                (Some(Ok(_)), Some(Ok(Def::Var(name, expr)))) => {
                    point = Some(expr.clone());
                    env.variable_row(row.id, &name, &expr)
                }
                (Some(Ok(_)), Some(Ok(Def::Func(name, f)))) => env.function_row(row, &name, &f),
                (Some(Ok(Statement::Regression(_, rhs))), None) => {
                    let fit = fits.remove(&row.id).expect("fitted above");
                    env.regression_row(row.id, &rhs, fit)
                }
                (Some(Ok(statement)), None) => {
                    if let Statement::Expr(e) = &statement {
                        point = Some(e.clone());
                    }
                    env.other_row_cached(row, statement)
                }
            };
            if let Some(Value::Dist(d)) = out.value {
                env.dist_row(row, d, &mut out);
            }
            if out.error.is_none() && out.points.len() == 1 && out.stats.is_none() {
                out.drag = point.as_ref().and_then(|e| env.drag_of(e));
                if out.drag.is_none() {
                    out.moves = point.as_ref().and_then(|e| env.moves_of(e));
                }
            }
            if out.error.is_none() && out.points3.len() == 1 && out.points.is_empty() {
                out.drag3 = point.as_ref().and_then(|e| env.drag3_of(e));
            }
            show_units(&mut out, shown);
            if color_rows.contains_key(&out.id) {
                // Its point (r, g, b) is a color, not something to draw.
                out.colors = std::mem::take(&mut out.points3);
                out.value = None;
                out.drag3 = None;
                return out;
            }
            match mode {
                Mode::ThreeD => into_3d(&mut out),
                Mode::Flat => flat(&mut out),
            }
            if let (Some(p), None) = (projections.remove(&out.id), &out.error) {
                draw_projection(&mut out, &p, mode);
            }
            out
        })
        .collect::<Vec<_>>();
    env.new.funcs = std::mem::take(&mut env.funcs);
    *cache = std::mem::take(&mut env.new);
    results
}

/// Shows a row's answer in its units, or says why its units don't agree.
pub(super) fn show_units(row: &mut RowAnalysis, shown: Result<Option<units::Shown>, String>) {
    match shown {
        Err(e) => {
            if row.error.is_none() {
                row.error = Some(e);
            }
            row.value = None;
        }
        Ok(Some(shown)) => {
            let scale = |v: &mut f64| *v /= shown.factor;
            match &mut row.value {
                Some(Value::Number(v)) => scale(v),
                Some(Value::Numbers(vs)) => vs.iter_mut().for_each(scale),
                _ => return,
            }
            row.unit = Some(shown.latex);
        }
        Ok(None) => {}
    }
}

/// In a 3D graph, flat points and parametric curves sit on the xy plane,
/// as in Desmos 3D. What only a flat graph can draw (curves of x, shading,
/// polygons, tables) is dropped and the row says so.
pub(super) fn into_3d(row: &mut RowAnalysis) {
    if !row.fractals.is_empty()
        && row
            .fractals
            .iter()
            .all(|f| matches!(f, Fractal::Recurrence3(_)))
    {
        return;
    }
    for p in std::mem::take(&mut row.points) {
        row.points3.push([p[0], p[1], 0.0]);
    }
    if !row.parametrics.is_empty() {
        let zero = Program::compile(&Low::Const(0.0)).expect("a constant compiles");
        for p in std::mem::take(&mut row.parametrics) {
            row.curves3.push(Curve3 {
                x: p.x,
                y: p.y,
                z: zero.clone(),
                domain: p.domain,
            });
        }
    }
    for p in std::mem::take(&mut row.polygons) {
        row.polygons3
            .push(p.iter().map(|q| [q[0], q[1], 0.0]).collect());
    }
    if let Some([x, y]) = row.drag.take() {
        if row.points3.len() == 1 {
            row.drag3 = Some([x, y, None]);
        }
    }
    row.moves = None;
    let flat = !(row.curves.is_empty()
        && row.odes.iter().all(|o| matches!(o, Ode::System3 { .. }))
        && row.regions.is_empty()
        && row.fractals.is_empty()
        && row.paths.is_empty()
        && row.cloud.is_empty()
        && row.lyapunov.is_none()
        && row.polygons.is_empty()
        && row.columns.iter().all(|c| c.points.is_empty()));
    if !flat {
        return;
    }
    row.curves.clear();
    row.odes.clear();
    row.ode = None;
    row.seeds.clear();
    row.regions.clear();
    row.fractals.clear();
    row.paths.clear();
    row.cloud.clear();
    row.lyapunov = None;
    row.polygons.clear();
    row.parameter = None;
    for column in &mut row.columns {
        column.points.clear();
    }
    // A function of x defined for other rows to use, as by revolve(f, a,
    // b), only defines it.
    if row.error.is_none() && !matches!(row.kind, RowKind::Function(_)) {
        row.error = Some("3D graphs can't draw this yet".into());
    }
}

/// In a flat graph, 3D points and curves can't be drawn.
pub(super) fn flat(row: &mut RowAnalysis) {
    if row.points3.is_empty()
        && row.curves3.is_empty()
        && row.param_surfaces.is_empty()
        && row.polygons3.is_empty()
    {
        return;
    }
    row.points3.clear();
    row.drag3 = None;
    row.polygons3.clear();
    row.curves3.clear();
    row.param_surfaces.clear();
    row.parameter = None;
    if row.error.is_none() {
        row.error = Some("Points with three coordinates need a 3D graph".into());
    }
}

/// One matrix entry, read. Entries are remembered by their text: a big
/// matrix has hundreds, and every update of the graph reads them all
/// again though at most one has changed.
fn read_cell(c: &str) -> Result<Expr, String> {
    use std::cell::RefCell;
    thread_local! {
        static READ: RefCell<HashMap<String, Result<Expr, String>>> = RefCell::new(HashMap::new());
    }
    // How `\times` and `\cdot` read is set around the parse, so it is
    // part of what an entry is remembered by.
    let key = format!(
        "{}{}{c}",
        crate::lexer::vector_ops() as u8,
        crate::lexer::graph_times() as u8
    );
    if let Some(done) = READ.with(|r| r.borrow().get(&key).cloned()) {
        return done;
    }
    let out = match parse(c) {
        Ok(Statement::Expr(e)) => Ok(e),
        Ok(_) => Err("Each entry of a matrix is a number".into()),
        Err(e) => Err(e),
    };
    READ.with(|r| {
        let mut r = r.borrow_mut();
        // Typed entries pile up over a long session; start afresh now
        // and then.
        if r.len() > 20_000 {
            r.clear();
        }
        r.insert(key, out.clone());
    });
    out
}

/// A matrix row's name and cells, read.
pub(super) fn read_grid(name: &str, cells: &[Vec<String>]) -> Result<matrix::Grid, String> {
    let name = match parse(name) {
        _ if name.trim().is_empty() => return Err("Name this matrix, like A".into()),
        Ok(Statement::Expr(Expr::Var(n))) if definable(&n) => n,
        _ => return Err("A matrix's name is a letter, like A or M_1".into()),
    };
    let cells = cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|c| (!c.trim().is_empty()).then(|| read_cell(c)))
                .collect()
        })
        .collect();
    Ok(matrix::Grid { name, cells })
}

/// A row whose value is a matrix: a matrix row, `B = A^{-1}`, or
/// `\operatorname{rref}(A)`.
pub(super) fn matrix_row(
    input: &RowInput,
    name: Option<&str>,
    m: Matrix,
    source: matrix::Source,
    mode: Mode,
) -> RowAnalysis {
    let kind = match name {
        Some(n) => RowKind::Variable(n.to_owned()),
        None => RowKind::Value,
    };
    let mut row = RowAnalysis::new(input.id, kind);
    let eigen = matches!(source, matrix::Source::Eigen);
    if let matrix::Source::Rref(a) = &source {
        // Row reduction one step at a time: the transformation slider
        // picks the step, and the rows of an augmented matrix are drawn
        // as lines (or planes) that keep meeting at the same place.
        let steps = matrix::visuals::row_reduce_steps_cached(a);
        row.steps = steps.iter().map(|s| s.op.clone()).collect();
        let Some(t) = input.transform else {
            row.step = steps.len() - 1;
            row.matrix = Some(m);
            return row;
        };
        let last = steps.len() - 1;
        row.step = ((t.clamp(0.0, 1.0) * last as f64).round() as usize).min(last);
        let shown = steps[row.step].matrix.clone();
        if shown.data.iter().all(|v| v.is_finite()) {
            match mode {
                Mode::Flat => row.picture = matrix::visuals::equation_lines(&shown),
                Mode::ThreeD => {
                    for low in matrix::visuals::equation_planes(&shown) {
                        if let Ok(program) = Program::compile(&low) {
                            row.implicits3.push(Implicit3 {
                                program,
                                shade: None,
                            });
                        }
                    }
                }
            }
        }
        row.matrix = Some(shown);
        return row;
    }
    let flat = m.rows == 2 && m.cols == 2 && !eigen;
    match input.transform {
        Some(_) if !flat => {}
        Some(_) if mode == Mode::ThreeD => {
            row.error = Some("The transformation view needs a 2D graph".into());
        }
        Some(t) if m.data.iter().all(|v| v.is_finite()) => {
            row.picture = matrix::transformation(&m, t);
        }
        _ => {}
    }
    if eigen && mode == Mode::Flat {
        row.picture = matrix::eigen_picture(&m);
    }
    if eigen && mode == Mode::ThreeD {
        row.paths3 = matrix::visuals::eigen_space(&m);
    }
    row.matrix = Some(m);
    row
}

/// Adds the picture of `proj(u, v)` to its row, drawn as a point.
fn draw_projection(row: &mut RowAnalysis, p: &matrix::visuals::Projection, mode: Mode) {
    match mode {
        Mode::Flat => row.picture = p.strokes(),
        Mode::ThreeD => row.paths3.extend(p.space()),
    }
}

pub(super) fn failed_row(id: u64, f: matrix::Failure) -> RowAnalysis {
    let mut row = RowAnalysis::error(id, f.message);
    row.missing = slider_names(&f.missing);
    row
}

/// Rewrites trig calls for degree mode: `sin(a)` becomes `sin(a·π/180)`
/// and `arcsin(a)` becomes `arcsin(a)·180/π`.
pub(super) fn degree_calls(statement: &mut Statement) {
    let fix = |e: &mut Expr| {
        let taken = std::mem::replace(e, Expr::Num(0.0));
        *e = degree_expr(taken);
    };
    match statement {
        Statement::Expr(e) => fix(e),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            if !matches!(a, Expr::Apply(..)) {
                fix(a);
            }
            fix(b);
        }
        Statement::Chain(c) => c.operands.iter_mut().for_each(fix),
    }
}

pub(super) fn degree_expr(e: Expr) -> Expr {
    use Builtin::*;
    const RADIANS_PER_DEGREE: f64 = std::f64::consts::PI / 180.0;
    units::rewrite(e, &mut |e| match e {
        Expr::Call(f @ (Sin | Cos | Tan | Csc | Sec | Cot), args) => {
            let args = args
                .into_iter()
                .map(|a| {
                    Expr::Mul(
                        Box::new(degree_expr(a)),
                        Box::new(Expr::Num(RADIANS_PER_DEGREE)),
                    )
                })
                .collect();
            Ok(Expr::Call(f, args))
        }
        Expr::Call(f @ (Arcsin | Arccos | Arctan | Arccsc | Arcsec | Arccot), args) => {
            let args = args.into_iter().map(degree_expr).collect();
            Ok(Expr::Mul(
                Box::new(Expr::Call(f, args)),
                Box::new(Expr::Num(1.0 / RADIANS_PER_DEGREE)),
            ))
        }
        e => Err(e),
    })
}

/// Rewrites `Γ(x)`, `ζ(s)`, `J_n(x)` and the other special functions
/// written with letters as calls, unless `defined` (or the parameters of
/// the function this row defines) has the name.
pub(super) fn special_calls(statement: &mut Statement, defined: &HashSet<String>) {
    let mut params: Vec<String> = Vec::new();
    if let Statement::Relation(Expr::Apply(_, args), Relation::Eq, _) = statement {
        params = args
            .iter()
            .filter_map(|a| match a {
                Expr::Var(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
    }
    let skip = |name: &str| defined.contains(name) || params.iter().any(|p| p == name);
    let fix = |e: &mut Expr| {
        let taken = std::mem::replace(e, Expr::Num(0.0));
        *e = special_expr(taken, &skip);
    };
    match statement {
        Statement::Expr(e) => fix(e),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            // The left of a definition is its name, not a call.
            if !matches!(a, Expr::Apply(..)) {
                fix(a);
            }
            fix(b);
        }
        Statement::Chain(c) => c.operands.iter_mut().for_each(fix),
    }
}

/// div(F) and curl(F) written out as partial derivatives: F a vector
/// field function of (x, y) or (x, y, z), or a point written in place.
/// In the plane, curl is the scalar ∂Q/∂x − ∂P/∂y.
pub(super) fn vector_ops(e: Expr, params: &HashMap<String, usize>) -> Expr {
    use crate::ast::Coord;
    units::rewrite(e, &mut |e| match e {
        Expr::Apply(op, mut args) if (op == "div" || op == "curl") && args.len() == 1 => {
            let arg = vector_ops(args.pop().unwrap(), params);
            let comps: Vec<Expr> = match &arg {
                Expr::Point(a, b) => vec![(**a).clone(), (**b).clone()],
                Expr::Point3(a, b, c) => vec![(**a).clone(), (**b).clone(), (**c).clone()],
                Expr::Var(f) if matches!(params.get(f), Some(2 | 3)) => {
                    let n = params[f];
                    let vars: Vec<Expr> = ["x", "y", "z"][..n]
                        .iter()
                        .map(|v| Expr::Var((*v).to_owned()))
                        .collect();
                    let call = Expr::Apply(f.clone(), vars);
                    [Coord::X, Coord::Y, Coord::Z][..n]
                        .iter()
                        .map(|c| Expr::Coord(Box::new(call.clone()), *c))
                        .collect()
                }
                _ => return Err(Expr::Apply(op, vec![arg])),
            };
            let d = |v: &str, e: &Expr| Expr::Derivative(v.to_owned(), Box::new(e.clone()));
            let sub = |a: Expr, b: Expr| Expr::bin(Expr::Sub, a, b);
            Ok(match (op.as_str(), comps.len()) {
                ("div", 2) => Expr::bin(Expr::Add, d("x", &comps[0]), d("y", &comps[1])),
                ("div", _) => Expr::bin(
                    Expr::Add,
                    Expr::bin(Expr::Add, d("x", &comps[0]), d("y", &comps[1])),
                    d("z", &comps[2]),
                ),
                ("curl", 2) => sub(d("x", &comps[1]), d("y", &comps[0])),
                _ => Expr::Point3(
                    Box::new(sub(d("y", &comps[2]), d("z", &comps[1]))),
                    Box::new(sub(d("z", &comps[0]), d("x", &comps[2]))),
                    Box::new(sub(d("x", &comps[1]), d("y", &comps[0]))),
                ),
            })
        }
        e => Err(e),
    })
}

pub(super) fn special_expr(e: Expr, skip: &dyn Fn(&str) -> bool) -> Expr {
    units::rewrite(e, &mut |e| match e {
        // δ_{mn}: the Kronecker delta of two one-character subscripts.
        Expr::Var(name) if !skip(&name) && !skip("delta") => match kronecker_parts(&name) {
            Some((m, n)) => Ok(Expr::Call(Builtin::Kronecker, vec![m, n])),
            None => Err(Expr::Var(name)),
        },
        // δ'(x), δ''(x): derivatives of the delta, and H'(x) = δ(x).
        Expr::Prime(name, order, mut args)
            if args.len() == 1 && (name == "delta" || name == "H") && !skip(&name) =>
        {
            let arg = special_expr(args.pop().unwrap(), skip);
            let order = order as f64 - if name == "H" { 1.0 } else { 0.0 };
            Ok(Expr::Call(Builtin::Dirac, vec![arg, Expr::Num(order)]))
        }
        // u(t − c): the unit step, when nothing else in the graph uses u.
        Expr::Apply(name, mut args) if name == "u" && args.len() == 1 && !skip("u") => {
            Ok(Expr::Call(
                Builtin::Heaviside,
                vec![special_expr(args.pop().unwrap(), skip)],
            ))
        }
        Expr::Apply(name, args) if !skip(&name) => {
            let lower = |args: Vec<Expr>| -> Vec<Expr> {
                args.into_iter().map(|a| special_expr(a, skip)).collect()
            };
            if let Some(b) = crate::builtins::from_letter(&name, args.len()) {
                return Ok(Expr::Call(b, lower(args)));
            }
            // J_{n+1}(x): the order is an expression, the first argument.
            if let Some(letter) = name.strip_suffix('_') {
                if let (Some(b), 2) = (crate::builtins::bessel(letter), args.len()) {
                    return Ok(Expr::Call(b, lower(args)));
                }
            }
            // J_n(x): the subscript is the order, a number or a variable.
            if let Some((letter, sub)) = name.split_once('_').filter(|(_, sub)| !sub.is_empty()) {
                if let (Some(b), 1) = (crate::builtins::bessel(letter), args.len()) {
                    let order = sub
                        .parse::<f64>()
                        .map(Expr::Num)
                        .unwrap_or_else(|_| Expr::Var(sub.to_owned()));
                    let mut all = vec![order];
                    all.extend(lower(args));
                    return Ok(Expr::Call(b, all));
                }
            }
            Err(Expr::Apply(name, args))
        }
        e => Err(e),
    })
}

/// δ_{mn} read as the Kronecker delta's two indices: a subscript of two
/// characters, each a letter or a digit, as in δ_{ij}, δ_{n1} or δ_{12}.
pub(crate) fn kronecker_parts(name: &str) -> Option<(Expr, Expr)> {
    let sub = name.strip_prefix("delta_")?;
    let mut chars = sub.chars();
    let (a, b) = (chars.next()?, chars.next()?);
    if chars.next().is_some() || !a.is_ascii_alphanumeric() || !b.is_ascii_alphanumeric() {
        return None;
    }
    let side = |c: char| match c.to_digit(10) {
        Some(d) => Expr::Num(d as f64),
        None => Expr::Var(c.to_string()),
    };
    Some((side(a), side(b)))
}

/// Whether a statement uses `u` other than as the step u(t − c): as a
/// variable, a function of more than one argument or a derivative.
pub(crate) fn uses_u_otherwise(statement: &Statement) -> bool {
    let mut found = false;
    let mut look = |e: &Expr| {
        e.walk(&mut |e| match e {
            Expr::Var(n) | Expr::Prime(n, ..) if n == "u" => found = true,
            Expr::Apply(n, args) if n == "u" && args.len() != 1 => found = true,
            _ => {}
        })
    };
    // u(0) = 1 is a condition on an unknown u.
    let condition = matches!(
        statement,
        Statement::Relation(Expr::Apply(n, _), ..) | Statement::Regression(Expr::Apply(n, _), _)
            if n == "u"
    );
    match statement {
        Statement::Expr(e) => look(e),
        Statement::Relation(a, _, b) | Statement::Regression(a, b) => {
            look(a);
            look(b);
        }
        Statement::Chain(c) => c.operands.iter().for_each(&mut look),
    }
    found || condition
}

/// The functions `body` calls by name.
pub(super) fn callees(body: &Expr, funcs: &FastMap<String, Rc<FuncDef>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    body.walk(&mut |e| {
        if let Expr::Apply(n, _) | Expr::Prime(n, ..) = e {
            if funcs.contains_key(n) && !out.contains(n) {
                out.push(n.clone());
            }
        }
    });
    out
}

/// Every function reachable from `start`'s calls (not `start` itself,
/// unless it calls itself back).
pub(super) fn reachable(start: &str, funcs: &FastMap<String, Rc<FuncDef>>) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut todo: Vec<String> = funcs
        .get(start)
        .map(|f| callees(&f.body, funcs))
        .unwrap_or_default();
    while let Some(n) = todo.pop() {
        if seen.insert(n.clone()) {
            if let Some(f) = funcs.get(&n) {
                todo.extend(callees(&f.body, funcs));
            }
        }
    }
    seen
}

/// The functions that call themselves, directly or through others.
pub(super) fn recursive_functions(funcs: &FastMap<String, Rc<FuncDef>>) -> HashSet<String> {
    funcs
        .keys()
        .filter(|n| reachable(n, funcs).contains(*n))
        .cloned()
        .collect()
}

/// `name` and the functions that call it back: the group lowered together.
pub(super) fn recursive_group(name: &str, funcs: &FastMap<String, Rc<FuncDef>>) -> Vec<String> {
    let mut group: Vec<String> = reachable(name, funcs)
        .into_iter()
        .filter(|g| g == name || reachable(g, funcs).contains(name))
        .collect();
    if !group.iter().any(|g| g == name) {
        group.push(name.to_owned());
    }
    group.sort();
    group
}

pub(super) fn def_name(def: &Def) -> &str {
    match def {
        Def::Var(n, _) | Def::Func(n, _) => n,
    }
}

pub(super) fn definable(name: &str) -> bool {
    // `y'` is a derivative in a differential equation, never a variable.
    !name.contains('\'')
        && !GRAPH_VARIABLES.contains(&name)
        && !CONSTANTS.iter().any(|(c, _)| *c == name)
}

pub(super) fn definition(statement: &Statement) -> Option<Result<Def, String>> {
    let Statement::Relation(lhs, Relation::Eq, rhs) = statement else {
        return None;
    };
    match lhs {
        Expr::Var(name) if definable(name) => {
            // `a_n = 2a_{n-1}` uses itself through the subscript.
            let recurs =
                crate::subscripts::indexed(name).is_some_and(|(key, _)| rhs.mentions(&key));
            if rhs.mentions(name) || recurs {
                return Some(Err(format!("'{name}' is defined in terms of itself")));
            }
            Some(Ok(Def::Var(name.clone(), rhs.clone())))
        }
        Expr::Var(name) if CONSTANTS.iter().any(|(c, _)| c == name) => Some(Err(format!(
            "'{name}' is a built-in constant and can't be redefined"
        ))),
        // x and y can name functions too, as in `x(t) = 4 sin t`.
        Expr::Apply(name, args) if definable(name) || name == "x" || name == "y" => {
            let mut params = Vec::new();
            for arg in args {
                match arg {
                    Expr::Var(p)
                        if !params.contains(p) && !CONSTANTS.iter().any(|(c, _)| c == p) =>
                    {
                        params.push(p.clone())
                    }
                    // Not a definition: `a(x+1) = 3` is an equation in x.
                    _ => return None,
                }
            }
            Some(Ok(Def::Func(
                name.clone(),
                FuncDef {
                    params,
                    body: rhs.clone(),
                },
            )))
        }
        _ => None,
    }
}
