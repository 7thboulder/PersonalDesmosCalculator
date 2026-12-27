//! Implicit curves.

use super::*;

// ---- Implicit curves -------------------------------------------------------

/// Numbers to try for letters the curve leaves free (n in |xyⁿ| = x² + |y|).
pub(super) const PARAM_TRY: [f64; 2] = [3.0, 2.0];

pub(super) struct Curve {
    pub(super) h: Sym,
    pub(super) params: Vec<String>,
}

impl Curve {
    pub(super) fn at(&self, s: &Sym, x: f64, y: f64, which: usize) -> f64 {
        s.eval(&|nm| match nm {
            "x" => Some(x),
            "y" => Some(y),
            _ if self.params.iter().any(|p| p == nm) => Some(PARAM_TRY[which % PARAM_TRY.len()]),
            _ => None,
        })
    }

    /// Whether `s` is (numerically) zero at the point for the trial values
    /// of the free letters.
    pub(super) fn zero_at(&self, s: &Sym, px: &Sym, py: &Sym) -> bool {
        (0..PARAM_TRY.len()).all(|w| {
            let x = self.at(px, 0.0, 0.0, w);
            let y = self.at(py, 0.0, 0.0, w);
            let val = self.at(s, x, y, w);
            x.is_finite()
                && y.is_finite()
                && val.is_finite()
                && val.abs() < 1e-7 * (1.0 + x.abs() + y.abs())
        })
    }
}

/// A sample of points to compare a curve's equation at, away from the axes.
pub(super) const SAMPLE: [(f64, f64); 8] = [
    (0.37, 1.21),
    (1.43, 0.58),
    (2.11, 1.97),
    (0.83, 2.64),
    (1.77, 0.29),
    (2.9, 1.1),
    (0.51, 0.77),
    (1.2, 3.1),
];

/// Whether the zero set of H is unchanged by (x, y) → swap(x, y): H at the
/// moved point is ±H.
pub(super) fn symmetric(c: &Curve, map: &dyn Fn(f64, f64) -> (f64, f64)) -> bool {
    let quads: [(f64, f64); 4] = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    for sign in [1.0, -1.0] {
        let mut seen = 0;
        let mut ok = true;
        'outer: for (qx, qy) in quads {
            for (a, b) in SAMPLE {
                let (x, y) = (qx * a, qy * b);
                let (u, w) = map(x, y);
                let (p, q) = (c.at(&c.h, x, y, 0), c.at(&c.h, u, w, 0));
                if p.is_finite() && q.is_finite() {
                    seen += 1;
                    if !close(p, sign * q) && (p - sign * q).abs() > 1e-10 {
                        ok = false;
                        break 'outer;
                    }
                }
            }
        }
        if ok && seen >= 6 {
            return true;
        }
    }
    false
}

/// H with each |u| written as u or −u, from u's sign where x, y > 0, when
/// that sign is the same at every sample point there.
pub(super) fn first_quadrant(c: &Curve) -> Option<Sym> {
    let mut ok = true;
    let out = tidy::map(&c.h, &|t| match t {
        Sym::Fn(Func::Abs, u) => {
            let signs: Vec<f64> = SAMPLE
                .iter()
                .flat_map(|(a, b)| (0..PARAM_TRY.len()).map(move |w| (*a, *b, w)))
                .map(|(a, b, w)| c.at(u, a, b, w))
                .collect();
            if signs.iter().all(|y| *y > 0.0) {
                Some((**u).clone())
            } else if signs.iter().all(|y| *y < 0.0) {
                Some(neg((**u).clone()))
            } else {
                None
            }
        }
        _ => None,
    });
    let mut left = false;
    crate::symbolic::trigint::walk(&out, &mut |t| left |= matches!(t, Sym::Fn(Func::Abs, _)));
    if left {
        ok = false;
    }
    (ok && out != c.h).then(|| nice(&out))
}

