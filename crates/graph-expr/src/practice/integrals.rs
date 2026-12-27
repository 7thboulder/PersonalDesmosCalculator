//! Integral templates, beginner to hard.

use super::exact::*;
use super::{template, Build, Done, Kind, Level, Rng, Template};

const I: Kind = Kind::Integral;

pub(super) static TEMPLATES: [Template; 22] = [
    template("int-poly", I, Level::Beginner, "Power rule", poly_rule),
    template("int-exp", I, Level::Beginner, "Exponentials", exp_rule),
    template(
        "int-log-deriv",
        I,
        Level::Beginner,
        "Logarithmic integrals",
        log_deriv,
    ),
    template(
        "int-trig",
        I,
        Level::Beginner,
        "Trigonometric integrals",
        trig_basic,
    ),
    template(
        "int-parts-exp",
        I,
        Level::Easy,
        "Integration by parts",
        parts_exp,
    ),
    template(
        "int-parts-trig",
        I,
        Level::Easy,
        "Integration by parts",
        parts_trig,
    ),
    template(
        "int-partial",
        I,
        Level::Easy,
        "Partial fractions",
        partial_fractions,
    ),
    template("int-usub-root", I, Level::Easy, "u-substitution", usub_root),
    template(
        "int-improper-exp",
        I,
        Level::Easy,
        "Improper integrals",
        improper_exp,
    ),
    template("int-root-sub", I, Level::Easy, "Substitution", root_sub),
    template(
        "int-wallis",
        I,
        Level::Medium,
        "Powers of sine and cosine",
        wallis,
    ),
    template("int-king", I, Level::Medium, "Symmetry (King's rule)", king),
    template(
        "int-arctan",
        I,
        Level::Medium,
        "Completing the square",
        arctan_quad,
    ),
    template(
        "int-exp-sin",
        I,
        Level::Medium,
        "Integration by parts twice",
        exp_sin,
    ),
    template("int-beta", I, Level::Medium, "Beta function", beta),
    template("int-xlnx", I, Level::Medium, "Integration by parts", x_ln_x),
    template("int-gauss", I, Level::Medium, "Gaussian integrals", gauss),
    template(
        "int-frullani",
        I,
        Level::Hard,
        "Frullani integrals",
        frullani,
    ),
    template(
        "int-feynman",
        I,
        Level::Hard,
        "Differentiating under the integral",
        feynman,
    ),
    template("int-gamma-log", I, Level::Hard, "Gamma function", gamma_log),
    template("int-zeta", I, Level::Hard, "Zeta values", zeta),
    template(
        "int-rational-inf",
        I,
        Level::Hard,
        "Beta function",
        rational_inf,
    ),
];

fn int(a: &str, b: &str, body: &str) -> String {
    format!("\\int_{{{a}}}^{{{b}}}{body}dx")
}

fn q(n: i64) -> Q {
    Q::int(n)
}

/// With a + in front unless it starts with a minus.
pub(super) fn signed(s: String) -> String {
    if s.starts_with('-') {
        s
    } else {
        format!("+{s}")
    }
}

/// A coefficient in front of a bracket or function: `3`, `-`, ``.
fn coef(c: i64) -> String {
    match c {
        1 => String::new(),
        -1 => "-".into(),
        _ => c.to_string(),
    }
}

// ---- Beginner ---------------------------------------------------------------

fn poly_rule(r: &mut Rng) -> Done {
    let deg = r.int(2, 3) as usize;
    let mut c: Vec<Q> = (0..=deg).map(|_| q(r.int(-5, 5))).collect();
    if c[0].is_zero() {
        c[0] = q(r.nonzero(-4, 4));
    }
    let a = r.int(-2, 1);
    let b = a + r.int(1, 3);
    let f = poly(&c, "x");
    let big = antideriv(&c);
    let fa = eval(&big, q(a));
    let fb = eval(&big, q(b));
    let ans = fb - fa;
    let problem = int(
        &a.to_string(),
        &b.to_string(),
        &format!("\\left({f}\\right)"),
    );
    let mut p = Build::new("Definite Integral of a Polynomial");
    p.math(&problem)
        .hint("Integrate each term with the power rule: $\\int x^{n}dx=\\frac{x^{n+1}}{n+1}$.")
        .hint(format!(
            "An antiderivative is $F(x)={}$. Work out $F({b})-F({a})$.",
            poly(&big, "x")
        ))
        .step(
            "Integrate term by term with the power rule.",
            format!(
                "{problem}=\\left[{}\\right]_{{{a}}}^{{{b}}}",
                poly(&big, "x")
            ),
        )
        .step(
            format!("Put in the bounds: $F({b})-F({a})$."),
            format!("={}-{}", fb.paren(), fa.paren()),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.f());
    p.done(&Lin::q(ans))
}

