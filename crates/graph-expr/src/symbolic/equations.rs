//! Identities and equations.

use super::*;

/// An equation in x solved for another letter, such as
/// d/dx[(x − k)⁵(x + 3)⁷] = (x − k)⁴(x + 3)⁶(px + 1) for k: it has to hold
/// for every x, so after cancelling the factors both sides share, the
/// coefficients of each power of x must agree.
pub(super) fn identity_in_x(l: &Sym, r: &Sym, v: &str, st: &mut Steps) -> Option<Done> {
    if v == "x" || !(l.has("x") || r.has("x")) || r.is_zero() {
        return None;
    }
    let ratio = nice(&div(l.clone(), r.clone()));
    let (top, bottom) = num_den(&together(&ratio));
    let diff = nice(&expand(&sub(top, bottom)));
    let cs = poly::coeffs(&diff, "x")?;
    if cs.len() < 2 || cs.iter().any(|c| c.has("x")) {
        return None;
    }
    let eqs: Vec<Sym> = cs.into_iter().filter(|c| !c.is_zero()).collect();
    let shown: Vec<String> = eqs.iter().map(|c| format!("{}=0", latex(c))).collect();
    let mark = st.mark();
    st.push(
        format!(
            "This has to hold for every $x$, so the two sides must match power by power: every coefficient of their difference is $0$"
        ),
        shown.join(",\\quad "),
    );
    // Solve the coefficient that reads only the wanted letter, then check
    // the rest with each root (other letters may each be found the same way).
    let only = eqs
        .iter()
        .find(|c| c.has(v) && c.names().iter().all(|n| n == v || is_constant_name(n)))?;
    let roots = match solve::solve(only.clone(), n(0), v, &mut Steps::quiet(), 0) {
        Outcome::Roots(rs) if !rs.is_empty() => rs,
        _ => {
            st.undo(mark);
            return None;
        }
    };
    let mut good = Vec::new();
    for root in roots {
        let rest: Vec<Sym> = eqs.iter().map(|c| nice(&c.subs_var(v, &root))).collect();
        // Every other coefficient must be solvable in the remaining letters,
        // or already 0.
        let ok = rest
            .iter()
            .all(|c| c.is_zero() || c.names().iter().any(|n| !is_constant_name(n)));
        if ok {
            good.push(root);
        }
    }
    if good.is_empty() {
        st.undo(mark);
        return None;
    }
    let shown: Vec<String> = good
        .iter()
        .map(|g| format!("{}={}", name(v), with_approx(g)))
        .collect();
    let result = shown.join("\\quad\\text{or}\\quad ");
    st.push(
        format!("Solve the one with only ${}$ in it", name(v)),
        result.clone(),
    );
    // With one value, the other letters follow the same way.
    if let [root] = good.as_slice() {
        let mut rest: Vec<Sym> = eqs
            .iter()
            .map(|c| nice(&expand(&c.subs_var(v, root))))
            .filter(|c| !c.is_zero())
            .collect();
        let mut found = Vec::new();
        while let Some(c) = rest.iter().find(|c| {
            let ns: Vec<String> = c
                .names()
                .into_iter()
                .filter(|n| !is_constant_name(n))
                .collect();
            ns.len() == 1
        }) {
            let o = c
                .names()
                .into_iter()
                .find(|n| !is_constant_name(n))
                .unwrap_or_default();
            let Outcome::Roots(rs) = solve::solve(c.clone(), n(0), &o, &mut Steps::quiet(), 0)
            else {
                break;
            };
            let Some(val) = rs.into_iter().find(|val| {
                rest.iter().all(|c| {
                    !c.names().iter().all(|n| n == &o || is_constant_name(n))
                        || nice(&expand(&c.subs_var(&o, val))).is_zero()
                })
            }) else {
                break;
            };
            rest = rest
                .iter()
                .map(|c| nice(&expand(&c.subs_var(&o, &val))))
                .filter(|c| !c.is_zero())
                .collect();
            found.push(format!("{}={}", name(&o), with_approx(&val)));
        }
        if !found.is_empty() {
            st.push(
                format!(
                    "Put ${}={}$ into the other coefficients to find the other letters",
                    name(v),
                    latex(root)
                ),
                found.join(",\\quad "),
            );
        }
    }
    let answer = (good.len() == 1).then(|| latex(&good[0]));
    Some(Ok((result, answer)))
}

