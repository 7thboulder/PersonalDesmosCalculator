//! Differential equation templates, easy to hard. Each one's checks put
//! the exact solution back into the equation at a few points, and into the
//! conditions, with the engine's own derivatives.

use super::exact::*;
use super::integrals::signed;
use super::{template, Build, Done, Kind, Level, Rng, Template};

const O: Kind = Kind::Differential;

pub(super) static TEMPLATES: [Template; 14] = [
    template(
        "ode-separable-root",
        O,
        Level::Easy,
        "Separable equations",
        separable_root,
    ),
    template(
        "ode-separable-y2",
        O,
        Level::Easy,
        "Separable equations",
        separable_y2,
    ),
    template(
        "ode-linear",
        O,
        Level::Easy,
        "First-order linear equations",
        linear_const,
    ),
    template(
        "ode-cooling",
        O,
        Level::Easy,
        "Newton's law of cooling",
        cooling,
    ),
    template(
        "ode-half-life",
        O,
        Level::Easy,
        "Exponential growth and decay",
        half_life,
    ),
    template(
        "ode-2nd-distinct",
        O,
        Level::Medium,
        "Second-order constant coefficients",
        distinct,
    ),
    template(
        "ode-2nd-repeated",
        O,
        Level::Medium,
        "Second-order constant coefficients",
        repeated,
    ),
    template(
        "ode-2nd-complex",
        O,
        Level::Medium,
        "Second-order constant coefficients",
        complex_roots,
    ),
    template(
        "ode-undetermined",
        O,
        Level::Medium,
        "Undetermined coefficients",
        undetermined,
    ),
    template(
        "ode-logistic",
        O,
        Level::Medium,
        "Logistic growth",
        logistic,
    ),
    template("ode-euler", O, Level::Hard, "Cauchy-Euler equations", euler),
    template(
        "ode-variation",
        O,
        Level::Hard,
        "Variation of parameters",
        variation,
    ),
    template("ode-system", O, Level::Hard, "Linear systems", system),
    template(
        "ode-bernoulli",
        O,
        Level::Hard,
        "Bernoulli equations",
        bernoulli,
    ),
];

fn q(n: i64) -> Q {
    Q::int(n)
}

/// Sample points for putting a solution back into its equation.
const AT: [&str; 3] = ["0.3", "0.7", "1.1"];

/// Rows checking `residual` (in x, with the solution defined in `defs`)
/// is 0 at each sample point.
fn residuals(b: &mut Build, defs: &[String], residual: &str) {
    for x in AT {
        let mut rows = defs.to_vec();
        rows.push(residual.replace("{x}", x));
        b.checks(rows, 0.0);
    }
}

fn with(defs: &[String], last: String) -> Vec<String> {
    let mut rows = defs.to_vec();
    rows.push(last);
    rows
}

// ---- Easy -------------------------------------------------------------------

fn separable_root(r: &mut Rng) -> Done {
    let k = r.int(1, 5);
    let y0 = r.int(1, 4);
    let a = r.int(1, 3);
    let kx = if k == 1 {
        "x".to_string()
    } else {
        format!("{k}x")
    };
    let ans = sqrt_lin(q(k * a * a + y0 * y0));
    let sol = format!(
        "\\sqrt{{{}+{}}}",
        if k == 1 {
            "x^{2}".to_string()
        } else {
            format!("{k}x^{{2}}")
        },
        y0 * y0
    );
    let mut p = Build::new("Solve a First Order Separable Differential Equation");
    p.text("A function $y$ satisfies the differential equation")
        .math(format!("\\frac{{dy}}{{dx}}=\\frac{{{kx}}}{{y}}"))
        .text(format!("with $y(0)={y0}$. Find $y({a})$."))
        .hint("Separate the variables: $y\\ dy=" .to_string() + &format!("{kx}\\ dx$."))
        .hint("Integrate both sides, then use $y(0)$ to find the constant. Take the positive root, since $y(0)>0$.")
        .step("Separate and integrate.", format!("\\int y\\ dy=\\int {kx}\\ dx\\Rightarrow\\frac{{y^{{2}}}}{{2}}={}+C", Q::new(k as i128, 2).times("x^{2}")))
        .step(format!("$y(0)={y0}$ gives the constant."), format!("y^{{2}}={}x^{{2}}+{}", if k == 1 { String::new() } else { k.to_string() }, y0 * y0))
        .step("Take the positive root.", format!("y={sol}"))
        .step(format!("Put in $x={a}$."), format!("y\\left({a}\\right)={}", ans.latex()));
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    residuals(
        &mut p,
        &defs,
        &format!("Y'\\left({{x}}\\right)-\\frac{{{k}\\cdot {{x}}}}{{Y\\left({{x}}\\right)}}"),
    );
    p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(with(&defs, format!("Y\\left({a}\\right)")), ans.value());
    p.done(&ans)
}

