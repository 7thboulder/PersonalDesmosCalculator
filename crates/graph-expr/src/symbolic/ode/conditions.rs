//! Fitting a general solution to initial and boundary conditions.

use super::*;

/// An explicit solution with each y = f in its simplest form, the working
/// shown, kept only if it still solves the equation.
pub(crate) fn simplest_sol(
    sol: Sol,
    eq: &Sym,
    dep: &str,
    x: &str,
    order: usize,
    st: &mut Steps,
) -> Sol {
    let Sol::Explicit(fs) = &sol else { return sol };
    let mark = st.mark();
    let yv = var(dep);
    let mut out = Vec::new();
    for f in fs {
        let mut quiet = Steps::new();
        let g = crate::symbolic::tidy::final_form(f, &mut quiet);
        for step in quiet.into_steps() {
            st.push(step.note, format!("{}={}", latex(&yv), step.latex));
        }
        out.push(g);
    }
    let tidied = Sol::Explicit(out);
    if valid(&tidied, eq, dep, x, order) {
        tidied
    } else {
        st.undo(mark);
        sol
    }
}

/// Whether a tidied solution still solves the equation.
pub(super) fn valid(sol: &Sol, eq: &Sym, dep: &str, x: &str, order: usize) -> bool {
    match sol {
        Sol::Explicit(fs) => fs.iter().all(|f| verify(eq, dep, x, order, f)),
        Sol::Implicit(..) => true,
    }
}

