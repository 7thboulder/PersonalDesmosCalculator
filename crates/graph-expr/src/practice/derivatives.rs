//! Derivative templates, easy to hard.

use super::exact::*;
use super::integrals::signed;
use super::{template, Build, Done, Kind, Level, Rng, Template};

const D: Kind = Kind::Derivative;

pub(super) static TEMPLATES: [Template; 14] = [
    template("der-xn-ln", D, Level::Easy, "Product rule", xn_ln),
    template("der-quotient", D, Level::Easy, "Quotient rule", quotient),
    template("der-trig-power", D, Level::Easy, "Chain rule", trig_power),
    template("der-exp-chain", D, Level::Easy, "Chain rule", exp_chain),
    template(
        "der-implicit",
        D,
        Level::Medium,
        "Implicit differentiation",
        implicit,
    ),
    template(
        "der-logdiff",
        D,
        Level::Medium,
        "Logarithmic differentiation",
        log_diff,
    ),
    template(
        "der-inverse",
        D,
        Level::Medium,
        "Inverse functions",
        inverse,
    ),
    template(
        "der-parametric",
        D,
        Level::Medium,
        "Parametric curves",
        parametric,
    ),
    template(
        "der-related-rates",
        D,
        Level::Medium,
        "Related rates",
        related_rates,
    ),
    template("der-nth", D, Level::Hard, "Higher derivatives", nth),
    template(
        "der-leibniz",
        D,
        Level::Hard,
        "Leibniz integral rule",
        leibniz,
    ),
    template(
        "der-implicit2",
        D,
        Level::Hard,
        "Implicit differentiation",
        implicit_second,
    ),
    template(
        "der-removable",
        D,
        Level::Hard,
        "Series at a removable point",
        removable,
    ),
    template("der-tangent", D, Level::Easy, "Tangent lines", tangent),
];

fn q(n: i64) -> Q {
    Q::int(n)
}

fn xn_ln(r: &mut Rng) -> Done {
    let n = r.int(2, 4);
    let second = r.chance(0.5);
    let f = format!("x^{{{n}}}\\ln\\left(x\\right)");
    let mut p = Build::new(if second {
        "Second Derivative of a Power times a Logarithm"
    } else {
        "Derivative of a Power times a Logarithm"
    });
    let d1 =
        format!("{n}x^{{{}}}\\ln\\left(x\\right)+x^{{{}}}", n - 1, n - 1).replace("x^{1}", "x");
    let ask = if second {
        "f''\\left(e\\right)"
    } else {
        "f'\\left(e\\right)"
    };
    p.text(format!("Let $f(x)={f}$."))
        .text(format!("Find ${ask}$."))
        .hint("Use the product rule, $(uv)'=u'v+uv'$, with $u=x^{n}$ and $v=\\ln x$.")
        .hint("At $x=e$, $\\ln e=1$.")
        .step("Product rule.", format!("f'\\left(x\\right)={d1}"));
    let ans = if second {
        let d2 = format!(
            "{}x^{{{}}}\\ln\\left(x\\right)+{}x^{{{}}}",
            n * (n - 1),
            n - 2,
            2 * n - 1,
            n - 2
        )
        .replace("x^{1}", "x")
        .replace("x^{0}", "");
        p.step("Differentiate again.", format!("f''\\left(x\\right)={d2}"));
        // e^{n-2}(n(n-1) + 2n - 1)
        Lin::of(q(n * n + n - 1), exp(q(n - 2)))
    } else {
        Lin::of(q(n + 1), exp(q(n - 1)))
    };
    p.step(
        "Put in $x=e$, where $\\ln e=1$.",
        format!("{ask}={}", ans.latex()),
    )
    .checks(
        vec![format!("f\\left(x\\right)={f}"), ask.to_string()],
        ans.value(),
    );
    p.done(&ans)
}