fn separable_y2(r: &mut Rng) -> Done {
    loop {
        let k = r.nonzero(-3, 3);
        let y0 = r.pick(&[1, 2, 3, -1, -2]);
        let a = r.int(1, 2);
        // 1/y = 1/y0 − k x²/2, which mustn't reach 0 on [0, a].
        let inv = |x: i64| Q::new(1, y0 as i128) - Q::new((k * x * x) as i128, 2);
        let end = inv(a);
        if end.is_zero() || (end.n > 0) != (y0 > 0) {
            continue;
        }
        let ans = Lin::q(end.recip());
        let kx = q(k).times("x");
        let mut p = Build::new("Separable Equation with a Square");
        let sol = format!(
            "\\frac{{1}}{{{}{}}}",
            Q::new(1, y0 as i128).latex(),
            signed(Q::new(-k as i128, 2).times("x^{2}"))
        );
        p.text("Solve the initial value problem")
            .math(format!("y'={kx}y^{{2}},\\ y\\left(0\\right)={y0}"))
            .text(format!("and find $y({a})$."))
            .hint("Separate: $\\frac{dy}{y^{2}}=".to_string() + &format!("{kx}\\ dx$."))
            .hint("$\\int y^{-2}dy=-\\frac{1}{y}$.")
            .step(
                "Separate and integrate.",
                format!(
                    "-\\frac{{1}}{{y}}={}+C",
                    Q::new(k as i128, 2).times("x^{2}")
                ),
            )
            .step(
                format!("$y(0)={y0}$ gives $C={}$.", Q::new(-1, y0 as i128).latex()),
                format!("y={sol}"),
            )
            .step(
                format!("Put in $x={a}$."),
                format!("y\\left({a}\\right)={}", ans.latex()),
            );
        let defs = vec![format!("Y\\left(x\\right)={sol}")];
        // Sample points inside [0, a] where the solution exists.
        for x in ["0.2", "0.5"] {
            p.checks(
                with(
                    &defs,
                    format!("Y'\\left({x}\\right)-{k}\\cdot {x}Y\\left({x}\\right)^{{2}}"),
                ),
                0.0,
            );
        }
        p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
            .checks(with(&defs, format!("Y\\left({a}\\right)")), ans.value());
        return p.done(&ans);
    }
}

fn linear_const(r: &mut Rng) -> Done {
    let pp = r.nonzero(-3, 3);
    let qq = r.nonzero(-6, 6);
    let y0 = r.int(-3, 4);
    let a = r.int(1, 2);
    let eq = Q::new(qq as i128, pp as i128); // equilibrium q/p
    let c = q(y0) - eq;
    let mut ans = Lin::q(eq);
    ans.add(c, exp(q(-pp * a)));
    let sol = format!(
        "{}{}",
        eq.latex(),
        signed(c.times(&format!("e^{{{}}}", q(-pp).times("x"))))
    );
    let mut p = Build::new("First Order Linear Initial Value Problem");
    p.text("Solve")
        .math(format!(
            "y'{}={qq},\\ y\\left(0\\right)={y0}",
            signed(q(pp).times("y"))
        ))
        .text(format!("and find $y({a})$."))
        .hint(format!(
            "Multiply by the integrating factor $e^{{{}}}$.",
            q(pp).times("x")
        ))
        .hint(format!(
            "The constant solution is $y={}$; the rest decays or grows like $e^{{{}}}$.",
            eq.latex(),
            q(-pp).times("x")
        ))
        .step(
            format!(
                "Multiply by $e^{{{}}}$; the left side is a product's derivative.",
                q(pp).times("x")
            ),
            format!(
                "\\left(e^{{{}}}y\\right)'={qq}e^{{{}}}",
                q(pp).times("x"),
                q(pp).times("x")
            ),
        )
        .step(
            "Integrate and divide.",
            format!("y={}+Ce^{{{}}}", eq.latex(), q(-pp).times("x")),
        )
        .step(
            format!("$y(0)={y0}$ gives $C={}$.", c.latex()),
            format!("y={sol}"),
        )
        .step(
            format!("Put in $x={a}$."),
            format!("y\\left({a}\\right)={}", ans.latex()),
        );
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    residuals(
        &mut p,
        &defs,
        &format!(
            "Y'\\left({{x}}\\right)+{}Y\\left({{x}}\\right)-{}",
            q(pp).paren(),
            q(qq).paren()
        ),
    );
    p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(with(&defs, format!("Y\\left({a}\\right)")), ans.value());
    p.done(&ans)
}

fn cooling(r: &mut Rng) -> Done {
    let room = r.pick(&[15, 20, 20, 22, 25]);
    let (gap0, gap1) = r.pick(&[
        (80, 40),
        (64, 48),
        (60, 30),
        (72, 48),
        (81, 54),
        (50, 40),
        (90, 60),
    ]);
    let t1 = r.pick(&[5, 10, 15, 20]);
    let mult = r.int(2, 3);
    let ratio = Q::new(gap1 as i128, gap0 as i128);
    let ans = Lin::q(q(room) + q(gap0) * ratio.pow(mult as i32));
    let mut p = Build::new("Newton's Law of Cooling");
    p.text(format!(
        "A cup of coffee at {}°C is left in a room at {room}°C. After {t1} minutes it is {}°C.",
        room + gap0,
        room + gap1
    ))
    .text("Its temperature obeys Newton's law of cooling,")
    .math(format!("\\frac{{dT}}{{dt}}=-k\\left(T-{room}\\right)"))
    .text(format!(
        "What is its temperature, in °C, after {} minutes?",
        t1 * mult
    ))
    .hint(format!(
        "The gap $T-{room}$ shrinks by the same factor in every {t1} minutes."
    ))
    .hint(format!(
        "$T(t)={room}+{gap0}e^{{-kt}}$, and $e^{{-{t1}k}}={}$.",
        ratio.latex()
    ))
    .step(
        "Solve the equation: the gap to room temperature decays exponentially.",
        format!("T\\left(t\\right)={room}+{gap0}e^{{-kt}}"),
    )
    .step(
        format!("At $t={t1}$: ${gap0}e^{{-{t1}k}}={gap1}$."),
        format!("e^{{-{t1}k}}={}", ratio.latex()),
    )
    .step(
        format!(
            "${}$ minutes is {mult} times as long, so the factor is used {mult} times.",
            t1 * mult
        ),
        format!(
            "T\\left({}\\right)={room}+{gap0}\\left({}\\right)^{{{mult}}}={}",
            t1 * mult,
            ratio.latex(),
            ans.latex()
        ),
    );
    let k = format!(
        "\\frac{{\\ln\\left({}\\right)}}{{{t1}}}",
        ratio.recip().latex()
    );
    let defs = vec![format!("T\\left(t\\right)={room}+{gap0}e^{{-{k}t}}")];
    for t in ["1", "7"] {
        p.checks(
            with(
                &defs,
                format!("T'\\left({t}\\right)+{k}\\left(T\\left({t}\\right)-{room}\\right)"),
            ),
            0.0,
        );
    }
    p.checks(
        with(&defs, format!("T\\left({t1}\\right)")),
        (room + gap1) as f64,
    )
    .checks(
        with(&defs, format!("T\\left({}\\right)", t1 * mult)),
        ans.value(),
    );
    p.done(&ans)
}