/// Finds the constants that make the solution pass through the initial
/// point with the given initial derivatives.
pub(crate) fn apply_conditions(
    sol: &Sol,
    consts: &[String],
    cond: &Conditions,
    eq: Option<(&Sym, usize)>,
    dep: &str,
    x: &str,
    st: &mut Steps,
) -> Option<Sol> {
    let mark = st.mark();
    let n = consts.len();
    // Fewer conditions than constants fix only some of them (a linear
    // equation's): the rest stay free.
    let m = cond.values.len().min(n);
    if m == 0 || (m < n && cond.points.is_empty()) {
        return None;
    }
    let x0 = &cond.x0;
    // One constant is fixed by the value of y itself.
    if n == 1 && cond.at(0).0 != 0 {
        return None;
    }
    let shown: Vec<String> = (0..m)
        .map(|k| {
            let (order, at) = cond.at(k);
            format!(
                "{}\\left({}\\right)={}",
                name(&dname(dep, order)),
                latex(&at),
                latex(&cond.values[k])
            )
        })
        .collect();
    st.push(
        match (n == 1, cond.at_one_point()) {
            (true, _) => "Use the initial condition to find the constant",
            (false, true) => "Use the initial conditions to find the constants",
            (false, false) => "Use the conditions to find the constants",
        },
        shown.join(",\\ "),
    );
    let values: Vec<Sym> = match sol {
        Sol::Implicit(l, r) => {
            if n != 1 {
                st.undo(mark);
                return None;
            }
            let at = |s: &Sym| s.subs_var(x, x0).subs_var(dep, &cond.values[0]);
            let (l0, r0) = (nice(&at(l)), nice(&at(r)));
            st.push("Put the point in", eq_latex(&l0, &r0));
            let c = pick_root(solve::solve(l0, r0, &consts[0], &mut Steps::quiet(), 0))?;
            vec![c]
        }
        Sol::Explicit(fs) => {
            // The branch that can pass through the point: one with a
            // constant that really puts it through the point (squaring can
            // bring in constants that don't), else the first that might.
            let meets = |f: &Sym, c: &Sym| {
                let back = f.subs_var(&consts[0], c).subs_var(x, x0);
                let (a, b) = (back.value(), cond.values[0].value());
                a.is_finite() && b.is_finite() && (a - b).abs() < 1e-7 * b.abs().max(1.0)
            };
            let roots_of = |f: &Sym| {
                all_roots(solve::solve(
                    nice(&f.subs_var(x, x0)),
                    cond.values[0].clone(),
                    &consts[0],
                    &mut Steps::quiet(),
                    0,
                ))
            };
            let sure = if n == 1 {
                fs.iter()
                    .find(|f| roots_of(f).iter().any(|c| meets(f, c)))
                    .cloned()
            } else {
                None
            };
            let f = sure
                .or_else(|| {
                    fs.iter()
                        .find(|f| {
                            let at = nice(&f.subs_var(x, x0));
                            n > 1 || {
                                let c = pick_root(solve::solve(
                                    at,
                                    cond.values[0].clone(),
                                    &consts[0],
                                    &mut Steps::quiet(),
                                    0,
                                ));
                                c.is_some_and(|c| {
                                    let back = f.subs_var(&consts[0], &c).subs_var(x, x0);
                                    let (a, b) = (back.value(), cond.values[0].value());
                                    !(a.is_finite() && b.is_finite())
                                        || (a - b).abs() < 1e-7 * b.abs().max(1.0)
                                })
                            }
                        })
                        .cloned()
                })
                .or_else(|| fs.first().cloned())?;
            let mut eqs: Vec<(Sym, Sym)> = Vec::new();
            let mut ds = vec![f.clone()];
            for k in 0..m {
                let (order, at) = cond.at(k);
                while ds.len() <= order {
                    let next = expand(&derivative(ds.last()?, x));
                    ds.push(next);
                }
                eqs.push((nice(&ds[order].subs_var(x, &at)), cond.values[k].clone()));
            }
            st.push(
                if cond.at_one_point() {
                    "Put the point in"
                } else {
                    "Put each condition in"
                },
                eqs.iter()
                    .map(|(l, r)| eq_latex(l, r))
                    .collect::<Vec<_>>()
                    .join(",\\ "),
            );
            let values = if n == 1 {
                // Squaring can bring in a constant whose solution passes
                // through the point but solves the equation only on the
                // other branch (√y = x² − 31 < 0 at x = 4): keep the one
                // that solves it near the point.
                let roots = all_roots(solve::solve(
                    eqs[0].0.clone(),
                    eqs[0].1.clone(),
                    &consts[0],
                    &mut Steps::quiet(),
                    0,
                ));
                let first = roots.first().cloned()?;
                let solves = |c: &Sym| {
                    eq.is_none_or(|(eq, order)| {
                        verify_near(eq, dep, x, order, &f.subs_var(&consts[0], c), x0)
                    })
                };
                let good = roots
                    .iter()
                    .find(|c| meets(&f, c) && solves(c))
                    .or_else(|| roots.iter().find(|c| solves(c)));
                if let (Some(good), true) = (good, roots.len() > 1) {
                    if *good != first {
                        let bad: Vec<String> = roots
                            .iter()
                            .filter(|c| *c != good)
                            .map(|c| format!("${}={}$", name(&consts[0]), latex(c)))
                            .collect();
                        st.push(
                            format!(
                                "Drop {}: that solution passes through the point but doesn't solve the equation there",
                                bad.join(" and ")
                            ),
                            format!("{}={}", name(&consts[0]), latex(good)),
                        );
                    }
                }
                vec![good.cloned().unwrap_or(first)]
            } else if m == n && cond.points.is_empty() {
                // The constants appear linearly in a linear equation's solution.
                let rows: Vec<Vec<Sym>> = eqs
                    .iter()
                    .map(|(l, r)| {
                        let mut row: Vec<Sym> =
                            consts.iter().map(|c| nice(&derivative(l, c))).collect();
                        let rest = consts.iter().fold(l.clone(), |s, c| s.subs_var(c, &n0()));
                        row.push(nice(&sub(r.clone(), rest)));
                        row
                    })
                    .collect();
                solve_linear_sym(rows, n)?
            } else {
                // Conditions typed as rows: some constants may stay free,
                // and conditions that are all 0 may only allow nonzero
                // solutions for some values of a letter (eigenvalues).
                let Some((fixed, f)) = fit_linear(&f, &eqs, consts, x, st) else {
                    st.undo(mark);
                    return None;
                };
                let names: Vec<String> = fixed.iter().map(|(c, _)| c.clone()).collect();
                let values: Vec<Sym> = fixed.into_iter().map(|(_, v)| v).collect();
                let sol = Sol::Explicit(vec![f]);
                return finish_conditions(sol, &names, values, cond, dep, x, st, mark);
            };
            let sol = Sol::Explicit(vec![f]);
            return finish_conditions(sol, consts, values, cond, dep, x, st, mark);
        }
    };
    finish_conditions(sol.clone(), consts, values, cond, dep, x, st, mark)
}