fn quotient(r: &mut Rng) -> Done {
    loop {
        let a = r.nonzero(-5, 5);
        let b = r.int(-6, 6);
        let c = r.nonzero(-4, 4);
        let d = r.int(-6, 6);
        let x0 = r.int(-3, 3);
        let den = c * x0 + d;
        if a * d - b * c == 0 || den == 0 {
            continue;
        }
        let top = polyi(&[a, b], "x");
        let bot = polyi(&[c, d], "x");
        let f = format!("\\frac{{{top}}}{{{bot}}}");
        let ans = Lin::q(Q::new((a * d - b * c) as i128, (den * den) as i128));
        let ask = format!("f'\\left({x0}\\right)");
        let mut p = Build::new("Derivative of a Quotient");
        p.text(format!("Let $f(x)={f}$."))
            .text(format!("Find ${ask}$."))
            .hint("Quotient rule: $\\left(\\frac{u}{v}\\right)'=\\frac{u'v-uv'}{v^{2}}$.")
            .hint("For $\\frac{ax+b}{cx+d}$ the top of the derivative is the constant $ad-bc$.")
            .step(
                "Quotient rule.",
                format!("f'\\left(x\\right)=\\frac{{{a}\\left({bot}\\right)-{}\\left({top}\\right)}}{{\\left({bot}\\right)^{{2}}}}", Q::int(c).paren()),
            )
            .step("The x terms cancel on top.", format!("f'\\left(x\\right)=\\frac{{{}}}{{\\left({bot}\\right)^{{2}}}}", a * d - b * c))
            .step(format!("Put in $x={x0}$."), format!("{ask}=\\frac{{{}}}{{{}}}={}", a * d - b * c, den * den, ans.latex()))
            .checks(vec![format!("f\\left(x\\right)={f}"), ask.clone()], ans.value());
        return p.done(&ans);
    }
}

/// sin² and cos² of π/m.
fn sq_at(m: i64) -> (Q, Q) {
    match m {
        3 => (Q::new(3, 4), Q::new(1, 4)),
        4 => (Q::new(1, 2), Q::new(1, 2)),
        6 => (Q::new(1, 4), Q::new(3, 4)),
        _ => unreachable!(),
    }
}

fn trig_power(r: &mut Rng) -> Done {
    let n = r.int(2, 5);
    let m = r.pick(&[3, 4, 6]);
    let cosine = r.chance(0.4);
    let (s2, c2) = sq_at(m);
    let (g, h) = if cosine {
        ("\\cos", "\\sin")
    } else {
        ("\\sin", "\\cos")
    };
    let f = format!("{g}^{{{n}}}\\left(x\\right)");
    // n g^{n-1} g', with g' = ±h; both positive on (0, π/2).
    let (gg, hh) = if cosine { (c2, s2) } else { (s2, c2) };
    let inside = gg.pow((n - 1) as i32) * hh;
    let ans = sqrt_lin(inside).scale(q(if cosine { -n } else { n }));
    let at = format!("\\frac{{\\pi}}{{{m}}}");
    let ask = format!("f'\\left({at}\\right)");
    let mut p = Build::new(if cosine {
        "Derivative of a Power of Cosine"
    } else {
        "Derivative of a Power of Sine"
    });
    let d = format!(
        "{}{g}^{{{}}}\\left(x\\right){h}\\left(x\\right)",
        if cosine {
            format!("-{n}")
        } else {
            n.to_string()
        },
        n - 1
    )
    .replace("^{1}", "");
    p.text(format!("Let $f(x)={f}$."))
        .text(format!("Find ${ask}$."))
        .hint(format!(
            "Chain rule: the outside is $u^{{{n}}}$, the inside is ${g} x$."
        ))
        .hint(format!(
            "$\\sin\\frac{{\\pi}}{{{m}}}={}$ and $\\cos\\frac{{\\pi}}{{{m}}}={}$.",
            sqrt_lin(s2).latex(),
            sqrt_lin(c2).latex()
        ))
        .step("Chain rule.", format!("f'\\left(x\\right)={d}"))
        .step(
            format!(
                "Put in $x={at}$: $\\sin={}$, $\\cos={}$.",
                sqrt_lin(s2).latex(),
                sqrt_lin(c2).latex()
            ),
            format!("{ask}={}", ans.latex()),
        )
        .checks(
            vec![format!("f\\left(x\\right)={f}"), ask.clone()],
            ans.value(),
        );
    p.done(&ans)
}