/// `p = q, r = s` in two unknowns, solved with working: both linear by
/// elimination, otherwise one letter from the equation it appears in once,
/// put into the other. None leaves it to Giac.
pub(super) fn equation_pair(source: &str, defs: &Defs) -> Option<Report> {
    let pieces = split_top(source);
    if pieces.len() != 2 {
        return None;
    }
    let mut eqs: Vec<(Sym, Sym)> = Vec::new();
    for p in &pieces {
        let Ok(Statement::Relation(l, Relation::Eq, r)) = crate::parse(p.trim()) else {
            return None;
        };
        eqs.push((to_sym(&l, defs).ok()?, to_sym(&r, defs).ok()?));
    }
    let mut vars: Vec<String> = Vec::new();
    for (l, r) in &eqs {
        for nm in l.names().into_iter().chain(r.names()) {
            if !is_constant_name(&nm) && !vars.contains(&nm) {
                vars.push(nm);
            }
        }
    }
    if vars.len() != 2 {
        return None;
    }
    // Keep the order letters are usually written in: x before a.
    vars.sort_by_key(|v| (!matches!(v.as_str(), "x" | "y" | "z"), v.clone()));
    let zeroes: Vec<Sym> = eqs
        .iter()
        .map(|(l, r)| nice(&sub(l.clone(), r.clone())))
        .collect();
    let mut st = Steps::new();
    st.push("Solve the equations together", source.to_owned());
    let (x, y) = (vars[0].as_str(), vars[1].as_str());
    let free = |s: &Sym| s.names().iter().all(|n| is_constant_name(n));
    let mut sols: Vec<(Sym, Sym)> = Vec::new();
    let mut found = false;
    'outer: for (i, j) in [(0usize, 1usize), (1, 0)] {
        for (one, other) in [(y, x), (x, y)] {
            if solve::occurrences(&zeroes[i], one) != 1 {
                continue;
            }
            let mark = st.mark();
            st.push(
                format!(
                    "Solve the {} equation for ${}$",
                    if i == 0 { "first" } else { "second" },
                    name(one)
                ),
                format!("{}=0", latex(&zeroes[i])),
            );
            let Outcome::Roots(vals) = solve::solve(zeroes[i].clone(), n(0), one, &mut st, 0)
            else {
                st.undo(mark);
                continue;
            };
            if vals.len() != 1 || vals[0].has("k") {
                st.undo(mark);
                continue;
            }
            let val = nice(&vals[0]);
            let rest = nice(&expand(&zeroes[j].subs_var(one, &val)));
            st.push(
                format!(
                    "Put ${}={}$ into the other equation",
                    name(one),
                    latex(&val)
                ),
                format!("{}=0", latex(&rest)),
            );
            let Outcome::Roots(os) = solve::solve(rest, n(0), other, &mut st, 0) else {
                st.undo(mark);
                continue;
            };
            if os.is_empty() || os.iter().any(|o| o.has("k") || !free(o)) {
                st.undo(mark);
                continue;
            }
            let mut back = Vec::new();
            for o in &os {
                let b = nice(&val.subs_var(other, o));
                if !free(&b) {
                    st.undo(mark);
                    continue 'outer;
                }
                back.push(format!("{}={}", name(one), latex(&b)));
                sols.push(if one == x {
                    (b, o.clone())
                } else {
                    (o.clone(), b)
                });
            }
            st.push(
                format!("Put each value back into ${}={}$", name(one), latex(&val)),
                back.join(",\\quad "),
            );
            found = true;
            break 'outer;
        }
    }
    if !found {
        return None;
    }
    // Every solution checked in both equations.
    for (xv, yv) in &sols {
        for z in &zeroes {
            let (a, b) = (xv.value(), yv.value());
            let v = z.eval(&|nm: &str| {
                if nm == x {
                    Some(a)
                } else if nm == y {
                    Some(b)
                } else {
                    None
                }
            });
            if !(v.abs() < 1e-7 * (1.0 + a.abs() + b.abs())) {
                return None;
            }
        }
    }
    let each: Vec<String> = sols
        .iter()
        .map(|(a, b)| format!("{}={},\\ {}={}", name(x), latex(a), name(y), latex(b)))
        .collect();
    let result = each.join("\\quad\\text{or}\\quad ");
    st.push("So", result.clone());
    let answer = (x == "x" && y == "y").then(|| {
        let pts: Vec<String> = sols
            .iter()
            .map(|(a, b)| format!("\\left({},{}\\right)", latex(a), latex(b)))
            .collect();
        if pts.len() == 1 {
            pts[0].clone()
        } else {
            format!("\\left[{}\\right]", pts.join(","))
        }
    });
    Some(Report {
        op: "solve".into(),
        steps: st.into_steps(),
        result: Some(result),
        answer,
        ..Report::default()
    })
}