/// Fits the constants of y = f, in which they appear linearly, to the
/// equations `eqs` (each yᵏ at a point = value): the constants fixed, as
/// (name, value) with any free constant left in the value, and f (with a
/// letter put in when only some of its values allow a nonzero solution).
pub(super) fn fit_linear(
    f: &Sym,
    eqs: &[(Sym, Sym)],
    consts: &[String],
    x: &str,
    st: &mut Steps,
) -> Option<(Vec<(String, Sym)>, Sym)> {
    // The constants must appear linearly.
    let linear = eqs.iter().all(|(l, _)| {
        consts.iter().all(|c| {
            let d = nice(&derivative(l, c));
            consts.iter().all(|c2| !d.has(c2))
        })
    });
    if !linear {
        return None;
    }
    let rows: Vec<Vec<Sym>> = eqs
        .iter()
        .map(|(l, r)| {
            let mut row: Vec<Sym> = consts.iter().map(|c| nice(&derivative(l, c))).collect();
            let rest = consts.iter().fold(l.clone(), |s, c| s.subs_var(c, &n0()));
            row.push(nice(&sub(r.clone(), rest)));
            row
        })
        .collect();
    let homogeneous = rows.iter().all(|r| zero_everywhere(&r[consts.len()]));
    let (fixed, pivots) = solve_linear_free(rows.clone(), consts)?;
    let trivial = homogeneous && fixed.len() == consts.len();
    // Conditions that are all 0 and fix every constant give y = 0, unless
    // a letter makes a pivot 0: then those values give nonzero solutions.
    if trivial {
        for pv in &pivots {
            // The letter of the equation (λ, k), not one only in the
            // conditions (L).
            let letters: Vec<String> = pv
                .names()
                .into_iter()
                .filter(|n| n != x && !consts.contains(n) && !is_constant_name(n) && f.has(n))
                .collect();
            let [p] = letters.as_slice() else { continue };
            let int = if f.has("n") || pv.has("n") { "k" } else { "n" };
            // c·sin g = 0 when g = nπ; c·cos g = 0 when g = π/2 + nπ.
            let mut zero_at = None;
            crate::symbolic::trigint::walk(pv, &mut |t| {
                if zero_at.is_some() {
                    return;
                }
                if let Sym::Fn(func @ (Func::Sin | Func::Cos), g) = t {
                    let rest = nice(&div(pv.clone(), t.clone()));
                    if !rest.has(p) && g.has(p) {
                        let k = mul2(var(int), pi());
                        let at = if matches!(func, Func::Sin) {
                            k
                        } else {
                            add(vec![div(pi(), n(2)), k])
                        };
                        zero_at = Some(((**g).clone(), nice(&at)));
                    }
                }
            });
            let Some((g, at)) = zero_at else { continue };
            let Outcome::Roots(roots) =
                solve::solve(g.clone(), at.clone(), p, &mut Steps::quiet(), 0)
            else {
                continue;
            };
            let Some(root) = roots.into_iter().find(|r| r.has(int)) else {
                continue;
            };
            // With g = nπ (or π/2 + nπ) put in, sin g (or cos g) is 0.
            // The factor of g with the letter in it (√λ in L√λ) is
            // replaced whole, so √λ = nπ/L rather than √(n²π²/L²).
            let core = match &g {
                Sym::Mul(fs) => {
                    let with: Vec<&Sym> = fs.iter().filter(|f| f.has(p)).collect();
                    match with.as_slice() {
                        [one] => (*one).clone(),
                        _ => g.clone(),
                    }
                }
                _ => g.clone(),
            };
            let core_value = nice(&mul2(at.clone(), div(core.clone(), g.clone())));
            let put = |s: &Sym| {
                let s =
                    crate::symbolic::tidy::map(s, &|t| (*t == core).then(|| core_value.clone()));
                let s = nice(&s.subs_var(p, &root));
                nice(&crate::symbolic::tidy::map(&s, &|t| match t {
                    Sym::Fn(Func::Sin | Func::Cos, h)
                        if zero_everywhere(&sub((**h).clone(), at.clone())) =>
                    {
                        Some(n(0))
                    }
                    _ => None,
                }))
            };
            let rows2: Vec<Vec<Sym>> = rows.iter().map(|r| r.iter().map(put).collect()).collect();
            let Some((fixed2, _)) = solve_linear_free(rows2, consts) else {
                continue;
            };
            if fixed2.len() == consts.len() {
                continue;
            }
            st.push(
                format!(
                    "The conditions are all 0, so every constant is 0 and $y=0$, unless ${}=0$, which leaves a constant free",
                    latex(pv)
                ),
                format!("{}=0", latex(pv)),
            );
            st.push(
                format!("Nonzero solutions need, for whole numbers ${int}$"),
                format!("{}={}", name(p), latex(&root)),
            );
            return Some((fixed2, put(f)));
        }
    }
    // Dividing by a pivot with a letter in it (sin L) assumes it isn't 0.
    let assumed: Vec<String> = pivots
        .iter()
        .filter(|pv| {
            pv.names()
                .iter()
                .any(|n| n != x && !consts.contains(n) && !is_constant_name(n))
        })
        .map(|pv| format!("{}\\ne0", latex(pv)))
        .collect();
    if !assumed.is_empty() {
        st.push(
            "Finding the constants divided by a letter's expression, so this holds when",
            assumed.join(",\\ "),
        );
    }
    Some((fixed, f.clone()))
}