fn half_life(r: &mut Rng) -> Done {
    let m = r.pick(&[10, 20, 40, 50, 80, 100, 200]);
    let half = r.pick(&[2, 4, 6, 8, 10, 12]);
    let n = r.int(1, 7);
    let t = half * n / 2;
    // m · 2^{-n/2}
    let ans = sqrt_lin(Q::new(1, 1i128 << n)).scale(q(m));
    let mut p = Build::new("Radioactive Decay with a Half-Life");
    p.text(format!(
        "A sample of {m} g of an isotope decays at a rate proportional to the amount left,"
    ))
    .math("\\frac{dA}{dt}=-kA")
    .text(format!(
        "and its half-life is {half} years. How many grams are left after {t} years?"
    ))
    .hint("$A(t)=A_0e^{-kt}$, and the half-life $h$ has $e^{-kh}=\\frac{1}{2}$.")
    .hint("So $A(t)=A_0\\left(\\frac{1}{2}\\right)^{t/h}$.")
    .step(
        "Solve the equation.",
        format!("A\\left(t\\right)={m}e^{{-kt}}"),
    )
    .step(
        format!("The half-life gives $e^{{-{half}k}}=\\frac{{1}}{{2}}$."),
        format!("A\\left(t\\right)={m}\\left(\\frac{{1}}{{2}}\\right)^{{\\frac{{t}}{{{half}}}}}"),
    )
    .step(
        format!(
            "Put in $t={t}$: the power is ${}$.",
            Q::new(n as i128, 2).latex()
        ),
        format!(
            "A\\left({t}\\right)={m}\\left(\\frac{{1}}{{2}}\\right)^{{{}}}={}",
            Q::new(n as i128, 2).latex(),
            ans.latex()
        ),
    );
    let k = format!("\\frac{{\\ln\\left(2\\right)}}{{{half}}}");
    let defs = vec![format!("A\\left(t\\right)={m}e^{{-{k}t}}")];
    p.checks(
        with(&defs, format!("A'\\left(3\\right)+{k}A\\left(3\\right)")),
        0.0,
    )
    .checks(
        with(&defs, format!("A\\left({half}\\right)")),
        m as f64 / 2.0,
    )
    .checks(with(&defs, format!("A\\left({t}\\right)")), ans.value());
    p.done(&ans)
}

// ---- Medium -----------------------------------------------------------------

/// y'' + b y' + c y written out.
fn lhs(b: i64, c: i64) -> String {
    format!(
        "y''{}{}",
        if b == 0 {
            String::new()
        } else {
            signed(q(b).times("y'"))
        },
        if c == 0 {
            String::new()
        } else {
            signed(q(c).times("y"))
        }
    )
}

fn residual2(b: i64, c: i64, rhs: &str) -> String {
    format!(
        "Y''\\left({{x}}\\right)+{}Y'\\left({{x}}\\right)+{}Y\\left({{x}}\\right)-\\left({rhs}\\right)",
        q(b).paren(),
        q(c).paren()
    )
}

/// c·e^{rx}, written.
fn term(c: Q, r: i64) -> String {
    let e = if r == 0 {
        String::new()
    } else {
        format!("e^{{{}}}", q(r).times("x"))
    };
    if e.is_empty() {
        c.latex()
    } else {
        c.times(&e)
    }
}

fn distinct(r: &mut Rng) -> Done {
    let (r1, r2) = loop {
        let a = r.int(-3, 3);
        let b = r.int(-3, 3);
        if a < b {
            break (a, b);
        }
    };
    let b = -(r1 + r2);
    let c = r1 * r2;
    let y0 = r.int(-3, 3);
    let d0 = r.int(-4, 4);
    if y0 == 0 && d0 == 0 {
        return distinct(r);
    }
    let c1 = Q::new((d0 - r2 * y0) as i128, (r1 - r2) as i128);
    let c2 = q(y0) - c1;
    let mut ans = Lin::of(c1, exp(q(r1)));
    ans.add(c2, exp(q(r2)));
    let sol = format!("{}{}", term(c1, r1), signed(term(c2, r2)));
    let mut p = Build::new("Second Order Homogeneous Initial Value Problem");
    p.text("Solve")
        .math(format!("{}=0", lhs(b, c)))
        .text(format!(
            "with $y(0)={y0}$ and $y'(0)={d0}$, and find $y(1)$."
        ))
        .hint(
            "Try $y=e^{rx}$: the characteristic equation is $r^{2}".to_string()
                + &format!("{}=0$.", poly_tail(b, c)),
        )
        .hint(format!(
            "Its roots are ${r1}$ and ${r2}$, so $y=c_1e^{{{}}}+c_2e^{{{}}}$.",
            q(r1).times("x"),
            q(r2).times("x")
        ))
        .step(
            "The characteristic equation and its roots.",
            format!("r^{{2}}{}=0\\Rightarrow r={r1},\\ {r2}", poly_tail(b, c)),
        )
        .step(
            "The conditions give two equations for the constants.",
            format!(
                "c_1+c_2={y0},\\ {}c_1{}c_2={d0}",
                r1,
                signed(r2.to_string())
            )
            .replace("1c_1", "c_1"),
        )
        .step(
            format!("Solve: $c_1={}$, $c_2={}$.", c1.latex(), c2.latex()),
            format!("y={sol}"),
        )
        .step(
            "Put in $x=1$.",
            format!("y\\left(1\\right)={}", ans.latex()),
        );
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    residuals(&mut p, &defs, &residual2(b, c, "0"));
    p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(with(&defs, "Y'\\left(0\\right)".into()), d0 as f64)
        .checks(with(&defs, "Y\\left(1\\right)".into()), ans.value());
    p.done(&ans)
}

