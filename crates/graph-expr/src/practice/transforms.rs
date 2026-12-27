//! Laplace and Fourier transforms and Fourier series: transforms and
//! inverses (marked as expressions in s, t, ω or n by sampling), solving
//! ODEs and an integral equation with the Laplace transform, step
//! functions, convolution, and Parseval's identity.

use super::exact::*;
use super::kit::*;
use super::{template, Build, Done, Kind, Level, Rng, Template};
use std::f64::consts::PI;

const T: Kind = Kind::Transform;

pub(super) static TEMPLATES: [Template; 13] = [
    template("tr-laplace", T, Level::Easy, "Laplace transforms", laplace),
    template(
        "tr-inverse",
        T,
        Level::Easy,
        "Inverse Laplace transforms",
        inverse,
    ),
    template(
        "tr-fourier-coef",
        T,
        Level::Easy,
        "Fourier series",
        fourier_coef,
    ),
    template(
        "tr-laplace-ode",
        T,
        Level::Medium,
        "Solving ODEs with Laplace",
        laplace_ode,
    ),
    template("tr-shift", T, Level::Medium, "Shifting theorems", shift),
    template("tr-step", T, Level::Medium, "Step functions", step),
    template(
        "tr-fourier",
        T,
        Level::Medium,
        "Fourier transforms",
        fourier,
    ),
    template("tr-convolution", T, Level::Hard, "Convolution", convolution),
    template(
        "tr-step-ode",
        T,
        Level::Hard,
        "Solving ODEs with Laplace",
        step_ode,
    ),
    template("tr-parseval", T, Level::Hard, "Fourier series", parseval),
    template(
        "tr-integral-eq",
        T,
        Level::Expert,
        "Integral equations",
        integral_eq,
    ),
    template(
        "tr-fourier-ode",
        T,
        Level::Expert,
        "Fourier transforms",
        fourier_ode,
    ),
    template(
        "tr-periodic",
        T,
        Level::Expert,
        "Laplace transforms",
        periodic,
    ),
];

fn q(n: i64) -> Q {
    Q::int(n)
}

/// Sample points for an expression in s, all right of `past`.
fn s_samples(past: f64) -> Vec<Vec<f64>> {
    [1.3, 2.1, 3.7, 5.2, 8.0]
        .iter()
        .map(|d| vec![past.max(0.0) + d])
        .collect()
}

fn t_samples() -> Vec<Vec<f64>> {
    TS.iter().map(|s| s.to_vec()).collect()
}

/// `e^{ct}` written plainly.
fn et(c: i64) -> String {
    match c {
        0 => String::new(),
        1 => "e^{t}".into(),
        -1 => "e^{-t}".into(),
        _ => format!("e^{{{c}t}}"),
    }
}

/// `s-c` written plainly.
fn s_minus(c: i64) -> String {
    match c {
        0 => "s".into(),
        c if c > 0 => format!("s-{c}"),
        c => format!("s+{}", -c),
    }
}

// ---- Easy -------------------------------------------------------------------

fn laplace(r: &mut Rng) -> Done {
    let a = r.int(1, 5);
    let n = r.int(1, 3);
    let bb = r.nonzero(-4, 4);
    let c = r.nonzero(-3, 3);
    let d = r.int(1, 4);
    let w = r.int(1, 3);
    let f = format!(
        "{}{}{}",
        q(a).times(&format!("t^{{{n}}}")).replace("t^{1}", "t"),
        signed_times(bb, &et(c)),
        signed_times(
            d,
            &format!(
                "\\sin\\left({}\\right)",
                if w == 1 { "t".into() } else { format!("{w}t") }
            )
        )
    );
    let fact = factorial(n) as i64;
    let big = format!(
        "\\frac{{{}}}{{s^{{{}}}}}{}\\frac{{{}}}{{{}}}+\\frac{{{}}}{{s^{{2}}+{}}}",
        a * fact,
        n + 1,
        if bb < 0 { "-" } else { "+" },
        bb.abs(),
        s_minus(c),
        d * w,
        w * w
    );
    let mut b = Build::new("Laplace Transform");
    b.text("Find the Laplace transform $F(s)=\\mathcal{L}\\{f(t)\\}$ of")
        .math(format!("f\\left(t\\right)={f}"));
    b.part_function(
        "",
        "",
        "F(s)=",
        expr_at(&["s"], big.clone(), s_samples(c as f64)),
    );
    b.hint("The transform is linear: transform each term.")
        .hint("$\\mathcal{L}\\{t^n\\}=\\frac{n!}{s^{n+1}}$, $\\mathcal{L}\\{e^{ct}\\}=\\frac{1}{s-c}$, $\\mathcal{L}\\{\\sin\\omega t\\}=\\frac{\\omega}{s^2+\\omega^2}$.")
        .idea("The Laplace transform $\\mathcal{L}\\{f\\}(s)=\\int_0^{\\infty}f(t)e^{-st}dt$ turns functions of time into functions of $s$. It is linear, so a sum is transformed term by term, and each basic function has a standard transform worth knowing: powers, exponentials, sines and cosines.")
        .step(
            "Split it up: the transform of a sum is the sum of the transforms.",
            format!("\\mathcal{{L}}\\{{f\\}}={}\\mathcal{{L}}\\{{t^{{{n}}}\\}}{}\\mathcal{{L}}\\{{{}\\}}{}\\mathcal{{L}}\\{{\\sin\\left({}\\right)\\}}", if a == 1 { String::new() } else { a.to_string() }, signed_times(bb, ""), et(c), signed_times(d, ""), if w == 1 { "t".to_string() } else { format!("{w}t") }).replace("t^{1}", "t"),
        )
        .why("Linearity: $\\mathcal{L}\\{af+bg\\}=a\\mathcal{L}\\{f\\}+b\\mathcal{L}\\{g\\}$, because the defining integral is linear.")
        .step(
            "Each one from the table.",
            format!("\\mathcal{{L}}\\{{t^{{{n}}}\\}}=\\frac{{{fact}}}{{s^{{{}}}}},\\ \\mathcal{{L}}\\{{{}\\}}=\\frac{{1}}{{{}}},\\ \\mathcal{{L}}\\{{\\sin\\left({}\\right)\\}}=\\frac{{{w}}}{{s^{{2}}+{}}}", n + 1, et(c), s_minus(c), if w == 1 { "t".to_string() } else { format!("{w}t") }, w * w).replace("t^{1}", "t"),
        )
        .why("$t^{n}$: integrate by parts $n$ times, giving $\\frac{n!}{s^{n+1}}$. $e^{ct}$: $\\int_0^\\infty e^{-(s-c)t}dt=\\frac{1}{s-c}$ for $s>c$. $\\sin$: the imaginary part of $\\frac{1}{s-i\\omega}$.")
        .step("Term by term from the table.", format!("F(s)={big}"));
    // The engine's own integral, at two values of s.
    for s in [c.max(0) as f64 + 2.0, c.max(0) as f64 + 3.5] {
        b.verify(
        "Large-$s$ check: every term of a transform must tend to $0$ as $s\\to\\infty$, and these all do.",
        format!("F(s)\\to 0"),
    );
        b.checks(
            vec![
                format!("f\\left(t\\right)={f}"),
                format!(
                    "\\int_{{0}}^{{40}}f\\left(t\\right)e^{{-{s}t}}dt-\\left({}\\right)",
                    subst(&big, &[("s", &num(s))])
                ),
            ],
            0.0,
        );
    }
    b.done_parts()
}