fn exp_chain(r: &mut Rng) -> Done {
    let a = r.nonzero(-2, 2);
    let b = r.int(-3, 3);
    let c = r.int(-2, 2);
    let inner = polyi(&[a, b, 0], "x");
    let f = format!("e^{{{inner}}}");
    let ans = Lin::of(q(2 * a * c + b), exp(q(a * c * c + b * c)));
    let ask = format!("f'\\left({c}\\right)");
    let d_inner = polyi(&[2 * a, b], "x");
    let mut p = Build::new("Derivative of an Exponential by the Chain Rule");
    p.text(format!("Let $f(x)={f}$."))
        .text(format!("Find ${ask}$."))
        .hint("Chain rule: $\\frac{d}{dx}e^{g(x)}=g'(x)e^{g(x)}$.")
        .hint(format!("Here $g(x)={inner}$ and $g'(x)={d_inner}$."))
        .step(
            "Chain rule.",
            format!("f'\\left(x\\right)=\\left({d_inner}\\right)e^{{{inner}}}"),
        )
        .step(format!("Put in $x={c}$."), format!("{ask}={}", ans.latex()))
        .checks(
            vec![format!("f\\left(x\\right)={f}"), ask.clone()],
            ans.value(),
        );
    p.done(&ans)
}

fn tangent(r: &mut Rng) -> Done {
    // y-intercept of the tangent to a cubic at x0.
    let c: Vec<Q> = vec![
        q(r.nonzero(-2, 2)),
        q(r.int(-3, 3)),
        q(r.int(-4, 4)),
        q(r.int(-5, 5)),
    ];
    let x0 = r.nonzero(-2, 2);
    let f = poly(&c, "x");
    let y0 = eval(&c, q(x0));
    let m = eval(&deriv(&c), q(x0));
    let b = y0 - m * q(x0);
    let ans = Lin::q(b);
    let mut p = Build::new("Tangent Line to a Cubic");
    p.text(format!("Let $f(x)={f}$."))
        .text(format!(
            "The tangent line to $y=f(x)$ at $x={x0}$ crosses the $y$-axis at $y=b$. Find $b$."
        ))
        .hint("The tangent at $a$ is $y=f(a)+f'(a)(x-a)$.")
        .hint("Put $x=0$ in the tangent line.")
        .step(
            "Differentiate.",
            format!("f'\\left(x\\right)={}", poly(&deriv(&c), "x")),
        )
        .step(
            format!(
                "At $x={x0}$: $f({x0})={}$ and $f'({x0})={}$.",
                y0.latex(),
                m.latex()
            ),
            format!(
                "y={}{}",
                y0.latex(),
                signed(m.times(&format!("\\left({}\\right)", shift("x", q(-x0)))))
            ),
        )
        .step("Put in $x=0$.", format!("b={}", ans.latex()))
        .checks(
            vec![
                format!("f\\left(x\\right)={f}"),
                format!(
                    "f\\left({x0}\\right)-{x0}f'\\left({x0}\\right)",
                    x0 = Q::int(x0).paren()
                ),
            ],
            ans.value(),
        );
    p.done(&ans)
}

fn implicit(r: &mut Rng) -> Done {
    loop {
        let folium = r.chance(0.4);
        let x0 = r.nonzero(-3, 3);
        let y0 = r.nonzero(-3, 3);
        let mut p = Build::new(if folium {
            "Implicit Differentiation on a Folium"
        } else {
            "Implicit Differentiation on a Conic"
        });
        let (curve, fx, fy, fdef, kxy) = if folium {
            // x³ + y³ = k x y through (x0, y0)
            let k = Q::new((x0.pow(3) + y0.pow(3)) as i128, (x0 * y0) as i128);
            if k.is_zero() {
                continue;
            }
            let fx = q(3 * x0 * x0) - k * q(y0);
            let fy = q(3 * y0 * y0) - k * q(x0);
            (
                format!("x^{{3}}+y^{{3}}={}", k.times("xy")),
                fx,
                fy,
                format!("F\\left(x,y\\right)=x^{{3}}+y^{{3}}-{}", k.paren() + "xy"),
                k,
            )
        } else {
            let a = r.nonzero(-3, 3);
            let c = x0 * x0 + a * x0 * y0 + y0 * y0;
            let fx = q(2 * x0 + a * y0);
            let fy = q(a * x0 + 2 * y0);
            (
                format!("x^{{2}}{}+y^{{2}}={c}", signed(q(a).times("xy"))),
                fx,
                fy,
                format!("F\\left(x,y\\right)=x^{{2}}+{}xy+y^{{2}}", q(a).paren()),
                q(a),
            )
        };
        if fy.is_zero() {
            continue;
        }
        let slope = -fx / fy;
        let ans = Lin::q(slope);
        p.text(format!("The curve ${curve}$ passes through $({x0},{y0})$."))
            .text("Find $\\frac{dy}{dx}$ at that point.".to_string())
            .hint("Differentiate both sides with respect to $x$, treating $y$ as a function of $x$.")
            .hint("Every $y$ term picks up a factor $y'$; then solve for $y'$.")
            .step(
                "Differentiate both sides; the $xy$ term uses the product rule.",
                if folium {
                    format!("3x^{{2}}+3y^{{2}}y'={}\\left(y+xy'\\right)", kxy.paren())
                } else {
                    format!("2x+{}\\left(y+xy'\\right)+2yy'=0", kxy.paren())
                },
            )
            .step(
                format!("Put in $x={x0}$, $y={y0}$ and solve for $y'$."),
                format!("y'=-\\frac{{{}}}{{{}}}={}", fx.latex(), fy.latex(), ans.latex()),
            )
            .checks(
                vec![
                    fdef,
                    "h=0.0001".into(),
                    format!(
                        "-\\frac{{F\\left({x0}+h,{y0}\\right)-F\\left({x0}-h,{y0}\\right)}}{{F\\left({x0},{y0}+h\\right)-F\\left({x0},{y0}-h\\right)}}"
                    ),
                ],
                ans.value(),
            );
        return p.done(&ans);
    }
}

