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
        .idea("A product of two different kinds of function needs the product rule: differentiate one factor at a time, keeping the other fixed, and add. Evaluating at $x=e$ is easy because $\\ln e=1$ makes every logarithm disappear.")
        .step("Product rule.", format!("f'\\left(x\\right)={d1}"))
        .why(format!("With $u=x^{{{n}}}$, $u'={n}x^{{{}}}$; with $v=\\ln x$, $v'=\\frac{{1}}{{x}}$. The second term $x^{{{n}}}\\cdot\\frac{{1}}{{x}}$ simplifies to a single power.", n - 1).replace("x^{1}", "x"))
        .step(
            "Factor out the common power; this form is easier to differentiate again or evaluate.",
            format!("f'\\left(x\\right)=x^{{{}}}\\left({n}\\ln\\left(x\\right)+1\\right)", n - 1).replace("x^{1}", "x"),
        );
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
        p.step("Differentiate again.", format!("f''\\left(x\\right)={d2}"))
        .why("Apply the product rule to the $\\ln$ term again. That produces another plain power, which joins the plain power from the first derivative after it is differentiated.");
        // e^{n-2}(n(n-1) + 2n - 1)
        Lin::of(q(n * n + n - 1), exp(q(n - 2)))
    } else {
        Lin::of(q(n + 1), exp(q(n - 1)))
    };
    p.step(
        "Put in $x=e$, where $\\ln e=1$.",
        format!("{ask}={}", ans.latex()),
    )
    .why("Every $\\ln x$ becomes $1$, so the terms just add as powers of $e$.")
    .verify(
            "Check with a difference quotient: $\\frac{f(e+h)-f(e-h)}{2h}$ with a small $h$ is close to the exact value.",
            format!("{ask}\\approx {}", super::kit::dec(ans.value())),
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
            .idea("For a fraction, use the quotient rule $\\left(\\frac{u}{v}\\right)'=\\frac{u'v-uv'}{v^{2}}$. With a linear top and bottom something nice happens: the $x$ terms on top always cancel, leaving the constant $ad-bc$. So the slope never changes sign, and the graph is a hyperbola that is either always rising or always falling.")
            .step(
                "Quotient rule.",
                format!("f'\\left(x\\right)=\\frac{{{a}\\left({bot}\\right)-{}\\left({top}\\right)}}{{\\left({bot}\\right)^{{2}}}}", Q::int(c).paren()),
            )
            .why(format!("Here $u={top}$ with $u'={a}$, and $v={bot}$ with $v'={c}$. Keep the order $u'v-uv'$: swapping it flips the sign."))
            .step("The x terms cancel on top.", format!("f'\\left(x\\right)=\\frac{{{}}}{{\\left({bot}\\right)^{{2}}}}", a * d - b * c))
            .why(format!("Expanding: ${a}\\cdot{}x$ and ${c}\\cdot{}x$ are both ${}x$, so they cancel, and ${}-{}={}$ is left.", c, a, a * c, Q::int(a * d).paren(), Q::int(b * c).paren(), a * d - b * c))
            .step(format!("Put in $x={x0}$."), format!("{ask}=\\frac{{{}}}{{{}}}={}", a * d - b * c, den * den, ans.latex()))
            .verify(
            "Sign check: the derivative has the sign of $ad-bc$ everywhere, since the bottom is a square.",
            format!("ad-bc={}", a * d - b * c),
        )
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
        .idea("$\\sin^{n}x$ means $(\\sin x)^{n}$: a power on the outside of a sine. The chain rule differentiates the outside (bring down $n$, lower the power by one) and multiplies by the derivative of the inside. The exact values at $\\frac{\\pi}{3}$, $\\frac{\\pi}{4}$, $\\frac{\\pi}{6}$ come from the 30-60-90 and 45-45-90 triangles.")
        .step("Chain rule.", format!("f'\\left(x\\right)={d}"))
        .why(format!("Outside: $\\frac{{d}}{{du}}u^{{{n}}}={n}u^{{{}}}$. Inside: $\\frac{{d}}{{dx}}{g} x={}$. {}", n - 1, if cosine { "-\\sin x" } else { "\\cos x" }, if cosine { "The minus sign comes from the derivative of cosine." } else { "" }))
        .step(
            format!("Raise ${g}\\frac{{\\pi}}{{{m}}}$ to the power ${}$.", n - 1),
            format!("{g}^{{{}}}\\left({at}\\right)={}", n - 1, sqrt_lin(gg.pow((n - 1) as i32)).latex()).replace("^{1}", ""),
        )
        .step(
            format!(
                "Put in $x={at}$: $\\sin={}$, $\\cos={}$.",
                sqrt_lin(s2).latex(),
                sqrt_lin(c2).latex()
            ),
            format!("{ask}={}", ans.latex()),
        )
        .why(format!("Raise ${g}\\frac{{\\pi}}{{{m}}}$ to the power ${}$ first; squares of these values are fractions, which keeps the arithmetic exact.", n - 1))
        .verify(
            format!("Sign check: on $(0,\\frac{{\\pi}}{{2}})$ the function is {}, so the derivative must be {}.", if cosine { "falling" } else { "rising" }, if cosine { "negative" } else { "positive" }),
            format!("{ask}\\approx {}", super::kit::dec(ans.value())),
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
        .idea("$e^{u}$ is its own derivative, so for $e^{g(x)}$ the chain rule just multiplies by $g'(x)$. The exponential factor is copied unchanged and only the exponent gets differentiated.")
        .step(
            "Chain rule.",
            format!("f'\\left(x\\right)=\\left({d_inner}\\right)e^{{{inner}}}"),
        )
        .why(format!("The outside $e^{{u}}$ differentiates to itself; the inside ${inner}$ differentiates to ${d_inner}$."))
        .step(
            format!("Evaluate each factor at $x={c}$."),
            format!("g'\\left({c}\\right)={},\\ g\\left({c}\\right)={}", 2 * a * c + b, a * c * c + b * c),
        )
        .why("Work out the two factors separately, so the exponent and the multiplier don't get mixed up.")
        .step(format!("Put in $x={c}$."), format!("{ask}={}", ans.latex()))
        .verify(
            "Sign check: $e^{g}$ is always positive, so the sign of the derivative is the sign of $g'$.",
            format!("g'\\left({c}\\right)={}", 2 * a * c + b),
        )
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
        .idea("The tangent line at $x=a$ goes through the point $(a,f(a))$ with slope $f'(a)$. Point-slope form gives the line, and the $y$-intercept is its value at $x=0$, which works out to $f(a)-af'(a)$.")
        .step(
            "Differentiate.",
            format!("f'\\left(x\\right)={}", poly(&deriv(&c), "x")),
        )
        .why("Power rule on each term: bring the exponent down and lower it by one.")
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
        .why("This is point-slope form $y=f(a)+f'(a)(x-a)$: it passes through the point and has the right slope.")
        .step("Put in $x=0$.", format!("b={}", ans.latex()))
        .verify(
            "Shortcut check: put $x=0$ into point-slope form directly.",
            format!("b=f\\left({x0}\\right)-{}f'\\left({x0}\\right)={}-{}\\cdot {}={}", Q::int(x0).paren(), y0.latex(), Q::int(x0).paren(), m.paren(), ans.latex()),
        )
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
            .idea("The curve can't easily be solved for $y$, so differentiate it as it stands, thinking of $y$ as an unknown function of $x$. By the chain rule every $y$ term gets an extra factor $y'$. The result is linear in $y'$, so it can be solved for $y'$ at the point.")
            .step(
                "Differentiate both sides; the $xy$ term uses the product rule.",
                if folium {
                    format!("3x^{{2}}+3y^{{2}}y'={}\\left(y+xy'\\right)", kxy.paren())
                } else {
                    format!("2x+{}\\left(y+xy'\\right)+2yy'=0", kxy.paren())
                },
            )
            .why("$\\frac{d}{dx}y^{k}=ky^{k-1}y'$ by the chain rule, and $\\frac{d}{dx}(xy)=y+xy'$ by the product rule.")
            .step(
                format!("Put in $x={x0}$, $y={y0}$ and collect the $y'$ terms."),
                format!("{}y'={}", fy.latex(), (-fx).latex()),
            )
            .step(
                "Solve for $y'$.".to_string(),
                format!("y'=-\\frac{{{}}}{{{}}}={}", fx.latex(), fy.latex(), ans.latex()),
            )
            .why(format!("Collect the $y'$ terms on one side: the coefficient of $y'$ is ${}$ and the rest is ${}$ at this point.", fy.latex(), fx.latex()))
            .verify(
            "Same result from the gradient: the slope of a level curve $F(x,y)=c$ is $-\\frac{F_x}{F_y}$.",
            format!("-\\frac{{F_x}}{{F_y}}=-\\frac{{{}}}{{{}}}={}", fx.latex(), fy.latex(), ans.latex()),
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
        .idea("$x^{x}$ is neither a power rule case (the exponent moves) nor an exponential rule case (the base moves). Taking logarithms brings the exponent down, $\\ln f=x\\ln x$, which is an ordinary product. Differentiating $\\ln f$ gives $\\frac{f'}{f}$, and multiplying back by $f$ finishes.")
        .step("Take logarithms.", format!("\\ln f\\left(x\\right)={ax}\\ln\\left(x\\right)"))
        .why("$\\ln(a^{b})=b\\ln a$ turns the variable exponent into a factor.")
        .step(
            "Differentiate both sides.",
            format!("\\frac{{f'\\left(x\\right)}}{{f\\left(x\\right)}}={a}\\left(\\ln\\left(x\\right)+1\\right)"),
        )
        .why(format!("Left: the chain rule on $\\ln f$ gives $\\frac{{f'}}{{f}}$. Right: the product rule on ${ax}\\ln x$ gives ${a}\\ln x+{ax}\\cdot\\frac{{1}}{{x}}$."))
        .step(
            format!("Multiply by $f(x)$ and put in $x={c}$, where $f({c})={}$.", power.latex()),
            format!("{ask}={}", ans.latex()),
        )
        .verify(
            "Same result by writing $x^{g(x)}=e^{g(x)\\ln x}$ and using the chain rule.",
            format!("\\frac{{d}}{{dx}}e^{{{ax}\\ln x}}=e^{{{ax}\\ln x}}\\cdot {a}\\left(\\ln x+1\\right)"),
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
        .idea("The inverse function undoes $f$, so its graph is $f$'s graph reflected in $y=x$. Reflecting swaps rise and run, so slopes become reciprocals: $g'(b)=\\frac{1}{f'(a)}$ where $f(a)=b$. You never need a formula for $g$, only the matching point $a$.")
        .step(
            format!(
                "Find $g({})$: $f({x0})={}$, so $g({})={x0}$.",
                b.latex(),
                b.latex(),
                b.latex()
            ),
            format!("g\\left({}\\right)={x0}", b.latex()),
        )
        .why("$g(b)$ is the $x$ that $f$ sends to $b$. For a cubic with small coefficients, try small whole numbers.")
        .step(
            "Differentiate $f$.",
            format!("f'\\left(x\\right)=3x^{{2}}+{pp}"),
        )
        .step(
            "Use $g'(b)=\\frac{1}{f'(g(b))}$.",
            format!("{ask}=\\frac{{1}}{{f'\\left({x0}\\right)}}={}", ans.latex()),
        )
        .why("Differentiate $f(g(x))=x$ with the chain rule: $f'(g(x))g'(x)=1$.")
        .checks(
            vec![
                format!("f\\left(x\\right)={f}"),
                format!("f\\left({x0}\\right)"),
            ],
            b.f(),
        )
        .verify(
            format!("$f'(x)=3x^{{2}}+{pp}>0$ everywhere, so $f$ is increasing and really has an inverse, and $g'$ must be positive."),
            format!("{ask}\\approx {}", super::kit::dec(ans.value())),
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
            .idea("Both $x$ and $y$ move as $t$ changes. In a small step $dt$, $x$ changes by $\\frac{dx}{dt}dt$ and $y$ by $\\frac{dy}{dt}dt$, so the slope rise over run is the ratio of the two rates. The $dt$ cancels.")
            .step(
                "Differentiate in $t$.",
                format!(
                    "\\frac{{dx}}{{dt}}={},\\ \\frac{{dy}}{{dt}}={}",
                    polyi(&[2, a], "t"),
                    polyi(&[3, 0, b], "t")
                ),
            )
            .why("Each coordinate is an ordinary polynomial in $t$, so the power rule does it.")
            .step(
                format!("Put in $t={t0}$."),
                format!("\\frac{{dx}}{{dt}}={dx},\\ \\frac{{dy}}{{dt}}={}", 3 * t0 * t0 + b),
            )
            .step(
                format!("Divide and put in $t={t0}$."),
                format!(
                    "\\frac{{dy}}{{dx}}=\\frac{{{}}}{{{dx}}}={}",
                    3 * t0 * t0 + b,
                    ans.latex()
                ),
            )
            .why(format!("At $t={t0}$, $\\frac{{dx}}{{dt}}={dx}\\neq 0$, so the curve is not vertical there and the slope exists."))
            .verify(
            format!("Check numerically: the points at $t={t0}\\pm 0.001$ give a chord with almost the same slope."),
            format!("\\frac{{dy}}{{dx}}\\approx {}", super::kit::dec(ans.value())),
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
            .idea("Write down the relation that holds at every moment (Pythagoras for the ladder), then differentiate it in time. Each quantity that changes picks up its rate by the chain rule. Only after differentiating do you put in the numbers for this instant: putting them in first would freeze them and lose the rates.")
            .step(format!("When $x={x}$, $y=\\sqrt{{{l}^{{2}}-{x}^{{2}}}}={y}$."), format!("x^{{2}}+y^{{2}}={}", l * l))
            .why("The ladder, wall and ground make a right triangle whose hypotenuse never changes.")
            .step(
                "Differentiate in $t$ and solve for $\\frac{dy}{dt}$.",
                format!("\\frac{{dy}}{{dt}}=-\\frac{{x}}{{y}}\\frac{{dx}}{{dt}}=-\\frac{{{x}\\cdot {v}}}{{{y}}}"),
            )
            .why(format!("$\\frac{{d}}{{dt}}\\left(x^{{2}}+y^{{2}}\\right)=2x\\frac{{dx}}{{dt}}+2y\\frac{{dy}}{{dt}}$, and the right side ${}$ is constant, so its derivative is $0$.", l * l))
            .step("The top slides down at this speed.", format!("{}\\text{{ m/s}}", ans.latex()))
            .verify(
                "The minus sign says the height is falling, as it must when the foot moves out. And the top moves faster than the foot exactly when $x>y$.",
                format!("\\frac{{dy}}{{dt}}=-{}", ans.latex()),
            )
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
            .idea("Write the volume in terms of the radius, then differentiate in time with the chain rule: $\\frac{dV}{dt}=\\frac{dV}{dr}\\frac{dr}{dt}$. Since $\\frac{dV}{dr}=4\\pi r^{2}$ is the surface area, the radius grows more slowly as the balloon gets bigger: the same volume is spread over a larger skin.")
            .step("Differentiate the volume in $t$.", "\\frac{dV}{dt}=4\\pi r^{2}\\frac{dr}{dt}".to_string())
            .why("$\\frac{d}{dt}\\frac{4}{3}\\pi r^{3}=\\frac{4}{3}\\pi\\cdot 3r^{2}\\frac{dr}{dt}$ by the chain rule, because $r$ depends on $t$.")
            .step(
                "Solve for the rate of the radius.",
                "\\frac{dr}{dt}=\\frac{1}{4\\pi r^{2}}\\frac{dV}{dt}".to_string(),
            )
            .step(
                format!("Put in $\\frac{{dV}}{{dt}}={k}$ and $r={r0}$."),
                format!("\\frac{{dr}}{{dt}}=\\frac{{{k}}}{{4\\pi\\cdot {}}}={answer}", r0 * r0),
            )
            .why("Solve for $\\frac{dr}{dt}$ by dividing by the surface area $4\\pi r^{2}$.")
            .verify(
                "Units check: $\\frac{\\text{cm}^{3}/\\text{s}}{\\text{cm}^{2}}=\\text{cm}/\\text{s}$.",
                format!("\\frac{{dr}}{{dt}}={answer}"),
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
            .idea("Differentiating $e^{ax}\\sin bx$ by hand $n$ times gets messy fast: every derivative doubles the number of terms. But $e^{ax}\\sin bx$ is the imaginary part of $e^{(a+bi)x}$, and differentiating that just multiplies by $a+bi$ each time. So $n$ derivatives at $0$ are one power of a complex number.")
            .step(
                "Write $f$ with a complex exponential.",
                format!("f\\left(x\\right)=\\operatorname{{Im}}e^{{\\left({z}\\right)x}}"),
            )
            .why("Euler's formula: $e^{(a+bi)x}=e^{ax}(\\cos bx+i\\sin bx)$, whose imaginary part is $f$.")
            .step(
                format!("Differentiate {n} times and put in $x=0$."),
                format!("{ask}=\\operatorname{{Im}}\\left({z}\\right)^{{{n}}}"),
            )
            .why("Taking the imaginary part commutes with differentiating in the real variable $x$, and $e^{0}=1$.")
            .step(
                "Expand the power.",
                format!("\\left({z}\\right)^{{{n}}}={re}{}i", if im < 0 { im.to_string() } else { format!("+{im}") }),
            )
            .why("Multiply out one factor at a time, or use the binomial theorem with $i^{2}=-1$.")
            .step("Take the imaginary part.", format!("{ask}={}", ans.latex()))
            .verify(
                "Same answer from the binomial theorem on $\\operatorname{Im}(a+bi)^{n}$: only odd powers of $i$ are imaginary.",
                format!("\\sum_{{k}}\\binom{{{n}}}{{k}}{a}^{{{n}-k}}{b}^{{k}}\\sin\\frac{{k\\pi}}{{2}}={}", ans.latex()),
            )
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
            .idea("The $n$th derivative at $0$ hides inside the Taylor series: $f(x)=\\sum\\frac{f^{(n)}(0)}{n!}x^{n}$. So instead of differentiating many times, write the series another way (here from $e^{u}$'s series) and read off the coefficient of $x^{n}$, then multiply by $n!$.")
            .step(
                "Expand in a series.",
                format!("f\\left(x\\right)=\\sum_{{k=0}}^{{\\infty}}\\frac{{{}^{{k}}}}{{k!}}x^{{k+{m}}}", q(a).paren()),
            )
            .why(format!("$e^{{u}}=\\sum\\frac{{u^{{k}}}}{{k!}}$ with $u={ax}$; multiplying by ${xm}$ raises every power by ${m}$."))
            .step(
                format!("The $x^{{{n}}}$ term has $k={}$.", n - m),
                format!("\\text{{coefficient}}=\\frac{{{}^{{{}}}}}{{{}!}}", q(a).paren(), n - m, n - m),
            )
            .why(format!("$x^{{k+{m}}}=x^{{{n}}}$ means $k={n}-{m}$."))
            .step(
                format!("Multiply by ${n}!$."),
                format!("{ask}=\\frac{{{n}!}}{{{}!}}{}^{{{}}}={}", n - m, q(a).paren(), n - m, ans.latex()),
            )
            .verify(
                "Leibniz's rule for the $n$th derivative of a product agrees: only the term where $x^{m}$ is differentiated exactly $m$ times survives at $x=0$.",
                format!("\\binom{{{n}}}{{{m}}}\\cdot {m}!\\cdot {}^{{{}}}={}", q(a).paren(), n - m, ans.latex()),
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
        .idea("By the Fundamental Theorem of Calculus, the derivative of $\\int_{a}^{x}g(t)dt$ is $g(x)$. When both bounds move, the top bound adds area at rate $g(b(x))b'(x)$ and the bottom bound removes area at rate $g(a(x))a'(x)$. You never need to work out the integral itself.")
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
        .why("Top bound: put $t=x^{2}$ into the integrand and multiply by $(x^{2})'=2x$. Bottom bound: put $t=x$ and multiply by $(x)'=1$, with a minus sign.")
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
        .why("Both terms now share the factor $\\ln x$, so it can be pulled out.")
        .step(format!("Put in $x={c}$."), format!("{ask}={}", ans.latex()))
        .verify(
            "Check with the chain rule: if $G'=g$, then $F(x)=G(x^{2})-G(x)$ and $F'(x)=2xG'(x^{2})-G'(x)$, which is the same expression.",
            format!("{ask}\\approx {}", super::kit::dec(ans.value())),
        )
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
        .idea("Find $y'$ implicitly, then differentiate $y'$ again. The second derivative will contain $y'$, which you replace by what you already found. On a circle the result simplifies using the circle's own equation, so $y''=-\\frac{r^{2}}{y^{3}}$ depends only on the height.")
        .step("Differentiate implicitly.", "2x+2yy'=0\\Rightarrow y'=-\\frac{x}{y}".to_string())
        .why("Differentiate $x^{2}+y^{2}=r^{2}$: $2x+2yy'=0$, then divide by $2y$.")
        .step(
            "Differentiate again and put in $y'$.",
            "y''=-\\frac{y-xy'}{y^{2}}=-\\frac{x^{2}+y^{2}}{y^{3}}".to_string(),
        )
        .why("Quotient rule on $-\\frac{x}{y}$, remembering that $y$ is a function of $x$ so its derivative is $y'$. Then $y-xy'=y+\\frac{x^{2}}{y}=\\frac{x^{2}+y^{2}}{y}$.")
        .step(
            format!("Use $x^{{2}}+y^{{2}}={}$ and $y={y0}$.", rr * rr),
            format!("y''=-\\frac{{{}}}{{{}}}={}", rr * rr, Q::int(y0).paren() + "^{3}", ans.latex()),
        )
        .verify(
            format!("Concavity check: the {} half of a circle bends {}, so $y''$ should be {}.", if y0 > 0 { "top" } else { "bottom" }, if y0 > 0 { "down" } else { "up" }, if y0 > 0 { "negative" } else { "positive" }),
            format!("y''={}", ans.latex()),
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
        .idea("At $x=0$ the formula is $\\frac{0}{0}$, so the quotient rule can't be used there. But a Taylor series for the top divides cleanly by the power of $x$ underneath, giving a power series for $f$ itself. For any power series $c_0+c_1x+c_2x^{2}+\\dots$, the value at $0$ is $c_0$ and the derivative at $0$ is $c_1$.")
        .step(
            "Expand the top in a Taylor series.",
            match way {
                0 => format!("e^{{{ax}}}-1{}={}x^{{2}}{}+\\ldots", signed(q(-a).times("x")), Q::new((a * a) as i128, 2).latex(), signed(Q::new((a * a * a) as i128, 6).times("x^{3}"))),
                1 => format!("1-\\cos\\left({ax}\\right)={}{}+\\ldots", Q::new((a * a) as i128, 2).times("x^{2}"), signed(Q::new(-(a.pow(4)) as i128, 24).times("x^{4}"))),
                _ => format!("\\ln\\left(1{}\\right)={}{}+\\ldots", signed(q(a).times("x")), q(a).times("x"), signed(Q::new(-(a * a) as i128, 2).times("x^{2}"))),
            },
        )
        .step("Divide by the bottom.", format!("f\\left(x\\right)={series}"))
        .why(match way { 0 => "$e^{u}=1+u+\\frac{u^{2}}{2}+\\frac{u^{3}}{6}+\\dots$; the $1$ and the linear term cancel, leaving terms that start at $x^{2}$.", 1 => "$\\cos u=1-\\frac{u^{2}}{2}+\\frac{u^{4}}{24}-\\dots$; the $1$ cancels, and every remaining term has at least $x^{2}$.", _ => "$\\ln(1+u)=u-\\frac{u^{2}}{2}+\\frac{u^{3}}{3}-\\dots$; every term has at least one factor of $x$." })
        .step("$f'(0)$ is the coefficient of $x$.", format!("f'\\left(0\\right)={}", ans.latex()))
        .why("The constant term matches the given $f(0)$, which is what makes $f$ continuous (and differentiable) at $0$.")
        .verify(
            "Check with the limit definition: $\\frac{f(h)-f(0)}{h}$ for small $h$ approaches the same number.",
            format!("f'\\left(0\\right)\\approx {}", super::kit::dec(ans.value())),
        )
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