fn signed_times(k: i64, what: &str) -> String {
    if k < 0 {
        format!("-{}", q(-k).times(what))
    } else {
        format!("+{}", q(k).times(what))
    }
}

fn inverse(r: &mut Rng) -> Done {
    let (a, bb) = loop {
        let a = r.int(-3, 3);
        let bb = r.int(-3, 3);
        if a != bb {
            break (a, bb);
        }
    };
    let alpha = r.nonzero(-4, 4);
    let beta = r.nonzero(-4, 4);
    // F = α/(s−a) + β/(s−b) = (As + B)/((s−a)(s−b))
    let coef_s = alpha + beta;
    let coef_1 = -(alpha * bb + beta * a);
    let num_tex = if coef_s == 0 {
        coef_1.to_string()
    } else {
        format!(
            "{}{}",
            q(coef_s).times("s"),
            if coef_1 == 0 {
                String::new()
            } else {
                signed_times(coef_1, "")
            }
        )
    };
    let big = format!(
        "\\frac{{{num_tex}}}{{\\left({}\\right)\\left({}\\right)}}",
        s_minus(a),
        s_minus(bb)
    );
    let sol = format!(
        "{}{}",
        q(alpha)
            .times(&if a == 0 { String::new() } else { et(a) })
            .replace("{}", ""),
        signed_times(beta, &et(bb))
    );
    let sol = if sol.is_empty() { "0".into() } else { sol };
    let mut b = Build::new("Inverse Laplace Transform");
    b.text("Find $f(t)=\\mathcal{L}^{-1}\\{F(s)\\}$ for")
        .math(format!("F\\left(s\\right)={big}"));
    b.part_function("", "", "f(t)=", expr_at(&["t"], sol.clone(), t_samples()));
    b.hint("Split $F$ into partial fractions $\\frac{A}{s-a}+\\frac{B}{s-b}$.")
        .hint("$\\mathcal{L}^{-1}\\{\\frac{1}{s-a}\\}=e^{at}$.")
        .idea("To undo a Laplace transform, rewrite $F(s)$ as a sum of entries from the table. A fraction with a factored bottom splits into partial fractions, and each $\\frac{A}{s-a}$ is the transform of $Ae^{at}$. The roots of the bottom become the exponents in time.")
        .step(
            "Factor the bottom and split into simple fractions with unknown tops.",
            format!("{big}=\\frac{{A}}{{{}}}+\\frac{{B}}{{{}}}", s_minus(a), s_minus(bb)),
        )
        .why("Each simple fraction $\\frac{1}{s-a}$ is the transform of an exponential $e^{at}$, so this split is the inverse transform in disguise.")
        .step(
            "Partial fractions.",
            format!(
                "F={}+{}",
                Q::int(alpha).latex() + &format!("\\frac{{1}}{{{}}}", s_minus(a)),
                Q::int(beta).latex() + &format!("\\frac{{1}}{{{}}}", s_minus(bb))
            )
            .replace("+-", "-"),
        )
        .why(format!("Cover-up: at $s={a}$ the rest of $F$ is ${alpha}$, and at $s={bb}$ it is ${beta}$."))
        .step("Invert each.", format!("f(t)={sol}"));
    for s in [3.5, 5.0] {
        b.verify(
            "Initial value check: $f(0)=\\lim_{s\\to\\infty}sF(s)$, the coefficient of $s$ on top.",
            format!(
                "f\\left(0\\right)={}={coef_s}",
                Q::int(alpha).latex() + &signed_times(beta, "")
            ),
        );
        b.checks(
            vec![
                format!("f\\left(t\\right)={sol}"),
                format!(
                    "\\int_{{0}}^{{40}}f\\left(t\\right)e^{{-{s}t}}dt-\\left({}\\right)",
                    subst(&big, &[("s", &num(s))])
                ),
            ],
            0.0,
        );
    }
    b.done_parts()
}

fn fourier_coef(r: &mut Rng) -> Done {
    let kind = r.int(0, 2);
    let (f, part_label, coef_name, coef, a0): (&str, &str, &str, &str, Option<(String, f64)>) =
        match kind {
            0 => (
                "x",
                "b_n",
                "b_{n}",
                "\\frac{2\\left(-1\\right)^{n+1}}{n}",
                None,
            ),
            1 => (
                "\\left|x\\right|",
                "a_n",
                "a_{n}",
                "\\frac{2\\left(\\left(-1\\right)^{n}-1\\right)}{\\pi n^{2}}",
                Some(("\\pi".into(), PI)),
            ),
            _ => (
                "x^{2}",
                "a_n",
                "a_{n}",
                "\\frac{4\\left(-1\\right)^{n}}{n^{2}}",
                Some(("\\frac{2\\pi^{2}}{3}".into(), 2.0 * PI * PI / 3.0)),
            ),
        };
    let even = a0.is_some();
    let mut b = Build::new("Fourier Series");
    b.text(format!(
        "Expand $f(x)={f}$ on $-\\pi<x<\\pi$ in a Fourier series $\\frac{{a_0}}{{2}}+\\sum_{{n=1}}^{{\\infty}}\\left(a_n\\cos nx+b_n\\sin nx\\right)$."
    ));
    if let Some((tex, v)) = &a0 {
        b.part_number("a_0", "Find $a_0$.", "a_{0}=", tex.clone(), *v);
    }
    b.part_function(
        part_label,
        format!("Find ${coef_name}$ for $n\\ge1$ (the other coefficients are 0)."),
        &format!("{coef_name}="),
        expr(&["n"], coef, &[&[1.0], &[2.0], &[3.0], &[4.0], &[7.0]]),
    );
    let int = if even {
        format!("\\frac{{1}}{{\\pi}}\\int_{{-\\pi}}^{{\\pi}}{f}\\cos\\left(nx\\right)dx")
    } else {
        format!("\\frac{{1}}{{\\pi}}\\int_{{-\\pi}}^{{\\pi}}{f}\\sin\\left(nx\\right)dx")
    };
    b.hint(if even {
        "$f$ is even, so every $b_n=0$; $a_n=\\frac{2}{\\pi}\\int_0^\\pi f(x)\\cos nx\\,dx$."
    } else {
        "$f$ is odd, so every $a_n=0$; $b_n=\\frac{2}{\\pi}\\int_0^\\pi f(x)\\sin nx\\,dx$."
    })
    .hint("Integrate by parts, and use $\\cos n\\pi=(-1)^n$.")
    .idea("A Fourier series writes a function on $[-\\pi,\\pi]$ as a sum of sines and cosines. Because these are orthogonal, each coefficient is a single integral of $f$ against one sine or cosine. Symmetry saves half the work: odd functions have only sines, even functions only cosines.")
    .step("The coefficient formula.", format!("{coef_name}={int}"))
    .why("The sines and cosines are orthogonal on $[-\\pi,\\pi]$, so integrating $f$ against one of them picks out its coefficient alone.")
    .step(
        if even { "$f$ is even, so double the integral over $[0,\\pi]$." } else { "$x\\sin nx$ is even, so double the integral over $[0,\\pi]$." },
        format!("{coef_name}=\\frac{{2}}{{\\pi}}\\int_{{0}}^{{\\pi}}{}{}dx", if kind == 1 { "x" } else { f }, if even { "\\cos\\left(nx\\right)" } else { "\\sin\\left(nx\\right)" }),
    )
    .why(if even { "On $[0,\\pi]$, $|x|=x$; evenness also makes every $b_n$ zero, since $f\\sin nx$ is odd." } else { "$f$ is odd, so every $a_n$ is $0$: $f\\cos nx$ is odd and integrates to $0$." })
    .step("Integrate by parts.", format!("{coef_name}={coef}"))
    .why("By parts, the boundary terms give $\\cos n\\pi=(-1)^{n}$; the leftover integral of $\\sin$ or $\\cos$ over whole periods vanishes or gives another boundary term.");
    b.verify(
        "Check with $n=1$: work the integral numerically and compare with the formula at $n=1$.",
        format!(
            "{coef_name}\\text{{ at }}n=1:\\ {}",
            subst(coef, &[("n", "1")])
        ),
    );
    for n in [1, 2, 3] {
        let v = match kind {
            0 => 2.0 * (-1f64).powi(n + 1) / n as f64,
            1 => 2.0 * ((-1f64).powi(n) - 1.0) / (PI * (n * n) as f64),
            _ => 4.0 * (-1f64).powi(n) / (n * n) as f64,
        };
        b.check(&[&subst(&int, &[("n", &n.to_string())])], v);
    }
    b.done_parts()
}