/// (aᵇ)ᶜ as a^{bc} for a positive number a, and 1/a^b as (1/a)... kept as
/// a^{−b}: the forms letters in exponents leave behind.
pub(super) fn merged_powers(s: &Sym) -> Sym {
    let out = tidy::map(s, &|t| match t {
        Sym::Pow(inner, c) => match inner.as_ref() {
            Sym::Pow(a, b) if a.is_constant() && a.value() > 0.0 => Some(pow(
                (**a).clone(),
                nice(&expand(&mul(vec![(**b).clone(), (**c).clone()]))),
            )),
            _ => None,
        },
        _ => None,
    });
    let out = nice(&out);
    if out != *s {
        merged_powers(&out)
    } else {
        out
    }
}

/// a·wᵖ + b·w^q = 0 for w > 0, with exponents that may hold letters (as
/// y^{2n}/4 − y = 0): w^{p−q} = −b/a, then the (p − q)th root.
pub(super) fn two_powers(e: &Sym, w: &str, st: &mut Steps) -> Option<Vec<Sym>> {
    let e = expand(e);
    let terms = e.terms();
    if terms.len() != 2 {
        return None;
    }
    let split = |t: &Sym| -> Option<(Sym, Sym)> {
        let mut coef = Vec::new();
        let mut power = None;
        for f in t.factors() {
            match &f {
                Sym::Var(x) if x == w && power.is_none() => power = Some(n(1)),
                Sym::Pow(b, p)
                    if matches!(b.as_ref(), Sym::Var(x) if x == w)
                        && !p.has(w)
                        && power.is_none() =>
                {
                    power = Some((**p).clone())
                }
                _ if f.has(w) => return None,
                _ => coef.push(f),
            }
        }
        Some((mul(coef), power.unwrap_or_else(|| n(0))))
    };
    let (a, p) = split(&terms[0])?;
    let (b, q) = split(&terms[1])?;
    // Divide by the simpler power: y, not y^{2n}.
    let ((a, p), (b, q)) = if q.size() > p.size() {
        ((b, q), (a, p))
    } else {
        ((a, p), (b, q))
    };
    let gap = nice(&expand(&sub(p, q.clone())));
    if gap.is_zero() {
        return None;
    }
    let wl = name(w);
    let right = nice(&neg(div(b, a.clone())));
    if !q.is_zero() {
        st.push(
            format!(
                "With ${wl}>0$, divide by ${}$",
                latex(&pow(var(w), q.clone()))
            ),
            format!("{}={}", latex(&pow(var(w), gap.clone())), latex(&right)),
        );
    } else {
        st.push(
            "Move the other term across and divide",
            format!("{}={}", latex(&pow(var(w), gap.clone())), latex(&right)),
        );
    }
    let root = merged_powers(&nice(&pow(right, div(n(1), gap.clone()))));
    st.push(
        format!("Take the ${}$th root", latex(&gap)),
        format!("{wl}={}", latex(&root)),
    );
    Some(vec![root])
}

/// The points where `a` = 0 on the curve `b` = 0: solve `a` for one letter,
/// put it into `b`, solve for the other. None when that can't be done.
pub(super) fn on_curve(
    a: &Sym,
    b: &Sym,
    c: &Curve,
    positive: bool,
    st: &mut Steps,
) -> Option<Vec<(Sym, Sym)>> {
    if !a.has("x") && !a.has("y") {
        return Some(Vec::new());
    }
    for (u, w) in [("x", "y"), ("y", "x")] {
        if !a.has(u) {
            continue;
        }
        let mark = st.mark();
        let mut quiet = Steps::quiet();
        let Outcome::Roots(gs) = solve::solve(a.clone(), n(0), u, &mut quiet, 0) else {
            continue;
        };
        st.push(
            format!("From ${}=0$", latex(a)),
            gs.iter()
                .map(|g| format!("{}={}", name(u), latex(g)))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad "),
        );
        let mut out = Vec::new();
        let mut failed = false;
        for g in &gs {
            let put = nice(&expand(&b.subs_var(u, g)));
            st.push(
                format!("Put ${}={}$ into the curve", name(u), latex(g)),
                format!("{}=0", latex(&put)),
            );
            if !put.has(w) {
                // Every point of the line, or none of it.
                if put.is_zero() {
                    failed = true;
                }
                continue;
            }
            let mut quiet = Steps::quiet();
            let found = match solve::solve(put.clone(), n(0), w, &mut quiet, 0) {
                Outcome::Roots(ws) => {
                    // Again with the working shown.
                    let _ = solve::solve(put.clone(), n(0), w, st, 0);
                    Some(ws)
                }
                _ if positive => two_powers(&put, w, st),
                _ => None,
            };
            match found {
                Some(ws) => {
                    for r in ws {
                        let ur = merged_powers(&tidy_value(&g.subs_var(w, &r)));
                        let (px, py) = if u == "x" { (ur, r) } else { (r, ur) };
                        if c.zero_at(a, &px, &py)
                            && c.zero_at(b, &px, &py)
                            && !out.iter().any(|(p, q): &(Sym, Sym)| p == &px && q == &py)
                        {
                            out.push((px, py));
                        }
                    }
                }
                _ => failed = true,
            }
        }
        if !failed {
            return Some(out);
        }
        st.undo(mark);
    }
    if c.params.is_empty() {
        let found = crate::symbolic::vecalc::roots_of(
            &[a.clone(), b.clone()],
            &["x".to_owned(), "y".to_owned()],
            &[],
        );
        st.push(
            "Solve couldn't separate the letters, so the points were found numerically",
            found
                .iter()
                .map(|p| point(&p[0], &p[1]))
                .collect::<Vec<_>>()
                .join(",\\ "),
        );
        return Some(
            found
                .into_iter()
                .map(|p| (p[0].clone(), p[1].clone()))
                .collect(),
        );
    }
    None
}

