//! Equations with Re, Im, conjugates and moduli.

use super::*;

// ---- Equations with Re, Im, conjugates and moduli ---------------------------

/// Writes v = x + iy, splits the equation into real and imaginary parts
/// and solves the two real equations.
pub(super) fn by_parts(l: &Expr, r: &Expr, v: &str, defs: &Defs, st: &mut Steps) -> Done {
    let mut used = expr_names(l);
    used.extend(expr_names(r));
    let (xn, yn) = part_names(v, &used);
    let with = split_expr(&xn, &yn);
    let (xs, ys, vs) = (name(&xn), name(&yn), name(v));
    st.push(
        format!("Write ${vs}={xs}+i{ys}$ with ${xs}$ and ${ys}$ real"),
        format!("\\overline{{{vs}}}={xs}-i{ys},\\quad |{vs}|=\\sqrt{{{xs}^2+{ys}^2}}"),
    );
    crate::symbolic::convert::take_notes();
    let ls = to_sym(&replace_var(l, v, &with), defs)?;
    let rs = to_sym(&replace_var(r, v, &with), defs)?;
    crate::symbolic::convert::take_notes();
    let d = sub(ls, rs);
    let (p, q) =
        cparts(&d, false).ok_or("Solve can't split this equation into real and imaginary parts")?;
    let (p, q) = (nice(&p), nice(&q));
    st.push(
        "The real parts and the imaginary parts must each agree",
        format!("{}=0,\\quad {}=0", latex(&p), latex(&q)),
    );
    let points = real_system(&p, &q, &xn, &yn, st)?;
    match points {
        System::Points(list) => {
            let mut kept = Vec::new();
            for (a, b) in list {
                let z = rect(&a, &b);
                if !kept.iter().any(|k| tidy_same(k, &z)) {
                    kept.push(z);
                }
            }
            if kept.is_empty() {
                return Ok((format!("\\text{{no complex }}{vs}\\text{{ works}}"), None));
            }
            let shown: Vec<String> = kept
                .iter()
                .map(|s| match number_parts(s) {
                    Some((a, b)) => format!("{vs}={}", show_number(&a, &b)),
                    None => format!("{vs}={}", latex(s)),
                })
                .collect();
            let answer = (kept.len() == 1).then(|| format!("{vs}={}", latex(&kept[0])));
            Ok((shown.join("\\quad\\text{or}\\quad "), answer))
        }
        System::Curve(eq) => Ok((
            format!("\\text{{every }}{vs}={xs}+i{ys}\\text{{ with }}{eq}"),
            None,
        )),
        System::Every => Ok((format!("\\text{{every complex }}{vs}"), None)),
    }
}

pub(super) enum System {
    Points(Vec<(Sym, Sym)>),
    /// The answers make a curve, shown as its equation.
    Curve(String),
    Every,
}

pub(super) fn identically_zero(s: &Sym, x: &str, y: &str) -> bool {
    if s.is_zero() {
        return true;
    }
    for (a, b) in [(0.37, 1.21), (-1.3, 0.77), (2.2, -0.45), (0.1, 0.2)] {
        let c = ceval(s, &|nm| {
            if nm == x {
                Some(C::real(a))
            } else if nm == y {
                Some(C::real(b))
            } else {
                None
            }
        });
        if !(c.abs() < 1e-9) {
            return false;
        }
    }
    true
}

/// Real solutions of one equation in one letter.
pub(super) fn real_roots(e: &Sym, v: &str, st: &mut Steps) -> Option<Vec<Sym>> {
    match crate::symbolic::solve::solve(e.clone(), n(0), v, st, 0) {
        crate::symbolic::solve::Outcome::Roots(r) => Some(
            r.into_iter()
                .filter(|s| !s.has("i") && !s.has("k"))
                .collect(),
        ),
        _ => None,
    }
}

/// The factors of a product that hold letters, or the whole thing.
pub(super) fn cases(e: &Sym) -> Vec<Sym> {
    let common = crate::symbolic::solve::common_factor(e);
    let mut out = Vec::new();
    if !common.is_one() && !common.is_constant() {
        out.push(common.clone());
        out.push(nice(&div(e.clone(), common)));
        return out;
    }
    match e {
        Sym::Mul(xs) => xs.iter().filter(|f| !f.is_constant()).cloned().collect(),
        _ => vec![e.clone()],
    }
}