// ---- Medium -----------------------------------------------------------------

fn laplace_ode(r: &mut Rng) -> Done {
    // y'' − (a+b) y' + ab y = 0 with roots a, b; y(0) = α+β, y'(0) = aα+bβ.
    let (a, bb) = loop {
        let a = r.int(-3, 2);
        let bb = r.int(-3, 2);
        if a < bb {
            break (a, bb);
        }
    };
    let alpha = r.nonzero(-3, 3);
    let beta = r.nonzero(-3, 3);
    let y0 = alpha + beta;
    let y1 = a * alpha + bb * beta;
    let p = -(a + bb);
    let qq = a * bb;
    let lhs = format!(
        "y''{}{}",
        if p == 0 {
            String::new()
        } else {
            signed_times(p, "y'")
        },
        if qq == 0 {
            String::new()
        } else {
            signed_times(qq, "y")
        }
    );
    let sol = format!("{}{}", q(alpha).times(&et(a)), signed_times(beta, &et(bb)));
    let ys_num = {
        // Y = (s y0 + y1 + p y0) / (s² + p s + q)
        let c1 = y1 + p * y0;
        format!(
            "{}{}",
            q(y0).times("s"),
            if c1 == 0 {
                String::new()
            } else {
                signed_times(c1, "")
            }
        )
    };
    let den = format!(
        "s^{{2}}{}{}",
        if p == 0 {
            String::new()
        } else {
            signed_times(p, "s")
        },
        if qq == 0 {
            String::new()
        } else {
            signed_times(qq, "")
        }
    );
    let ybig = format!("\\frac{{{ys_num}}}{{{den}}}");
    let value = alpha as f64 * (a as f64).exp() + beta as f64 * (bb as f64).exp();
    let mut b = Build::new("Solve an ODE with the Laplace Transform");
    b.text("Use the Laplace transform to solve").math(format!(
        "{lhs}=0,\\ y\\left(0\\right)={y0},\\ y'\\left(0\\right)={y1}"
    ));
    b.part_function(
        "Transform",
        "Find $Y(s)=\\mathcal{L}\\{y\\}$.",
        "Y(s)=",
        expr_at(&["s"], ybig.clone(), s_samples(bb as f64)),
    );
    b.part_function(
        "Invert",
        "Find $y(t)$.",
        "y(t)=",
        expr_at(&["t"], sol.clone(), t_samples()),
    );
    b.part_number(
        "Find",
        "Find $y(1)$.",
        "y(1)=",
        format!(
            "{}{}",
            q(alpha).times(&exp_tex(a)),
            signed_times(beta, &exp_tex(bb))
        ),
        value,
    );
    b.hint("$\\mathcal{L}\\{y'\\}=sY-y(0)$, $\\mathcal{L}\\{y''\\}=s^2Y-sy(0)-y'(0)$.")
        .hint(format!(
            "The denominator factors as $({})({})$.",
            s_minus(a),
            s_minus(bb)
        ))
        .idea("The Laplace transform turns derivatives into multiplication by $s$ (plus the starting values): $\\mathcal{L}\\{y'\\}=sY-y(0)$. So a linear ODE with its initial conditions becomes an algebra problem for $Y(s)$. Solve for $Y$, split it into partial fractions, and read $y(t)$ off the table.")
        .step(
            "Transform the equation and gather the $Y$ terms.",
            format!("\\left({den}\\right)Y={ys_num}"),
        )
        .why("$\\mathcal{L}\\{y''\\}=s^{2}Y-sy(0)-y'(0)$ and $\\mathcal{L}\\{y'\\}=sY-y(0)$; the initial conditions arrive automatically, no constants to fit later.")
        .step("Solve for $Y$.", format!("Y={ybig}"))
        .why(format!("The bottom is the characteristic polynomial; it factors as $({})({})$.", s_minus(a), s_minus(bb)))
        .step("Partial fractions and invert.", format!("y(t)={sol}"))
        .why("Each $\\frac{A}{s-r}$ inverts to $Ae^{rt}$, and the roots of the bottom are the exponents.");
    let defs = vec![format!("Y\\left(t\\right)={sol}")];
    for t in ["0.3", "0.9"] {
        b.checks(
            vec![
                defs[0].clone(),
                format!(
                    "Y''\\left({t}\\right){}{}",
                    if p == 0 {
                        String::new()
                    } else {
                        format!("+{}Y'\\left({t}\\right)", q(p).paren())
                    },
                    if qq == 0 {
                        String::new()
                    } else {
                        format!("+{}Y\\left({t}\\right)", q(qq).paren())
                    }
                ),
            ],
            0.0,
        );
    }
    b.verify(
        "The initial conditions hold: at $t=0$ the exponentials are $1$.",
        format!("y\\left(0\\right)={alpha}{}={y0}", signed_times(beta, "")),
    );
    b.checks(
        vec![
            format!("f\\left(t\\right)={sol}"),
            format!(
                "\\int_{{0}}^{{40}}f\\left(t\\right)e^{{-6t}}dt-\\left({}\\right)",
                subst(&ybig, &[("s", "6")])
            ),
        ],
        0.0,
    );
    b.done_parts()
}

