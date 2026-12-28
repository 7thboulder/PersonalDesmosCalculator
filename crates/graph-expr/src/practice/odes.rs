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
        .idea("The right side is a function of $x$ times a function of $y$, so the equation is separable: move every $y$ to the side with $dy$ and every $x$ to the side with $dx$, then integrate each side in its own variable. The initial condition fixes the one constant of integration, and also says which square root to take.")
        .step("Separate and integrate.", format!("\\int y\\ dy=\\int {kx}\\ dx\\Rightarrow\\frac{{y^{{2}}}}{{2}}={}+C", Q::new(k as i128, 2).times("x^{2}")))
        .why(format!("Multiply both sides by $y\\,dx$: $y\\,dy={kx}\\,dx$. One constant is enough, because constants from both sides combine into one."))
        .step(format!("$y(0)={y0}$ gives the constant."), format!("y^{{2}}={}x^{{2}}+{}", if k == 1 { String::new() } else { k.to_string() }, y0 * y0))
        .why(format!("At $x=0$: $\\frac{{{y0}^{{2}}}}{{2}}=0+C$, so $C=\\frac{{{}}}{{2}}$; multiplying by $2$ clears the halves.", y0 * y0))
        .step("Take the positive root.", format!("y={sol}"))
        .why(format!("Both $\\pm\\sqrt{{\\ }}$ solve $y^{{2}}=\\dots$, but only the $+$ branch passes through $y(0)={y0}>0$."))
        .step(format!("Put in $x={a}$."), format!("y\\left({a}\\right)={}", ans.latex()))
        .verify(
            "Put the solution back in: $y'=\\frac{kx}{\\sqrt{\\dots}}=\\frac{kx}{y}$, so the equation holds.",
            format!("y'={}\\cdot\\frac{{x}}{{{sol}}}=\\frac{{{kx}}}{{y}}", if k == 1 { String::new() } else { k.to_string() }).replace("{}\\cdot", ""),
        );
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
            .idea("$y'=kxy^{2}$ is separable: divide by $y^{2}$ and integrate. Solutions of $y'\\propto y^{2}$ can blow up in finite time, because the faster $y$ grows the faster it is pushed; that shows up as the denominator reaching $0$.")
            .step(
                "Separate and integrate.",
                format!(
                    "-\\frac{{1}}{{y}}={}+C",
                    Q::new(k as i128, 2).times("x^{2}")
                ),
            )
            .why("$\\int y^{-2}dy=\\frac{y^{-1}}{-1}=-\\frac{1}{y}$, by the power rule for integrals.")
            .step(
                format!("$y(0)={y0}$ gives $C={}$.", Q::new(-1, y0 as i128).latex()),
                format!("y={sol}"),
            )
            .why("Solve $-\\frac{1}{y}=\\dots$ for $y$: flip both sides and change the sign.")
            .step(
                format!("Put in $x={a}$."),
                format!("y\\left({a}\\right)={}", ans.latex()),
            )
            .verify(
                "Put the solution back in: differentiating $\\frac{1}{D(x)}$ gives $-\\frac{D'}{D^{2}}=kx\\cdot y^{2}$.",
                format!("y\\left(0\\right)={y0},\\ y\\left({a}\\right)={}", ans.latex()),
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
        .idea("A first-order linear equation $y'+py=q$ becomes one derivative after multiplying by the integrating factor $e^{px}$, because $(e^{px}y)'=e^{px}(y'+py)$. With constant $p$ and $q$ the answer is the equilibrium $\\frac{q}{p}$ plus a term that decays (or grows) like $e^{-px}$.")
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
        .why("Product rule backwards: $(e^{px}y)'=pe^{px}y+e^{px}y'$, which is exactly the left side times $e^{px}$.")
        .step(
            "Integrate and divide.",
            format!("y={}+Ce^{{{}}}", eq.latex(), q(-pp).times("x")),
        )
        .why(format!("$\\int {qq}e^{{px}}dx=\\frac{{{qq}}}{{p}}e^{{px}}+C$; dividing by $e^{{px}}$ leaves the constant $\\frac{{{qq}}}{{{pp}}}$ plus $Ce^{{-px}}$."))
        .step(
            format!("$y(0)={y0}$ gives $C={}$.", c.latex()),
            format!("y={sol}"),
        )
        .step(
            format!("Put in $x={a}$."),
            format!("y\\left({a}\\right)={}", ans.latex()),
        )
        .verify(
            format!("Equilibrium check: $y={}$ makes $y'=0$, and then ${}\\cdot{}={qq}$.", eq.latex(), pp, eq.paren()),
            format!("y\\left(0\\right)={}+{}={y0}", eq.latex(), c.paren()),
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
    .idea("Newton's law says the gap to room temperature, $T-T_{room}$, shrinks at a rate proportional to itself, so the gap decays exponentially. Exponential decay multiplies by the same factor in every equal time step. You don't even need $k$: one measurement gives the factor per interval, and later times reuse it.")
    .step(
        "Solve the equation: the gap to room temperature decays exponentially.",
        format!("T\\left(t\\right)={room}+{gap0}e^{{-kt}}"),
    )
    .why(format!("With $G=T-{room}$, $G'=-kG$, so $G=G_0e^{{-kt}}$ and $G_0={}-{room}={gap0}$.", room + gap0))
    .step(
        format!("At $t={t1}$: ${gap0}e^{{-{t1}k}}={gap1}$."),
        format!("e^{{-{t1}k}}={}", ratio.latex()),
    )
    .why(format!("The gap went from ${gap0}$ to ${gap1}$, so it was multiplied by $\\frac{{{gap1}}}{{{gap0}}}$."))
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
    )
    .verify(
        format!("Sense check: the temperature keeps falling towards {room}°C but never below it."),
        format!("{room}<{}<{}", ans.latex(), room + gap1),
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
    .idea("Decay at a rate proportional to the amount is exponential decay. The half-life is the time for the amount to halve, so after $t$ years the amount has been halved $\\frac{t}{h}$ times. A non-whole number of half-lives gives a square root.")
    .step(
        "Solve the equation.",
        format!("A\\left(t\\right)={m}e^{{-kt}}"),
    )
    .why("$A'=-kA$ says the relative rate $\\frac{A'}{A}$ is constant, which is what exponentials do.")
    .step(
        format!("The half-life gives $e^{{-{half}k}}=\\frac{{1}}{{2}}$."),
        format!("A\\left(t\\right)={m}\\left(\\frac{{1}}{{2}}\\right)^{{\\frac{{t}}{{{half}}}}}"),
    )
    .why(format!("$e^{{-kt}}=\\left(e^{{-{half}k}}\\right)^{{t/{half}}}=\\left(\\frac{{1}}{{2}}\\right)^{{t/{half}}}$."))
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
    )
    .verify(
        format!("Sense check: after {t} years, {} half-lives have passed, so the amount is between ${m}\\cdot 2^{{-{}}}$ and ${m}\\cdot 2^{{-{}}}$.", Q::new(n as i128, 2).latex().replace("$",""), (n + 1) / 2, n / 2),
        format!("A\\left({t}\\right)\\approx {}", super::kit::dec(ans.value())),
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
        .idea("Linear equations with constant coefficients have exponential solutions: putting $y=e^{rx}$ in turns every derivative into a factor of $r$, so the differential equation becomes the quadratic $r^{2}+br+c=0$. Two different roots give two independent solutions, and the two conditions fix how much of each.")
        .step(
            "The characteristic equation and its roots.",
            format!("r^{{2}}{}=0\\Rightarrow r={r1},\\ {r2}", poly_tail(b, c)),
        )
        .why(format!("$y'=re^{{rx}}$ and $y''=r^{{2}}e^{{rx}}$; dividing out $e^{{rx}}\\neq 0$ leaves the quadratic. It factors as $(r-{})(r-{})$.", Q::int(r1).paren(), Q::int(r2).paren()))
        .step(
            "The conditions give two equations for the constants.",
            format!(
                "c_1+c_2={y0},\\ {}c_1{}c_2={d0}",
                r1,
                signed(r2.to_string())
            )
            .replace("1c_1", "c_1"),
        )
        .why("At $x=0$ every exponential is $1$, so $y(0)=c_1+c_2$, and $y'(0)$ weights each constant by its root.")
        .step(
            format!("Solve: $c_1={}$, $c_2={}$.", c1.latex(), c2.latex()),
            format!("y={sol}"),
        )
        .step(
            "Put in $x=1$.",
            format!("y\\left(1\\right)={}", ans.latex()),
        )
        .verify(
            "Each exponential solves the equation on its own because its exponent is a root, so any combination does too.",
            format!("y\\left(0\\right)={}+{}={y0}", c1.latex(), c2.paren()),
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
        .idea("When the characteristic equation has a double root $r$, the exponential $e^{rx}$ gives only one solution. The second one is $xe^{rx}$: the double root makes both the quadratic and its derivative vanish at $r$, which is exactly what $xe^{rx}$ needs. This is the critically damped case.")
        .step(
            "The characteristic equation.",
            format!(
                "r^{{2}}{}=\\left({}\\right)^{{2}}=0",
                poly_tail(b, c),
                shift("r", q(-rr))
            ),
        )
        .why(format!("The equation is a perfect square, so $r={rr}$ is a double root."))
        .step(
            "Write the general solution with $xe^{rx}$ as the second solution.",
            format!("y=\\left(c_1+c_2x\\right)e^{{{}}}", q(rr).times("x")),
        )
        .why("Check $xe^{rx}$: its derivatives are $(1+rx)e^{rx}$ and $(2r+r^{2}x)e^{rx}$, and putting them in leaves $(r^{2}+br+c)x+(2r+b)$, both $0$ for a double root.")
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
        )
        .verify(
            "At $x=1$ the bracket is $c_1+c_2$, times $e^{r}$.",
            format!("y\\left(1\\right)=\\left({}{}\\right)e^{{{rr}}}", c1.latex(), signed(c2.latex())),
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
        .idea("When the characteristic equation has complex roots $\\alpha\\pm\\beta i$, the solutions $e^{(\\alpha\\pm\\beta i)x}$ are complex, but by Euler's formula their real and imaginary parts, $e^{\\alpha x}\\cos\\beta x$ and $e^{\\alpha x}\\sin\\beta x$, are real solutions. The motion oscillates with angular frequency $\\beta$ inside an envelope $e^{\\alpha x}$.")
        .step(
            "Roots of the characteristic equation.",
            format!("r^{{2}}{}=0\\Rightarrow r={}", poly_tail(b, c), if al == 0 { format!("\\pm {}i", if be == 1 { String::new() } else { be.to_string() }) } else { format!("{al}\\pm {}i", if be == 1 { String::new() } else { be.to_string() }) }),
        )
        .why(format!("Quadratic formula: the discriminant is ${}^{{2}}-4\\cdot{c}={}<0$, so the roots are $\\alpha\\pm\\beta i$ with $\\alpha=-\\frac{{b}}{{2}}={al}$.", q(b).paren(), b * b - 4 * c))
        .step(
            format!("$y(0)={y0}$ gives $c_1={y0}$; $y'(0)={al}c_1+{be}c_2={d0}$ gives $c_2={}$.", c2.latex()),
            format!("y={sol}"),
        )
        .why("At $x=0$, $\\cos 0=1$ and $\\sin 0=0$, so only $c_1$ survives in $y(0)$. Differentiating with the product rule gives $y'(0)=\\alpha c_1+\\beta c_2$.")
        .step(
            format!("At $x={at}$, $\\cos({be}x)=0$ and $\\sin({be}x)=1$."),
            format!("y\\left({at}\\right)={}", ans.latex()),
        )
        .verify(
            format!("At $x={at}$ the angle is ${be}x=\\frac{{\\pi}}{{2}}$, so only the sine term counts, times $e^{{\\alpha x}}$."),
            format!("y\\left({at}\\right)={}e^{{{al}\\cdot{at}}}", c2.latex()),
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
        .idea("The general solution is one particular solution plus every solution of the homogeneous equation. An exponential right side $e^{kx}$ suggests a guess $y_p=Ae^{kx}$, since derivatives of $e^{kx}$ are multiples of itself. That works as long as $k$ isn't a root of the characteristic equation.")
        .step(
            format!("Try $y_p=A{ekx}$: $A\\left({}^{{2}}{}{}\\right)={amp}$.", q(k).paren(), signed(format!("{}\\cdot{}", b, q(k).paren())), signed(c.to_string())),
            format!("y_p={}", term(a_p, k)),
        )
        .why(format!("Putting $Ae^{{kx}}$ in multiplies it by $k^{{2}}+bk+c={den}$, which is not $0$ because ${k}$ isn't a root; so $A=\\frac{{{amp}}}{{{den}}}$."))
        .step(
            format!("The homogeneous equation has roots ${r1}$ and ${r2}$."),
            format!("y=c_1{}+c_2{}+{}", exp_x(r1), exp_x(r2), term(a_p, k)),
        )
        .why("Add the homogeneous solutions so there are two constants for the two conditions. Fit the constants to the conditions only after adding $y_p$.")
        .step(format!("The conditions give $c_1={}$, $c_2={}$.", c1.latex(), c2.latex()), format!("y={sol}"))
        .step("Put in $x=1$.", format!("y\\left(1\\right)={}", ans.latex()))
        .verify(
            "The particular part alone already balances the right side; the homogeneous part contributes $0$ to it.",
            format!("y_p''{}={rhs}", signed(format!("{}y_p'", b)).replace("1y", "y") + &signed(format!("{}y_p", c))),
        );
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
        .idea("Logistic growth is exponential at first, slows as $P$ nears the carrying capacity $K$, and levels off at $K$. The equation is separable; partial fractions split $\\frac{1}{P(1-P/K)}$ into $\\frac{1}{P}+\\frac{1/K}{1-P/K}$, and solving for $P$ gives an S-shaped curve.")
        .step("The logistic solution.", format!("P\\left(t\\right)=\\frac{{{cap}}}{{1+Ae^{{-{}}}}}", rate.times("t")))
        .why("Integrating gives $\\ln\\frac{P}{K-P}=rt+c$; exponentiate and solve for $P$.")
        .step(format!("$P(0)={p0}$ gives $A=\\frac{{{cap}-{p0}}}{{{p0}}}={}$.", m.latex()), format!("P\\left(t\\right)=\\frac{{{cap}}}{{1+{}}}", m.times(&format!("e^{{-{}}}", rate.times("t")))))
        .why("At $t=0$ the exponential is $1$, so $P(0)=\\frac{K}{1+A}$, and $A=\\frac{K-P_0}{P_0}$.")
        .step(format!("Put in $t={t}$."), format!("P\\left({t}\\right)={answer}"))
        .verify(
            format!("Sense check: the answer lies between the start {p0} and the capacity {cap}."),
            format!("P\\left({t}\\right)\\approx {}", super::kit::dec(value)),
        );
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
        .idea("In $x^{2}y''+axy'+by=0$ each derivative comes with a matching power of $x$, so the equation doesn't change when $x$ is rescaled. That suggests power solutions $y=x^{m}$: each term becomes a multiple of $x^{m}$, and the ODE turns into a quadratic for $m$, the indicial equation. It is the same as the substitution $x=e^{s}$, which makes the equation constant-coefficient.")
        .step(
            "Put $y=x^{m}$ in: the indicial equation and its roots.",
            format!(
                "m^{{2}}{}=0\\Rightarrow m={r1},\\ {r2}",
                poly_tail(a - 1, b).replace('r', "m")
            ),
        )
        .why("$xy'=mx^{m}$ and $x^{2}y''=m(m-1)x^{m}$, so dividing by $x^{m}$ leaves $m(m-1)+am+b=0$.")
        .step(
            "So $y=c_1x^{m_1}+c_2x^{m_2}$; the conditions at $x=1$ give the constants.",
            format!("c_1+c_2={y1},\\ {r1}c_1+{r2}c_2={d1}").replace("+-", "-"),
        )
        .why("At $x=1$ every power is $1$, and $\\frac{d}{dx}x^{m}=mx^{m-1}$ is $m$ there. That's why the conditions are given at $x=1$ rather than at $0$.")
        .step(
            format!("$c_1={}$, $c_2={}$.", c1.latex(), c2.latex()),
            format!("y={sol}"),
        )
        .step(
            "Put in $x=2$.",
            format!("y\\left(2\\right)={}", ans.latex()),
        )
        .verify(
            "Each power solves the equation because its exponent is a root of the indicial equation.",
            format!("y\\left(2\\right)={}\\cdot 2^{{{r1}}}{}\\cdot 2^{{{r2}}}={}", c1.paren(), signed(c2.paren()), ans.latex()),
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
        .idea("The left side has a double root $r=-a$, so $e^{-ax}$ and $xe^{-ax}$ solve the homogeneous equation. Writing $y=e^{-ax}u$ (an ansatz in the spirit of variation of parameters) cancels every $u$ and $u'$ term, because of the double root. What's left is $u''=$ something you can integrate twice.")
        .step(
            format!("Let $y={ex}u$. The equation becomes"),
            format!("u''=\\frac{{{c}}}{{x^{{2}}}}"),
        )
        .why("$y'=e^{-ax}(u'-au)$ and $y''=e^{-ax}(u''-2au'+a^{2}u)$. Adding $2ay'+a^{2}y$ cancels everything except $e^{-ax}u''$, and the $e^{-ax}$ cancels with the right side.")
        .step(
            "Integrate twice.",
            format!("u={}+c_1x+c_2", q(-c).times("\\ln\\left(x\\right)")),
        )
        .why(format!("$\\int\\frac{{{c}}}{{x^{{2}}}}dx=-\\frac{{{c}}}{{x}}+c_1$, then $\\int -\\frac{{{c}}}{{x}}dx=-{c}\\ln x$."))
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
        )
        .verify(
            "Check the conditions: at $x=1$, $x-1-\\ln x=0$, and its derivative $1-\\frac{1}{x}$ is $0$ too.",
            format!("u\\left(1\\right)={c}\\left(1-1-0\\right)=0"),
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
        .idea("For $\\vec{x}'=A\\vec{x}$, an eigenvector of $A$ doesn't change direction: along it the system is just $v'=\\lambda v$, which grows like $e^{\\lambda t}$. So write the starting point as a mix of eigenvectors; each part then grows by its own exponential, and adding them back gives the solution.")
        .step(
            "Eigenvalues of the coefficient matrix.",
            format!(
                "\\det\\begin{{pmatrix}}{a11}-\\lambda&{a12}\\\\{a21}&{a22}-\\lambda\\end{{pmatrix}}=0\\Rightarrow\\lambda={l1},\\ {l2}"
            ),
        )
        .why(format!("Trace ${}$ and determinant ${}$ give $\\lambda^{{2}}-{}\\lambda+{}=0$. The eigenvalues add to the trace and multiply to the determinant.", a11 + a22, a11 * a22 - a12 * a21, Q::int(a11 + a22).paren(), Q::int(a11 * a22 - a12 * a21).paren()))
        .step(
            "Write the start as a mix of the eigenvectors.",
            format!(
                "\\left({x0},{y0}\\right)={}\\left({p11},{p21}\\right){}\\left({p12},{p22}\\right)",
                w1,
                signed(w2.to_string())
            ),
        )
        .why("Solve the 2 by 2 linear system for the two weights. The eigenvectors are independent, so the weights are unique.")
        .step("Each eigenvector part grows by its own exponential.", format!("x={xs},\\ y={ys}"))
        .why("Each weight times its eigenvector times $e^{\\lambda t}$, added up; read off the $x$ and $y$ components.")
        .step("Put in $t=1$.", format!("{ask}={}", ans.latex()))
        .verify(
            "At $t=0$ every exponential is $1$, so the solution starts where it should.",
            format!("x\\left(0\\right)={x0},\\ y\\left(0\\right)={y0}"),
        );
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
            .idea("A Bernoulli equation $y'+Py=Qy^{n}$ is not linear because of the $y^{n}$, but the substitution $v=y^{1-n}$ makes it linear. Here $n=2$, so $v=\\frac{1}{y}$. Then the linear equation is solved with an integrating factor, and the answer flipped back.")
            .step("Let $v=\\frac{1}{y}$, so $v'=-\\frac{y'}{y^{2}}$. Divide the equation by $-y^{2}$.", format!("v'-\\frac{{v}}{{x}}={}", -k))
            .why("Dividing by $-y^{2}$: $-\\frac{y'}{y^{2}}=v'$, $-\\frac{y}{xy^{2}}=-\\frac{v}{x}$, and $-\\frac{ky^{2}}{y^{2}}=-k$.")
            .step("Multiply by $\\frac{1}{x}$ and integrate.", format!("\\left(\\frac{{v}}{{x}}\\right)'={}\\Rightarrow v=x\\left(C{}\\right)", Q::int(-k).times("\\frac{1}{x}"), signed(q(-k).times("\\ln\\left(x\\right)"))))
            .why("The integrating factor for $v'-\\frac{v}{x}$ is $e^{-\\int\\frac{dx}{x}}=\\frac{1}{x}$, and $\\left(\\frac{v}{x}\\right)'=\\frac{v'}{x}-\\frac{v}{x^{2}}$.")
            .step(format!("$y(1)={}$ gives $C={}$.", y0.latex(), start.latex()), format!("y={sol}"))
            .step("Put in $x=e$, where $\\ln e=1$.", format!("y\\left(e\\right)={}", ans.latex()))
            .verify(
            "At $x=1$, $\\ln 1=0$, so $y(1)=\\frac{1}{C}$, as required.",
            format!("y\\left(1\\right)=\\frac{{1}}{{{}}}={}", start.latex(), y0.latex()),
        );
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