fn log_diff(r: &mut Rng) -> Done {
    let a = r.pick(&[1, 1, 2]);
    let c = r.pick(&[1, 2, 3]);
    let ax = if a == 1 {
        "x".to_string()
    } else {
        format!("{a}x")
    };
    let f = format!("x^{{{ax}}}");
    let power = q(c).pow((a * c) as i32);
    // f' = x^{ax} a (ln x + 1)
    let mut ans = Lin::of(power * q(a), if c == 1 { one() } else { ln(q(c)) });
    if c != 1 {
        ans.add(power * q(a), one());
    }
    let ask = format!("f'\\left({c}\\right)");
    let mut p = Build::new("Derivative of a Variable Power by Logarithms");
    p.text(format!("Let $f(x)={f}$ for $x>0$."))
        .text(format!("Find ${ask}$."))
        .hint("Take logarithms first: $\\ln f(x)=" .to_string() + &format!("{ax}\\ln x$."))
        .hint("Differentiate: $\\frac{f'(x)}{f(x)}$ on the left; the product rule on the right.")
        .step("Take logarithms.", format!("\\ln f\\left(x\\right)={ax}\\ln\\left(x\\right)"))
        .step(
            "Differentiate both sides.",
            format!("\\frac{{f'\\left(x\\right)}}{{f\\left(x\\right)}}={a}\\left(\\ln\\left(x\\right)+1\\right)"),
        )
        .step(
            format!("Multiply by $f(x)$ and put in $x={c}$, where $f({c})={}$.", power.latex()),
            format!("{ask}={}", ans.latex()),
        )
        .checks(vec![format!("f\\left(x\\right)={f}"), ask.clone()], ans.value());
    p.done(&ans)
}

fn inverse(r: &mut Rng) -> Done {
    let pp = r.int(1, 5);
    let qq = r.int(-4, 4);
    let x0 = r.nonzero(-2, 2);
    let c = [q(1), q(0), q(pp), q(qq)];
    let f = poly(&c, "x");
    let b = eval(&c, q(x0));
    let slope = q(3 * x0 * x0 + pp);
    let ans = Lin::q(slope.recip());
    let ask = format!("g'\\left({}\\right)", b.latex());
    let mut p = Build::new("Derivative of an Inverse Function");
    p.text(format!("Let $f(x)={f}$ and let $g$ be the inverse of $f$."))
        .text(format!("Find ${ask}$."))
        .hint("$g'(b)=\\frac{1}{f'(g(b))}$.")
        .hint(format!(
            "First find $a$ with $f(a)={}$; try small whole numbers.",
            b.latex()
        ))
        .step(
            format!(
                "Find $g({})$: $f({x0})={}$, so $g({})={x0}$.",
                b.latex(),
                b.latex(),
                b.latex()
            ),
            format!("g\\left({}\\right)={x0}", b.latex()),
        )
        .step(
            "Differentiate $f$.",
            format!("f'\\left(x\\right)=3x^{{2}}+{pp}"),
        )
        .step(
            "Use $g'(b)=\\frac{1}{f'(g(b))}$.",
            format!("{ask}=\\frac{{1}}{{f'\\left({x0}\\right)}}={}", ans.latex()),
        )
        .checks(
            vec![
                format!("f\\left(x\\right)={f}"),
                format!("f\\left({x0}\\right)"),
            ],
            b.f(),
        )
        .checks(
            vec![
                format!("f\\left(x\\right)={f}"),
                format!("\\frac{{1}}{{f'\\left({x0}\\right)}}"),
            ],
            ans.value(),
        );
    p.done(&ans)
}