/// `+br+c` for the characteristic polynomial r² + br + c.
fn poly_tail(b: i64, c: i64) -> String {
    format!(
        "{}{}",
        if b == 0 {
            String::new()
        } else {
            signed(q(b).times("r"))
        },
        if c == 0 {
            String::new()
        } else {
            signed(c.to_string())
        }
    )
}

fn repeated(r: &mut Rng) -> Done {
    let rr = r.nonzero(-3, 3);
    let b = -2 * rr;
    let c = rr * rr;
    let y0 = r.int(-3, 3);
    let d0 = r.int(-4, 4);
    let c1 = q(y0);
    let c2 = q(d0 - rr * y0);
    if c1.is_zero() && c2.is_zero() {
        return repeated(r);
    }
    let ans = Lin::of(c1 + c2, exp(q(rr)));
    let poly_part = format!("{}{}", c1.latex(), signed(c2.times("x")));
    let sol = format!("\\left({poly_part}\\right)e^{{{}}}", q(rr).times("x"));
    let mut p = Build::new("Second Order Equation with a Repeated Root");
    p.text("Solve")
        .math(format!("{}=0", lhs(b, c)))
        .text(format!(
            "with $y(0)={y0}$ and $y'(0)={d0}$, and find $y(1)$."
        ))
        .hint("The characteristic equation has a double root.")
        .hint(format!(
            "With a double root $r={rr}$, $y=\\left(c_1+c_2x\\right)e^{{{}}}$.",
            q(rr).times("x")
        ))
        .step(
            "The characteristic equation.",
            format!(
                "r^{{2}}{}=\\left({}\\right)^{{2}}=0",
                poly_tail(b, c),
                shift("r", q(-rr))
            ),
        )
        .step(
            format!(
                "$y(0)={y0}$ gives $c_1={y0}$; $y'(0)=c_2+{}c_1={d0}$ gives $c_2={}$.",
                q(rr).paren(),
                c2.latex()
            ),
            format!("y={sol}"),
        )
        .step(
            "Put in $x=1$.",
            format!("y\\left(1\\right)={}", ans.latex()),
        );
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    residuals(&mut p, &defs, &residual2(b, c, "0"));
    p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(with(&defs, "Y'\\left(0\\right)".into()), d0 as f64)
        .checks(with(&defs, "Y\\left(1\\right)".into()), ans.value());
    p.done(&ans)
}

fn complex_roots(r: &mut Rng) -> Done {
    let al = r.int(-2, 2);
    let be = r.int(1, 3);
    let b = -2 * al;
    let c = al * al + be * be;
    let y0 = r.int(-3, 3);
    let d0 = r.int(-4, 4);
    let c2 = Q::new((d0 - al * y0) as i128, be as i128);
    if c2.is_zero() {
        return complex_roots(r);
    }
    // At x = π/(2β): cos = 0, sin = 1.
    let shift_q = Q::new(al as i128, (2 * be) as i128);
    let ans = Lin::of(c2, exp_pi(shift_q));
    let bx = q(be).times("x");
    let ex = if al == 0 {
        String::new()
    } else {
        format!("e^{{{}}}", q(al).times("x"))
    };
    let sol = format!(
        "{ex}\\left({}\\cos\\left({bx}\\right){}\\right)",
        y0,
        signed(c2.times(&format!("\\sin\\left({bx}\\right)")))
    );
    let sol = if y0 == 0 {
        c2.times(&format!("{ex}\\sin\\left({bx}\\right)"))
    } else {
        sol
    };
    let at = format!("\\frac{{\\pi}}{{{}}}", 2 * be);
    let mut p = Build::new("Second Order Equation with Complex Roots");
    p.text("Solve")
        .math(format!("{}=0", lhs(b, c)))
        .text(format!("with $y(0)={y0}$ and $y'(0)={d0}$, and find $y\\left({at}\\right)$."))
        .hint("The characteristic equation has complex roots $\\alpha\\pm\\beta i$.")
        .hint(format!(
            "Then $y=e^{{\\alpha x}}\\left(c_1\\cos\\beta x+c_2\\sin\\beta x\\right)$ with $\\alpha={al}$, $\\beta={be}$."
        ))
        .step(
            "Roots of the characteristic equation.",
            format!("r^{{2}}{}=0\\Rightarrow r={}", poly_tail(b, c), if al == 0 { format!("\\pm {}i", if be == 1 { String::new() } else { be.to_string() }) } else { format!("{al}\\pm {}i", if be == 1 { String::new() } else { be.to_string() }) }),
        )
        .step(
            format!("$y(0)={y0}$ gives $c_1={y0}$; $y'(0)={al}c_1+{be}c_2={d0}$ gives $c_2={}$.", c2.latex()),
            format!("y={sol}"),
        )
        .step(
            format!("At $x={at}$, $\\cos({be}x)=0$ and $\\sin({be}x)=1$."),
            format!("y\\left({at}\\right)={}", ans.latex()),
        );
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    residuals(&mut p, &defs, &residual2(b, c, "0"));
    p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(with(&defs, "Y'\\left(0\\right)".into()), d0 as f64)
        .checks(with(&defs, format!("Y\\left({at}\\right)")), ans.value());
    p.done(&ans)
}