pub(super) fn equation(l: Sym, r: Sym, v: &str, st: &mut Steps) -> Done {
    let x = var(v);
    let xs = name(v);
    // sgn u = 1 holds wherever u > 0 and sgn u = −1 wherever u < 0: a
    // whole side of a point, so these become inequalities.
    let sign_of = |a: &Sym, b: &Sym| match a {
        Sym::Fn(Func::Sign, u) if b.is_int(1) => Some(((**u).clone(), Relation::Gt)),
        Sym::Fn(Func::Sign, u) if b.is_int(-1) => Some(((**u).clone(), Relation::Lt)),
        _ => None,
    };
    if let Some((u, rel)) = sign_of(&l, &r).or_else(|| sign_of(&r, &l)) {
        st.push(
            format!(
                "sgn is {} exactly where its inside is {}",
                if rel == Relation::Gt { "1" } else { "−1" },
                if rel == Relation::Gt {
                    "positive"
                } else {
                    "negative"
                }
            ),
            format!("{}{}0", latex(&u), solve::rel_latex(rel)),
        );
        return solve::inequality(u, rel, n(0), v, st);
    }
    let before = st.mark();
    let outcome = solve::solve(l.clone(), r.clone(), v, st, 0);
    let found = match outcome {
        Outcome::All => return Ok((format!("\\text{{every }}{xs}"), None)),
        Outcome::Fail => {
            st.undo(before);
            if let Some(done) = identity_in_x(&l, &r, v, st) {
                return done;
            }
            return Err(format!("Solve couldn't find ${xs}$ here"));
        }
        Outcome::Roots(r) => r,
    };
    // Drop repeats, and answers that don't work in the original equation.
    let k = solve::integer_name(v);
    let checkable = l.names().iter().chain(r.names().iter()).all(|n| n == v);
    let mut roots: Vec<Sym> = Vec::new();
    for root in found {
        let root = match root {
            Sym::Real(x) => Sym::Real(x),
            other => nice(&other),
        };
        let same = |a: &Sym| {
            *a == root
                || (a.is_constant()
                    && root.is_constant()
                    && (a.value() - root.value()).abs() < 1e-9)
        };
        if roots.iter().any(same) {
            continue;
        }
        if checkable && root.is_constant() && !root.has(k) {
            let t = root.value();
            let (a, b) = (l.at(v, t), r.at(v, t));
            let scale = a.abs().max(b.abs()).max(1.0);
            let exact = !matches!(root, Sym::Real(_));
            let tolerance = if exact { 1e-7 } else { 1e-5 };
            if !(a.is_finite() && b.is_finite() && (a - b).abs() <= tolerance * scale) {
                let why = if a.is_finite() && b.is_finite() {
                    "it doesn't work in the original equation"
                } else {
                    "the original equation is undefined there"
                };
                st.push(
                    format!("Check ${xs}={}$: {why}, so drop it", latex(&root)),
                    "",
                );
                continue;
            }
        }
        roots.push(root);
    }
    // Each answer in its simplest form, with the working.
    let mut roots: Vec<Sym> = roots
        .into_iter()
        .map(|root| simplest_root(&root, &xs, st))
        .collect();
    if roots.iter().all(Sym::is_constant) {
        roots.sort_by(|a, b| a.value().total_cmp(&b.value()));
    }
    let restricted = sets::domain_of(v);
    let roots = sets::restrict(roots, v, st);
    if roots.is_empty() {
        if let Some(d) = restricted {
            st.push(format!("So there is no solution with ${}$", d.latex), "");
            return Ok((format!("\\text{{no solution with }}{}", d.latex), None));
        }
        st.push("So there is no real solution", "");
        return Ok(("\\text{no real solution}".into(), None));
    }
    let shown: Vec<String> = roots
        .iter()
        // A root found numerically is only close: ≈, not =.
        .map(|r| match r {
            Sym::Real(_) => format!("{xs}\\approx {}", latex(r)),
            _ => format!("{xs}={}", with_approx(r)),
        })
        .collect();
    let result = shown.join("\\quad\\text{or}\\quad ");
    let general = roots.iter().any(|r| r.has(k));
    if general {
        st.push(format!("So, for any integer ${}$", name(k)), result.clone());
        // The ones in one turn, for a feel of where they are.
        let mut within: Vec<Sym> = Vec::new();
        for r in &roots {
            for j in -8..=8 {
                let s = nice(&r.subs_var(k, &n(j)));
                if s.is_constant() {
                    let t = s.value();
                    let two_pi = 2.0 * std::f64::consts::PI;
                    if t > -1e-12
                        && t < two_pi - 1e-12
                        && !within.iter().any(|w| (w.value() - t).abs() < 1e-9)
                    {
                        within.push(s);
                    }
                }
            }
        }
        within.sort_by(|a, b| a.value().total_cmp(&b.value()));
        if !within.is_empty() {
            let list: Vec<String> = within.iter().map(with_approx).collect();
            st.push(
                "The solutions from $0$ up to $2\\pi$ are".to_owned(),
                format!("{xs}={}", list.join(",\\ ")),
            );
        }
        return Ok((result, None));
    }
    st.push("So", result.clone());
    let answer =
        (roots.iter().all(Sym::is_constant) && !roots.iter().any(|r| r.has("i"))).then(|| {
            let values: Vec<String> = roots.iter().map(latex).collect();
            if values.len() == 1 {
                format!("{}={}", latex(&x), values[0])
            } else {
                format!("{}=\\left[{}\\right]", latex(&x), values.join(","))
            }
        });
    Ok((result, answer))
}
