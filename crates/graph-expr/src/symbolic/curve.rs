//! Curve analysis: everything a calculus course asks about the graph of a
//! function, worked out in one go. Domain and range, intercepts, symmetry
//! and period, where it increases and decreases, its local and absolute
//! extrema, concavity and inflection points, and its asymptotes and holes.
//! Implicit curves F(x, y) = G(x, y) get their symmetry, intercepts, dy/dx
//! and the points with horizontal and vertical tangents.
//!
//! The working goes in the steps under headings (notes that start with
//! [`HEADING`]); the findings come back as summary lines, each with a row
//! the graph can draw when there is one.

use super::extrema::{sampled_range, tidy_value};
use super::latex::{latex, name};
use super::limits::{worked_end, End};
use super::solve::{self, integer_name, Outcome};
use super::sym::*;
use super::{diff, nice, partial_derivative, poly, simplify_first, tidy, Steps, SummaryLine};
mod domain;
mod implicit_curves;
mod range;
pub(super) use domain::undefined_points;
use domain::*;
pub(crate) use implicit_curves::implicit;
use range::*;

/// How far from 0 the intervals of an oscillating derivative are listed.
const NEAR: f64 = 12.0;

/// A step note starting with this is a section heading.
pub const HEADING: &str = "§ ";

/// Decimals cut to 6 significant figures, for reading: the rows keep them
/// in full.
pub(crate) fn short_decimals(latex: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = latex.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let starts = c.is_ascii_digit()
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric() && chars[i - 1] != '.');
        if starts {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                j += 1;
            }
            let num: String = chars[i..j].iter().collect();
            let digits = num.chars().filter(|d| d.is_ascii_digit()).count();
            if num.contains('.') && digits > 6 {
                if let Ok(v) = num.parse::<f64>() {
                    let shown = format!(
                        "{:.*}",
                        (5 - v.abs().log10().floor().max(0.0) as i32).max(0) as usize,
                        v
                    );
                    let shown = shown.trim_end_matches('0').trim_end_matches('.').to_owned();
                    out.push_str(&shown);
                    i = j;
                    continue;
                }
            }
            out.push_str(&num);
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn heading(st: &mut Steps, title: &str) {
    st.push(format!("{HEADING}{title}"), "");
}

fn line(label: &str, latex: impl Into<String>, row: Option<String>) -> SummaryLine {
    SummaryLine {
        label: label.into(),
        latex: latex.into(),
        row,
    }
}

fn point(a: &Sym, b: &Sym) -> String {
    format!("\\left({},{}\\right)", latex(a), latex(b))
}