fn exp_rule(r: &mut Rng) -> Done {
    let k = r.nonzero(-3, 3);
    let c = r.pick(&[1, 2, 3, 4, 6]) * if r.chance(0.2) { -1 } else { 1 };
    let b = r.int(1, 2);
    let problem = int(
        "0",
        &b.to_string(),
        &format!("{}e^{{{}}}", coef(c), Q::int(k).times("x")),
    );
    // (c/k)(e^{kb} - 1)
    let ck = q(c) / q(k);
    let mut ans = Lin::of(ck, exp(q(k * b)));
    ans.add(-ck, one());
    let mut p = Build::new("Definite Integral of an Exponential");
    p.math(&problem)
        .hint("$\\int e^{kx}dx=\\frac{1}{k}e^{kx}+C$.")
        .hint(format!(
            "Here $k={k}$, so an antiderivative is ${}$.",
            ck.times(&format!("e^{{{}}}", q(k).times("x")))
        ))
        .step(
            format!("Integrate: $\\int e^{{kx}}dx=\\frac{{1}}{{k}}e^{{kx}}$ with $k={k}$."),
            format!(
                "{problem}=\\left[{}\\right]_{{0}}^{{{b}}}",
                ck.times(&format!("e^{{{}}}", q(k).times("x")))
            ),
        )
        .step(
            "Put in the bounds; $e^{0}=1$.",
            format!("={}\\left({}-1\\right)", ck.latex(), exp(q(k * b)).latex),
        )
        .step("Expand.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn log_deriv(r: &mut Rng) -> Done {
    loop {
        let pp = r.int(-4, 4);
        let qq = r.int(-6, 8);
        let a = r.int(0, 3);
        let b = a + r.int(1, 3);
        let m = r.pick(&[1, 1, 2, 3]);
        let den = |x: i64| x * x + pp * x + qq;
        // The denominator must stay positive over the interval.
        let vertex = -(pp as f64) / 2.0;
        let lowest = if vertex > a as f64 && vertex < b as f64 {
            vertex * vertex + pp as f64 * vertex + qq as f64
        } else {
            den(a).min(den(b)) as f64
        };
        if lowest <= 0.0 || den(a) == den(b) {
            continue;
        }
        let num = polyi(&[2 * m, m * pp], "x");
        let d = polyi(&[1, pp, qq], "x");
        let problem = int(
            &a.to_string(),
            &b.to_string(),
            &format!("\\frac{{{num}}}{{{d}}}"),
        );
        let ratio = Q::new(den(b) as i128, den(a) as i128);
        let ans = ln_lin(ratio).scale(q(m));
        let mut p = Build::new("Definite Integral of a Rational Function");
        p.math(&problem)
            .hint("Compare the top with the derivative of the bottom.")
            .hint(format!("Let $u={d}$. Then $du=\\left({}\\right)dx$.", polyi(&[2, pp], "x")))
            .step(
                format!("The top is ${}$ times the derivative of the bottom, so with $u={d}$ the integral is ${}\\ln|u|$.", m, coef(m)),
                format!("{problem}=\\left[{}\\ln\\left|{d}\\right|\\right]_{{{a}}}^{{{b}}}", coef(m)),
            )
            .step(
                format!("At $x={b}$ the bottom is ${}$; at $x={a}$ it is ${}$.", den(b), den(a)),
                format!("={}\\left(\\ln{}-\\ln{}\\right)", coef(m), den(b), den(a)),
            )
            .step("Combine the logarithms.", format!("={}", ans.latex()))
            .check(&[&problem], ans.value());
        return p.done(&ans);
    }
}

/// cos and sin of π/m, exactly.
fn trig_at(m: i64) -> (Lin, Lin) {
    let half = Q::new(1, 2);
    match m {
        2 => (Lin::new(), Lin::q(Q::ONE)),
        3 => (Lin::q(half), sqrt_lin(Q::int(3)).scale(half)),
        4 => (
            sqrt_lin(Q::int(2)).scale(half),
            sqrt_lin(Q::int(2)).scale(half),
        ),
        6 => (sqrt_lin(Q::int(3)).scale(half), Lin::q(half)),
        _ => unreachable!(),
    }
}

fn trig_basic(r: &mut Rng) -> Done {
    let m = r.pick(&[2, 3, 4, 6]);
    let a = r.nonzero(-4, 4);
    let b = r.nonzero(-4, 4);
    let top = format!("\\frac{{\\pi}}{{{m}}}");
    let sin_part = format!("{}\\sin\\left(x\\right)", coef(a));
    let cos_part = format!("{}\\cos\\left(x\\right)", coef(b));
    let body = if b > 0 {
        format!("\\left({sin_part}+{cos_part}\\right)")
    } else {
        format!("\\left({sin_part}{cos_part}\\right)")
    };
    let problem = int("0", &top, &body);
    let (c, s) = trig_at(m);
    // [-a cos x + b sin x] from 0 to π/m = a(1 - cos) + b sin
    let ans = Lin::q(q(a))
        .plus(&c.clone().scale(q(-a)))
        .plus(&s.clone().scale(q(b)));
    let mut p = Build::new("Definite Integral of Sine and Cosine");
    p.math(&problem)
        .hint("$\\int\\sin x\\ dx=-\\cos x$ and $\\int\\cos x\\ dx=\\sin x$.")
        .hint(format!(
            "You need $\\cos\\frac{{\\pi}}{{{m}}}={}$ and $\\sin\\frac{{\\pi}}{{{m}}}={}$.",
            c.latex(),
            s.latex()
        ))
        .step(
            "Integrate each term.",
            format!(
                "{problem}=\\left[{}\\cos\\left(x\\right){}\\right]_{{0}}^{{{top}}}",
                coef(-a),
                signed(Q::int(b).times("\\sin\\left(x\\right)"))
            ),
        )
        .step(
            format!(
                "Use $\\cos\\frac{{\\pi}}{{{m}}}={}$, $\\sin\\frac{{\\pi}}{{{m}}}={}$, $\\cos 0=1$, $\\sin 0=0$.",
                c.latex(),
                s.latex()
            ),
            format!(
                "={}\\left({}-1\\right){}",
                coef(-a),
                c.latex(),
                {
                    let t = s.clone().scale(q(b));
                    if t.is_zero() { String::new() } else { signed(t.latex()) }
                }
            ),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

// ---- Easy -------------------------------------------------------------------

fn parts_exp(r: &mut Rng) -> Done {
    let k = r.pick(&[1, 2, 3, -1, -2]);
    let c = r.pick(&[1, 1, 2, 3]);
    let kq = q(k);
    let problem = int("0", "1", &format!("{}xe^{{{}}}", coef(c), kq.times("x")));
    // ∫ x e^{kx} = e^{kx}(x/k - 1/k²)
    let at1 = kq.recip() - kq.recip() * kq.recip();
    let at0 = -(kq.recip() * kq.recip());
    let mut ans = Lin::of(at1 * q(c), exp(kq));
    ans.add(-at0 * q(c), one());
    let ekx = format!("e^{{{}}}", kq.times("x"));
    let mut p = Build::new("Integration by Parts with an Exponential");
    p.math(&problem)
        .hint("Use integration by parts, $\\int u\\ dv=uv-\\int v\\ du$.")
        .hint(format!(
            "Take $u=x$ and $dv={ekx}dx$, so $v={}$.",
            kq.recip().times(&ekx)
        ))
        .step(
            format!(
                "By parts with $u=x$, $dv={ekx}dx$, $v={}$.",
                kq.recip().times(&ekx)
            ),
            format!(
                "\\int xe^{{{}}}dx={}-\\int {}dx",
                kq.times("x"),
                kq.recip().times(&format!("x{ekx}")),
                kq.recip().times(&ekx)
            ),
        )
        .step(
            "Integrate the last term and factor.",
            format!(
                "\\int xe^{{{}}}dx={ekx}\\left({}{}\\right)+C",
                kq.times("x"),
                kq.recip().times("x"),
                {
                    let t = -(kq.recip() * kq.recip());
                    if t.n < 0 {
                        t.latex()
                    } else {
                        format!("+{}", t.latex())
                    }
                }
            ),
        )
        .step(
            format!(
                "Put in the bounds 0 and 1{}.",
                if c != 1 {
                    format!(", times {c}")
                } else {
                    String::new()
                }
            ),
            format!("{problem}={}", ans.latex()),
        )
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn parts_trig(r: &mut Rng) -> Done {
    let k = r.int(1, 4);
    let sine = r.chance(0.5);
    let k = if sine {
        k
    } else {
        [1, 3][r.int(0, 1) as usize]
    };
    let f = if sine { "\\sin" } else { "\\cos" };
    let kx = q(k).times("x");
    let problem = int("0", "\\pi", &format!("x{f}\\left({kx}\\right)"));
    let sign = if k % 2 == 0 { -1 } else { 1 };
    let ans = if sine {
        // [-x cos(kx)/k + sin(kx)/k²] = -π(-1)^k / k
        Lin::of(Q::new(sign, k as i128), pi())
    } else {
        // [x sin(kx)/k + cos(kx)/k²] = ((-1)^k - 1)/k²
        Lin::q(Q::new(-2, (k * k) as i128))
    };
    let kr = q(k).recip();
    let mut p = Build::new(if sine {
        "Integration by Parts with Sine"
    } else {
        "Integration by Parts with Cosine"
    });
    let (v, rest, anti) = if sine {
        (
            kr.times(&format!("-\\cos\\left({kx}\\right)"))
                .replace("--", ""),
            format!("+{}", kr.times(&format!("\\int\\cos\\left({kx}\\right)dx"))),
            format!(
                "{}+{}",
                (-kr).times(&format!("x\\cos\\left({kx}\\right)")),
                (kr * kr).times(&format!("\\sin\\left({kx}\\right)"))
            ),
        )
    } else {
        (
            kr.times(&format!("\\sin\\left({kx}\\right)")),
            format!("-{}", kr.times(&format!("\\int\\sin\\left({kx}\\right)dx"))),
            format!(
                "{}+{}",
                kr.times(&format!("x\\sin\\left({kx}\\right)")),
                (kr * kr).times(&format!("\\cos\\left({kx}\\right)"))
            ),
        )
    };
    p.math(&problem)
        .hint("Use integration by parts with $u=x$.")
        .hint(format!("With $u=x$ and $dv={f}\\left({kx}\\right)dx$, $v={v}$. Remember $\\cos(n\\pi)=(-1)^n$."))
        .step(
            format!("By parts with $u=x$, $v={v}$."),
            format!(
                "\\int x{f}\\left({kx}\\right)dx={}{rest}",
                if sine {
                    (-kr).times(&format!("x\\cos\\left({kx}\\right)"))
                } else {
                    kr.times(&format!("x\\sin\\left({kx}\\right)"))
                }
            ),
        )
        .step("Integrate the last term.", format!("\\int x{f}\\left({kx}\\right)dx={anti}+C"))
        .step(
            format!(
                "Put in $\\pi$ and $0$, using $\\sin({}\\pi)=0$ and $\\cos({}\\pi)={}$.",
                if k == 1 { String::new() } else { k.to_string() },
                if k == 1 { String::new() } else { k.to_string() },
                sign
            ),
            format!("{problem}={}", ans.latex()),
        )
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn partial_fractions(r: &mut Rng) -> Done {
    loop {
        let r1 = r.int(-4, 3);
        let r2 = r.int(-4, 3);
        if r1 >= r2 {
            continue;
        }
        let c = r.int(-3, 3);
        let d = r.int(-5, 5);
        if c == 0 && d == 0 {
            continue;
        }
        let a = r2 + r.int(1, 2);
        let b = a + r.int(1, 3);
        let ca = Q::new((c * r1 + d) as i128, (r1 - r2) as i128);
        let cb = Q::new((c * r2 + d) as i128, (r2 - r1) as i128);
        if ca.is_zero() || cb.is_zero() {
            continue;
        }
        let num = polyi(&[c, d], "x");
        let den = format!(
            "\\left({}\\right)\\left({}\\right)",
            shift("x", q(-r1)),
            shift("x", q(-r2))
        );
        let problem = int(
            &a.to_string(),
            &b.to_string(),
            &format!("\\frac{{{num}}}{{{den}}}"),
        );
        let l1 = Q::new((b - r1) as i128, (a - r1) as i128);
        let l2 = Q::new((b - r2) as i128, (a - r2) as i128);
        let ans = ln_lin(l1).scale(ca).plus(&ln_lin(l2).scale(cb));
        let x1 = shift("x", q(-r1));
        let x2 = shift("x", q(-r2));
        let split = format!(
            "\\frac{{{}}}{{{x1}}}{}\\frac{{{}}}{{{x2}}}",
            ca.latex(),
            if cb.n < 0 { "-" } else { "+" },
            cb.abs().latex()
        );
        let mut p = Build::new("Definite Integral by Partial Fractions");
        p.math(&problem)
            .hint(format!("Split into $\\frac{{A}}{{{x1}}}+\\frac{{B}}{{{x2}}}$."))
            .hint(format!("Cover-up: put $x={r1}$ in everything but ${x1}$ to get $A$, and $x={r2}$ for $B$."))
            .step(
                format!("Split into partial fractions (cover-up at $x={r1}$ and $x={r2}$)."),
                format!("\\frac{{{num}}}{{{den}}}={split}"),
            )
            .step(
                "Each piece integrates to a logarithm.",
                format!(
                    "{problem}=\\left[{}\\ln\\left|{x1}\\right|{}\\ln\\left|{x2}\\right|\\right]_{{{a}}}^{{{b}}}",
                    if ca == Q::ONE { String::new() } else if ca == -Q::ONE { "-".into() } else { ca.latex() },
                    if cb.n < 0 { if cb == -Q::ONE { "-".into() } else { cb.latex() } } else if cb == Q::ONE { "+".into() } else { format!("+{}", cb.latex()) }
                ),
            )
            .step("Put in the bounds and combine the logarithms.", format!("={}", ans.latex()))
            .check(&[&problem], ans.value());
        return p.done(&ans);
    }
}

fn usub_root(r: &mut Rng) -> Done {
    if r.chance(0.5) {
        // ∫ m x / √(x²+s²) from 0 to b, with √(b²+s²) whole.
        let (b, s, h) = r.pick(&[
            (3, 4, 5),
            (4, 3, 5),
            (5, 12, 13),
            (12, 5, 13),
            (8, 6, 10),
            (6, 8, 10),
            (15, 8, 17),
            (8, 15, 17),
        ]);
        let m = r.pick(&[1, 2, 3]);
        let c = s * s;
        let problem = int(
            "0",
            &b.to_string(),
            &format!(
                "\\frac{{{}x}}{{\\sqrt{{x^{{2}}+{c}}}}}",
                if m == 1 { String::new() } else { m.to_string() }
            ),
        );
        let ans = Lin::q(q(m * (h - s)));
        let mut p = Build::new("Integral of a Radical by Substitution");
        p.math(&problem)
            .hint(format!("Let $u=x^{{2}}+{c}$."))
            .hint("Then $x\\ dx=\\frac{1}{2}du$, and $\\int u^{-1/2}du=2\\sqrt{u}$.")
            .step(
                format!(
                    "Let $u=x^{{2}}+{c}$, $du=2x\\ dx$. The bounds become $u={c}$ and $u={}$.",
                    b * b + c
                ),
                format!(
                    "{problem}={}\\int_{{{c}}}^{{{}}}u^{{-\\frac{{1}}{{2}}}}du",
                    Q::new(m as i128, 2).latex(),
                    b * b + c
                ),
            )
            .step(
                "Integrate.",
                format!(
                    "={}\\left[\\sqrt{{u}}\\right]_{{{c}}}^{{{}}}={}\\left({h}-{s}\\right)",
                    coef(m),
                    b * b + c,
                    coef(m)
                ),
            )
            .step("Simplify.", format!("={}", ans.latex()))
            .check(&[&problem], ans.value());
        p.done(&ans)
    } else {
        // ∫ x (x²+c)^n from 0 to b = ((b²+c)^{n+1} - c^{n+1}) / (2(n+1))
        let n = r.int(2, 3);
        let c = r.int(1, 3);
        let b = r.int(1, 2);
        let problem = int(
            "0",
            &b.to_string(),
            &format!("x\\left(x^{{2}}+{c}\\right)^{{{n}}}"),
        );
        let top = q(b * b + c).pow((n + 1) as i32) - q(c).pow((n + 1) as i32);
        let ans = Lin::q(top / q(2 * (n + 1)));
        let mut p = Build::new("Integral of a Power by Substitution");
        p.math(&problem)
            .hint(format!("Let $u=x^{{2}}+{c}$."))
            .hint(format!("Then $x\\ dx=\\frac{{1}}{{2}}du$ and the integral is $\\frac{{1}}{{2}}\\int u^{{{n}}}du$."))
            .step(
                format!("Let $u=x^{{2}}+{c}$, $du=2x\\ dx$; the bounds become ${c}$ and ${}$.", b * b + c),
                format!("{problem}=\\frac{{1}}{{2}}\\int_{{{c}}}^{{{}}}u^{{{n}}}du", b * b + c),
            )
            .step(
                "Integrate with the power rule.",
                format!("=\\left[\\frac{{u^{{{}}}}}{{{}}}\\right]_{{{c}}}^{{{}}}=\\frac{{{}^{{{}}}-{c}^{{{}}}}}{{{}}}", n + 1, 2 * (n + 1), b * b + c, b * b + c, n + 1, n + 1, 2 * (n + 1)),
            )
            .step("Simplify.", format!("={}", ans.latex()))
            .check(&[&problem], ans.value());
        p.done(&ans)
    }
}

fn improper_exp(r: &mut Rng) -> Done {
    let a = r.int(1, 4);
    let b = r.int(1, 4);
    let sine = r.chance(0.5);
    let f = if sine { "\\sin" } else { "\\cos" };
    let bx = q(b).times("x");
    let ax = q(-a).times("x");
    let problem = int("0", "\\infty", &format!("e^{{{ax}}}{f}\\left({bx}\\right)"));
    let d = (a * a + b * b) as i128;
    let ans = Lin::q(Q::new(if sine { b } else { a } as i128, d));
    let mut p = Build::new(if sine {
        "Improper Integral of Exponential and Sine"
    } else {
        "Improper Integral of Exponential and Cosine"
    });
    p.math(&problem)
        .hint(format!("Write ${f}({bx})$ with $e^{{i{bx}}}$, or integrate by parts twice."))
        .hint(format!(
            "$\\int_0^\\infty e^{{-sx}}dx=\\frac{{1}}{{s}}$ for complex $s$ with positive real part; here $s={a}-{b}i$."
        ))
        .step(
            format!("Write it as the {} part of a complex exponential.", if sine { "imaginary" } else { "real" }),
            format!("{problem}=\\operatorname{{{}}}\\int_{{0}}^{{\\infty}}e^{{-\\left({a}-{b}i\\right)x}}dx", if sine { "Im" } else { "Re" }),
        )
        .step(
            "The exponential decays, so the integral is one over the rate.",
            format!("=\\operatorname{{{}}}\\frac{{1}}{{{a}-{b}i}}=\\operatorname{{{}}}\\frac{{{a}+{b}i}}{{{d}}}", if sine { "Im" } else { "Re" }, if sine { "Im" } else { "Re" }),
        )
        .step("Take that part.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn root_sub(r: &mut Rng) -> Done {
    let a = r.int(0, 2);
    let b = a + r.int(1, 3);
    let problem = int(
        &(a * a).to_string(),
        &(b * b).to_string(),
        "\\frac{1}{1+\\sqrt{x}}",
    );
    // u = √x: ∫ 2u/(1+u) du = 2[u - ln(1+u)]
    let mut ans = Lin::q(q(2 * (b - a)));
    ans = ans.plus(&ln_lin(Q::new((1 + b) as i128, (1 + a) as i128)).scale(q(-2)));
    let mut p = Build::new("Definite Integral of a Reciprocal Radical");
    p.math(&problem)
        .hint("Let $u=\\sqrt{x}$, so $x=u^{2}$ and $dx=2u\\ du$.")
        .hint("Then $\\frac{2u}{1+u}=2-\\frac{2}{1+u}$.")
        .step(
            format!("Let $u=\\sqrt{{x}}$, $dx=2u\\ du$; the bounds become ${a}$ and ${b}$."),
            format!("{problem}=\\int_{{{a}}}^{{{b}}}\\frac{{2u}}{{1+u}}du"),
        )
        .step(
            "Divide: $\\frac{2u}{1+u}=2-\\frac{2}{1+u}$.",
            format!("=\\left[2u-2\\ln\\left(1+u\\right)\\right]_{{{a}}}^{{{b}}}"),
        )
        .step("Put in the bounds.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

// ---- Medium -----------------------------------------------------------------

fn trig_power(f: &str, n: i64) -> String {
    match n {
        0 => String::new(),
        1 => format!("{f}\\left(x\\right)"),
        _ => format!("{f}^{{{n}}}\\left(x\\right)"),
    }
}

fn wallis(r: &mut Rng) -> Done {
    let (m, n) = loop {
        let m = r.int(0, 6);
        let n = r.int(0, 6);
        if m + n >= 3 && (m > 0 && n > 0 || r.chance(0.3)) {
            break (m, n);
        }
    };
    let body = format!("{}{}", trig_power("\\sin", m), trig_power("\\cos", n));
    let problem = int("0", "\\frac{\\pi}{2}", &body);
    let ratio = Q::new(
        double_factorial(m - 1) * double_factorial(n - 1),
        double_factorial(m + n),
    );
    let even = m % 2 == 0 && n % 2 == 0;
    let ans = if even {
        Lin::of(ratio / q(2), pi())
    } else {
        Lin::q(ratio)
    };
    let mut p = Build::new("Integral of Powers of Sine and Cosine");
    p.math(&problem)
        .hint(if m % 2 == 1 || n % 2 == 1 {
            "An odd power lets you split off one factor and substitute $u=\\sin x$ or $u=\\cos x$."
        } else {
            "Both powers are even: use $\\sin^2x=\\frac{1-\\cos 2x}{2}$, or the Wallis formula."
        })
        .hint("Wallis: $\\int_0^{\\pi/2}\\sin^m x\\cos^n x\\ dx=\\frac{(m-1)!!\\ (n-1)!!}{(m+n)!!}$, times $\\frac{\\pi}{2}$ when $m$ and $n$ are both even.")
        .step(
            format!("Use the Wallis formula with $m={m}$, $n={n}$ (where $(-1)!!=0!!=1$)."),
            format!(
                "{problem}=\\frac{{{}!!\\cdot {}!!}}{{{}!!}}{}",
                m - 1,
                n - 1,
                m + n,
                if even { "\\cdot\\frac{\\pi}{2}" } else { "" }
            ),
        )
        .step(
            "Work out the double factorials.",
            format!(
                "=\\frac{{{}\\cdot {}}}{{{}}}{}",
                double_factorial(m - 1),
                double_factorial(n - 1),
                double_factorial(m + n),
                if even { "\\cdot\\frac{\\pi}{2}" } else { "" }
            ),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn king(r: &mut Rng) -> Done {
    let way = r.int(0, 3);
    let mut p = Build::new("Integral using the Reflection Property");
    let (problem, ans, sym, half) = match way {
        0 => {
            let n = r.int(1, 9);
            let s = trig_power("\\sin", n);
            let c = trig_power("\\cos", n);
            (
                int("0", "\\frac{\\pi}{2}", &format!("\\frac{{{s}}}{{{s}+{c}}}")),
                Lin::of(Q::new(1, 4), pi()),
                "x\\to\\frac{\\pi}{2}-x".to_string(),
                "\\frac{1}{2}\\int_{0}^{\\frac{\\pi}{2}}1dx".to_string(),
            )
        }
        1 => {
            let n = r.int(2, 7);
            (
                int(
                    "0",
                    "\\frac{\\pi}{2}",
                    &format!("\\frac{{1}}{{1+\\tan^{{{n}}}\\left(x\\right)}}"),
                ),
                Lin::of(Q::new(1, 4), pi()),
                "x\\to\\frac{\\pi}{2}-x".to_string(),
                "\\frac{1}{2}\\int_{0}^{\\frac{\\pi}{2}}1dx".to_string(),
            )
        }
        _ => {
            let a = r.int(0, 3);
            let b = a + r.int(1, 4) * 2;
            let pp = r.int(if way == 3 { 2 - a } else { 1 - a }, 3);
            let s = a + b + pp;
            let (u, v) = if way == 2 {
                (
                    format!("\\sqrt{{{}}}", shift("x", q(pp))),
                    format!("\\sqrt{{{s}-x}}"),
                )
            } else {
                (
                    format!("\\ln\\left({}\\right)", shift("x", q(pp))),
                    format!("\\ln\\left({s}-x\\right)"),
                )
            };
            (
                int(
                    &a.to_string(),
                    &b.to_string(),
                    &format!("\\frac{{{u}}}{{{u}+{v}}}"),
                ),
                Lin::q(Q::new((b - a) as i128, 2)),
                format!("x\\to{}-x", a + b),
                format!("\\frac{{1}}{{2}}\\int_{{{a}}}^{{{b}}}1dx"),
            )
        }
    };
    p.math(&problem)
        .hint("Try the substitution $x\\to a+b-x$, which swaps the bounds back.")
        .hint("Call the integral $I$. Add $I$ to its reflected form: the two fractions add to 1.")
        .step(
            format!("Reflect, ${sym}$: the integrand becomes the other fraction, and the integral $I$ is unchanged."),
            "2I=\\int_{a}^{b}\\left(\\frac{f}{f+g}+\\frac{g}{g+f}\\right)dx".to_string(),
        )
        .step("The two fractions add to 1.", format!("I={half}"))
        .step("Integrate.", format!("I={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn arctan_value(t: i64) -> Lin {
    match t {
        0 => Lin::new(),
        1 => Lin::of(Q::new(1, 4), pi()),
        -1 => Lin::of(Q::new(-1, 4), pi()),
        _ => {
            let b = named(
                format!("\\arctan\\left({}\\right)", t.abs()),
                (t.abs() as f64).atan(),
            );
            Lin::of(q(t.signum()), b)
        }
    }
}

fn arctan_quad(r: &mut Rng) -> Done {
    let s = r.int(1, 3);
    let pp = r.int(-3, 3);
    let (t1, t2) = loop {
        let t1 = r.int(-1, 1);
        let t2 = r.int(-1, 3);
        if t2 > t1 {
            break (t1, t2);
        }
    };
    let m = r.pick(&[1, 1, 2, 3, 4]);
    let a = -pp + s * t1;
    let b = -pp + s * t2;
    let qq = pp * pp + s * s;
    let den = polyi(&[1, 2 * pp, qq], "x");
    let problem = int(
        &a.to_string(),
        &b.to_string(),
        &format!("\\frac{{{m}}}{{{den}}}"),
    );
    let ans = arctan_value(t2)
        .plus(&arctan_value(t1).scale(-Q::ONE))
        .scale(Q::new(m as i128, s as i128));
    let xp = shift("x", q(pp));
    let mut p = Build::new("Definite Integral by Completing the Square");
    p.math(&problem)
        .hint("Complete the square in the bottom.")
        .hint(format!("${den}=\\left({xp}\\right)^{{2}}+{}$; use $\\int\\frac{{dx}}{{u^2+s^2}}=\\frac{{1}}{{s}}\\arctan\\frac{{u}}{{s}}$.", s * s))
        .step(
            "Complete the square.",
            format!("{problem}=\\int_{{{a}}}^{{{b}}}\\frac{{{m}}}{{\\left({xp}\\right)^{{2}}+{}}}dx", s * s),
        )
        .step(
            if s == 1 {
                "Integrate with $\\int\\frac{du}{u^2+1}=\\arctan u$.".to_string()
            } else {
                format!("Integrate with $\\int\\frac{{du}}{{u^2+{}}}=\\frac{{1}}{{{s}}}\\arctan\\frac{{u}}{{{s}}}$.", s * s)
            },
            format!(
                "={}\\left[\\arctan\\left({}\\right)\\right]_{{{a}}}^{{{b}}}",
                Q::new(m as i128, s as i128).latex().replace("^1$", ""),
                if s == 1 { xp.clone() } else { format!("\\frac{{{xp}}}{{{s}}}") }
            ),
        )
        .step(
            format!("At the bounds the argument is ${t2}$ and ${t1}$."),
            format!("={}\\left(\\arctan\\left({t2}\\right)-\\arctan\\left({t1}\\right)\\right)", Q::new(m as i128, s as i128).latex()),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn exp_sin(r: &mut Rng) -> Done {
    let a = r.nonzero(-2, 2);
    let b = r.int(1, 3);
    let ax = q(a).times("x");
    let bx = q(b).times("x");
    let problem = int("0", "\\pi", &format!("e^{{{ax}}}\\sin\\left({bx}\\right)"));
    let d = (a * a + b * b) as i128;
    let sign = if b % 2 == 0 { 1 } else { -1 };
    // b(1 - (-1)^b e^{aπ}) / (a²+b²)
    let mut ans = Lin::of(Q::new((-sign * b) as i128, d), exp_pi(q(a)));
    ans.add(Q::new(b as i128, d), one());
    let mut p = Build::new("Integral of an Exponential times Sine");
    p.math(&problem)
        .hint("Integrate by parts twice; the original integral comes back.")
        .hint(format!(
            "Or use $\\int e^{{ax}}\\sin(bx)dx=\\frac{{e^{{ax}}\\left(a\\sin bx-b\\cos bx\\right)}}{{a^2+b^2}}$ with $a={a}$, $b={b}$."
        ))
        .step(
            "Integrating by parts twice brings back the integral; solving for it gives the antiderivative.",
            format!(
                "\\int e^{{{ax}}}\\sin\\left({bx}\\right)dx=\\frac{{e^{{{ax}}}\\left({a}\\sin\\left({bx}\\right)-{b}\\cos\\left({bx}\\right)\\right)}}{{{d}}}+C"
            ),
        )
        .step(
            format!("At $\\pi$: $\\sin({b}\\pi)=0$, $\\cos({b}\\pi)={sign}$. At $0$: $\\sin 0=0$, $\\cos 0=1$."),
            format!("{problem}=\\frac{{{}\\cdot{}e^{{{}}}+{b}}}{{{d}}}", -b, sign, q(a).times("\\pi")),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

/// Γ(n + 1/2) / √π, exactly: (2n)! / (4ⁿ n!).
fn gamma_half(n: i64) -> Q {
    Q::new(factorial(2 * n), 4i128.pow(n as u32) * factorial(n))
}

fn beta(r: &mut Rng) -> Done {
    let m = r.pick(&[1, 3, 5, 7]);
    let c = r.pick(&[1, 2, 4, 8]);
    let body = format!(
        "\\sqrt{{{}x^{{{m}}}-x^{{{}}}}}",
        if c == 1 { String::new() } else { c.to_string() },
        m + 1
    );
    let body = body.replace("x^{1}", "x");
    let problem = int("0", &c.to_string(), &body);
    // ∫ x^{m/2}(c-x)^{1/2} = c^{(m+3)/2} B(m/2+1, 3/2)
    let na = (m + 1) / 2; // m/2 + 1 = na + 1/2
    let top = gamma_half(na) * Q::new(1, 2); // Γ(a)Γ(3/2) / π
    let bottom = Q::new(factorial((m + 3) / 2), 1); // Γ(a + 3/2)
    let scale = q(c).pow(((m + 3) / 2) as i32);
    let coeff = scale * top / bottom;
    let ans = Lin::of(coeff, pi());
    let mut p = Build::new("Definite Integral using the Beta Function");
    p.math(&problem)
        .hint(format!("Factor: the integrand is $x^{{{m}/2}}\\left({c}-x\\right)^{{1/2}}$."))
        .hint(format!("Let $x={c}t$ to get a Beta integral, $B(a,b)=\\int_0^1 t^{{a-1}}(1-t)^{{b-1}}dt=\\frac{{\\Gamma(a)\\Gamma(b)}}{{\\Gamma(a+b)}}$."))
        .step(
            format!("Factor out $x^{{{m}}}$ and let $x={c}t$."),
            format!(
                "{problem}={c}^{{\\frac{{{}}}{{2}}}}\\int_{{0}}^{{1}}t^{{\\frac{{{m}}}{{2}}}}\\left(1-t\\right)^{{\\frac{{1}}{{2}}}}dt",
                m + 3
            ),
        )
        .step(
            "This is a Beta function.",
            format!(
                "={}B\\left(\\frac{{{}}}{{2}},\\frac{{3}}{{2}}\\right)={}\\cdot\\frac{{\\Gamma\\left(\\frac{{{}}}{{2}}\\right)\\Gamma\\left(\\frac{{3}}{{2}}\\right)}}{{\\Gamma\\left({}\\right)}}",
                scale.latex(),
                m + 2,
                scale.latex(),
                m + 2,
                (m + 5) / 2
            ),
        )
        .step(
            format!(
                "Use $\\Gamma\\left(\\frac{{{}}}{{2}}\\right)={}$, $\\Gamma\\left(\\frac{{3}}{{2}}\\right)=\\frac{{\\sqrt{{\\pi}}}}{{2}}$ and $\\Gamma({})={}$.",
                m + 2,
                gamma_half(na).times("\\sqrt{\\pi}"),
                (m + 5) / 2,
                factorial((m + 3) / 2)
            ),
            format!("={}", ans.latex()),
        )
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn x_ln_x(r: &mut Rng) -> Done {
    let n = r.int(1, 4);
    let xn = if n == 1 {
        "x".to_string()
    } else {
        format!("x^{{{n}}}")
    };
    let problem = int("1", "e", &format!("{xn}\\ln\\left(x\\right)"));
    let d = ((n + 1) * (n + 1)) as i128;
    let mut ans = Lin::of(Q::new(n as i128, d), exp(q(n + 1)));
    ans.add(Q::new(1, d), one());
    let mut p = Build::new("Integral of a Power times a Logarithm");
    p.math(&problem)
        .hint("Integrate by parts, differentiating the logarithm.")
        .hint(format!("Take $u=\\ln x$, $dv={xn}dx$, so $v=\\frac{{x^{{{}}}}}{{{}}}$.", n + 1, n + 1))
        .step(
            format!("By parts with $u=\\ln x$, $v=\\frac{{x^{{{}}}}}{{{}}}$.", n + 1, n + 1),
            format!(
                "\\int {xn}\\ln\\left(x\\right)dx=\\frac{{x^{{{}}}\\ln\\left(x\\right)}}{{{}}}-\\frac{{1}}{{{}}}\\int {xn}dx",
                n + 1,
                n + 1,
                n + 1
            ),
        )
        .step(
            "Integrate the rest.",
            format!(
                "=\\frac{{x^{{{}}}\\ln\\left(x\\right)}}{{{}}}-\\frac{{x^{{{}}}}}{{{d}}}+C",
                n + 1,
                n + 1,
                n + 1
            ),
        )
        .step(
            "Put in $e$ (where $\\ln e=1$) and $1$ (where $\\ln 1=0$).",
            format!("{problem}=\\frac{{e^{{{}}}}}{{{}}}-\\frac{{e^{{{}}}}}{{{d}}}+\\frac{{1}}{{{d}}}={}", n + 1, n + 1, n + 1, ans.latex()),
        )
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn gauss(r: &mut Rng) -> Done {
    let k = r.int(1, 3);
    let b = r.int(-4, 4);
    let expo = polyi(&[-(k * k), b, 0], "x");
    let problem = int("-\\infty", "\\infty", &format!("e^{{{expo}}}"));
    let shift_q = Q::new((b * b) as i128, (4 * k * k) as i128);
    let root_pi = named("\\sqrt{\\pi}", std::f64::consts::PI.sqrt());
    let basis = if shift_q.is_zero() {
        root_pi
    } else {
        let e = exp(shift_q);
        named(
            format!("\\sqrt{{\\pi}}{}", e.latex),
            std::f64::consts::PI.sqrt() * e.value,
        )
    };
    let ans = Lin::of(Q::new(1, k as i128), basis);
    let center = Q::new(b as i128, (2 * k * k) as i128);
    let mut p = Build::new("Gaussian Integral with a Linear Term");
    p.math(&problem)
        .hint("Complete the square in the exponent.")
        .hint("$\\int_{-\\infty}^{\\infty}e^{-a u^{2}}du=\\sqrt{\\frac{\\pi}{a}}$.")
        .step(
            "Complete the square in the exponent.",
            format!(
                "{expo}=-{}\\left({}\\right)^{{2}}+{}",
                if k == 1 {
                    String::new()
                } else {
                    (k * k).to_string()
                },
                shift("x", -center),
                shift_q.latex()
            ),
        )
        .step(
            "Shift $x$; the bounds stay infinite.",
            format!(
                "{problem}={}\\int_{{-\\infty}}^{{\\infty}}e^{{{}}}du",
                exp(shift_q).latex,
                Q::int(-(k * k)).times("u^{2}")
            ),
        )
        .step(
            format!(
                "Use $\\int e^{{-au^{{2}}}}du=\\sqrt{{\\frac{{\\pi}}{{a}}}}$ with $a={}$.",
                k * k
            ),
            format!("={}", ans.latex()),
        )
        .check(&[&problem], ans.value());
    p.done(&ans)
}

// ---- Hard -------------------------------------------------------------------

fn frullani(r: &mut Rng) -> Done {
    let a = r.int(1, 5);
    let b = a + r.int(1, 4);
    let ratio = Q::new(b as i128, a as i128);
    let exp_way = r.chance(0.5);
    let ax = q(a).times("x");
    let bx = q(b).times("x");
    let (problem, ans, f, limit) = if exp_way {
        (
            int(
                "0",
                "\\infty",
                &format!("\\frac{{e^{{-{ax}}}-e^{{-{bx}}}}}{{x}}"),
            ),
            ln_lin(ratio),
            "f(t)=e^{-t}",
            "f(0)-f(\\infty)=1",
        )
    } else {
        let basis = named(
            format!("\\pi\\ln\\left({}\\right)", ratio.latex()),
            std::f64::consts::PI * ratio.f().ln(),
        );
        (
            int(
                "0",
                "\\infty",
                &format!("\\frac{{\\arctan\\left({bx}\\right)-\\arctan\\left({ax}\\right)}}{{x}}"),
            ),
            Lin::of(Q::new(1, 2), basis),
            "f(t)=\\arctan t",
            "f(\\infty)-f(0)=\\frac{\\pi}{2}",
        )
    };
    let mut p = Build::new(if exp_way {
        "Improper Integral of a Difference of Exponentials"
    } else {
        "Improper Integral of a Difference of Arctangents"
    });
    p.math(&problem)
        .hint("This is a Frullani integral, $\\int_0^\\infty\\frac{f(ax)-f(bx)}{x}dx$.")
        .hint("Frullani: $\\int_0^\\infty\\frac{f(ax)-f(bx)}{x}dx=\\left(f(0)-f(\\infty)\\right)\\ln\\frac{b}{a}$. Or differentiate under the integral sign in $a$.")
        .step(
            format!("It has the form $\\int_0^\\infty\\frac{{f(ax)-f(bx)}}{{x}}dx$ with ${f}$ (up to order), $a={a}$, $b={b}$."),
            format!("{problem}=\\left({limit}\\right)\\text{{ times }}\\ln\\frac{{{b}}}{{{a}}}"),
        )
        .step("Frullani's theorem gives the answer.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn feynman(r: &mut Rng) -> Done {
    let b = r.int(0, 3);
    let a = b + r.int(1, 5);
    let top = if b == 0 {
        format!("x^{{{a}}}-1")
    } else {
        format!("x^{{{a}}}-x^{{{b}}}")
    }
    .replace("x^{1}", "x");
    let problem = int(
        "0",
        "1",
        &format!("\\frac{{{top}}}{{\\ln\\left(x\\right)}}"),
    );
    let ans = ln_lin(Q::new((a + 1) as i128, (b + 1) as i128));
    let mut p = Build::new("Integral solved by Feynman's Trick");
    p.math(&problem)
        .hint("Put a parameter in the power: $I(t)=\\int_0^1\\frac{x^{t}-1}{\\ln x}dx$.")
        .hint("Differentiate under the integral sign: $I'(t)=\\int_0^1x^{t}dx=\\frac{1}{t+1}$, and $I(0)=0$.")
        .step(
            "Let $I(t)=\\int_0^1\\frac{x^{t}-1}{\\ln x}dx$; the integral is $I(a)-I(b)$.",
            format!("{problem}=I\\left({a}\\right)-I\\left({b}\\right)"),
        )
        .step(
            "Differentiate under the integral: $\\frac{d}{dt}x^{t}=x^{t}\\ln x$, so the logarithm cancels.",
            "I'\\left(t\\right)=\\int_{0}^{1}x^{t}dx=\\frac{1}{t+1}".to_string(),
        )
        .step("With $I(0)=0$, $I(t)=\\ln(t+1)$.", format!("=\\ln\\left({}\\right)-\\ln\\left({}\\right)={}", a + 1, b + 1, ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn gamma_log(r: &mut Rng) -> Done {
    let m = r.int(0, 4);
    let n = r.int(2, 4);
    let xm = match m {
        0 => String::new(),
        1 => "x".into(),
        _ => format!("x^{{{m}}}"),
    };
    let problem = int(
        "0",
        "1",
        &format!("{xm}\\left(\\ln\\left(x\\right)\\right)^{{{n}}}"),
    );
    let sign = if n % 2 == 0 { 1 } else { -1 };
    let val = Q::new(sign * factorial(n), ((m + 1) as i128).pow((n + 1) as u32));
    let ans = Lin::q(val);
    let mut p = Build::new("Integral of a Power times a Power of a Logarithm");
    p.math(&problem)
        .hint("Substitute $x=e^{-t}$.")
        .hint(format!("You get $(-1)^{{n}}\\int_0^\\infty t^{{n}}e^{{-(m+1)t}}dt$, a Gamma integral, with $m={m}$, $n={n}$."))
        .step(
            "Let $x=e^{-t}$, $dx=-e^{-t}dt$; $x$ from 0 to 1 is $t$ from $\\infty$ to 0.",
            format!("{problem}={}\\int_{{0}}^{{\\infty}}t^{{{n}}}e^{{-{}t}}dt", if sign < 0 { "-" } else { "" }, if m == 0 { String::new() } else { (m + 1).to_string() }),
        )
        .step(
            format!("Use $\\int_0^\\infty t^{{n}}e^{{-st}}dt=\\frac{{n!}}{{s^{{n+1}}}}$ with $s={}$.", m + 1),
            format!("={}\\frac{{{n}!}}{{{}^{{{}}}}}", if sign < 0 { "-" } else { "" }, m + 1, n + 1),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}

fn zeta(r: &mut Rng) -> Done {
    let n = r.pick(&[1, 1, 3, 3, 5]);
    let a = r.int(1, 3);
    let xn = if n == 1 {
        "x".to_string()
    } else {
        format!("x^{{{n}}}")
    };
    let ax = q(a).times("x");
    let problem = int("0", "\\infty", &format!("\\frac{{{xn}}}{{e^{{{ax}}}-1}}"));
    // n! ζ(n+1) / a^{n+1}; ζ(2) = π²/6, ζ(4) = π⁴/90, ζ(6) = π⁶/945
    let z = match n {
        1 => Q::new(1, 6),
        3 => Q::new(1, 90),
        _ => Q::new(1, 945),
    };
    let coeff = Q::new(factorial(n), 1) * z / q(a).pow((n + 1) as i32);
    let ans = Lin::of(coeff, pi_pow((n + 1) as i32));
    let zl = match n {
        1 => "\\frac{\\pi^{2}}{6}",
        3 => "\\frac{\\pi^{4}}{90}",
        _ => "\\frac{\\pi^{6}}{945}",
    };
    let mut p = Build::new("Improper Integral giving a Zeta Value");
    p.math(&problem)
        .hint(format!(
            "Expand $\\frac{{1}}{{e^{{{ax}}}-1}}=\\sum_{{k=1}}^{{\\infty}}e^{{-{}kx}}$.",
            if a == 1 { String::new() } else { a.to_string() }
        ))
        .hint(format!(
            "Each term is a Gamma integral; the sum is $\\zeta({})$.",
            n + 1
        ))
        .step(
            "Expand as a geometric series and swap the sum and integral.",
            format!(
                "{problem}=\\sum_{{k=1}}^{{\\infty}}\\int_{{0}}^{{\\infty}}{xn}e^{{-{}kx}}dx",
                if a == 1 { String::new() } else { a.to_string() }
            ),
        )
        .step(
            format!(
                "Each integral is $\\frac{{{n}!}}{{({}k)^{{{}}}}}$.",
                if a == 1 { String::new() } else { a.to_string() },
                n + 1
            ),
            format!(
                "=\\frac{{{n}!}}{{{a}^{{{}}}}}\\zeta\\left({}\\right)",
                n + 1,
                n + 1
            ),
        )
        .step(
            format!("Use $\\zeta({})={zl}$.", n + 1),
            format!("={}", ans.latex()),
        )
        .check(&[&problem], ans.value());
    p.done(&ans)
}

/// sin²(kπ/n) for n in 2, 3, 4, 6, exactly.
fn sin_sq(k: i64, n: i64) -> Q {
    // kπ/n reduced to an angle in (0, π) with a known sine.
    let deg = 180 * k / n;
    match deg % 180 {
        90 => Q::ONE,
        60 | 120 => Q::new(3, 4),
        45 | 135 => Q::new(1, 2),
        30 | 150 => Q::new(1, 4),
        _ => unreachable!("sin {k}π/{n}"),
    }
}

fn rational_inf(r: &mut Rng) -> Done {
    let n = r.pick(&[2, 3, 4, 4, 6, 6]);
    let m = r.int(0, n - 2);
    let xm = match m {
        0 => "1".to_string(),
        1 => "x".into(),
        _ => format!("x^{{{m}}}"),
    };
    let problem = int("0", "\\infty", &format!("\\frac{{{xm}}}{{x^{{{n}}}+1}}"));
    // π / (n sin((m+1)π/n)) = √(1 / (n² sin²)) π
    let s = sin_sq(m + 1, n);
    let ans = sqrt_times(Q::ONE / (q(n * n) * s), &pi());
    let mut p = Build::new("Improper Integral of a Rational Function");
    p.math(&problem)
        .hint(format!("Let $u=x^{{{n}}}$ to turn it into a Beta integral."))
        .hint("$\\int_0^\\infty\\frac{u^{s-1}}{1+u}du=\\frac{\\pi}{\\sin(\\pi s)}$ for $0<s<1$.")
        .step(
            format!("Let $u=x^{{{n}}}$, $dx=\\frac{{1}}{{{n}}}u^{{\\frac{{1}}{{{n}}}-1}}du$."),
            format!("{problem}=\\frac{{1}}{{{n}}}\\int_{{0}}^{{\\infty}}\\frac{{u^{{{}}}}}{{1+u}}du", Q::new((m + 1) as i128, n as i128) - Q::ONE),
        )
        .step(
            format!("Use $\\int_0^\\infty\\frac{{u^{{s-1}}}}{{1+u}}du=\\frac{{\\pi}}{{\\sin\\pi s}}$ with $s={}$.", Q::new((m + 1) as i128, n as i128)),
            format!("=\\frac{{\\pi}}{{{n}\\sin\\left({}\\right)}}", Q::new((m + 1) as i128, n as i128).times("\\pi")),
        )
        .step("Simplify.", format!("={}", ans.latex()))
        .check(&[&problem], ans.value());
    p.done(&ans)
}