fn parametric(r: &mut Rng) -> Done {
    loop {
        let a = r.int(-3, 3);
        let b = r.int(-4, 4);
        let t0 = r.nonzero(-2, 2);
        let dx = 2 * t0 + a;
        if dx == 0 {
            continue;
        }
        let xt = polyi(&[1, a, 0], "t");
        let yt = polyi(&[1, 0, b, 0], "t");
        let ans = Lin::q(Q::new((3 * t0 * t0 + b) as i128, dx as i128));
        let mut p = Build::new("Slope of a Parametric Curve");
        p.text(format!("A curve is given by $x={xt}$, $y={yt}$."))
            .text(format!("Find $\\frac{{dy}}{{dx}}$ at $t={t0}$."))
            .hint("$\\frac{dy}{dx}=\\frac{dy/dt}{dx/dt}$.")
            .hint("Differentiate each in $t$ and divide.")
            .step(
                "Differentiate in $t$.",
                format!(
                    "\\frac{{dx}}{{dt}}={},\\ \\frac{{dy}}{{dt}}={}",
                    polyi(&[2, a], "t"),
                    polyi(&[3, 0, b], "t")
                ),
            )
            .step(
                format!("Divide and put in $t={t0}$."),
                format!(
                    "\\frac{{dy}}{{dx}}=\\frac{{{}}}{{{dx}}}={}",
                    3 * t0 * t0 + b,
                    ans.latex()
                ),
            )
            .checks(
                vec![
                    format!("X\\left(t\\right)={xt}"),
                    format!("Y\\left(t\\right)={yt}"),
                    format!("\\frac{{Y'\\left({t0}\\right)}}{{X'\\left({t0}\\right)}}"),
                ],
                ans.value(),
            );
        return p.done(&ans);
    }
}

fn related_rates(r: &mut Rng) -> Done {
    if r.chance(0.5) {
        let (x, y, l) = r.pick(&[
            (3, 4, 5),
            (4, 3, 5),
            (6, 8, 10),
            (8, 6, 10),
            (5, 12, 13),
            (12, 5, 13),
            (9, 12, 15),
            (12, 9, 15),
        ]);
        let v = r.int(1, 4);
        let ans = Lin::q(Q::new((x * v) as i128, y as i128));
        let mut p = Build::new("Related Rates for a Sliding Ladder");
        p.text(format!("A ladder {l} m long leans against a wall. Its foot slides away from the wall at {v} m/s."))
            .text(format!("How fast, in m/s, is the top sliding down the wall when the foot is {x} m from the wall?"))
            .hint("Let $x$ be the foot's distance and $y$ the top's height: $x^{2}+y^{2}=L^{2}$.")
            .hint("Differentiate in $t$: $2x\\frac{dx}{dt}+2y\\frac{dy}{dt}=0$.")
            .step(format!("When $x={x}$, $y=\\sqrt{{{l}^{{2}}-{x}^{{2}}}}={y}$."), format!("x^{{2}}+y^{{2}}={}", l * l))
            .step(
                "Differentiate in $t$ and solve for $\\frac{dy}{dt}$.",
                format!("\\frac{{dy}}{{dt}}=-\\frac{{x}}{{y}}\\frac{{dx}}{{dt}}=-\\frac{{{x}\\cdot {v}}}{{{y}}}"),
            )
            .step("The top slides down at this speed.", format!("{}\\text{{ m/s}}", ans.latex()))
            .checks(
                vec![format!("H\\left(t\\right)=\\sqrt{{{}-\\left({x}+{v}t\\right)^{{2}}}}", l * l), "-H'\\left(0\\right)".into()],
                ans.value(),
            );
        p.done(&ans)
    } else {
        let k = r.pick(&[4, 8, 10, 12, 16, 20, 50, 100]);
        let r0 = r.int(1, 5);
        let c = Q::new(k as i128, (4 * r0 * r0) as i128);
        let answer = if c.is_int() {
            format!("\\frac{{{}}}{{\\pi}}", c.n)
        } else {
            format!("\\frac{{{}}}{{{}\\pi}}", c.n, c.d)
        };
        let value = c.f() / std::f64::consts::PI;
        let mut p = Build::new("Related Rates for a Growing Sphere");
        p.text(format!("A balloon is a sphere whose volume grows at {k} cm³/s."))
            .text(format!("How fast, in cm/s, is its radius growing when the radius is {r0} cm?"))
            .hint("$V=\\frac{4}{3}\\pi r^{3}$.")
            .hint("Differentiate in $t$: $\\frac{dV}{dt}=4\\pi r^{2}\\frac{dr}{dt}$.")
            .step("Differentiate the volume in $t$.", "\\frac{dV}{dt}=4\\pi r^{2}\\frac{dr}{dt}".to_string())
            .step(
                format!("Put in $\\frac{{dV}}{{dt}}={k}$ and $r={r0}$."),
                format!("\\frac{{dr}}{{dt}}=\\frac{{{k}}}{{4\\pi\\cdot {}}}={answer}", r0 * r0),
            )
            .checks(
                vec![
                    format!("R\\left(t\\right)=\\left(\\frac{{3\\left(\\frac{{4}}{{3}}\\pi\\cdot {}+{k}t\\right)}}{{4\\pi}}\\right)^{{\\frac{{1}}{{3}}}}", r0 * r0 * r0),
                    "R'\\left(0\\right)".into(),
                ],
                value,
            );
        p.done_with(answer, value)
    }
}