fn undetermined(r: &mut Rng) -> Done {
    let (r1, r2) = loop {
        let a = r.int(-3, 2);
        let b = r.int(-3, 2);
        if a < b {
            break (a, b);
        }
    };
    let k = loop {
        let k = r.nonzero(-2, 3);
        if k != r1 && k != r2 {
            break k;
        }
    };
    let b = -(r1 + r2);
    let c = r1 * r2;
    let den = k * k + b * k + c;
    let amp = den * r.nonzero(-2, 2);
    let a_p = q(amp / den);
    let y0 = r.int(-2, 3);
    let d0 = r.int(-3, 3);
    // y = c1 e^{r1 x} + c2 e^{r2 x} + A e^{kx}
    let h0 = q(y0) - a_p;
    let h1 = q(d0) - a_p * q(k);
    let c1 = (h1 - q(r2) * h0) / q(r1 - r2);
    let c2 = h0 - c1;
    let mut ans = Lin::of(c1, exp(q(r1)));
    ans.add(c2, exp(q(r2))).add(a_p, exp(q(k)));
    let sol = [term(c1, r1), term(c2, r2), term(a_p, k)]
        .into_iter()
        .filter(|t| t != "0")
        .enumerate()
        .map(|(i, t)| if i == 0 { t } else { signed(t) })
        .collect::<String>();
    let ekx = format!("e^{{{}}}", q(k).times("x"));
    let rhs = q(amp).times(&ekx);
    let mut p = Build::new("Non-Homogeneous Equation by Undetermined Coefficients");
    p.text("Solve")
        .math(format!("{}={rhs}", lhs(b, c)))
        .text(format!("with $y(0)={y0}$ and $y'(0)={d0}$, and find $y(1)$."))
        .hint(format!("Try a particular solution $y_p=A{ekx}$."))
        .hint(format!("Putting it in gives $A\\left({den}\\right)={amp}$. Then add the homogeneous solution, with roots ${r1}$ and ${r2}$."))
        .step(
            format!("Try $y_p=A{ekx}$: $A\\left({}^{{2}}{}{}\\right)={amp}$.", q(k).paren(), signed(format!("{}\\cdot{}", b, q(k).paren())), signed(c.to_string())),
            format!("y_p={}", term(a_p, k)),
        )
        .step(
            format!("The homogeneous equation has roots ${r1}$ and ${r2}$."),
            format!("y=c_1{}+c_2{}+{}", exp_x(r1), exp_x(r2), term(a_p, k)),
        )
        .step(format!("The conditions give $c_1={}$, $c_2={}$.", c1.latex(), c2.latex()), format!("y={sol}"))
        .step("Put in $x=1$.", format!("y\\left(1\\right)={}", ans.latex()));
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    residuals(
        &mut p,
        &defs,
        &residual2(b, c, &format!("{amp}e^{{{k}\\cdot {{x}}}}")),
    );
    p.checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(with(&defs, "Y'\\left(0\\right)".into()), d0 as f64)
        .checks(with(&defs, "Y\\left(1\\right)".into()), ans.value());
    p.done(&ans)
}

fn exp_x(r: i64) -> String {
    if r == 0 {
        String::new()
    } else {
        format!("e^{{{}}}", q(r).times("x"))
    }
}

fn logistic(r: &mut Rng) -> Done {
    let cap = r.pick(&[100, 200, 500, 1000]);
    let p0 = cap / r.pick(&[4, 5, 10, 20]);
    let rate = r.pick(&[
        Q::new(1, 2),
        Q::new(1, 5),
        Q::new(1, 10),
        Q::ONE,
        Q::new(3, 10),
    ]);
    let t = r.pick(&[2, 3, 5, 10]);
    let m = Q::new((cap - p0) as i128, p0 as i128);
    let expo = -rate * q(t);
    let value = cap as f64 / (1.0 + m.f() * expo.f().exp());
    let answer = format!(
        "\\frac{{{cap}}}{{1+{}}}",
        m.times(&format!("e^{{{}}}", expo.latex()))
    );
    let mut p = Build::new("Logistic Population Growth");
    p.text(format!("A population starts at {p0} and grows logistically with rate ${}$ and carrying capacity {cap}:", rate.latex()))
        .math(format!("\\frac{{dP}}{{dt}}={}P\\left(1-\\frac{{P}}{{{cap}}}\\right)", rate.latex().replace("^1$", "")))
        .text(format!("What is the population at $t={t}$?"))
        .hint("Separate with partial fractions: $\\frac{1}{P(1-P/K)}=\\frac{1}{P}+\\frac{1/K}{1-P/K}$.")
        .hint("The solution is $P=\\frac{K}{1+Ae^{-rt}}$; find $A$ from $P(0)$.")
        .step("The logistic solution.", format!("P\\left(t\\right)=\\frac{{{cap}}}{{1+Ae^{{-{}}}}}", rate.times("t")))
        .step(format!("$P(0)={p0}$ gives $A=\\frac{{{cap}-{p0}}}{{{p0}}}={}$.", m.latex()), format!("P\\left(t\\right)=\\frac{{{cap}}}{{1+{}}}", m.times(&format!("e^{{-{}}}", rate.times("t")))))
        .step(format!("Put in $t={t}$."), format!("P\\left({t}\\right)={answer}"));
    let defs = vec![format!(
        "P\\left(t\\right)=\\frac{{{cap}}}{{1+{}e^{{-{}t}}}}",
        m.paren(),
        rate.paren()
    )];
    p.checks(with(&defs, format!("P'\\left(1\\right)-{}P\\left(1\\right)\\left(1-\\frac{{P\\left(1\\right)}}{{{cap}}}\\right)", rate.paren())), 0.0)
        .checks(with(&defs, "P\\left(0\\right)".into()), p0 as f64)
        .checks(with(&defs, format!("P\\left({t}\\right)")), value);
    p.done_with(answer, value)
}