fn points_row(ps: &[(Sym, Sym)]) -> Option<String> {
    if ps.is_empty()
        || ps.iter().any(|(a, b)| {
            a.names().iter().any(|n| !is_constant_name(n))
                || b.names().iter().any(|n| !is_constant_name(n))
        })
    {
        return None;
    }
    if ps.len() == 1 {
        return Some(point(&ps[0].0, &ps[0].1));
    }
    Some(format!(
        "\\left[{}\\right]",
        ps.iter()
            .map(|(a, b)| point(a, b))
            .collect::<Vec<_>>()
            .join(",")
    ))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn sign_of(y: f64) -> Option<i8> {
    if !y.is_finite() {
        None
    } else if y.abs() < 1e-12 {
        Some(0)
    } else if y > 0.0 {
        Some(1)
    } else {
        Some(-1)
    }
}

// ---- The analysis --------------------------------------------------------

/// The slider values other rows give (a = 2), to put into the function.
pub(crate) fn slider_values(others: &[String]) -> Vec<(String, Sym, String)> {
    use crate::ast::{Expr, Relation, Statement};
    let defs = super::convert::Defs::from_rows(&[]);
    let mut out = Vec::new();
    for o in others {
        if let Ok(Statement::Relation(Expr::Var(nm), Relation::Eq, value)) = crate::parse(o) {
            if value.as_literal().is_some() {
                if let Ok(val) = super::convert::to_sym(&value, &defs) {
                    let shown = o
                        .split_once('=')
                        .map(|(_, r)| r.trim().to_owned())
                        .unwrap_or_default();
                    out.push((nm, val, shown));
                }
            }
        }
    }
    out
}

/// f over one fraction bar, top and bottom multiplied out: the form the
/// limit working at ∞ reads best.
fn one_fraction(s: &Sym) -> Sym {
    let (a, b) = num_den(&together(s));
    div(expand(&a), expand(&b))
}

/// A one-sided limit the engine only had a rough number for, settled by
/// closing in: f at c ± 10⁻⁴, 10⁻⁶, … 10⁻¹². A value that keeps shrinking
/// towards 0 (as √x ln x at 0⁺) is 0; one that stops moving is that value,
/// made exact where a simple value fits.
fn settle(f: &Sym, v: &str, c: f64, side: i8) -> Option<Sym> {
    let ys: Vec<f64> = (2..=6)
        .map(|k| {
            f.at(
                v,
                c + f64::from(side) * 10f64.powi(-2 * k) * (1.0 + c.abs()),
            )
        })
        .collect();
    if ys.iter().any(|y| !y.is_finite()) {
        return None;
    }
    let shrinking = ys.windows(2).all(|w| w[1].abs() < 0.6 * w[0].abs()) && ys[4].abs() < 1e-4;
    if shrinking {
        return Some(n(0));
    }
    let last = ys[4];
    if (ys[4] - ys[3]).abs() < 1e-6 * (1.0 + last.abs()) {
        return Some(super::recognize(last).unwrap_or_else(|| num_f64(last)));
    }
    None
}

/// Whether f is a straight line mx + b (then it is its own asymptote,
/// which isn't worth saying).
fn is_line(f: &Sym, v: &str) -> bool {
    poly::coeffs(&expand(f), v).is_some_and(|c| c.len() <= 2 && c.iter().all(|t| t.is_constant()))
}

/// The value of f at an exact point.
fn value_at(f: &Sym, v: &str, at: &Sym) -> Sym {
    tidy_value(&f.subs_var(v, at))
}

/// Analyzes y = f(v). The working goes into `st`, the findings into the
/// summary lines.
pub(crate) fn explicit(
    f: &Sym,
    v: &str,
    fname: &str,
    others: &[String],
    st: &mut Steps,
) -> Result<Vec<SummaryLine>, String> {
    let x = name(v);
    let fl = name(fname);
    let mut f = f.clone();
    // Letters with slider values: the curve on the graph.
    let sliders = slider_values(others);
    let mut put_in = Vec::new();
    for (nm, val, shown) in &sliders {
        if nm != v && f.has(nm) {
            f = f.subs_var(nm, val);
            put_in.push(format!("${}={shown}$", name(nm)));
        }
    }
    if !put_in.is_empty() {
        st.push(
            format!("Put in {} from the graph", put_in.join(", ")),
            format!("{fl}\\left({x}\\right)={}", latex(&f)),
        );
    }
    let others_letters: Vec<String> = f
        .names()
        .into_iter()
        .filter(|nm| nm != v && !is_constant_name(nm))
        .collect();
    if let Some(a) = others_letters.first() {
        return Err(format!(
            "Curve analysis needs a number for ${}$: add a slider for it, or analyze an implicit curve instead",
            name(a)
        ));
    }
    if !f.has(v) {
        return Err(format!(
            "${fl}$ is constant: its graph is a horizontal line"
        ));
    }
    // The domain comes from the function as typed: (x² − 4)/(x − 2) is
    // undefined at 2 even though it simplifies to x + 2.
    let typed = f.clone();
    let f = simplify_first(&f, "function", st);
    let fx = format!("{fl}\\left({x}\\right)");
    let mut lines: Vec<SummaryLine> = Vec::new();

    // Period: then everything is worked out over one period.
    let p = period(&f, v);
    let frame = Frame {
        period: p.clone().map(|p| {
            let pv = p.value();
            (p, pv)
        }),
        start: 0.0,
        partial: std::cell::Cell::new(false),
    };

    // -- Domain
    heading(st, "Domain");
    let mut conds = Vec::new();
    let mut unsure = false;
    conditions(&typed, v, &mut conds, &mut unsure);
    let mut roots = Vec::new();
    let mut scanned = unsure;
    if conds.is_empty() && !unsure {
        st.push(
            format!("Nothing in ${fx}$ can be undefined, so it is defined for every ${x}$"),
            "",
        );
    }
    for c in &conds {
        let mut quiet = Steps::quiet();
        match roots_of(&c.u, v, &mut quiet) {
            Some(r) => {
                let shown = match c.need {
                    Need::NonZero if r.is_empty() => {
                        format!("{}\\ne 0\\ \\text{{for every}}\\ {x}", latex(&c.u))
                    }
                    Need::NonZero => format!(
                        "{}\\ne 0\\Rightarrow {}",
                        latex(&c.u),
                        r.iter()
                            .map(|a| format!("{x}\\ne {}", latex(a)))
                            .collect::<Vec<_>>()
                            .join(",\\ ")
                    ),
                    _ => {
                        let rel = if c.need == Need::Positive {
                            crate::ast::Relation::Gt
                        } else {
                            crate::ast::Relation::Ge
                        };
                        match solve::inequality(c.u.clone(), rel, n(0), v, &mut Steps::quiet()) {
                            Ok((res, _)) => format!("{}\\Rightarrow {res}", c.shown()),
                            Err(_) => c.shown(),
                        }
                    }
                };
                st.push(c.why.clone(), shown);
                roots.extend(r);
            }
            None => {
                st.push(c.why.clone(), c.shown());
                scanned = true;
            }
        }
    }
    let mut cuts = frame.cuts_of(&roots, v);
    if scanned {
        let found = scanned_edges(&typed, v, &frame);
        let extra = frame.cuts_of(&found, v);
        let before = cuts.len();
        for c in extra {
            if !cuts.iter().any(|d| close(d.x, c.x)) {
                cuts.push(c);
            }
        }
        cuts.sort_by(|a, b| a.x.total_cmp(&b.x));
        if cuts.len() > before {
            st.push(
                "Some of these can't be solved exactly here, so their edges were found numerically",
                cuts.iter()
                    .map(|c| format!("{x}={}", latex(&c.at)))
                    .collect::<Vec<_>>()
                    .join(",\\ "),
            );
        }
    }
    let dom = Domain {
        conds: conds.clone(),
        cuts: cuts.clone(),
        f: typed.clone(),
        v: v.to_owned(),
    };
    let spans = frame.spans(&dom.cuts);
    let in_span: Vec<Option<i8>> = spans
        .iter()
        .map(|s| Some(dom.has(test_point(*s)) as i8))
        .collect();
    let in_cut: Vec<bool> = dom.cuts.iter().map(|c| dom.has_cut(c)).collect();
    if in_span.iter().all(|s| *s == Some(0)) && !in_cut.iter().any(|c| *c) {
        return Err(format!("${fx}$ isn't defined for any real ${x}$"));
    }
    let pieces = runs(&frame, &dom.cuts, &in_span, 1, &|j| in_cut[j]);
    let isolated: Vec<usize> = (0..dom.cuts.len())
        .filter(|&j| {
            let (l, r) = frame.sides(&dom.cuts, j);
            in_cut[j] && in_span[l] == Some(0) && in_span[r] == Some(0)
        })
        .collect();
    let domain_latex = if in_span.iter().all(|s| *s == Some(1)) && !in_cut.contains(&false) {
        "\\left(-\\infty,\\infty\\right)".to_owned()
    } else if in_span.iter().all(|s| *s == Some(1)) {
        let excluded: Vec<Sym> = dom
            .cuts
            .iter()
            .zip(&in_cut)
            .filter(|(_, i)| !**i)
            .map(|(c, _)| c.at.clone())
            .collect();
        let out: Vec<String> = spread(&frame, &excluded, v)
            .iter()
            .map(|a| format!("{x}\\ne {}", latex(a)))
            .collect();
        every_k(&frame, v, out.join(",\\ "))
    } else {
        let mut parts: Vec<String> = pieces
            .iter()
            .map(|r| {
                let closed = (
                    r.lo_cut.is_some_and(|j| in_cut[j]),
                    r.hi_cut.is_some_and(|j| in_cut[j]),
                );
                interval_latex(&frame, r, closed, v)
            })
            .collect();
        for j in &isolated {
            parts.push(format!(
                "\\left\\{{{}\\right\\}}",
                latex(&repeating(&frame, &dom.cuts[*j].at, v))
            ));
        }
        every_k(&frame, v, union(parts))
    };
    st.push("So the domain is", domain_latex.clone());
    lines.push(line("Domain", domain_latex, None));
    if let Some(p) = &p {
        lines.push(line("Period", latex(p), None));
    }

    // -- Symmetry
    heading(st, "Symmetry");
    let mirrored = nice(&f.subs_var(v, &neg(var(v))));
    let samples = [0.37, 0.81, 1.29, 1.93, 2.47, 3.11, 4.6, 0.11];
    let compare = |sign: f64| {
        let mut seen = 0;
        for t in samples {
            let (a, b) = (f.at(v, -t), f.at(v, t));
            if a.is_finite() && b.is_finite() {
                seen += 1;
                if !close(a, sign * b) && (a - sign * b).abs() > 1e-10 {
                    return false;
                }
            }
        }
        seen >= 3
    };
    let symmetry = if compare(1.0) {
        st.push(
            format!("Put in $-{x}$: it gives ${fx}$ back, so ${fl}$ is even"),
            format!("{fl}\\left(-{x}\\right)={}={fx}", latex(&mirrored)),
        );
        Some("\\text{even (symmetric about the}\\ y\\ \\text{axis)}")
    } else if compare(-1.0) {
        st.push(
            format!("Put in $-{x}$: it gives $-{fx}$, so ${fl}$ is odd"),
            format!("{fl}\\left(-{x}\\right)={}=-{fx}", latex(&mirrored)),
        );
        Some("\\text{odd (symmetric about the origin)}")
    } else {
        st.push(
            format!("Put in $-{x}$: it is neither ${fx}$ nor $-{fx}$"),
            format!("{fl}\\left(-{x}\\right)={}", latex(&mirrored)),
        );
        None
    };
    lines.push(line(
        "Symmetry",
        symmetry.unwrap_or("\\text{neither even nor odd}"),
        None,
    ));

    // -- Intercepts
    heading(st, "Intercepts");
    let zero = Cut { at: n(0), x: 0.0 };
    let zero_in = if dom.cuts.iter().any(|c| c.x.abs() < 1e-12) {
        dom.has_cut(&zero)
    } else {
        dom.has(0.0)
    };
    if zero_in {
        let y0 = value_at(&f, v, &n(0));
        st.push(
            format!("Put in ${x}=0$ for the ${}$ intercept", "y"),
            format!("{fl}\\left(0\\right)={}", latex(&y0)),
        );
        lines.push(line(
            "y-intercept",
            point(&n(0), &y0),
            Some(point(&n(0), &y0)),
        ));
    } else {
        st.push(
            format!("${x}=0$ isn't in the domain, so there is no $y$ intercept"),
            "",
        );
        lines.push(line("y-intercept", "\\text{none}", None));
    }
    st.push(
        format!("Solve ${fx}=0$ for the ${x}$ intercepts"),
        format!("{}=0", latex(&f)),
    );
    let mark = st.mark();
    match roots_of(&f, v, st) {
        Some(r) if frame.period.is_none() && r.iter().any(|a| a.has(integer_name(v))) => {
            // Infinitely many zeros of a function that doesn't repeat, as
            // sin x / x: the family, less the members that aren't zeros.
            let k = integer_name(v);
            let mut shown = Vec::new();
            for a in &r {
                if !a.has(k) {
                    let c = Cut {
                        at: a.clone(),
                        x: a.value(),
                    };
                    if dom.has_cut(&c) && f.at(v, c.x).abs() < 1e-7 {
                        shown.push(format!("{x}={}", latex(a)));
                    }
                    continue;
                }
                let missing: Vec<String> = (-6..=6i128)
                    .filter(|i| {
                        let at = tidy_value(&a.subs_var(k, &n(*i)));
                        let c = Cut { x: at.value(), at };
                        !(dom.has_cut(&c) && f.at(v, c.x).abs() < 1e-7)
                    })
                    .map(|i| i.to_string())
                    .collect();
                let except = if missing.is_empty() {
                    String::new()
                } else {
                    format!("\\ \\left({k}\\ne {}\\right)", missing.join(",\\ "))
                };
                shown.push(format!("{x}={}{except}", latex(a)));
            }
            lines.push(line(
                "x-intercepts",
                format!("{}\\ \\text{{for every integer}}\\ {k}", shown.join(",\\ ")),
                None,
            ));
        }
        Some(r) => {
            let zs: Vec<Cut> = frame
                .cuts_of(&r, v)
                .into_iter()
                .filter(|c| dom.has_cut(c) && f.at(v, c.x).abs() < 1e-7)
                .collect();
            if zs.is_empty() {
                st.push(format!("${fl}$ is never zero"), "");
                lines.push(line("x-intercepts", "\\text{none}", None));
            } else {
                let at: Vec<Sym> = zs.iter().map(|c| c.at.clone()).collect();
                let shown: Vec<String> = spread(&frame, &at, v)
                    .iter()
                    .map(|a| format!("{x}={}", latex(a)))
                    .collect();
                let pts: Vec<(Sym, Sym)> = zs.iter().map(|c| (c.at.clone(), n(0))).collect();
                let row = if frame.period.is_some() || frame.partial.get() {
                    None
                } else {
                    points_row(&pts)
                };
                lines.push(line(
                    "x-intercepts",
                    every_k(&frame, v, shown.join(",\\ ")),
                    row,
                ));
            }
        }
        None => {
            st.undo(mark);
            st.push(format!("Solve couldn't solve ${fx}=0$ exactly"), "");
            lines.push(line("x-intercepts", "\\text{not found exactly}", None));
        }
    }

    // -- First derivative: increasing, decreasing, extrema
    heading(st, "Increasing and decreasing");
    st.push(
        format!("Differentiate ${fx}$"),
        format!("{fx}={}", latex(&f)),
    );
    let d = partial_derivative(&f, &[v.to_owned()], st)?;
    let d = if d.size() < 150 {
        tidy::final_form(&d, st)
    } else {
        d
    };
    st.push(
        format!("Critical points are where ${fl}'\\left({x}\\right)=0$ or is undefined"),
        format!("{fl}'\\left({x}\\right)={}=0", latex(&d)),
    );
    let mut crit_roots = Vec::new();
    // Zeros found only numerically and many of them: f′ oscillates, so only
    // the part near 0 is described.
    let osc1;
    let mark = st.mark();
    match roots_of(&d, v, st) {
        Some(r) => {
            osc1 = r.iter().filter(|a| super::has_decimal(a)).count() > 8;
            crit_roots.extend(r)
        }
        None => {
            st.undo(mark);
            let found = scanned_zeros(&d, v, &frame);
            st.push(
                format!("Solve couldn't solve ${fl}'\\left({x}\\right)=0$ exactly, so its zeros were found numerically"),
                found.iter().map(|a| format!("{x}\\approx {}", latex(a))).collect::<Vec<_>>().join(",\\ "),
            );
            osc1 = found.len() > 8;
            crit_roots.extend(found);
        }
    }
    // Where f' is undefined but f is: corners and cusps.
    let mut dconds = Vec::new();
    let mut dunsure = false;
    conditions(&d, v, &mut dconds, &mut dunsure);
    let mut undefined_d = Vec::new();
    for c in &dconds {
        if let Some(r) = roots_of(&c.u, v, &mut Steps::quiet()) {
            undefined_d.extend(r);
        }
    }
    let both_sides_in = |c: &Cut| dom.has_cut(c) && dom.has(c.x - 1e-6) && dom.has(c.x + 1e-6);
    let mut crits: Vec<Cut> = frame
        .cuts_of(&crit_roots, v)
        .into_iter()
        .filter(|c| dom.has_cut(c) && d.at(v, c.x).abs() < 1e-6 * (1.0 + f.at(v, c.x).abs()))
        .collect();
    for c in frame.cuts_of(&undefined_d, v) {
        if both_sides_in(&c) && !crits.iter().any(|d| close(d.x, c.x)) {
            st.push(format!("${fl}'$ is undefined at ${x}={}$, where ${fl}$ is defined: a critical point too", latex(&c.at)), "");
            crits.push(c);
        }
    }
    crits.sort_by(|a, b| a.x.total_cmp(&b.x));
    // The sign chart of f′, split at the critical points and the domain's
    // edges.
    let mut chart_cuts = dom.cuts.clone();
    for c in &crits {
        if !chart_cuts.iter().any(|d| close(d.x, c.x)) {
            chart_cuts.push(c.clone());
        }
    }
    chart_cuts.sort_by(|a, b| a.x.total_cmp(&b.x));
    let cspans = frame.spans(&chart_cuts);
    let dsign: Vec<Option<i8>> = cspans
        .iter()
        .map(|s| {
            let t = test_point(*s);
            if dom.has(t) {
                sign_of(d.at(v, t))
            } else {
                None
            }
        })
        .collect();
    let chart = sign_chart(&cspans, &dsign, &d, v, &format!("{fl}'"));
    if !chart.is_empty() {
        st.push(format!("Test one value of ${x}$ in each interval"), chart);
    }
    // A run goes on through a cut only where f is defined and the
    // derivative charted is too: x^{2/3} is concave down on each side of
    // its cusp, not across it.
    let joins_dom = |cuts: &[Cut], g: &Sym| -> Vec<bool> {
        cuts.iter()
            .map(|c| dom.has_cut(c) && g.at(v, c.x).is_finite())
            .collect()
    };
    let cjoin = joins_dom(&chart_cuts, &d);
    let inc = runs(&frame, &chart_cuts, &dsign, 1, &|j| cjoin[j]);
    let dec = runs(&frame, &chart_cuts, &dsign, -1, &|j| cjoin[j]);
    let near = |a: &Option<Sym>| a.as_ref().is_some_and(|a| a.value().abs() <= NEAR);
    let show_runs = |rs: &[Run], osc: bool| {
        let shown: Vec<String> = rs
            .iter()
            .filter(|r| !osc || (near(&r.lo) && near(&r.hi)))
            .map(|r| interval_latex(&frame, r, (false, false), v))
            .collect();
        let tail = if osc { "\\cup \\ldots" } else { "" };
        format!("{}{tail}", every_k(&frame, v, union(shown)))
    };
    let inc_l = show_runs(&inc, osc1);
    let dec_l = show_runs(&dec, osc1);
    if osc1 {
        st.push(format!("${fl}'$ changes sign over and over, so only the intervals with $|{x}|\\le {NEAR}$ are listed"), "");
    }
    st.push(format!("${fl}'>0$: increasing on"), inc_l.clone());
    st.push(format!("${fl}'<0$: decreasing on"), dec_l.clone());
    if inc.is_empty() && dec.is_empty() {
        lines.push(line("Increasing / decreasing", "\\text{constant}", None));
    } else {
        lines.push(line("Increasing on", inc_l, None));
        lines.push(line("Decreasing on", dec_l, None));
    }

    heading(st, "Maxima and minima");
    let (lo_all, hi_all) = sampled_range(&f, v);
    let mut maxima: Vec<(Sym, Sym, f64)> = Vec::new();
    let mut minima: Vec<(Sym, Sym, f64)> = Vec::new();
    for c in &crits {
        if osc1 && c.x.abs() > NEAR {
            continue;
        }
        let Some(j) = chart_cuts.iter().position(|d| close(d.x, c.x)) else {
            continue;
        };
        let (l, r) = frame.sides(&chart_cuts, j);
        let y = value_at(&f, v, &c.at);
        let where_ = format!("{x}={}", latex(&c.at));
        let at_pt = format!("{fl}\\left({}\\right)={}", latex(&c.at), latex(&y));
        match (dsign[l], dsign[r]) {
            (Some(1), Some(-1)) => {
                st.push(
                    format!("At ${where_}$, ${fl}'$ changes from $+$ to $-$: a local maximum"),
                    at_pt,
                );
                maxima.push((c.at.clone(), y, f.at(v, c.x)));
            }
            (Some(-1), Some(1)) => {
                st.push(
                    format!("At ${where_}$, ${fl}'$ changes from $-$ to $+$: a local minimum"),
                    at_pt,
                );
                minima.push((c.at.clone(), y, f.at(v, c.x)));
            }
            _ => st.push(
                format!(
                    "At ${where_}$, ${fl}'$ doesn't change sign: neither a maximum nor a minimum"
                ),
                at_pt,
            ),
        }
    }
    let tol = |y: f64| 1e-7 * (1.0 + y.abs());
    let describe = |ps: &[(Sym, Sym, f64)], top: bool| -> (String, Option<String>) {
        if ps.is_empty() {
            return ("\\text{none}".into(), None);
        }
        let best = if top {
            ps.iter().map(|p| p.2).fold(f64::NEG_INFINITY, f64::max)
        } else {
            ps.iter().map(|p| p.2).fold(f64::INFINITY, f64::min)
        };
        let absolute = if top {
            hi_all <= best + tol(best)
        } else {
            lo_all >= best - tol(best)
        };
        let parts: Vec<String> = ps
            .iter()
            .map(|(a, y, val)| {
                let mark = if absolute && close(*val, best) {
                    "\\ \\text{(absolute)}"
                } else {
                    ""
                };
                format!("{}{mark}", point(&repeating(&frame, a, v), y))
            })
            .collect();
        let pts: Vec<(Sym, Sym)> = ps.iter().map(|(a, y, _)| (a.clone(), y.clone())).collect();
        let row = if frame.period.is_some() || frame.partial.get() {
            None
        } else {
            points_row(&pts)
        };
        let tail = if osc1 { ",\\ \\ldots" } else { "" };
        (
            format!("{}{tail}", every_k(&frame, v, parts.join(",\\ "))),
            row,
        )
    };
    let (mx, mx_row) = describe(&maxima, true);
    let (mn, mn_row) = describe(&minima, false);
    if crits.is_empty() {
        st.push(
            format!("${fl}$ has no critical points, so no local maxima or minima"),
            "",
        );
    }
    lines.push(line("Local maxima", mx, mx_row));
    lines.push(line("Local minima", mn, mn_row));

    // -- Second derivative: concavity and inflection points
    heading(st, "Concavity and inflection points");
    st.push(
        format!("Differentiate again"),
        format!("{fl}'\\left({x}\\right)={}", latex(&d)),
    );
    let d2 = match partial_derivative(&d, &[v.to_owned()], st) {
        Ok(d2) => d2,
        Err(e) => return Err(e),
    };
    let d2 = if d2.size() < 150 {
        tidy::final_form(&d2, st)
    } else {
        d2
    };
    st.push(
        format!("Inflection points can be where ${fl}''\\left({x}\\right)=0$ or is undefined"),
        format!("{fl}''\\left({x}\\right)={}=0", latex(&d2)),
    );
    let mut infl_roots = Vec::new();
    let osc2;
    let mark = st.mark();
    match roots_of(&d2, v, st) {
        Some(r) => {
            osc2 = r.iter().filter(|a| super::has_decimal(a)).count() > 8;
            infl_roots.extend(r)
        }
        None => {
            st.undo(mark);
            let found = scanned_zeros(&d2, v, &frame);
            st.push(
                format!("Solve couldn't solve ${fl}''\\left({x}\\right)=0$ exactly, so its zeros were found numerically"),
                found.iter().map(|a| format!("{x}\\approx {}", latex(a))).collect::<Vec<_>>().join(",\\ "),
            );
            osc2 = found.len() > 8;
            infl_roots.extend(found);
        }
    }
    let mut d2conds = Vec::new();
    conditions(&d2, v, &mut d2conds, &mut dunsure);
    for c in &d2conds {
        if let Some(r) = roots_of(&c.u, v, &mut Steps::quiet()) {
            infl_roots.extend(r);
        }
    }
    let cands: Vec<Cut> = frame
        .cuts_of(&infl_roots, v)
        .into_iter()
        .filter(|c| both_sides_in(c))
        .collect();
    let mut ccuts = dom.cuts.clone();
    for c in &cands {
        if !ccuts.iter().any(|d| close(d.x, c.x)) {
            ccuts.push(c.clone());
        }
    }
    ccuts.sort_by(|a, b| a.x.total_cmp(&b.x));
    let c2spans = frame.spans(&ccuts);
    let csign: Vec<Option<i8>> = c2spans
        .iter()
        .map(|s| {
            let t = test_point(*s);
            if dom.has(t) {
                sign_of(d2.at(v, t))
            } else {
                None
            }
        })
        .collect();
    let chart = sign_chart(&c2spans, &csign, &d2, v, &format!("{fl}''"));
    if !chart.is_empty() {
        st.push(format!("Test one value of ${x}$ in each interval"), chart);
    }
    let c2join = joins_dom(&ccuts, &d2);
    let up = runs(&frame, &ccuts, &csign, 1, &|j| c2join[j]);
    let down = runs(&frame, &ccuts, &csign, -1, &|j| c2join[j]);
    let up_l = show_runs(&up, osc2);
    let down_l = show_runs(&down, osc2);
    st.push(format!("${fl}''>0$: concave up on"), up_l.clone());
    st.push(format!("${fl}''<0$: concave down on"), down_l.clone());
    if up.is_empty() && down.is_empty() {
        lines.push(line("Concavity", "\\text{none (a straight line)}", None));
    } else {
        lines.push(line("Concave up on", up_l, None));
        lines.push(line("Concave down on", down_l, None));
    }
    let mut inflections: Vec<(Sym, Sym)> = Vec::new();
    for c in &cands {
        if osc2 && c.x.abs() > NEAR {
            continue;
        }
        let Some(j) = ccuts.iter().position(|d| close(d.x, c.x)) else {
            continue;
        };
        let (l, r) = frame.sides(&ccuts, j);
        if matches!((csign[l], csign[r]), (Some(a), Some(b)) if a != 0 && b != 0 && a != b) {
            let y = value_at(&f, v, &c.at);
            st.push(
                format!(
                    "At ${x}={}$, ${fl}''$ changes sign: an inflection point",
                    latex(&c.at)
                ),
                point(&c.at, &y),
            );
            inflections.push((c.at.clone(), y));
        }
    }
    if inflections.is_empty() {
        lines.push(line("Inflection points", "\\text{none}", None));
    } else {
        let same_y = inflections.iter().all(|(_, y)| y == &inflections[0].1);
        let shown: Vec<String> = if same_y {
            let at: Vec<Sym> = inflections.iter().map(|(a, _)| a.clone()).collect();
            spread(&frame, &at, v)
                .iter()
                .map(|a| point(a, &inflections[0].1))
                .collect()
        } else {
            inflections
                .iter()
                .map(|(a, y)| point(&repeating(&frame, a, v), y))
                .collect()
        };
        let row = if frame.period.is_some() || frame.partial.get() {
            None
        } else {
            points_row(&inflections)
        };
        let tail = if osc2 { ",\\ \\ldots" } else { "" };
        lines.push(line(
            "Inflection points",
            format!("{}{tail}", every_k(&frame, v, shown.join(",\\ "))),
            row,
        ));
    }

    // -- Asymptotes and holes
    heading(st, "Asymptotes");
    let mut verticals: Vec<Sym> = Vec::new();
    let mut holes: Vec<(Sym, Sym)> = Vec::new();
    let mut jumps: Vec<String> = Vec::new();
    for (j, c) in dom.cuts.iter().enumerate() {
        if in_cut[j] {
            continue;
        }
        let (l, r) = frame.sides(&dom.cuts, j);
        let mut ends: Vec<(i8, End)> = Vec::new();
        for (side, span) in [(-1i8, l), (1i8, r)] {
            if in_span[span] != Some(1) {
                continue;
            }
            let mark = st.mark();
            let end = match worked_end(&f, v, Some(&c.at), 0, side, st) {
                End::Number(y) => settle(&f, v, c.x, side).map_or(End::Number(y), End::Exact),
                e => e,
            };
            let arrow = format!(
                "\\lim_{{{x}\\to {}^{{{}}}}}{fx}",
                latex(&c.at),
                if side < 0 { "-" } else { "+" }
            );
            match &end {
                End::Exact(s) => st.push("", format!("{arrow}={}", latex(s))),
                End::Infinite(sg) => st.push(
                    "",
                    format!("{arrow}={}\\infty", if *sg < 0 { "-" } else { "" }),
                ),
                End::Number(y) => st.push(
                    "",
                    format!("{arrow}\\approx {}", crate::format::value_latex(*y)),
                ),
                End::None => {
                    st.undo(mark);
                    st.push("", format!("{arrow}\\ \\text{{doesn't exist}}"));
                }
            }
            ends.push((side, end));
        }
        let infinite = ends.iter().any(|(_, e)| matches!(e, End::Infinite(_)));
        let values: Vec<f64> = ends
            .iter()
            .filter_map(|(_, e)| match e {
                End::Exact(s) => Some(s.value()),
                End::Number(y) => Some(*y),
                _ => None,
            })
            .collect();
        let shown = latex(&repeating(&frame, &c.at, v));
        if infinite {
            st.push(
                format!("${fl}$ goes to $\\pm\\infty$ there: a vertical asymptote"),
                format!("{x}={shown}"),
            );
            verticals.push(c.at.clone());
        } else if !values.is_empty()
            && values.len() == ends.len()
            && values.iter().all(|y| close(*y, values[0]))
        {
            let y = ends
                .iter()
                .find_map(|(_, e)| {
                    if let End::Exact(s) = e {
                        Some(s.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| num_f64(values[0]));
            if ends.len() == 2 {
                st.push(format!("Both sides go to the same value, but ${fl}$ is undefined at ${x}={}$: a hole", latex(&c.at)), point(&c.at, &y));
                holes.push((c.at.clone(), y));
            }
        } else if values.len() == 2 {
            st.push("The two sides go to different values: a jump", "");
            jumps.push(format!("{x}={shown}"));
        }
    }
    let shown_vert: Vec<String> = spread(&frame, &verticals, v)
        .iter()
        .map(|a| format!("{x}={}", latex(a)))
        .collect();
    let vert_row =
        (!verticals.is_empty() && frame.period.is_none() && !frame.partial.get()).then(|| {
            if verticals.len() == 1 {
                format!("x={}", latex(&verticals[0]))
            } else {
                format!(
                    "x=\\left[{}\\right]",
                    verticals.iter().map(latex).collect::<Vec<_>>().join(",")
                )
            }
        });
    lines.push(line(
        "Vertical asymptotes",
        if shown_vert.is_empty() {
            "\\text{none}".to_owned()
        } else {
            every_k(&frame, v, shown_vert.join(",\\ "))
        },
        vert_row,
    ));
    // Out to ±∞, when the domain goes there and f doesn't repeat.
    let mut far: Vec<(i8, String, Option<String>)> = Vec::new();
    if frame.period.is_none() {
        for sign in [1i8, -1] {
            let reaches = if sign > 0 {
                *in_span.last().unwrap_or(&None) == Some(1)
            } else {
                *in_span.first().unwrap_or(&None) == Some(1)
            };
            if !reaches {
                continue;
            }
            let inf = if sign > 0 { "\\infty" } else { "-\\infty" };
            let arrow = format!("\\lim_{{{x}\\to {inf}}}");
            match worked_end(&f, v, None, sign, 0, st) {
                End::Exact(l) => {
                    st.push(
                        format!("As ${x}\\to {inf}$, ${fl}$ settles: a horizontal asymptote"),
                        format!("{arrow}{fx}={}", latex(&l)),
                    );
                    far.push((
                        sign,
                        format!("y={}", latex(&l)),
                        Some(format!("y={}", latex(&l))),
                    ));
                }
                End::Infinite(s) => {
                    st.push(
                        "",
                        format!("{arrow}{fx}={}\\infty", if s < 0 { "-" } else { "" }),
                    );
                    // y = mx + b: m = lim f/x, then b = lim (f − mx).
                    let ratio = one_fraction(&div(f.clone(), var(v)));
                    let mark = st.mark();
                    let m = worked_end(&ratio, v, None, sign, 0, st);
                    let slant = match m {
                        End::Exact(m) if !m.is_zero() && !is_line(&f, v) => {
                            st.push(
                                "For a slant asymptote $y=mx+b$, first $m$",
                                format!("m={arrow}\\frac{{{fx}}}{{{x}}}={}", latex(&m)),
                            );
                            let rest = one_fraction(&sub(f.clone(), mul(vec![m.clone(), var(v)])));
                            match worked_end(&rest, v, None, sign, 0, st) {
                                End::Exact(b) => {
                                    let ln =
                                        nice(&add(vec![mul(vec![m.clone(), var(v)]), b.clone()]));
                                    st.push(
                                        "then $b$",
                                        format!(
                                            "b={arrow}\\left({fx}-{}\\right)={}",
                                            latex(&mul(vec![m.clone(), var(v)])),
                                            latex(&b)
                                        ),
                                    );
                                    Some(format!("y={}", latex(&ln.subs_var(v, &var("x")))))
                                }
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    match slant {
                        Some(s) => {
                            st.push(format!("A slant asymptote as ${x}\\to {inf}$"), s.clone());
                            far.push((sign, s.clone(), Some(s)));
                        }
                        None => {
                            st.undo(mark);
                            st.push(format!("${fl}$ grows without bound and no line $y=mx+b$ fits: no asymptote as ${x}\\to {inf}$"), "");
                        }
                    }
                }
                End::Number(y) if y.abs() < 1e-6 => {
                    st.push(
                        format!("As ${x}\\to {inf}$, ${fl}$ settles: a horizontal asymptote"),
                        format!("{arrow}{fx}=0"),
                    );
                    far.push((sign, "y=0".into(), Some("y=0".into())));
                }
                End::Number(y) => {
                    let shown = crate::format::value_latex(y);
                    st.push(
                        format!("As ${x}\\to {inf}$, ${fl}$ settles near ${shown}$"),
                        format!("{arrow}{fx}\\approx {shown}"),
                    );
                    far.push((
                        sign,
                        format!("y\\approx {shown}"),
                        Some(format!("y={shown}")),
                    ));
                }
                End::None => st.push(
                    format!("As ${x}\\to {inf}$, ${fl}$ keeps oscillating: no asymptote that way"),
                    "",
                ),
            }
        }
    }
    let far_line = match far.as_slice() {
        [] => "\\text{none}".to_owned(),
        [(s, a, _)] => format!(
            "{a}\\ \\text{{as}}\\ {x}\\to {}",
            if *s > 0 { "\\infty" } else { "-\\infty" }
        ),
        [(_, a, _), (_, b, _)] if a == b => format!("{a}\\ \\text{{both ways}}"),
        [(_, a, _), (_, b, _)] => {
            format!("{a}\\ \\text{{as}}\\ {x}\\to \\infty,\\ {b}\\ \\text{{as}}\\ {x}\\to -\\infty")
        }
        _ => unreachable!(),
    };
    let far_row = match far.as_slice() {
        [(_, _, r)] => r.clone(),
        [(_, a, r), (_, b, _)] if a == b => r.clone(),
        _ => None,
    };
    let label = if far.iter().any(|(_, a, _)| a.contains(x.as_str())) {
        "Slant asymptotes"
    } else {
        "Horizontal asymptotes"
    };
    if frame.period.is_none() {
        lines.push(line(label, far_line, far_row));
    }
    if !holes.is_empty() {
        let shown: Vec<String> = holes
            .iter()
            .map(|(a, y)| point(&repeating(&frame, a, v), y))
            .collect();
        lines.push(line("Holes", every_k(&frame, v, shown.join(",\\ ")), None));
    }
    if !jumps.is_empty() {
        lines.push(line("Jumps", every_k(&frame, v, jumps.join(",\\ ")), None));
    }

    // -- Range, from the extreme values and the limits at each piece's ends.
    heading(st, "Range");
    match range(
        &f, v, &frame, &dom, &pieces, &in_cut, &crits, &maxima, &minima,
    ) {
        Some((shown, steps)) => {
            for (note, l) in steps {
                st.push(note, l);
            }
            st.push("So the range is", shown.clone());
            let at = lines
                .iter()
                .position(|l| l.label == "Domain")
                .map_or(0, |i| i + 1);
            lines.insert(at, line("Range", shown, None));
        }
        None => {
            st.push("The range couldn't be pinned down exactly here", "");
        }
    }
    if frame.partial.get() {
        st.push(
            format!("Only a few of the infinitely many points (for small $k$) are shown"),
            "",
        );
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(f: &str) -> Vec<(String, String)> {
        let r = super::super::run(f, &[], Some("analyze"));
        assert!(r.error.is_none(), "{f}: {:?}", r.error);
        r.summary
            .iter()
            .map(|l| (l.label.clone(), l.latex.clone()))
            .collect()
    }

    fn get(lines: &[(String, String)], label: &str) -> String {
        lines
            .iter()
            .find(|l| l.0 == label)
            .map(|l| l.1.clone())
            .unwrap_or_else(|| panic!("no {label} in {lines:?}"))
    }

    #[test]
    fn rational_function() {
        let l = run("f(x)=\\frac{x^{2}-1}{x-2}");
        assert_eq!(get(&l, "Domain"), "x\\ne 2");
        assert_eq!(get(&l, "Vertical asymptotes"), "x=2");
        assert!(get(&l, "Slant asymptotes").starts_with("y=x+2"), "{l:?}");
        assert_eq!(
            get(&l, "Local maxima"),
            "\\left(2-\\sqrt{3},4-2\\sqrt{3}\\right)"
        );
        assert_eq!(get(&l, "Inflection points"), "\\text{none}");
    }

    #[test]
    fn cubic() {
        let l = run("y=x^{3}-3x");
        assert_eq!(get(&l, "Domain"), "\\left(-\\infty,\\infty\\right)");
        assert_eq!(
            get(&l, "Increasing on"),
            "\\left(-\\infty,-1\\right)\\cup \\left(1,\\infty\\right)"
        );
        assert_eq!(get(&l, "Decreasing on"), "\\left(-1,1\\right)");
        assert_eq!(get(&l, "Local maxima"), "\\left(-1,2\\right)");
        assert_eq!(get(&l, "Local minima"), "\\left(1,-2\\right)");
        assert_eq!(get(&l, "Inflection points"), "\\left(0,0\\right)");
        assert!(get(&l, "Symmetry").contains("odd"));
    }

    #[test]
    fn holes_logs_and_cusps() {
        let l = run("f(x)=\\frac{x^{2}-4}{x-2}");
        assert_eq!(get(&l, "Domain"), "x\\ne 2");
        assert_eq!(get(&l, "Holes"), "\\left(2,4\\right)");
        let l = run("f(x)=\\ln\\left(x^{2}-1\\right)");
        assert_eq!(
            get(&l, "Domain"),
            "\\left(-\\infty,-1\\right)\\cup \\left(1,\\infty\\right)"
        );
        assert_eq!(get(&l, "Vertical asymptotes"), "x=-1,\\ x=1");
        let l = run("f(x)=x^{\\frac{2}{3}}");
        assert_eq!(
            get(&l, "Local minima"),
            "\\left(0,0\\right)\\ \\text{(absolute)}"
        );
        assert_eq!(
            get(&l, "Concave down on"),
            "\\left(-\\infty,0\\right)\\cup \\left(0,\\infty\\right)"
        );
        let l = run("f(x)=\\sqrt{x}\\ln x");
        assert_eq!(get(&l, "Range"), "\\left[-\\frac{2}{e},\\infty\\right)");
    }

    #[test]
    fn periodic_functions() {
        let l = run("f(x)=\\sin x");
        assert_eq!(get(&l, "Period"), "2\\pi ");
        assert_eq!(get(&l, "Range"), "\\left[-1,1\\right]");
        assert!(get(&l, "x-intercepts").starts_with("x=\\pi k"), "{l:?}");
        assert!(
            get(&l, "Increasing on")
                .starts_with("\\left(2\\pi k-\\frac{\\pi }{2},2\\pi k+\\frac{\\pi }{2}\\right)"),
            "{l:?}"
        );
        let l = run("f(x)=\\tan x");
        assert!(
            get(&l, "Vertical asymptotes").starts_with("x=\\pi k+\\frac{\\pi }{2}"),
            "{l:?}"
        );
    }

    #[test]
    fn horizontal_asymptotes_and_sliders() {
        let l = run("f(x)=\\frac{1}{x^{2}+1}");
        assert_eq!(get(&l, "Range"), "\\left(0,1\\right]");
        assert!(get(&l, "Horizontal asymptotes").starts_with("y=0"));
        let r = super::super::run("f(x)=ax^{2}", &["a=-2".into()], Some("analyze"));
        assert!(r.error.is_none(), "{:?}", r.error);
        let l: Vec<(String, String)> = r
            .summary
            .iter()
            .map(|l| (l.label.clone(), l.latex.clone()))
            .collect();
        assert_eq!(
            get(&l, "Local maxima"),
            "\\left(0,0\\right)\\ \\text{(absolute)}"
        );
    }

    #[test]
    fn implicit_curves() {
        let l = run("x^{2}+y^{2}=25");
        assert_eq!(get(&l, "Slope"), "\\frac{dy}{dx}=-\\frac{x}{y}");
        assert_eq!(
            get(&l, "Horizontal tangents"),
            "\\left(0,5\\right),\\ \\left(0,-5\\right)"
        );
        let l = run("x^{3}+y^{3}=6xy");
        assert_eq!(get(&l, "Singular points"), "\\left(0,0\\right)");
        // The daily problem of 2026-12-26: four stationary points.
        let l = run("\\left|xy^{n}\\right|=x^{2}+\\left|y\\right|");
        assert_eq!(
            get(&l, "Horizontal tangents"),
            "\\left(\\pm \\frac{4^{\\frac{n}{2n-1}}}{2},\\pm 4^{\\frac{1}{2n-1}}\\right)"
        );
    }
}