fn nth(r: &mut Rng) -> Done {
    if r.chance(0.5) {
        let a = r.int(1, 2);
        let b = r.int(1, 2);
        let n = r.int(4, 8) as u32;
        // f^{(n)}(0) = Im((a+bi)^n)
        let (mut re, mut im) = (1i128, 0i128);
        for _ in 0..n {
            (re, im) = (
                re * a as i128 - im * b as i128,
                re * b as i128 + im * a as i128,
            );
        }
        let ans = Lin::q(Q::new(im, 1));
        let ax = q(a).times("x");
        let bx = q(b).times("x");
        let z = if b == 1 {
            format!("{a}+i")
        } else {
            format!("{a}+{b}i")
        };
        let f = format!("e^{{{ax}}}\\sin\\left({bx}\\right)");
        let ask = format!("f^{{\\left({n}\\right)}}\\left(0\\right)");
        let mut p = Build::new("High Derivative of an Exponential times Sine");
        p.text(format!("Let $f(x)={f}$."))
            .text(format!("Find ${ask}$, the {n}th derivative at $0$."))
            .hint(format!("Write $f$ as the imaginary part of $e^{{({z})x}}$."))
            .hint(format!("Each derivative of $e^{{({z})x}}$ multiplies by ${z}$."))
            .step(
                "Write $f$ with a complex exponential.",
                format!("f\\left(x\\right)=\\operatorname{{Im}}e^{{\\left({z}\\right)x}}"),
            )
            .step(
                format!("Differentiate {n} times and put in $x=0$."),
                format!("{ask}=\\operatorname{{Im}}\\left({z}\\right)^{{{n}}}"),
            )
            .step(
                "Expand the power.",
                format!("\\left({z}\\right)^{{{n}}}={re}{}i", if im < 0 { im.to_string() } else { format!("+{im}") }),
            )
            .step("Take the imaginary part.", format!("{ask}={}", ans.latex()))
            .checks(
                vec![format!("\\operatorname{{imag}}\\left(\\left({a}+{b}i\\right)^{{{n}}}\\right)")],
                ans.value(),
            )
            .checks(
                vec![format!(
                    "\\sum_{{k=0}}^{{{n}}}\\operatorname{{nCr}}\\left({n},k\\right){a}^{{{n}-k}}{b}^{{k}}\\sin\\left(\\frac{{k\\pi}}{{2}}\\right)"
                )],
                ans.value(),
            );
        p.done(&ans)
    } else {
        let m = r.int(1, 3);
        let a = r.nonzero(-3, 3);
        let n = r.int(m + 3, m + 6);
        let ax = q(a).times("x");
        let xm = if m == 1 {
            "x".to_string()
        } else {
            format!("x^{{{m}}}")
        };
        let f = format!("{xm}e^{{{ax}}}");
        let ask = format!("f^{{\\left({n}\\right)}}\\left(0\\right)");
        // n!/(n-m)! a^{n-m}
        let val = Q::new(factorial(n) / factorial(n - m), 1) * q(a).pow((n - m) as i32);
        let ans = Lin::q(val);
        let mut p = Build::new("High Derivative from a Taylor Series");
        p.text(format!("Let $f(x)={f}$."))
            .text(format!("Find ${ask}$."))
            .hint("Use the Taylor series: $f^{(n)}(0)=n!\\cdot[\\text{coefficient of }x^{n}]$.")
            .hint(format!("$e^{{{ax}}}=\\sum_k\\frac{{({a})^{{k}}x^{{k}}}}{{k!}}$; multiplying by ${xm}$ shifts the powers by {m}."))
            .step(
                "Expand in a series.",
                format!("f\\left(x\\right)=\\sum_{{k=0}}^{{\\infty}}\\frac{{{}^{{k}}}}{{k!}}x^{{k+{m}}}", q(a).paren()),
            )
            .step(
                format!("The $x^{{{n}}}$ term has $k={}$.", n - m),
                format!("\\text{{coefficient}}=\\frac{{{}^{{{}}}}}{{{}!}}", q(a).paren(), n - m, n - m),
            )
            .step(
                format!("Multiply by ${n}!$."),
                format!("{ask}=\\frac{{{n}!}}{{{}!}}{}^{{{}}}={}", n - m, q(a).paren(), n - m, ans.latex()),
            )
            .checks(
                vec![format!("\\frac{{{n}!}}{{{}!}}\\cdot {}^{{{}}}", n - m, q(a).paren(), n - m)],
                ans.value(),
            );
        p.done(&ans)
    }
}