// ---- Hard -------------------------------------------------------------------

fn euler(r: &mut Rng) -> Done {
    let (r1, r2) = loop {
        let a = r.int(-2, 3);
        let b = r.int(-2, 3);
        if a < b {
            break (a, b);
        }
    };
    // x²y'' + a x y' + b y = 0 with roots of m(m−1) + a m + b = m² + (a−1)m + b.
    let a = 1 - (r1 + r2);
    let b = r1 * r2;
    let y1 = r.int(-3, 3);
    let d1 = r.int(-3, 3);
    if y1 == 0 && d1 == 0 {
        return euler(r);
    }
    let c1 = Q::new((d1 - r2 * y1) as i128, (r1 - r2) as i128);
    let c2 = q(y1) - c1;
    let ans = Lin::q(c1 * q(2).pow(r1 as i32) + c2 * q(2).pow(r2 as i32));
    let pw = |c: Q, m: i64| -> String {
        match m {
            0 => c.latex(),
            1 => c.times("x"),
            _ => c.times(&format!("x^{{{m}}}")),
        }
    };
    let sol = [pw(c1, r1), pw(c2, r2)]
        .into_iter()
        .filter(|t| t != "0")
        .enumerate()
        .map(|(i, t)| if i == 0 { t } else { signed(t) })
        .collect::<String>();
    let sol = if sol.is_empty() { "0".into() } else { sol };
    let eq = format!(
        "x^{{2}}y''{}{}=0",
        if a == 0 {
            String::new()
        } else {
            signed(q(a).times("xy'"))
        },
        if b == 0 {
            String::new()
        } else {
            signed(q(b).times("y"))
        }
    );
    let mut p = Build::new("Cauchy-Euler Equation");
    p.text("Solve the equation")
        .math(&eq)
        .text(format!(
            "for $x>0$ with $y(1)={y1}$ and $y'(1)={d1}$, and find $y(2)$."
        ))
        .hint("Try $y=x^{m}$.")
        .hint(
            format!(
                "The indicial equation is $m(m-1){}m{}=0$.",
                signed(a.to_string()),
                signed(b.to_string())
            )
            .replace("+0m", "")
            .replace("+0=", "="),
        )
        .step(
            "Put $y=x^{m}$ in: the indicial equation and its roots.",
            format!(
                "m^{{2}}{}=0\\Rightarrow m={r1},\\ {r2}",
                poly_tail(a - 1, b).replace('r', "m")
            ),
        )
        .step(
            "So $y=c_1x^{m_1}+c_2x^{m_2}$; the conditions at $x=1$ give the constants.",
            format!("c_1+c_2={y1},\\ {r1}c_1+{r2}c_2={d1}").replace("+-", "-"),
        )
        .step(
            format!("$c_1={}$, $c_2={}$.", c1.latex(), c2.latex()),
            format!("y={sol}"),
        )
        .step(
            "Put in $x=2$.",
            format!("y\\left(2\\right)={}", ans.latex()),
        );
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    for x in ["0.6", "1.3", "2.2"] {
        p.checks(
            with(&defs, format!("{x}^{{2}}Y''\\left({x}\\right)+{}\\cdot {x}Y'\\left({x}\\right)+{}Y\\left({x}\\right)", q(a).paren(), q(b).paren())),
            0.0,
        );
    }
    p.checks(with(&defs, "Y\\left(1\\right)".into()), y1 as f64)
        .checks(with(&defs, "Y'\\left(1\\right)".into()), d1 as f64)
        .checks(with(&defs, "Y\\left(2\\right)".into()), ans.value());
    p.done(&ans)
}