/// e^{c} written plainly (1 for 0).
fn exp_tex(c: i64) -> String {
    match c {
        0 => String::new(),
        1 => "e".into(),
        _ => format!("e^{{{c}}}"),
    }
}

fn shift(r: &mut Rng) -> Done {
    let a = r.nonzero(-3, 3);
    let w = r.int(1, 4);
    let cosine = r.chance(0.5);
    let wt = if w == 1 {
        "t".to_string()
    } else {
        format!("{w}t")
    };
    let f = format!(
        "{}\\{}\\left({wt}\\right)",
        et(a),
        if cosine { "cos" } else { "sin" }
    );
    let sa = s_minus(a);
    let big = if cosine {
        format!("\\frac{{{sa}}}{{\\left({sa}\\right)^{{2}}+{}}}", w * w)
    } else {
        format!("\\frac{{{w}}}{{\\left({sa}\\right)^{{2}}+{}}}", w * w)
    };
    let inverse = r.chance(0.5);
    let mut b = Build::new(if inverse {
        "Inverse Laplace Transform (Shifting)"
    } else {
        "Laplace Transform (Shifting)"
    });
    if inverse {
        b.text("Find $\\mathcal{L}^{-1}\\{F(s)\\}$ for")
            .math(format!("F\\left(s\\right)={big}"));
        b.part_function("", "", "f(t)=", expr_at(&["t"], f.clone(), t_samples()));
    } else {
        b.text("Find the Laplace transform of")
            .math(format!("f\\left(t\\right)={f}"));
        b.part_function(
            "",
            "",
            "F(s)=",
            expr_at(&["s"], big.clone(), s_samples(a as f64)),
        );
    }
    b.hint("First shifting theorem: $\\mathcal{L}\\{e^{at}g(t)\\}=G(s-a)$.")
        .hint(format!(
            "$G$ is the transform of $\\{}({wt})$.",
            if cosine { "cos" } else { "sin" }
        ))
        .idea("The first shifting theorem: multiplying by $e^{at}$ in time shifts the transform, $\\mathcal{L}\\{e^{at}g\\}=G(s-a)$. Going backwards, a bottom like $(s+3)^{2}+4$ (an unfactorable quadratic after completing the square) signals a damped sine or cosine.")
        .step(
            "The transform without the exponential.",
            if cosine {
                format!("\\frac{{s}}{{s^{{2}}+{}}}", w * w)
            } else {
                format!("\\frac{{{w}}}{{s^{{2}}+{}}}", w * w)
            },
        )
        .why("Read the problem as an exponential times a familiar function; the familiar part's transform comes from the table.")
        .step(
            "Multiplying by $e^{at}$ shifts the transform.",
            "\\mathcal{L}\\left\\{e^{at}g\\left(t\\right)\\right\\}=\\int_{0}^{\\infty}g\\left(t\\right)e^{-\\left(s-a\\right)t}dt=G\\left(s-a\\right)".to_string(),
        )
        .why("The exponential combines with $e^{-st}$, which is the same as using $s-a$ in place of $s$.")
        .step(
            format!("Replace $s$ by ${sa}$."),
            format!("\\mathcal{{L}}\\left\\{{{f}\\right\\}}={big}"),
        );
    b.verify(
        "The poles moved: the transform of the plain cosine or sine blows up at $s=\\pm wi$; after the shift, at $s=a\\pm wi$, so the real part gives the growth or decay rate.",
        format!("s={a}\\pm {w}i"),
    );
    b.checks(
        vec![
            format!("f\\left(t\\right)={f}"),
            format!(
                "\\int_{{0}}^{{40}}f\\left(t\\right)e^{{-6t}}dt-\\left({}\\right)",
                subst(&big, &[("s", "6")])
            ),
        ],
        0.0,
    );
    b.done_parts()
}