/// Solves linear equations in the constants (rows of coefficients, then
/// the right side), leaving a constant free when no equation fixes it.
/// Gives the fixed constants with their values (in the free ones) and the
/// pivots divided by.
pub(super) fn solve_linear_free(
    mut rows: Vec<Vec<Sym>>,
    consts: &[String],
) -> Option<(Vec<(String, Sym)>, Vec<Sym>)> {
    let n = consts.len();
    let zero = |s: &Sym| zero_everywhere(s);
    let mut r = 0;
    let mut pivot_cols: Vec<(usize, usize)> = Vec::new();
    let mut pivots = Vec::new();
    for col in 0..n {
        if r == rows.len() {
            break;
        }
        let Some(p) = (r..rows.len()).find(|&i| !zero(&rows[i][col])) else {
            continue;
        };
        rows.swap(r, p);
        let pv = rows[r][col].clone();
        pivots.push(pv.clone());
        for k in col..=n {
            rows[r][k] = nice(&div(rows[r][k].clone(), pv.clone()));
        }
        for i in 0..rows.len() {
            if i != r && !zero(&rows[i][col]) {
                let f = rows[i][col].clone();
                for k in col..=n {
                    let v = sub(rows[i][k].clone(), mul2(f.clone(), rows[r][k].clone()));
                    rows[i][k] = nice(&expand(&v));
                }
            }
        }
        pivot_cols.push((r, col));
        r += 1;
        if out_of_time() {
            return None;
        }
    }
    // Leftover rows must say 0 = 0.
    if rows[r..].iter().any(|row| !zero(&row[n])) {
        return None;
    }
    let is_pivot = |c: usize| pivot_cols.iter().any(|&(_, pc)| pc == c);
    let fixed = pivot_cols
        .iter()
        .map(|&(i, col)| {
            let mut v = rows[i][n].clone();
            for c in 0..n {
                if !is_pivot(c) && !zero(&rows[i][c]) {
                    v = sub(v, mul2(rows[i][c].clone(), var(&consts[c])));
                }
            }
            (consts[col].clone(), nice(&expand(&v)))
        })
        .collect();
    Some((fixed, pivots))
}