fn variation(r: &mut Rng) -> Done {
    let a = r.pick(&[1, 2, -1]);
    let c = r.pick(&[1, 2, 3, -1]);
    // y'' + 2a y' + a² y = c e^{-ax}/x², y(1) = y'(1) = 0: y = c e^{-ax}(x − 1 − ln x).
    let ex = format!("e^{{{}}}", q(-a).times("x"));
    let rhs = format!(
        "\\frac{{{}{ex}}}{{x^{{2}}}}",
        if c == 1 {
            String::new()
        } else if c == -1 {
            "-".into()
        } else {
            c.to_string()
        }
    );
    let value = c as f64 * (-(a as f64) * std::f64::consts::E).exp() * (std::f64::consts::E - 2.0);
    let ee = Q::int(-a).times("e");
    let answer = format!(
        "{}\\left(e-2\\right)e^{{{ee}}}",
        if c == 1 {
            String::new()
        } else if c == -1 {
            "-".into()
        } else {
            c.to_string()
        }
    );
    let sol = format!(
        "{}{ex}\\left(x-1-\\ln\\left(x\\right)\\right)",
        if c == 1 {
            String::new()
        } else if c == -1 {
            "-".into()
        } else {
            c.to_string()
        }
    );
    let mut p = Build::new("Second Order Non-Homogeneous Initial Value Problem");
    p.text("Given the initial value problem")
        .math(format!("{}={rhs}", lhs(2 * a, a * a)))
        .text("with $y(1)=0$ and $y'(1)=0$, find $y(e)$.")
        .hint(format!(
            "The homogeneous equation has the double root $r={}$, so $y_1={ex}$, $y_2=x{ex}$.",
            -a
        ))
        .hint(
            "Use variation of parameters, or put $y=".to_string()
                + &format!("{ex}u$: then $u''=\\frac{{{c}}}{{x^{{2}}}}$."),
        )
        .step(
            format!("Let $y={ex}u$. The equation becomes"),
            format!("u''=\\frac{{{c}}}{{x^{{2}}}}"),
        )
        .step(
            "Integrate twice.",
            format!("u={}+c_1x+c_2", q(-c).times("\\ln\\left(x\\right)")),
        )
        .step(
            format!(
                "$y(1)=0$ and $y'(1)=0$ give $u(1)=0$, $u'(1)=0$: $c_1={c}$, $c_2={}$.",
                -c
            ),
            format!("y={sol}"),
        )
        .step(
            "Put in $x=e$, where $\\ln e=1$.",
            format!("y\\left(e\\right)={answer}"),
        );
    let defs = vec![format!("Y\\left(x\\right)={sol}")];
    for x in ["1.4", "2", "2.6"] {
        p.checks(
            with(
                &defs,
                format!(
                    "Y''\\left({x}\\right)+{}Y'\\left({x}\\right)+{}Y\\left({x}\\right)-\\frac{{{c}e^{{{}\\cdot {x}}}}}{{{x}^{{2}}}}",
                    q(2 * a).paren(),
                    q(a * a).paren(),
                    q(-a).paren()
                ),
            ),
            0.0,
        );
    }
    p.checks(with(&defs, "Y\\left(1\\right)".into()), 0.0)
        .checks(with(&defs, "Y'\\left(1\\right)".into()), 0.0)
        .checks(with(&defs, "Y\\left(e\\right)".into()), value);
    p.done_with(answer, value)
}

fn system(r: &mut Rng) -> Done {
    // A = P D P⁻¹ with det P = ±1, so everything stays whole.
    let pm = r.pick(&[
        [1, 1, 1, 2],
        [1, 1, 0, 1],
        [2, 1, 1, 1],
        [1, 2, 1, 3],
        [1, -1, 1, 0],
        [1, 0, 1, 1],
        [1, 1, -1, 0],
    ]);
    let (l1, l2) = loop {
        let a = r.int(-3, 2);
        let b = r.int(-3, 2);
        if a != b {
            break (a, b);
        }
    };
    let [p11, p12, p21, p22] = pm;
    let det = p11 * p22 - p12 * p21;
    // P⁻¹ = (1/det) [[p22, −p12], [−p21, p11]]
    let inv = [p22 * det, -p12 * det, -p21 * det, p11 * det];
    // A = P D P⁻¹
    let a11 = p11 * l1 * inv[0] + p12 * l2 * inv[2];
    let a12 = p11 * l1 * inv[1] + p12 * l2 * inv[3];
    let a21 = p21 * l1 * inv[0] + p22 * l2 * inv[2];
    let a22 = p21 * l1 * inv[1] + p22 * l2 * inv[3];
    let x0 = r.int(-3, 3);
    let y0 = r.int(-3, 3);
    if x0 == 0 && y0 == 0 {
        return system(r);
    }
    let w1 = inv[0] * x0 + inv[1] * y0;
    let w2 = inv[2] * x0 + inv[3] * y0;
    // x(t) = w1 p11 e^{l1 t} + w2 p12 e^{l2 t}; y(t) = w1 p21 e^{l1 t} + w2 p22 e^{l2 t}
    let sum = r.chance(0.5);
    let (k1, k2) = if sum {
        (w1 * (p11 + p21), w2 * (p12 + p22))
    } else {
        (w1 * p11, w2 * p12)
    };
    let mut ans = Lin::of(q(k1), exp(q(l1)));
    ans.add(q(k2), exp(q(l2)));
    let et = |l: i64| {
        if l == 0 {
            String::new()
        } else {
            format!("e^{{{}}}", q(l).times("t"))
        }
    };
    let comb = |c1: i64, c2: i64| -> String {
        let t1 = if c1 == 0 {
            String::new()
        } else if l1 == 0 {
            c1.to_string()
        } else {
            q(c1).times(&et(l1))
        };
        let t2 = if c2 == 0 {
            String::new()
        } else if l2 == 0 {
            c2.to_string()
        } else {
            q(c2).times(&et(l2))
        };
        match (t1.is_empty(), t2.is_empty()) {
            (true, true) => "0".into(),
            (false, true) => t1,
            (true, false) => t2,
            _ => format!("{t1}{}", signed(t2)),
        }
    };
    let xs = comb(w1 * p11, w2 * p12);
    let ys = comb(w1 * p21, w2 * p22);
    let rhs = |a: i64, b: i64| -> String {
        let s = format!(
            "{}{}",
            if a == 0 {
                String::new()
            } else {
                q(a).times("x")
            },
            if b == 0 {
                String::new()
            } else if a == 0 {
                q(b).times("y")
            } else {
                signed(q(b).times("y"))
            }
        );
        if s.is_empty() {
            "0".into()
        } else {
            s
        }
    };
    let ask = if sum { "x(1)+y(1)" } else { "x(1)" };
    let mut p = Build::new("Linear System of Differential Equations");
    p.text("Solve the system")
        .math(format!("x'={},\\ y'={}", rhs(a11, a12), rhs(a21, a22)))
        .text(format!("with $x(0)={x0}$, $y(0)={y0}$, and find ${ask}$."))
        .hint("Find the eigenvalues and eigenvectors of the matrix of coefficients.")
        .hint(format!("The eigenvalues are ${l1}$ and ${l2}$, with eigenvectors $({p11},{p21})$ and $({p12},{p22})$."))
        .step(
            "Eigenvalues of the coefficient matrix.",
            format!(
                "\\det\\begin{{pmatrix}}{a11}-\\lambda&{a12}\\\\{a21}&{a22}-\\lambda\\end{{pmatrix}}=0\\Rightarrow\\lambda={l1},\\ {l2}"
            ),
        )
        .step(
            "Write the start as a mix of the eigenvectors.",
            format!(
                "\\left({x0},{y0}\\right)={}\\left({p11},{p21}\\right){}\\left({p12},{p22}\\right)",
                w1,
                signed(w2.to_string())
            ),
        )
        .step("Each eigenvector part grows by its own exponential.", format!("x={xs},\\ y={ys}"))
        .step("Put in $t=1$.", format!("{ask}={}", ans.latex()));
    let defs = vec![
        format!("X\\left(t\\right)={xs}"),
        format!("Y\\left(t\\right)={ys}"),
    ];
    for t in ["0.4", "0.9"] {
        p.checks(
            with(
                &defs,
                format!(
                    "X'\\left({t}\\right)-{}X\\left({t}\\right)-{}Y\\left({t}\\right)",
                    q(a11).paren(),
                    q(a12).paren()
                ),
            ),
            0.0,
        )
        .checks(
            with(
                &defs,
                format!(
                    "Y'\\left({t}\\right)-{}X\\left({t}\\right)-{}Y\\left({t}\\right)",
                    q(a21).paren(),
                    q(a22).paren()
                ),
            ),
            0.0,
        );
    }
    p.checks(with(&defs, "X\\left(0\\right)".into()), x0 as f64)
        .checks(with(&defs, "Y\\left(0\\right)".into()), y0 as f64)
        .checks(
            with(
                &defs,
                if sum {
                    "X\\left(1\\right)+Y\\left(1\\right)".into()
                } else {
                    "X\\left(1\\right)".into()
                },
            ),
            ans.value(),
        );
    p.done(&ans)
}