fn leibniz(r: &mut Rng) -> Done {
    let pw = r.int(0, 2);
    let c: i64 = r.pick(&[2, 3]);
    let tp = match pw {
        0 => String::new(),
        1 => "t".into(),
        _ => format!("t^{{{pw}}}"),
    };
    let big = format!("\\int_{{x}}^{{x^{{2}}}}{tp}\\ln\\left(t\\right)dt");
    // F' = 2x·x^{2p}·ln(x²) − x^p ln x = (4x^{2p+1} − x^p) ln x
    let coeff = q(4 * c.pow((2 * pw + 1) as u32) - c.pow(pw as u32));
    let ans = Lin::of(coeff, ln(q(c)));
    let ask = format!("F'\\left({c}\\right)");
    let mut p = Build::new("Derivative of an Integral with Variable Bounds");
    p.text(format!("Let $F(x)={big}$."))
        .text(format!("Find ${ask}$."))
        .hint("Leibniz rule: $\\frac{d}{dx}\\int_{a(x)}^{b(x)}g(t)dt=g(b(x))b'(x)-g(a(x))a'(x)$.")
        .hint("You don't need to do the integral.")
        .step(
            "Leibniz rule with $b(x)=x^{2}$, $a(x)=x$.",
            format!(
                "F'\\left(x\\right)={}\\ln\\left(x^{{2}}\\right)\\cdot 2x-{}\\ln\\left(x\\right)",
                match pw {
                    0 => String::new(),
                    1 => "x^{2}".into(),
                    _ => format!("x^{{{}}}", 2 * pw),
                },
                match pw {
                    0 => String::new(),
                    1 => "x".into(),
                    _ => format!("x^{{{pw}}}"),
                }
            ),
        )
        .step(
            "Use $\\ln x^{2}=2\\ln x$.",
            format!(
                "F'\\left(x\\right)=\\left({}\\right)\\ln\\left(x\\right)",
                if pw == 0 {
                    "4x-1".to_string()
                } else {
                    format!(
                        "4x^{{{}}}-{}",
                        2 * pw + 1,
                        if pw == 1 {
                            "x".to_string()
                        } else {
                            format!("x^{{{pw}}}")
                        }
                    )
                }
            ),
        )
        .step(format!("Put in $x={c}$."), format!("{ask}={}", ans.latex()))
        .checks(
            vec![format!("F\\left(x\\right)={big}"), ask.clone()],
            ans.value(),
        );
    p.done(&ans)
}