/// Analyzes the implicit curve l = r in x and y.
pub(crate) fn implicit(
    l: &Sym,
    r: &Sym,
    others: &[String],
    st: &mut Steps,
) -> Result<Vec<SummaryLine>, String> {
    let mut h = nice(&sub(l.clone(), r.clone()));
    let mut put_in = Vec::new();
    for (nm, val, shown) in slider_values(others) {
        if nm != "x" && nm != "y" && h.has(&nm) {
            h = h.subs_var(&nm, &val);
            put_in.push(format!("${}={shown}$", name(&nm)));
        }
    }
    let h = nice(&h);
    if !put_in.is_empty() {
        st.push(
            format!("Put in {} from the graph", put_in.join(", ")),
            format!("{}=0", latex(&h)),
        );
    } else {
        st.push("Move everything to one side", format!("{}=0", latex(&h)));
    }
    let params: Vec<String> = h
        .names()
        .into_iter()
        .filter(|nm| nm != "x" && nm != "y" && !is_constant_name(nm))
        .collect();
    if !h.has("x") || !h.has("y") {
        return Err("Curve analysis of an equation needs both $x$ and $y$ in it".into());
    }
    let c = Curve {
        h: h.clone(),
        params: params.clone(),
    };
    let mut lines = Vec::new();
    if !params.is_empty() {
        let shown: Vec<String> = params.iter().map(|p| name(p)).collect();
        st.push(
            format!(
                "${}$ has no value, so the answers keep it as a letter",
                shown.join(",\\ ")
            ),
            "",
        );
    }

    heading(st, "Symmetry");
    let about_y = symmetric(&c, &|x, y| (-x, y));
    let about_x = symmetric(&c, &|x, y| (x, -y));
    let origin = symmetric(&c, &|x, y| (-x, -y));
    let diagonal = symmetric(&c, &|x, y| (y, x));
    let mut sym_parts = Vec::new();
    if about_y {
        st.push(
            "Putting in $-x$ for $x$ leaves the equation the same: symmetric about the $y$ axis",
            "",
        );
        sym_parts.push("y\\ \\text{axis}");
    }
    if about_x {
        st.push(
            "Putting in $-y$ for $y$ leaves it the same: symmetric about the $x$ axis",
            "",
        );
        sym_parts.push("x\\ \\text{axis}");
    }
    if origin {
        st.push(
            "Putting in $-x$ and $-y$ leaves it the same: symmetric about the origin",
            "",
        );
        sym_parts.push("\\text{the origin}");
    }
    if diagonal {
        st.push(
            "Swapping $x$ and $y$ leaves it the same: symmetric about $y=x$",
            "",
        );
        sym_parts.push("y=x");
    }
    if sym_parts.is_empty() {
        st.push(
            "Putting in $-x$, $-y$ or swapping them changes the equation: no symmetry",
            "",
        );
    }
    lines.push(line(
        "Symmetry",
        if sym_parts.is_empty() {
            "\\text{none}".to_owned()
        } else {
            format!("\\text{{about}}\\ {}", sym_parts.join(",\\ "))
        },
        None,
    ));

    heading(st, "Intercepts");
    for (u, w, label) in [("x", "y", "x-intercepts"), ("y", "x", "y-intercepts")] {
        let on_axis = nice(&expand(&h.subs_var(w, &n(0))));
        st.push(
            format!("Put ${w}=0$ and solve for ${u}$"),
            format!("{}=0", latex(&on_axis)),
        );
        let found = if on_axis.has(u) {
            match solve::solve(on_axis.clone(), n(0), u, st, 0) {
                Outcome::Roots(rs) => Some(rs),
                _ => None,
            }
        } else if on_axis.is_zero() {
            None
        } else {
            Some(Vec::new())
        };
        let (shown, row) = match found {
            Some(rs) if rs.is_empty() => ("\\text{none}".to_owned(), None),
            Some(rs) => {
                let pts: Vec<(Sym, Sym)> = rs
                    .iter()
                    .map(|r| {
                        if u == "x" {
                            (r.clone(), n(0))
                        } else {
                            (n(0), r.clone())
                        }
                    })
                    .collect();
                (
                    pts.iter()
                        .map(|(a, b)| point(a, b))
                        .collect::<Vec<_>>()
                        .join(",\\ "),
                    points_row(&pts),
                )
            }
            None => ("\\text{not found exactly}".to_owned(), None),
        };
        lines.push(line(label, shown, row));
    }

    heading(st, "Slope");
    st.push("Differentiate both sides in $x$, with $y$ a function of $x$: $F_{x}+F_{y}\\frac{dy}{dx}=0$", "");
    let hx = nice(&partial_derivative(&h, &["x".to_owned()], st)?);
    let hy = nice(&partial_derivative(&h, &["y".to_owned()], st)?);
    let slope = nice(&neg(div(hx.clone(), hy.clone())));
    let slope_l = format!(
        "\\frac{{dy}}{{dx}}=-\\frac{{F_{{x}}}}{{F_{{y}}}}={}",
        latex(&slope)
    );
    st.push("So", slope_l.clone());
    let slope_line = lines.len();
    lines.push(line(
        "Slope",
        format!("\\frac{{dy}}{{dx}}={}", latex(&slope)),
        None,
    ));

    // Where the curve is symmetric about both axes and has |…|: one
    // quadrant is enough, the rest by reflection.
    let quadrant = if (about_x && about_y) || ((about_x || about_y) && origin) {
        first_quadrant(&c)
    } else {
        None
    };
    let (work, mirror) = match &quadrant {
        Some(q) => {
            st.push(
                "By the symmetry, work where $x>0$ and $y>0$, where each $|\\ldots|$ has one sign",
                format!("{}=0", latex(q)),
            );
            (q.clone(), true)
        }
        None => (h.clone(), false),
    };
    let wc = Curve {
        h: work.clone(),
        params: params.clone(),
    };
    if mirror {
        let qx = nice(&diff::derivative(&work, "x"));
        let qy = nice(&diff::derivative(&work, "y"));
        let s1 = nice(&neg(div(qx, qy)));
        st.push(
            "There the slope is",
            format!("\\frac{{dy}}{{dx}}={}", latex(&s1)),
        );
        lines[slope_line] = line(
            "Slope where x, y > 0",
            format!("\\frac{{dy}}{{dx}}={}", latex(&s1)),
            None,
        );
    }
    let (wx, wy) = if mirror {
        (
            nice(&diff::derivative(&work, "x")),
            nice(&diff::derivative(&work, "y")),
        )
    } else {
        (hx.clone(), hy.clone())
    };
    let mirrored = |ps: Vec<(Sym, Sym)>| -> Vec<(Sym, Sym)> {
        if !mirror {
            return ps;
        }
        let mut out = Vec::new();
        for (a, b) in ps {
            let positive = (0..PARAM_TRY.len())
                .all(|w| wc.at(&a, 0.0, 0.0, w) > 1e-12 && wc.at(&b, 0.0, 0.0, w) > 1e-12);
            if !positive {
                continue;
            }
            for (sx, sy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                let p = (
                    nice(&mul(vec![n(sx), a.clone()])),
                    nice(&mul(vec![n(sy), b.clone()])),
                );
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out
    };
    let mut tangents =
        |title: &str, label: &str, a: &Sym, other: &Sym, st: &mut Steps| -> Vec<(Sym, Sym)> {
            heading(st, title);
            let which = if label.starts_with("Horizontal") {
                "F_{x}"
            } else {
                "F_{y}"
            };
            st.push(
                format!("Solve ${which}=0$ together with the curve's equation"),
                format!("{}=0,\\ {}=0", latex(a), latex(&work)),
            );
            match on_curve(a, &work, &wc, mirror, st) {
                Some(ps) => {
                    let kept: Vec<(Sym, Sym)> = ps
                        .into_iter()
                        .filter(|(px, py)| !wc.zero_at(other, px, py))
                        .collect();
                    let quarter = kept.clone();
                    let all = mirrored(kept);
                    let shown = if all.is_empty() {
                        "\\text{none}".to_owned()
                    } else if mirror {
                        // (±a, ±b): one point in each quadrant.
                        quarter
                            .iter()
                            .filter(|(a, b)| all.contains(&(a.clone(), b.clone())))
                            .map(|(a, b)| {
                                format!("\\left(\\pm {},\\pm {}\\right)", latex(a), latex(b))
                            })
                            .collect::<Vec<_>>()
                            .join(",\\ ")
                    } else {
                        all.iter()
                            .map(|(a, b)| point(a, b))
                            .collect::<Vec<_>>()
                            .join(",\\ ")
                    };
                    if mirror && !all.is_empty() {
                        st.push("Reflect into the other quadrants", shown.clone());
                    }
                    lines.push(line(label, shown, points_row(&all)));
                    all
                }
                None => {
                    st.push("Solve couldn't solve these together", "");
                    lines.push(line(label, "\\text{not found exactly}", None));
                    Vec::new()
                }
            }
        };
    let flat = tangents("Horizontal tangents", "Horizontal tangents", &wx, &wy, st);
    let _ = tangents("Vertical tangents", "Vertical tangents", &wy, &wx, st);
    // Highest and lowest points: y'' = −F_xx/F_y where F_x = 0.
    if params.is_empty() && !flat.is_empty() && !mirror {
        let hxx = nice(&diff::derivative(&hx, "x"));
        let mut tops = Vec::new();
        let mut bottoms = Vec::new();
        for (a, b) in &flat {
            let (xv, yv) = (a.value(), b.value());
            let y2 = -c.at(&hxx, xv, yv, 0) / c.at(&hy, xv, yv, 0);
            if y2 < -1e-12 {
                tops.push(point(a, b));
            } else if y2 > 1e-12 {
                bottoms.push(point(a, b));
            }
        }
        if !tops.is_empty() || !bottoms.is_empty() {
            st.push(
                "Where $F_{x}=0$, $\\frac{d^{2}y}{dx^{2}}=-\\frac{F_{xx}}{F_{y}}$: negative is a local top of the curve, positive a local bottom",
                format!("F_{{xx}}={}", latex(&hxx)),
            );
        }
        if !tops.is_empty() {
            lines.push(line("Local tops", tops.join(",\\ "), None));
        }
        if !bottoms.is_empty() {
            lines.push(line("Local bottoms", bottoms.join(",\\ "), None));
        }
    }
    // Both zero: where the curve crosses itself or has a cusp.
    if !mirror {
        let mut quiet = Steps::quiet();
        if let Some(ps) = on_curve(&hx, &h, &c, false, &mut quiet) {
            let sing: Vec<(Sym, Sym)> = ps
                .into_iter()
                .filter(|(px, py)| c.zero_at(&hy, px, py))
                .collect();
            if !sing.is_empty() {
                let shown = sing
                    .iter()
                    .map(|(a, b)| point(a, b))
                    .collect::<Vec<_>>()
                    .join(",\\ ");
                heading(st, "Singular points");
                st.push("$F_{x}$ and $F_{y}$ are both zero there: the curve crosses itself, has a cusp or an isolated point", shown.clone());
                lines.push(line("Singular points", shown, points_row(&sing)));
            }
        }
    }
    Ok(lines)
}