/// Solves p = 0, q = 0 for real x, y.
pub(super) fn real_system(
    p: &Sym,
    q: &Sym,
    x: &str,
    y: &str,
    st: &mut Steps,
) -> Result<System, String> {
    let (pz, qz) = (identically_zero(p, x, y), identically_zero(q, x, y));
    let never = |e: &Sym| !e.has(x) && !e.has(y) && !identically_zero(e, x, y);
    if never(p) || never(q) {
        st.push("One equation can never hold", String::new());
        return Ok(System::Points(Vec::new()));
    }
    if pz && qz {
        return Ok(System::Every);
    }
    if pz || qz {
        let e = if pz { q } else { p };
        return Ok(System::Curve(format!("{}=0", latex(e))));
    }
    let mut quiet = Steps::quiet();
    // Factor by factor of one equation, each giving one letter.
    for (a, b) in [(p, q), (q, p)] {
        let mut points = Vec::new();
        let mut ok = true;
        for g in cases(a) {
            let has = (g.has(x), g.has(y));
            let (one, other) = match has {
                (true, false) => (x, y),
                (false, true) => (y, x),
                _ => {
                    ok = false;
                    break;
                }
            };
            let Some(values) = real_roots(&g, one, &mut quiet) else {
                ok = false;
                break;
            };
            for val in values {
                let rest = nice(&b.subs_var(one, &val));
                if identically_zero(&rest, x, y) {
                    return Ok(System::Curve(format!("{}={}", name(one), latex(&val))));
                }
                let Some(others) = real_roots(&rest, other, &mut quiet) else {
                    ok = false;
                    break;
                };
                for o in others {
                    let (xv, yv) = if one == x {
                        (val.clone(), o)
                    } else {
                        (o, val.clone())
                    };
                    points.push((nice(&xv), nice(&yv)));
                }
            }
        }
        if ok {
            st.push(
                format!(
                    "Solve the two real equations for ${}$ and ${}$",
                    name(x),
                    name(y)
                ),
                points
                    .iter()
                    .map(|(a, b)| format!("({},{})", latex(a), latex(b)))
                    .collect::<Vec<_>>()
                    .join(",\\quad "),
            );
            return Ok(System::Points(points));
        }
    }
    // Both linear: Cramer's rule.
    let lin = |e: &Sym| -> Option<(Sym, Sym, Sym)> {
        let e = expand(e);
        let cx = poly::coeffs(&e, x)?;
        if cx.len() > 2 {
            return None;
        }
        let rest = cx[0].clone();
        let ax = cx.get(1).cloned().unwrap_or(n(0));
        let cy = poly::coeffs(&rest, y)?;
        if cy.len() > 2 || ax.has(y) {
            return None;
        }
        Some((ax, cy.get(1).cloned().unwrap_or(n(0)), cy[0].clone()))
    };
    if let (Some((a, b, c)), Some((d, e, f))) = (lin(p), lin(q)) {
        let det = nice(&sub(mul2(a.clone(), e.clone()), mul2(b.clone(), d.clone())));
        if !det.is_zero() {
            let xv = nice(&div(
                sub(mul2(b.clone(), f.clone()), mul2(e, c.clone())),
                det.clone(),
            ));
            let yv = nice(&div(sub(mul2(d, c), mul2(a, f)), det));
            st.push(
                "Both are linear: solve them together",
                format!(
                    "{}={},\\quad {}={}",
                    name(x),
                    latex(&xv),
                    name(y),
                    latex(&yv)
                ),
            );
            return Ok(System::Points(vec![(xv, yv)]));
        }
    }
    // One letter from one equation, put into the other.
    for (a, b) in [(p, q), (q, p)] {
        for (one, other) in [(y, x), (x, y)] {
            if crate::symbolic::solve::occurrences(a, one) != 1 {
                continue;
            }
            let Some(values) = real_roots(a, one, &mut quiet) else {
                continue;
            };
            let mut points = Vec::new();
            for val in values {
                let rest = nice(&b.subs_var(one, &val));
                let Some(others) = real_roots(&rest, other, &mut quiet) else {
                    continue;
                };
                for o in others {
                    let back = nice(&val.subs_var(other, &o));
                    let (xv, yv) = if one == x { (back, o) } else { (o, back) };
                    points.push((nice(&xv), nice(&yv)));
                }
            }
            if !points.is_empty() {
                st.push(
                    format!("Solve one for ${}$ and put it into the other", name(one)),
                    points
                        .iter()
                        .map(|(a, b)| format!("({},{})", latex(a), latex(b)))
                        .collect::<Vec<_>>()
                        .join(",\\quad "),
                );
                return Ok(System::Points(points));
            }
        }
    }
    Err("Solve couldn't solve the real and imaginary parts together".into())
}