pub(super) fn n0() -> Sym {
    n(0)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish_conditions(
    sol: Sol,
    consts: &[String],
    values: Vec<Sym>,
    cond: &Conditions,
    dep: &str,
    x: &str,
    st: &mut Steps,
    mark: usize,
) -> Option<Sol> {
    let values: Vec<Sym> = values.iter().map(nice).collect();
    if values
        .iter()
        .any(|v| v.has("i") || matches!(v, Sym::Real(r) if !r.is_finite()))
    {
        st.undo(mark);
        return None;
    }
    st.push(
        "So",
        consts
            .iter()
            .zip(&values)
            .map(|(c, v)| format!("{}={}", name(c), latex(v)))
            .collect::<Vec<_>>()
            .join(",\\ "),
    );
    let put = |s: &Sym| {
        let mut out = s.clone();
        for (c, v) in consts.iter().zip(&values) {
            out = out.subs_var(c, v);
        }
        nice(&out)
    };
    let out = match sol {
        Sol::Explicit(fs) => Sol::Explicit(fs.iter().map(put).collect()),
        Sol::Implicit(l, r) => Sol::Implicit(put(&l), put(&r)),
    };
    // |g(x)| with g of one sign at x₀: on the interval through the
    // starting point the bars come off.
    let x0v = cond.x0.value();
    let unbar = |s: &Sym| -> Sym {
        let mut signs: Vec<(Sym, f64)> = Vec::new();
        crate::symbolic::trigint::walk(s, &mut |t| {
            if let Sym::Fn(Func::Abs, g) = t {
                let at = g.at(x, x0v);
                if g.has(x) && at.is_finite() && at != 0.0 {
                    signs.push(((**g).clone(), at.signum()));
                }
            }
        });
        if signs.is_empty() {
            return s.clone();
        }
        crate::symbolic::tidy::map(s, &|t| match t {
            Sym::Fn(Func::Abs, g) => signs.iter().find(|(h, _)| *h == **g).map(|(h, sg)| {
                if *sg > 0.0 {
                    h.clone()
                } else {
                    neg(h.clone())
                }
            }),
            _ => None,
        })
    };
    let before = out.clone();
    let out = match out {
        Sol::Explicit(fs) => Sol::Explicit(fs.iter().map(|f| nice(&unbar(f))).collect()),
        Sol::Implicit(l, r) => Sol::Implicit(nice(&unbar(&l)), nice(&unbar(&r))),
    };
    let unbarred = match (&before, &out) {
        (Sol::Explicit(a), Sol::Explicit(b)) => a != b,
        (Sol::Implicit(a, b), Sol::Implicit(c, d)) => a != c || b != d,
        _ => false,
    };
    let shown = match &out {
        Sol::Explicit(fs) => eq_latex(&var(dep), &fs[0]),
        Sol::Implicit(l, r) => eq_latex(l, r),
    };
    st.push(
        if cond.at_one_point() {
            format!(
                "Put the constants back: the solution through $\\left({},{}\\right)$ is",
                latex(&cond.x0),
                latex(&cond.values[0])
            )
        } else {
            "Put the constants back: the solution that meets the conditions is".to_owned()
        },
        shown,
    );
    if unbarred {
        st.push(
            format!(
                "The solution lives on the interval through ${}={}$, where what is inside each $|\\ |$ keeps the sign it has there, so the bars come off",
                name(x),
                latex(&cond.x0)
            ),
            "",
        );
    }
    Some(out)
}

pub(crate) fn all_roots(o: Outcome) -> Vec<Sym> {
    match o {
        Outcome::Roots(rs) => {
            // A constant only fixed up to a period (C = kπ in tan(x + C))
            // gives the same solution for every k: take k = 0.
            let mut out: Vec<Sym> = Vec::new();
            for r in rs {
                let r = if r.has("k") || r.has("n") {
                    nice(&r.subs_var("k", &n(0)).subs_var("n", &n(0)))
                } else {
                    r
                };
                if !out.contains(&r) {
                    out.push(r);
                }
            }
            // Plain values first.
            out.sort_by_key(|r| !r.is_constant());
            out
        }
        _ => Vec::new(),
    }
}

/// Whether y = f solves `eq` = 0 just beside x₀ (on both sides where it
/// is defined), for a particular solution.
pub(crate) fn verify_near(eq: &Sym, dep: &str, x: &str, order: usize, f: &Sym, x0: &Sym) -> bool {
    let x0 = x0.value();
    if !x0.is_finite() || f.has("i") {
        return false;
    }
    let mut ds = vec![f.clone()];
    for _ in 0..order {
        if out_of_time() {
            return true;
        }
        let d = derivative(ds.last().unwrap(), x);
        ds.push(d);
    }
    let h = 1e-3 * x0.abs().max(1.0);
    let mut passed = 0;
    for at in [x0 + h, x0 - h, x0 + 3.0 * h, x0 - 3.0 * h] {
        let dv: Vec<f64> = ds
            .iter()
            .map(|d| d.eval(&|n: &str| (n == x).then_some(at)))
            .collect();
        if dv.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let r = eq.eval(&|n: &str| {
            if is_dep(dep, n) {
                dv.get(n.len() - dep.len()).copied()
            } else if n == x {
                Some(at)
            } else {
                None
            }
        });
        if !r.is_finite() {
            continue;
        }
        let scale = dv.iter().fold(1.0f64, |m, v| m.max(v.abs()));
        if r.abs() > 1e-6 * scale {
            return false;
        }
        passed += 1;
    }
    passed >= 1
}

pub(super) fn pick_root(o: Outcome) -> Option<Sym> {
    all_roots(o).into_iter().next()
}

/// Gaussian elimination over symbolic expressions; `rows` are augmented
/// with the right-hand side and may be more than `n`.
pub(super) fn solve_linear_sym(mut rows: Vec<Vec<Sym>>, n: usize) -> Option<Vec<Sym>> {
    let zero = |s: &Sym| zero_everywhere(s);
    let mut r = 0;
    let mut pivots = Vec::new();
    for col in 0..n {
        let Some(p) = (r..rows.len()).find(|&i| !zero(&rows[i][col])) else {
            return None;
        };
        rows.swap(r, p);
        let pv = rows[r][col].clone();
        for k in col..=n {
            rows[r][k] = nice(&div(rows[r][k].clone(), pv.clone()));
        }
        for i in 0..rows.len() {
            if i != r && !zero(&rows[i][col]) {
                let f = rows[i][col].clone();
                for k in col..=n {
                    let v = sub(rows[i][k].clone(), mul2(f.clone(), rows[r][k].clone()));
                    rows[i][k] = nice(&expand(&v));
                }
            }
        }
        pivots.push(r);
        r += 1;
        if out_of_time() {
            return None;
        }
    }
    // Leftover rows must say 0 = 0.
    if rows[r..].iter().any(|row| !zero(&row[n])) {
        return None;
    }
    Some(pivots.iter().map(|&i| rows[i][n].clone()).collect())
}

// ---- First order -------------------------------------------------------------------