fn step(r: &mut Rng) -> Done {
    let c = r.int(1, 3);
    let w = r.int(1, 3);
    let wsq = w * w;
    let big = format!("\\frac{{e^{{-{c}s}}}}{{s^{{2}}+{wsq}}}");
    let sh = format!("t-{c}");
    let sol = if w == 1 {
        format!("H\\left({sh}\\right)\\sin\\left({sh}\\right)")
    } else {
        format!("\\frac{{1}}{{{w}}}H\\left({sh}\\right)\\sin\\left({w}\\left({sh}\\right)\\right)")
    };
    let value_at = (c + 1) as f64;
    let value = (w as f64).sin() / w as f64;
    let mut b = Build::new("Inverse Laplace Transform with a Delay");
    b.text("Find $f(t)=\\mathcal{L}^{-1}\\{F(s)\\}$ for")
        .math(format!("F\\left(s\\right)={big}"));
    b.text("Write the unit step as $H(t)$.");
    b.part_function(
        "Invert",
        "",
        "f(t)=",
        expr_at(
            &["t"],
            sol.clone(),
            vec![
                vec![0.5],
                vec![c as f64 - 0.3],
                vec![c as f64 + 0.4],
                vec![c as f64 + 1.7],
                vec![c as f64 + 3.1],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $f({})$.", num(value_at)),
        &format!("f({})=", num(value_at)),
        if w == 1 {
            "\\sin\\left(1\\right)".into()
        } else {
            format!("\\frac{{\\sin\\left({w}\\right)}}{{{w}}}")
        },
        value,
    );
    b.hint("Second shifting theorem: $\\mathcal{L}\\{H(t-c)g(t-c)\\}=e^{-cs}G(s)$.")
        .hint(format!("$\\frac{{1}}{{s^2+{wsq}}}$ is the transform of $\\frac{{\\sin {w}t}}{{{w}}}$."))
        .idea("The second shifting theorem: a factor $e^{-cs}$ in the transform means a delay by $c$ in time. So invert the rest as usual, then shift that function right by $c$ and switch it on at $t=c$ with the unit step $H(t-c)$. Before $t=c$ the function is $0$.")
        .step("Without the delay.", format!("\\mathcal{{L}}^{{-1}}\\left\\{{\\frac{{1}}{{s^{{2}}+{wsq}}}\\right\\}}=\\frac{{\\sin\\left({w}t\\right)}}{{{w}}}"))
        .why(format!("$\\mathcal{{L}}\\{{\\sin\\omega t\\}}=\\frac{{\\omega}}{{s^{{2}}+\\omega^{{2}}}}$, so dividing by $\\omega={w}$ matches the top."))
        .step(format!("Delay it by {c}."), format!("f(t)={sol}"))
        .why(format!("$e^{{-{c}s}}$ means: replace $t$ by $t-{c}$, and switch on at $t={c}$ with the step $H(t-{c})$."))
        .step(format!("Put in $t={}$, where the step is on.", num(value_at)), format!("f\\left({}\\right)={}", num(value_at), if w == 1 { "\\sin\\left(1\\right)".to_string() } else { format!("\\frac{{\\sin\\left({w}\\right)}}{{{w}}}") }));
    b.verify(
        format!("Before the delay the function is $0$: $f(t)=0$ for $t<{c}$."),
        format!("f\\left({}\\right)=0", num(c as f64 - 0.5)),
    );
    b.checks(
        vec![
            format!("f\\left(t\\right)={sol}"),
            format!(
                "\\int_{{0}}^{{40}}f\\left(t\\right)e^{{-2t}}dt-\\left({}\\right)",
                subst(&big, &[("s", "2")])
            ),
        ],
        0.0,
    );
    b.done_parts()
}

fn fourier(r: &mut Rng) -> Done {
    let a = r.int(1, 3);
    let kind = r.int(0, 2);
    let (f, big): (String, String) = match kind {
        0 => (
            format!(
                "e^{{-{}\\left|x\\right|}}",
                if a == 1 { String::new() } else { a.to_string() }
            ),
            format!("\\frac{{{}}}{{{}+\\omega^{{2}}}}", 2 * a, a * a),
        ),
        1 => (
            format!("\\begin{{cases}}1&|x|<{a}\\\\0&\\text{{otherwise}}\\end{{cases}}"),
            format!(
                "\\frac{{2\\sin\\left({}\\omega\\right)}}{{\\omega}}",
                if a == 1 { String::new() } else { a.to_string() }
            ),
        ),
        _ => (
            format!(
                "e^{{-{}x^{{2}}}}",
                if a == 1 { String::new() } else { a.to_string() }
            ),
            format!(
                "\\sqrt{{\\frac{{\\pi}}{{{a}}}}}e^{{-\\frac{{\\omega^{{2}}}}{{{}}}}}",
                4 * a
            ),
        ),
    };
    let mut b = Build::new("Fourier Transform");
    b.text("With $\\hat{f}(\\omega)=\\int_{-\\infty}^{\\infty}f(x)e^{-i\\omega x}dx$, find the Fourier transform of")
        .math(format!("f\\left(x\\right)={f}"));
    b.part_function(
        "",
        "",
        "\\hat{f}(\\omega)=",
        expr_at(
            &["\\omega"],
            big.clone(),
            vec![vec![0.3], vec![0.9], vec![1.7], vec![2.6], vec![4.1]],
        ),
    );
    let (h1, h2) = match kind {
        0 => ("$f$ is even, so $\\hat f=2\\int_0^\\infty e^{-ax}\\cos\\omega x\\,dx$.", "$\\int_0^\\infty e^{-ax}\\cos\\omega x\\,dx=\\frac{a}{a^2+\\omega^2}$."),
        1 => ("Only $-a<x<a$ contributes: $\\int_{-a}^{a}e^{-i\\omega x}dx$.", "$\\frac{e^{i\\omega a}-e^{-i\\omega a}}{i\\omega}=\\frac{2\\sin a\\omega}{\\omega}$."),
        _ => ("Complete the square in the exponent: $-ax^2-i\\omega x=-a\\left(x+\\frac{i\\omega}{2a}\\right)^2-\\frac{\\omega^2}{4a}$.", "$\\int e^{-au^2}du=\\sqrt{\\pi/a}$."),
    };
    b.hint(h1).hint(h2);
    b.idea("The Fourier transform measures how much of each frequency $\\omega$ is in $f$. For an even function it is real. Each standard shape has a standard transform: a two-sided exponential gives a Lorentzian, a box gives $\\frac{\\sin}{\\omega}$, and a Gaussian gives another Gaussian. Narrow in $x$ always means wide in $\\omega$.");
    b.step(
        "Write the definition.",
        format!("\\hat{{f}}\\left(\\omega\\right)=\\int_{{-\\infty}}^{{\\infty}}{}e^{{-i\\omega x}}dx", if kind == 1 { "1_{|x|<a}".to_string() } else { f.clone() }),
    )
    .why(match kind { 0 => "$f$ is even, so the sine part of $e^{-i\\omega x}=\\cos\\omega x-i\\sin\\omega x$ integrates to $0$; only $2\\int_0^\\infty f\\cos\\omega x\\,dx$ is left.", 1 => "The box is zero outside $(-a,a)$, so only that interval contributes.", _ => "Combine the exponents into one: $-ax^{2}-i\\omega x$." })
    .step(
        match kind { 0 => "Use $\\int_0^\\infty e^{-ax}\\cos\\omega x\\,dx=\\frac{a}{a^{2}+\\omega^{2}}$.", 1 => "Integrate the exponential directly.", _ => "Complete the square and use the Gaussian integral." },
        match kind { 0 => format!("2\\cdot\\frac{{{a}}}{{{}+\\omega^{{2}}}}", a * a), 1 => format!("\\left[\\frac{{e^{{-i\\omega x}}}}{{-i\\omega}}\\right]_{{-{a}}}^{{{a}}}=\\frac{{e^{{i{a}\\omega}}-e^{{-i{a}\\omega}}}}{{i\\omega}}"), _ => format!("e^{{-\\frac{{\\omega^{{2}}}}{{{}}}}}\\int e^{{-{a}u^{{2}}}}du", 4 * a) },
    )
    .why(match kind { 0 => "That integral is the real part of $\\int_0^\\infty e^{-(a-i\\omega)x}dx=\\frac{1}{a-i\\omega}$.", 1 => "$e^{i\\theta}-e^{-i\\theta}=2i\\sin\\theta$ turns it into a real sine.", _ => "Shifting the contour by $\\frac{i\\omega}{2a}$ doesn't change the Gaussian integral, $\\sqrt{\\pi/a}$." })
    .step(
        "Work out the integral.",
        format!("\\hat{{f}}\\left(\\omega\\right)={big}"),
    );
    b.verify(
        "At $\\omega=0$ the transform is the total area under $f$.",
        format!("\\hat{{f}}\\left(0\\right)=\\int_{{-\\infty}}^{{\\infty}}f\\,dx"),
    );
    let real = match kind {
        0 => format!("2\\int_{{0}}^{{\\infty}}e^{{-{a}x}}\\cos\\left(1.3x\\right)dx"),
        1 => format!("2\\int_{{0}}^{{{a}}}\\cos\\left(1.3x\\right)dx"),
        _ => format!("2\\int_{{0}}^{{\\infty}}e^{{-{a}x^{{2}}}}\\cos\\left(1.3x\\right)dx"),
    };
    b.check(
        &[&format!(
            "{real}-\\left({}\\right)",
            big.replace("\\omega", "\\left(1.3\\right)")
        )],
        0.0,
    );
    b.done_parts()
}

// ---- Hard -------------------------------------------------------------------

fn convolution(r: &mut Rng) -> Done {
    let (a, bb) = loop {
        let a = r.int(-2, 3);
        let bb = r.int(-2, 3);
        if a > bb {
            break (a, bb);
        }
    };
    let d = a - bb;
    let sol = format!(
        "\\frac{{{}-{}}}{{{d}}}",
        if a == 0 { "1".into() } else { et(a) },
        if bb == 0 { "1".into() } else { et(bb) }
    );
    let value = ((a as f64).exp() - (bb as f64).exp()) / d as f64;
    let mut b = Build::new("Convolution");
    b.text(format!(
        "Let $f(t)={}$ and $g(t)={}$. Find the convolution $(f*g)(t)=\\int_0^t f(\\tau)g(t-\\tau)\\,d\\tau$.",
        if a == 0 { "1".into() } else { et(a) },
        if bb == 0 { "1".into() } else { et(bb) }
    ));
    b.part_function(
        "Convolve",
        "",
        "(f*g)(t)=",
        expr_at(&["t"], sol.clone(), t_samples()),
    );
    b.part_number(
        "Find",
        "Find $(f*g)(1)$.",
        "(f*g)(1)=",
        format!(
            "\\frac{{{}-{}}}{{{d}}}",
            if a == 0 { "1".into() } else { exp_tex(a) },
            if bb == 0 { "1".into() } else { exp_tex(bb) }
        ),
        value,
    );
    b.hint("Either integrate directly, or multiply the transforms: $\\mathcal{L}\\{f*g\\}=F(s)G(s)$.")
        .hint(format!("$F(s)G(s)=\\frac{{1}}{{({})({})}}$; split it in partial fractions.", s_minus(a), s_minus(bb)))
        .idea("The convolution $(f*g)(t)=\\int_0^{t}f(\\tau)g(t-\\tau)d\\tau$ mixes two functions by sliding one past the other. Its Laplace transform is just the product $F(s)G(s)$. Multiplying two simple fractions and splitting them again is quicker than doing the integral.")
        .step("Transforms multiply.", format!("\\frac{{1}}{{\\left({}\\right)\\left({}\\right)}}=\\frac{{1}}{{{d}}}\\left(\\frac{{1}}{{{}}}-\\frac{{1}}{{{}}}\\right)", s_minus(a), s_minus(bb), s_minus(a), s_minus(bb)))
        .why("The convolution theorem: $\\mathcal{L}\\{f*g\\}=F(s)G(s)$, so a hard integral in time is a product in $s$.")
        .step("Invert.", format!("(f*g)(t)={sol}"))
        .why("Each simple fraction inverts to an exponential.")
        .step("Put in $t=1$.", format!("(f*g)(1)={}", subst(&sol, &[("t", "1")])));
    b.verify(
        "Direct check: $\\int_0^{t}e^{a\\tau}e^{b(t-\\tau)}d\\tau=e^{bt}\\int_0^{t}e^{(a-b)\\tau}d\\tau$ gives the same answer.",
        format!("(f*g)(t)={sol}"),
    );
    b.check(
        &[&format!(
            "\\int_{{0}}^{{1}}e^{{{a}u}}e^{{{bb}\\left(1-u\\right)}}du"
        )],
        value,
    );
    b.done_parts()
}

fn step_ode(r: &mut Rng) -> Done {
    let w = r.int(1, 3);
    let c = r.int(1, 2);
    let wsq = w * w;
    let ybig = format!("\\frac{{e^{{-{c}s}}}}{{s\\left(s^{{2}}+{wsq}\\right)}}");
    let sh = format!("t-{c}");
    let sol = format!("\\frac{{1}}{{{wsq}}}H\\left({sh}\\right)\\left(1-\\cos\\left({}\\left({sh}\\right)\\right)\\right)", if w == 1 { String::new() } else { w.to_string() });
    let t1 = (c + 2) as f64;
    let value = (1.0 - (2.0 * w as f64).cos()) / wsq as f64;
    let mut b = Build::new("ODE with a Switched-On Force");
    b.text("Solve, with the unit step $H$,").math(format!(
        "y''+{}y=H\\left({sh}\\right),\\ y\\left(0\\right)=0,\\ y'\\left(0\\right)=0",
        if wsq == 1 {
            String::new()
        } else {
            wsq.to_string()
        }
    ));
    b.part_function(
        "Transform",
        "Find $Y(s)$.",
        "Y(s)=",
        expr_at(&["s"], ybig.clone(), s_samples(0.0)),
    );
    b.part_function(
        "Invert",
        "Find $y(t)$.",
        "y(t)=",
        expr_at(
            &["t"],
            sol.clone(),
            vec![
                vec![0.5],
                vec![c as f64 - 0.3],
                vec![c as f64 + 0.4],
                vec![c as f64 + 1.7],
                vec![c as f64 + 3.1],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $y({})$.", num(t1)),
        &format!("y({})=", num(t1)),
        format!("\\frac{{1-\\cos\\left({}\\right)}}{{{wsq}}}", 2 * w),
        value,
    );
    b.hint("$\\mathcal{L}\\{H(t-c)\\}=\\frac{e^{-cs}}{s}$.")
        .hint(format!("$\\frac{{1}}{{s(s^2+{wsq})}}=\\frac{{1}}{{{wsq}}}\\left(\\frac{{1}}{{s}}-\\frac{{s}}{{s^2+{wsq}}}\\right)$."))
        .idea("A force switched on at $t=c$ is a unit step $H(t-c)$, whose transform $\\frac{e^{-cs}}{s}$ carries the delay as a factor $e^{-cs}$. Solve the algebra as usual, invert without that factor, then delay the answer by $c$. Nothing happens before the switch.")
        .step("Transform: $(s^2+\\omega^2)Y=\\frac{e^{-cs}}{s}$.", format!("Y={ybig}"))
        .why("$\\mathcal{L}\\{H(t-c)\\}=\\frac{e^{-cs}}{s}$, and zero initial conditions mean no extra terms.")
        .step("Partial fractions without the delay.", format!("\\frac{{1}}{{s\\left(s^{{2}}+{wsq}\\right)}}=\\frac{{1}}{{{wsq}}}\\left(\\frac{{1}}{{s}}-\\frac{{s}}{{s^{{2}}+{wsq}}}\\right)"))
        .why(format!("These invert to $\\frac{{1}}{{{wsq}}}\\left(1-\\cos {w}t\\right)$."))
        .step("Partial fractions, then delay by $c$.", format!("y={sol}"));
    b.verify(
        "Before the switch, nothing moves: $y=0$ for $t<c$. Afterwards the mass oscillates about the new balance point $\\frac{1}{\\omega^{2}}$.",
        format!("0\\le y\\le\\frac{{2}}{{{wsq}}}"),
    );
    b.checks(
        vec![
            format!("Y\\left(t\\right)={sol}"),
            format!(
                "Y''\\left({}\\right)+{wsq}Y\\left({}\\right)",
                c as f64 + 0.7,
                c as f64 + 0.7
            ),
        ],
        1.0,
    );
    b.done_parts()
}

fn parseval(r: &mut Rng) -> Done {
    let k = r.int(1, 3);
    // f(x) = kx on (−π, π): b_n = 2k(−1)^{n+1}/n; Σ b_n² = (1/π)∫ k²x² = 2k²π²/3.
    let coef = format!("\\frac{{{}\\left(-1\\right)^{{n+1}}}}{{n}}", 2 * k);
    let sum = Lin::of(Q::new((2 * k * k) as i128, 3), named("\\pi^{2}", PI * PI));
    let mut b = Build::new("Parseval's Identity");
    b.text(format!(
        "Let $f(x)={}$ on $-\\pi<x<\\pi$, with Fourier sine coefficients $b_n$.",
        if k == 1 { "x".into() } else { format!("{k}x") }
    ));
    b.part_function(
        "b_n",
        "Find $b_n$.",
        "b_{n}=",
        expr(&["n"], coef.clone(), &[&[1.0], &[2.0], &[3.0], &[5.0]]),
    );
    b.part_number(
        "Sum",
        "Use Parseval's identity to find $\\sum_{n=1}^{\\infty}b_n^2$.",
        "\\sum b_{n}^{2}=",
        sum.latex(),
        sum.value(),
    );
    b.part_number(
        "Basel",
        "Hence find $\\sum_{n=1}^{\\infty}\\frac{1}{n^2}$.",
        "\\sum\\frac{1}{n^{2}}=",
        "\\frac{\\pi^{2}}{6}",
        PI * PI / 6.0,
    );
    b.hint("$b_n=\\frac{1}{\\pi}\\int_{-\\pi}^{\\pi}f(x)\\sin nx\\,dx$.")
        .hint("Parseval: $\\frac{1}{\\pi}\\int_{-\\pi}^{\\pi}f^2\\,dx=\\frac{a_0^2}{2}+\\sum(a_n^2+b_n^2)$.")
        .idea("Parseval's identity says the energy of a function equals the energy of its Fourier coefficients: $\\frac{1}{\\pi}\\int_{-\\pi}^{\\pi}f^{2}dx=\\frac{a_0^{2}}{2}+\\sum(a_n^{2}+b_n^{2})$. Use it with a function whose coefficients you know, and an infinite sum turns into an easy integral. With $f=x$ it gives Euler's $\\sum\\frac{1}{n^{2}}=\\frac{\\pi^{2}}{6}$.")
        .step("The coefficients.", format!("b_{{n}}={coef}"))
        .why("$f=kx$ is odd, so only sine terms; by parts, $b_n=\\frac{2k(-1)^{n+1}}{n}$.")
        .step("Parseval's identity.", format!("\\sum b_{{n}}^{{2}}=\\frac{{1}}{{\\pi}}\\int_{{-\\pi}}^{{\\pi}}{}x^{{2}}dx={}", k * k, sum.latex()))
        .why("Think of the sines as perpendicular axes: the squared length of $f$ is the sum of its squared components, like Pythagoras.")
        .step(format!("$b_n^2=\\frac{{{}}}{{n^2}}$, so divide by {}.", 4 * k * k, 4 * k * k), "\\sum\\frac{1}{n^{2}}=\\frac{\\pi^{2}}{6}");
    b.verify(
        "Partial sums creep up to it: $1+\\frac{1}{4}+\\frac{1}{9}\\approx 1.361$, and $\\frac{\\pi^{2}}{6}\\approx 1.645$.",
        "\\frac{\\pi^{2}}{6}\\approx 1.6449".to_string(),
    );
    b.check(
        &[&format!(
            "\\frac{{1}}{{\\pi}}\\int_{{-\\pi}}^{{\\pi}}{}x^{{2}}dx",
            k * k
        )],
        sum.value(),
    );
    b.done_parts()
}

// ---- Expert -----------------------------------------------------------------

fn integral_eq(r: &mut Rng) -> Done {
    let a = r.int(1, 4);
    let lin = r.chance(0.5);
    // y = f + ∫₀ᵗ sin(t−τ) y(τ) dτ ⇒ Y = F (s²+1)/s².
    let (f, ybig, sol, at2) = if lin {
        // f = a t: Y = a(s²+1)/s⁴ = a/s² + a/s⁴ ⇒ y = a(t + t³/6)
        (
            q(a).times("t"),
            format!("\\frac{{{a}\\left(s^{{2}}+1\\right)}}{{s^{{4}}}}"),
            format!(
                "{}\\left(t+\\frac{{t^{{3}}}}{{6}}\\right)",
                if a == 1 { String::new() } else { a.to_string() }
            ),
            a as f64 * (2.0 + 8.0 / 6.0),
        )
    } else {
        // f = a: Y = a(s²+1)/s³ ⇒ y = a(1 + t²/2)
        (
            a.to_string(),
            format!("\\frac{{{a}\\left(s^{{2}}+1\\right)}}{{s^{{3}}}}"),
            format!(
                "{}\\left(1+\\frac{{t^{{2}}}}{{2}}\\right)",
                if a == 1 { String::new() } else { a.to_string() }
            ),
            a as f64 * 3.0,
        )
    };
    let mut b = Build::new("Integral Equation");
    b.text("Solve for $y(t)$:").math(format!("y\\left(t\\right)={f}+\\int_{{0}}^{{t}}\\sin\\left(t-\\tau\\right)y\\left(\\tau\\right)d\\tau"));
    b.part_function(
        "Transform",
        "Find $Y(s)$.",
        "Y(s)=",
        expr_at(&["s"], ybig.clone(), s_samples(0.0)),
    );
    b.part_function(
        "Invert",
        "Find $y(t)$.",
        "y(t)=",
        expr_at(&["t"], sol.clone(), t_samples()),
    );
    b.part_number(
        "Find",
        "Find $y(2)$.",
        "y(2)=",
        subst(&sol, &[("t", "2")]),
        at2,
    );
    b.hint("The integral is the convolution $\\sin * y$, whose transform is $\\frac{Y}{s^2+1}$.")
        .hint("Solve $Y=F+\\frac{Y}{s^2+1}$ for $Y$.")
        .idea("The integral $\\int_0^{t}\\sin(t-\\tau)y(\\tau)d\\tau$ is a convolution $\\sin*y$. Under the Laplace transform it becomes the product $\\frac{1}{s^{2}+1}Y$, so the integral equation turns into a linear equation for $Y$.")
        .step(
            "Transform: the integral is a convolution.",
            format!("Y=\\mathcal{{L}}\\left\\{{{f}\\right\\}}+\\frac{{Y}}{{s^{{2}}+1}}"),
        )
        .why("$\\mathcal{L}\\{\\sin t\\}=\\frac{1}{s^{2}+1}$ and the convolution theorem multiplies transforms.")
        .step("Solve for $Y$.", format!("Y={ybig}"))
        .why("$Y\\left(1-\\frac{1}{s^{2}+1}\\right)=F$, and $1-\\frac{1}{s^{2}+1}=\\frac{s^{2}}{s^{2}+1}$.")
        .step("Split and invert.", format!("y(t)={sol}"))
        .why("Split into powers of $\\frac{1}{s}$; $\\mathcal{L}^{-1}\\left\\{\\frac{1}{s^{k+1}}\\right\\}=\\frac{t^{k}}{k!}$.");
    b.verify(
        "At $t=0$ the integral is $0$, so $y(0)$ must equal the forcing term's value there.",
        format!("y\\left(0\\right)={}", subst(&sol, &[("t", "0")])),
    );
    b.checks(
        vec![format!("y\\left(t\\right)={sol}"), format!("y\\left(1.3\\right)-{}-\\int_{{0}}^{{1.3}}\\sin\\left(1.3-u\\right)y\\left(u\\right)du", if lin { format!("{a}\\cdot1.3") } else { a.to_string() })],
        0.0,
    );
    b.done_parts()
}

fn fourier_ode(r: &mut Rng) -> Done {
    let a = r.int(1, 3);
    let asq = a * a;
    let ubig = format!("\\frac{{1}}{{\\omega^{{2}}+{asq}}}");
    let sol = format!(
        "\\frac{{e^{{-{}\\left|x\\right|}}}}{{{}}}",
        if a == 1 { String::new() } else { a.to_string() },
        2 * a
    );
    let value = (-(a as f64)).exp() / (2 * a) as f64;
    let mut b = Build::new("Solve an ODE with the Fourier Transform");
    b.text(format!(
        "Find the solution of $u''-{}u=-\\delta(x)$ that tends to 0 as $x\\to\\pm\\infty$, using $\\hat{{u}}(\\omega)=\\int_{{-\\infty}}^{{\\infty}}u(x)e^{{-i\\omega x}}dx$.",
        if asq == 1 { String::new() } else { asq.to_string() }
    ));
    b.part_function(
        "Transform",
        "Find $\\hat{u}(\\omega)$.",
        "\\hat{u}(\\omega)=",
        expr_at(
            &["\\omega"],
            ubig.clone(),
            vec![vec![0.3], vec![0.9], vec![1.7], vec![2.6]],
        ),
    );
    b.part_function(
        "Invert",
        "Find $u(x)$.",
        "u(x)=",
        expr_at(
            &["x"],
            sol.clone(),
            vec![vec![-1.4], vec![-0.3], vec![0.5], vec![1.2], vec![2.7]],
        ),
    );
    b.part_number(
        "Find",
        "Find $u(1)$.",
        "u(1)=",
        format!("\\frac{{e^{{-{a}}}}}{{{}}}", 2 * a),
        value,
    );
    b.hint("Transforming turns $u''$ into $-\\omega^2\\hat u$, and $\\delta$ into 1.")
        .hint("$e^{-a|x|}$ has transform $\\frac{2a}{a^2+\\omega^2}$.")
        .idea("The Fourier transform turns $\\frac{d}{dx}$ into multiplication by $i\\omega$, so $u''$ becomes $-\\omega^{2}\\hat u$ and the ODE becomes an algebraic equation. The point source $\\delta$ transforms to $1$. Solve for $\\hat u$ and recognise it as a known transform; the answer decays both ways from the source.")
        .step(
            "Transform.",
            format!("-\\omega^{{2}}\\hat{{u}}-{}\\hat{{u}}=-1\\Rightarrow\\hat{{u}}={ubig}", if asq == 1 { String::new() } else { asq.to_string() }),
        )
        .why("$\\widehat{u''}=(i\\omega)^{2}\\hat u=-\\omega^{2}\\hat u$, and $\\hat\\delta=1$; the ODE becomes algebra.")
        .step(
            "Match a known transform pair.",
            format!("\\mathcal{{F}}\\left\\{{e^{{-{}\\left|x\\right|}}\\right\\}}=\\frac{{{}}}{{\\omega^{{2}}+{asq}}}", if a == 1 { String::new() } else { a.to_string() }, 2 * a),
        )
        .why(format!("Our $\\hat u$ is this divided by ${}$.", 2 * a))
        .step("Invert with the known pair.", format!("u(x)={sol}"));
    b.verify(
        "Jump check: $u'$ jumps by $-1$ across $x=0$ (from $\\frac{1}{2}$ to $-\\frac{1}{2}$), which is exactly what $-\\delta$ requires.",
        format!("u'\\left(0^{{+}}\\right)-u'\\left(0^{{-}}\\right)=-1"),
    );
    b.checks(
        vec![
            format!("u\\left(x\\right)={sol}"),
            format!("u''\\left(0.7\\right)-{asq}u\\left(0.7\\right)"),
        ],
        0.0,
    );
    b.done_parts()
}

fn periodic(r: &mut Rng) -> Done {
    let a = r.int(1, 3);
    let big = format!(
        "\\frac{{1}}{{s\\left(1+e^{{-{}s}}\\right)}}",
        if a == 1 { String::new() } else { a.to_string() }
    );
    let mut b = Build::new("Laplace Transform of a Square Wave");
    b.text(format!(
        "$f(t)$ is a square wave of period {}: $f=1$ for $0\\le t<{a}$, $f=0$ for ${a}\\le t<{}$, and so on. Find its Laplace transform.",
        2 * a,
        2 * a
    ));
    b.part_function(
        "",
        "",
        "F(s)=",
        expr_at(&["s"], big.clone(), s_samples(0.0)),
    );
    b.hint("For period $p$: $\\mathcal{L}\\{f\\}=\\frac{1}{1-e^{-ps}}\\int_0^p f(t)e^{-st}dt$.")
        .hint("$1-e^{-2as}=(1-e^{-as})(1+e^{-as})$.")
        .idea("A periodic function is one period repeated forever. Its Laplace transform is the transform of one period divided by $1-e^{-ps}$, because each repeat is a delayed copy and the delays form a geometric series. For a square wave the result simplifies by a difference of squares.")
        .step(
            "One period's integral.",
            format!("\\int_{{0}}^{{{a}}}e^{{-st}}dt=\\frac{{1-e^{{-{a}s}}}}{{s}}"),
        )
        .why("Each later period is the first one delayed by a multiple of $p$, and the delays add up to a geometric series $\\sum e^{-kps}=\\frac{1}{1-e^{-ps}}$.")
        .step("Factor the bottom.", format!("1-e^{{-{}s}}=\\left(1-e^{{-{}s}}\\right)\\left(1+e^{{-{}s}}\\right)", if a == 1 { "2".to_string() } else { (2 * a).to_string() }, if a == 1 { String::new() } else { a.to_string() }, if a == 1 { String::new() } else { a.to_string() }))
        .why("Difference of squares, with $e^{-2as}=(e^{-as})^{2}$.")
        .step("Divide by $1-e^{-ps}$ and cancel.", format!("F(s)={big}"));
    b.verify(
        "Average check: for small $s$ the transform behaves like $\\frac{\\text{average}}{s}$; the square wave's average is $\\frac{1}{2}$.",
        "sF(s)\\to\\frac{1}{2}".to_string(),
    );
    b.check(
        &[&format!(
            "\\sum_{{k=0}}^{{40}}\\int_{{{}k}}^{{{}k+{a}}}e^{{-1.5t}}dt-\\left({}\\right)",
            2 * a,
            2 * a,
            subst(&big, &[("s", "1.5")])
        )],
        0.0,
    );
    b.done_parts()
}