fn implicit_second(r: &mut Rng) -> Done {
    let (a, b, rr) = r.pick(&[
        (3, 4, 5),
        (4, 3, 5),
        (5, 12, 13),
        (12, 5, 13),
        (6, 8, 10),
        (8, 6, 10),
        (0, 2, 2),
        (0, 3, 3),
    ]);
    let x0 = if r.chance(0.5) { a } else { -a };
    let y0 = if r.chance(0.5) { b } else { -b };
    // y'' = −r²/y³
    let ans = Lin::q(Q::new(-(rr * rr) as i128, (y0 * y0 * y0) as i128));
    let mut p = Build::new("Second Derivative on a Circle");
    p.text(format!("The point $({x0},{y0})$ lies on the circle $x^{{2}}+y^{{2}}={}$.", rr * rr))
        .text("Find $\\frac{d^{2}y}{dx^{2}}$ there.")
        .hint("First find $y'=-\\frac{x}{y}$ implicitly.")
        .hint("Differentiate $y'=-\\frac{x}{y}$ again with the quotient rule, then use $x^{2}+y^{2}=r^{2}$.")
        .step("Differentiate implicitly.", "2x+2yy'=0\\Rightarrow y'=-\\frac{x}{y}".to_string())
        .step(
            "Differentiate again and put in $y'$.",
            "y''=-\\frac{y-xy'}{y^{2}}=-\\frac{x^{2}+y^{2}}{y^{3}}".to_string(),
        )
        .step(
            format!("Use $x^{{2}}+y^{{2}}={}$ and $y={y0}$.", rr * rr),
            format!("y''=-\\frac{{{}}}{{{}}}={}", rr * rr, Q::int(y0).paren() + "^{3}", ans.latex()),
        )
        .checks(
            vec![
                format!("Y\\left(x\\right)={}\\sqrt{{{}-x^{{2}}}}", if y0 < 0 { "-" } else { "" }, rr * rr),
                format!("Y''\\left({x0}\\right)"),
            ],
            ans.value(),
        );
    p.done(&ans)
}

fn removable(r: &mut Rng) -> Done {
    let a = r.nonzero(-3, 3);
    let way = r.int(0, 2);
    let ax = q(a).times("x");
    let (expr, at0, ans, series) = match way {
        0 => (
            format!(
                "\\frac{{e^{{{ax}}}-1{}}}{{x^{{2}}}}",
                signed(q(-a).times("x"))
            ),
            Q::new((a * a) as i128, 2),
            Q::new((a * a * a) as i128, 6),
            format!(
                "{}{}+\\ldots",
                Q::new((a * a) as i128, 2).latex(),
                signed(Q::new((a * a * a) as i128, 6).times("x"))
            ),
        ),
        1 => (
            format!("\\frac{{1-\\cos\\left({ax}\\right)}}{{x}}"),
            Q::ZERO,
            Q::new((a * a) as i128, 2),
            format!(
                "{}{}+\\ldots",
                Q::new((a * a) as i128, 2).times("x"),
                signed(Q::new(-(a.pow(4)) as i128, 24).times("x^{3}"))
            ),
        ),
        _ => (
            format!(
                "\\frac{{\\ln\\left(1{}\\right)}}{{x}}",
                signed(q(a).times("x"))
            ),
            q(a),
            Q::new(-(a * a) as i128, 2),
            format!(
                "{a}{}+\\ldots",
                signed(Q::new(-(a * a) as i128, 2).times("x"))
            ),
        ),
    };
    let ans = Lin::q(ans);
    let mut p = Build::new("Derivative at a Removable Singularity");
    p.text(format!("Let $f(x)={expr}$ for $x\\neq 0$, with $f(0)={}$.", at0.latex()))
        .text("Find $f'(0)$.")
        .hint("The quotient rule fails at $0$. Expand the top as a Taylor series instead.")
        .hint("Once $f(x)=c_0+c_1x+\\ldots$, $f'(0)=c_1$.")
        .step("Expand the top in a Taylor series and divide.", format!("f\\left(x\\right)={series}"))
        .step("$f'(0)$ is the coefficient of $x$.", format!("f'\\left(0\\right)={}", ans.latex()))
        .checks(
            vec![
                format!("f\\left(x\\right)={expr}"),
                "h=0.001".into(),
                "\\frac{8\\left(f\\left(h\\right)-f\\left(-h\\right)\\right)-f\\left(2h\\right)+f\\left(-2h\\right)}{12h}".into(),
            ],
            ans.value(),
        );
    p.done(&ans)
}