fn bernoulli(r: &mut Rng) -> Done {
    loop {
        let k = r.nonzero(-3, 3);
        let y0 = r.pick(&[
            Q::ONE,
            Q::new(1, 2),
            Q::new(1, 3),
            Q::int(2),
            Q::new(-1, 2),
            Q::int(-1),
        ]);
        let start = y0.recip(); // 1/y at x = 1
        let m = start - q(k); // 1/y·(1/x) at x = e: 1/y0 − k
                              // 1/(xy) = 1/y0 − k ln x must keep its sign on [1, e].
        if m.is_zero() || (m.n > 0) != (start.n > 0) {
            continue;
        }
        let ans = Lin::of(m.recip(), exp(-Q::ONE));
        let sol = format!(
            "\\frac{{1}}{{x\\left({}{}\\right)}}",
            start.latex(),
            signed(q(-k).times("\\ln\\left(x\\right)"))
        );
        let mut p = Build::new("Bernoulli Differential Equation");
        p.text("Solve")
            .math(format!("y'+\\frac{{y}}{{x}}={}", q(k).times("y^{2}")))
            .text(format!("for $x\\geq 1$ with $y(1)={}$, and find $y(e)$.", y0.latex()))
            .hint("This is a Bernoulli equation: let $v=\\frac{1}{y}$.")
            .hint(format!("Then $v'-\\frac{{v}}{{x}}={}$, a linear equation with integrating factor $\\frac{{1}}{{x}}$.", -k))
            .step("Let $v=\\frac{1}{y}$, so $v'=-\\frac{y'}{y^{2}}$. Divide the equation by $-y^{2}$.", format!("v'-\\frac{{v}}{{x}}={}", -k))
            .step("Multiply by $\\frac{1}{x}$ and integrate.", format!("\\left(\\frac{{v}}{{x}}\\right)'={}\\Rightarrow v=x\\left(C{}\\right)", Q::int(-k).times("\\frac{1}{x}"), signed(q(-k).times("\\ln\\left(x\\right)"))))
            .step(format!("$y(1)={}$ gives $C={}$.", y0.latex(), start.latex()), format!("y={sol}"))
            .step("Put in $x=e$, where $\\ln e=1$.", format!("y\\left(e\\right)={}", ans.latex()));
        let defs = vec![format!("Y\\left(x\\right)={sol}")];
        for x in ["1.2", "1.8", "2.5"] {
            p.checks(
                with(&defs, format!("Y'\\left({x}\\right)+\\frac{{Y\\left({x}\\right)}}{{{x}}}-{}Y\\left({x}\\right)^{{2}}", q(k).paren())),
                0.0,
            );
        }
        p.checks(with(&defs, "Y\\left(1\\right)".into()), y0.f())
            .checks(with(&defs, "Y\\left(e\\right)".into()), ans.value());
        return p.done(&ans);
    }
}
