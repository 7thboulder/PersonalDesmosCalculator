//! More integrals, derivatives and differential equations: answers that
//! are expressions (antiderivatives up to a constant, derivatives as
//! functions), partial derivatives and Lagrange multipliers, and the
//! Expert level past the daily problems' Hard.

use super::exact::*;
use super::integrals::signed;
use super::kit::*;
use super::{template, Build, Done, Expr, Kind, Level, Rng, Template};
use std::f64::consts::PI;

const I: Kind = Kind::Integral;
const D: Kind = Kind::Derivative;
const O: Kind = Kind::Differential;

pub(super) static TEMPLATES: [Template; 14] = [
    template(
        "int-indef-parts",
        I,
        Level::Medium,
        "Antiderivatives",
        indef_parts,
    ),
    template("int-indef-pf", I, Level::Hard, "Antiderivatives", indef_pf),
    template("int-ln-sin", I, Level::Expert, "Log-sine integrals", ln_sin),
    template(
        "int-dilog",
        I,
        Level::Expert,
        "Series under the integral",
        dilog,
    ),
    template("int-residues", I, Level::Expert, "Residues", residues),
    template("int-cos-residue", I, Level::Expert, "Residues", cos_residue),
    template(
        "der-expression",
        D,
        Level::Easy,
        "Derivatives as functions",
        der_expression,
    ),
    template(
        "der-partial",
        D,
        Level::Medium,
        "Partial derivatives",
        der_partial,
    ),
    template(
        "der-directional",
        D,
        Level::Hard,
        "Directional derivatives",
        directional,
    ),
    template(
        "der-taylor",
        D,
        Level::Expert,
        "Taylor coefficients",
        taylor,
    ),
    template(
        "der-lagrange",
        D,
        Level::Expert,
        "Lagrange multipliers",
        lagrange,
    ),
    template("ode-exact", O, Level::Hard, "Exact equations", exact_eq),
    template("ode-airy", O, Level::Expert, "Power series solutions", airy),
    template("ode-system3", O, Level::Expert, "Linear systems", system3),
];

fn q(n: i64) -> Q {
    Q::int(n)
}

fn x_samples(from: f64) -> Vec<Vec<f64>> {
    [0.35, 0.9, 1.4, 2.2, 3.1]
        .iter()
        .map(|d| vec![from + d])
        .collect()
}

// ---- Integrals --------------------------------------------------------------

fn indef_parts(r: &mut Rng) -> Done {
    let a = r.nonzero(-3, 3);
    let n = r.int(1, 2);
    let ea = if a == 1 {
        "e^{x}".to_string()
    } else if a == -1 {
        "e^{-x}".to_string()
    } else {
        format!("e^{{{a}x}}")
    };
    let f = format!(
        "{}{ea}",
        if n == 1 {
            "x".to_string()
        } else {
            "x^{2}".to_string()
        }
    );
    // ∫x e^{ax} = e^{ax}(x/a − 1/a²); ∫x² e^{ax} = e^{ax}(x²/a − 2x/a² + 2/a³)
    let ia = Q::new(1, a as i128);
    let poly = if n == 1 {
        format!("{}{}", ia.times("x"), signed((-(ia * ia)).latex()))
    } else {
        format!(
            "{}{}{}",
            ia.times("x^{2}"),
            signed((-(q(2) * ia * ia)).times("x")),
            signed((q(2) * ia * ia * ia).latex())
        )
    };
    let sol = format!("{ea}\\left({poly}\\right)");
    let mut b = Build::new("Indefinite Integral");
    b.text("Find an antiderivative (any constant is fine):")
        .math(format!("\\int {f}\\,dx"));
    let mut e = expr_at(&["x"], sol.clone(), x_samples(-1.0));
    e.plus_c = true;
    b.part_function("", "", "\\int f\\,dx=", e);
    b.hint("Integrate by parts with $u$ the power of $x$ and $dv=e^{ax}dx$.")
        .hint(if n == 1 {
            "Once is enough."
        } else {
            "Twice: the power of $x$ drops by one each time."
        })
        .idea("A power of $x$ times an exponential: integrate by parts with $u$ the power, because differentiating lowers the power while integrating $e^{ax}$ only divides by $a$. Each round removes one power of $x$, so after $n$ rounds only an exponential is left. The answer always has the shape $e^{ax}\\times$(a polynomial of the same degree).")
        .step(
            "Integration by parts, $\\int u\\,dv=uv-\\int v\\,du$.",
            format!(
                "\\int {f}dx=\\frac{{{}{ea}}}{{{a}}}-\\int\\frac{{{}{ea}}}{{{a}}}dx",
                if n == 1 { "x" } else { "x^{2}" },
                if n == 1 { "" } else { "2x" }
            ),
        )
        .why(format!("$u={}$, $dv={ea}dx$, so $du={}dx$ and $v=\\frac{{{ea}}}{{{a}}}$.", if n == 1 { "x" } else { "x^{2}" }, if n == 1 { "" } else { "2x" }).replace("={dx}", "=dx").replace("$du=dx", "$du=dx"))
        .step(
            if n == 1 { "The last integral is a plain exponential." } else { "By parts again on the remaining $x$ term, then the last integral is a plain exponential." },
            format!("\\int\\frac{{{ea}}}{{{a}}}dx=\\frac{{{ea}}}{{{}}}", a * a),
        )
        .why("$\\int e^{ax}dx=\\frac{e^{ax}}{a}$: undo the chain rule's factor $a$.")
        .step("Finish and gather.", format!("{sol}+C"))
        .verify(
            "Differentiate the answer with the product rule: the polynomial's derivative and $a$ times the polynomial combine to the original power.",
            format!("\\frac{{d}}{{dx}}\\left({sol}\\right)={f}"),
        );
    b.checks(
        vec![
            format!("F\\left(x\\right)={sol}"),
            format!("F'\\left(0.7\\right)-{}", subst(&f, &[("x", "0.7")])),
        ],
        0.0,
    );
    b.done_parts()
}

fn indef_pf(r: &mut Rng) -> Done {
    let (a, bb) = loop {
        let a = r.int(-3, 3);
        let bb = r.int(-3, 3);
        if a < bb {
            break (a, bb);
        }
    };
    let al = r.nonzero(-3, 3);
    let be = r.nonzero(-3, 3);
    // (al(x−b) + be(x−a)) / ((x−a)(x−b)) = al/(x−a) + be/(x−b)
    let ps = al + be;
    let qs = -(al * bb + be * a);
    let xm = |c: i64| match c {
        0 => "x".to_string(),
        c if c > 0 => format!("x-{c}"),
        c => format!("x+{}", -c),
    };
    let numer = format!(
        "{}{}",
        if ps == 0 {
            String::new()
        } else {
            q(ps).times("x")
        },
        if qs == 0 {
            String::new()
        } else if ps == 0 {
            qs.to_string()
        } else {
            signed(qs.to_string())
        }
    );
    let f = format!(
        "\\frac{{{numer}}}{{\\left({}\\right)\\left({}\\right)}}",
        xm(a),
        xm(bb)
    );
    let sol = format!(
        "{}{}",
        q(al).times(&format!("\\ln\\left|{}\\right|", xm(a))),
        signed(q(be).times(&format!("\\ln\\left|{}\\right|", xm(bb))))
    );
    let mut b = Build::new("Indefinite Integral by Partial Fractions");
    b.text(
        "Find an antiderivative for $x>{}$ (any constant is fine):".replace("{}", &bb.to_string()),
    )
    .math(format!("\\int {f}\\,dx"));
    let mut e = expr_at(&["x"], sol.clone(), x_samples(bb as f64 + 0.2));
    e.plus_c = true;
    b.part_function("", "", "\\int f\\,dx=", e);
    b.hint("Write the fraction as $\\frac{A}{x-a}+\\frac{B}{x-b}$.")
        .hint("Cover-up: $A$ is the rest of the fraction at $x=a$.")
        .idea("A fraction with two different linear factors underneath splits into simple fractions $\\frac{A}{x-a}+\\frac{B}{x-b}$, each of which integrates to a logarithm. The cover-up rule finds $A$ fast: cover the factor $(x-a)$ and put $x=a$ into what's left.")
        .step(
            "Set up the split with unknown tops.",
            format!("{f}=\\frac{{A}}{{{}}}+\\frac{{B}}{{{}}}", xm(a), xm(bb)),
        )
        .step(
            "Partial fractions.",
            format!(
                "{f}={}{}",
                q(al).times(&format!("\\frac{{1}}{{{}}}", xm(a))),
                signed(q(be).times(&format!("\\frac{{1}}{{{}}}", xm(bb))))
            ),
        )
        .why(format!("Cover-up: at $x={a}$ the rest is $\\frac{{{}}}{{{}}}={al}$, and at $x={bb}$ it is $\\frac{{{}}}{{{}}}={be}$.", ps * a + qs, a - bb, ps * bb + qs, bb - a))
        .step("Integrate each.", format!("{sol}+C"))
        .why("$\\int\\frac{dx}{x-c}=\\ln|x-c|$, since the derivative of $\\ln|u|$ is $\\frac{1}{u}$.");
    b.verify(
        "Differentiate the answer and put the two fractions over a common denominator: the top comes back.",
        format!("\\frac{{{al}}}{{{}}}+\\frac{{{be}}}{{{}}}={f}", xm(a), xm(bb)),
    );
    b.checks(
        vec![
            format!("F\\left(x\\right)={sol}"),
            format!(
                "F'\\left({}\\right)-{}",
                bb as f64 + 1.3,
                subst(&f, &[("x", &num(bb as f64 + 1.3))])
            ),
        ],
        0.0,
    );
    b.done_parts()
}

fn ln_sin(r: &mut Rng) -> Done {
    let a = r.pick(&[1i64, 3, 4, 5, 6, 8]);
    // ∫₀^{π/2} ln(a sin x) dx = (π/2) ln a − (π/2) ln 2
    let mut ans = Lin::new();
    match a {
        1 => {
            ans.add(
                Q::new(-1, 2),
                named("\\pi\\ln\\left(2\\right)", PI * 2f64.ln()),
            );
        }
        4 => {
            ans.add(
                Q::new(1, 2),
                named("\\pi\\ln\\left(2\\right)", PI * 2f64.ln()),
            );
        }
        8 => {
            ans.add(Q::ONE, named("\\pi\\ln\\left(2\\right)", PI * 2f64.ln()));
        }
        _ => {
            ans.add(
                Q::new(1, 2),
                named(format!("\\pi\\ln\\left({a}\\right)"), PI * (a as f64).ln()),
            );
            ans.add(
                Q::new(-1, 2),
                named("\\pi\\ln\\left(2\\right)", PI * 2f64.ln()),
            );
        }
    }
    let inside = if a == 1 {
        "\\sin\\left(x\\right)".to_string()
    } else {
        format!("{a}\\sin\\left(x\\right)")
    };
    let integral = format!("\\int_{{0}}^{{\\frac{{\\pi}}{{2}}}}\\ln\\left({inside}\\right)dx");
    let mut b = Build::new("Log-Sine Integral");
    b.text("Evaluate").math(integral.clone());
    b.hint("Let $I=\\int_0^{\\pi/2}\\ln(\\sin x)\\,dx$. By symmetry it equals $\\int_0^{\\pi/2}\\ln(\\cos x)\\,dx$.")
        .hint("Add them: $2I=\\int_0^{\\pi/2}\\ln\\left(\\frac{\\sin 2x}{2}\\right)dx$, and substitute $u=2x$.")
        .idea("$\\int_0^{\\pi/2}\\ln\\sin x\\,dx$ has no elementary antiderivative, but symmetry pins it down. Reflecting $x\\to\\frac{\\pi}{2}-x$ shows the $\\ln\\cos$ integral is the same number $I$. Adding them uses $\\sin x\\cos x=\\frac{1}{2}\\sin 2x$, which gives an equation that only $I=-\\frac{\\pi}{2}\\ln 2$ satisfies.")
        .step("Split off the constant.", format!("\\int_{{0}}^{{\\frac{{\\pi}}{{2}}}}\\ln\\left({a}\\right)dx+I"))
        .why("$\\ln(a\\sin x)=\\ln a+\\ln\\sin x$; the constant part is $\\frac{\\pi}{2}\\ln a$.")
        .step("$2I=\\int_0^{\\pi/2}\\ln\\sin 2x\\,dx-\\frac{\\pi}{2}\\ln2=I-\\frac{\\pi}{2}\\ln 2$.", "I=-\\frac{\\pi}{2}\\ln\\left(2\\right)")
        .why("Substituting $u=2x$ gives $\\frac{1}{2}\\int_0^{\\pi}\\ln\\sin u\\,du$, and $\\sin$ is symmetric about $\\frac{\\pi}{2}$, so that is $I$ again. Then $2I=I-\\frac{\\pi}{2}\\ln 2$.")
        .step("Together.", ans.latex());
    b.verify(
        "Sign check: $\\ln\\sin x<0$ on $(0,\\frac{\\pi}{2})$, so $I$ must be negative.",
        format!(
            "I=-\\frac{{\\pi}}{{2}}\\ln 2\\approx {}",
            super::kit::dec(-PI / 2.0 * 2f64.ln())
        ),
    );
    b.check(&[&integral], ans.value());
    b.done(&ans)
}

fn dilog(r: &mut Rng) -> Done {
    let a = r.int(1, 4);
    // ∫₀¹ ln(1+x^a)/x dx = π²/(12a)
    let ans = Lin::of(Q::new(1, 12 * a as i128), named("\\pi^{2}", PI * PI));
    let power = if a == 1 {
        "x".to_string()
    } else {
        format!("x^{{{a}}}")
    };
    let integral = format!("\\int_{{0}}^{{1}}\\frac{{\\ln\\left(1+{power}\\right)}}{{x}}dx");
    let mut b = Build::new("Series Under the Integral");
    b.text("Evaluate").math(integral.clone());
    b.hint("Expand $\\ln(1+u)=\\sum_{k\\ge1}\\frac{(-1)^{k+1}u^k}{k}$ and integrate term by term.")
        .hint("$\\sum_{k\\ge1}\\frac{(-1)^{k+1}}{k^2}=\\frac{\\pi^2}{12}$.")
        .idea("Dividing $\\ln(1+x^{a})$ by $x$ leaves a power series with no constant term, so it can be integrated term by term. Each power integrates to a simple fraction, and the result is a famous series: the alternating sum of $\\frac{1}{k^{2}}$, which is half of $\\zeta(2)=\\frac{\\pi^{2}}{6}$.")
        .step("Expand and integrate each power.", format!("\\sum_{{k=1}}^{{\\infty}}\\frac{{\\left(-1\\right)^{{k+1}}}}{{k}}\\int_{{0}}^{{1}}x^{{{}k-1}}dx", if a == 1 { String::new() } else { a.to_string() }))
        .why(format!("$\\ln(1+u)=u-\\frac{{u^{{2}}}}{{2}}+\\frac{{u^{{3}}}}{{3}}-\\dots$ with $u={power}$; dividing by $x$ lowers each power by one."))
        .step("Each integral is $\\frac{1}{ak}$.", format!("\\frac{{1}}{{{a}}}\\sum_{{k=1}}^{{\\infty}}\\frac{{\\left(-1\\right)^{{k+1}}}}{{k^{{2}}}}={}", ans.latex()))
        .why("$\\sum\\frac{(-1)^{k+1}}{k^{2}}=\\zeta(2)-2\\cdot\\frac{1}{4}\\zeta(2)=\\frac{1}{2}\\cdot\\frac{\\pi^{2}}{6}$: take away the even terms twice.");
    b.step("Swap the sum and integral; the series converges uniformly on $[0,1]$.", format!("={}", ans.latex()))
        .verify(
            "Partial sums of the series bracket the answer: $1-\\frac{1}{4}=0.75$, $1-\\frac{1}{4}+\\frac{1}{9}\\approx 0.861$, closing in on $\\frac{\\pi^{2}}{12}\\approx 0.822$.",
            format!("{}\\approx {}", ans.latex(), super::kit::dec(ans.value())),
        );
    b.check(&[&integral], ans.value());
    b.done(&ans)
}

fn residues(r: &mut Rng) -> Done {
    let (a, bb) = loop {
        let a = r.int(1, 4);
        let bb = r.int(1, 4);
        if a < bb {
            break (a, bb);
        }
    };
    // ∫ dx/((x²+a²)(x²+b²)) = π/(ab(a+b))
    let ans = Lin::of(Q::new(1, (a * bb * (a + bb)) as i128), pi());
    let integral = format!("\\int_{{-\\infty}}^{{\\infty}}\\frac{{1}}{{\\left(x^{{2}}+{}\\right)\\left(x^{{2}}+{}\\right)}}dx", a * a, bb * bb);
    let mut b = Build::new("Integral by Residues");
    b.text("Evaluate").math(integral.clone());
    b.hint("Close the contour with a big half-circle in the upper half plane; its part vanishes.")
        .hint(format!("The poles inside are $z={a}i$ and $z={bb}i$."))
        .idea("A rational function that decays like $\\frac{1}{x^{4}}$ can be integrated over the whole real line with residues. Close the line with a large semicircle in the upper half plane; the arc contributes nothing in the limit, so the integral is $2\\pi i$ times the sum of the residues at the poles inside.")
        .step("Residues at the upper poles.", format!("\\frac{{1}}{{2\\cdot{a}i\\left({}-{}\\right)}},\\ \\frac{{1}}{{2\\cdot{bb}i\\left({}-{}\\right)}}", bb * bb, a * a, a * a, bb * bb))
        .why("At a simple pole $z_0$, the residue of $\\frac{1}{h(z)}$ is $\\frac{1}{h'(z_0)}$. The poles $\\pm ai$, $\\pm bi$ come in conjugate pairs, and only the upper ones are inside.")
        .step(
            "Add the residues over a common denominator.",
            format!("\\frac{{1}}{{2i\\left({}-{}\\right)}}\\left(\\frac{{1}}{{{a}}}-\\frac{{1}}{{{bb}}}\\right)=\\frac{{1}}{{2i\\cdot{a}\\cdot{bb}\\left({a}+{bb}\\right)}}", bb * bb, a * a),
        )
        .why("$b^{2}-a^{2}=(b-a)(b+a)$, and $\\frac{1}{a}-\\frac{1}{b}=\\frac{b-a}{ab}$, so $b-a$ cancels.")
        .step("$2\\pi i$ times their sum.", ans.latex())
        .verify(
            "Partial fractions check: $\\frac{1}{(x^{2}+a^{2})(x^{2}+b^{2})}=\\frac{1}{b^{2}-a^{2}}\\left(\\frac{1}{x^{2}+a^{2}}-\\frac{1}{x^{2}+b^{2}}\\right)$, and $\\int\\frac{dx}{x^{2}+c^{2}}=\\frac{\\pi}{c}$.",
            format!("\\frac{{1}}{{{}}}\\left(\\frac{{\\pi}}{{{a}}}-\\frac{{\\pi}}{{{bb}}}\\right)={}", bb * bb - a * a, ans.latex()),
        );
    b.check(&[&integral], ans.value());
    b.done(&ans)
}

fn cos_residue(r: &mut Rng) -> Done {
    let a = r.int(1, 3);
    let bb = r.int(1, 3);
    // ∫ cos(ax)/(x²+b²) dx = (π/b) e^{−ab}
    let ans = Lin::of(
        Q::new(1, bb as i128),
        named(
            format!("\\pi e^{{-{}}}", a * bb),
            PI * (-(a * bb) as f64).exp(),
        ),
    );
    let integral = format!(
        "\\int_{{-\\infty}}^{{\\infty}}\\frac{{\\cos\\left({}\\right)}}{{x^{{2}}+{}}}dx",
        if a == 1 {
            "x".to_string()
        } else {
            format!("{a}x")
        },
        bb * bb
    );
    let mut b = Build::new("Fourier-Type Integral by Residues");
    b.text("Evaluate").math(integral.clone());
    b.hint(format!("Write $\\cos({a}x)=\\Re\\,e^{{i{a}x}}$; $e^{{i{a}z}}$ is small in the upper half plane, so close the contour there."))
        .hint(format!("The only pole inside is $z={bb}i$."))
        .idea("Write $\\cos ax$ as the real part of $e^{iax}$. Unlike $\\cos az$, the function $e^{iaz}$ is tiny in the upper half plane ($|e^{iaz}|=e^{-a\\,\\mathrm{Im}\\,z}$), so a large semicircle there contributes nothing. One residue then gives the whole integral, and the decay $e^{-ab}$ comes from evaluating $e^{iaz}$ at the pole $bi$.")
        .step("Residue of $\\frac{e^{iaz}}{z^2+b^2}$ at $z=bi$.", format!("\\frac{{e^{{-{}}}}}{{2\\cdot{bb}i}}", a * bb))
        .why(format!("$z^{{2}}+{}=(z-{bb}i)(z+{bb}i)$; cover the first factor and put $z={bb}i$: $e^{{i\\cdot{a}\\cdot{bb}i}}=e^{{-{}}}$.", bb * bb, a * bb))
        .step("Times $2\\pi i$, real part.", ans.latex())
        .why("$2\\pi i\\cdot\\frac{1}{2bi}=\\frac{\\pi}{b}$ is already real, so the sine part of $e^{iax}$ integrates to $0$, as it must because $\\frac{\\sin ax}{x^{2}+b^{2}}$ is odd.")
        .step("Read it as a Fourier transform.", format!("\\int_{{-\\infty}}^{{\\infty}}\\frac{{e^{{i\\omega x}}}}{{x^{{2}}+{}}}dx=\\frac{{\\pi}}{{{bb}}}e^{{-{bb}\\left|\\omega\\right|}}", bb * bb))
        .verify(
            "Limit check: as $a\\to 0$ this becomes $\\int\\frac{dx}{x^{2}+b^{2}}=\\frac{\\pi}{b}$, the arctangent integral.",
            format!("{}\\approx {}", ans.latex(), super::kit::dec(ans.value())),
        );
    b.done(&ans)
}

// ---- Derivatives ------------------------------------------------------------

fn der_expression(r: &mut Rng) -> Done {
    let n = r.int(2, 4);
    let a = r.int(1, 4);
    let trig = if r.chance(0.5) { "sin" } else { "cos" };
    let ax = if a == 1 {
        "x".to_string()
    } else {
        format!("{a}x")
    };
    let f = format!("x^{{{n}}}\\{trig}\\left({ax}\\right)");
    let other = if trig == "sin" { "cos" } else { "sin" };
    let sign = if trig == "sin" { "+" } else { "-" };
    let d = format!(
        "{n}x^{{{}}}\\{trig}\\left({ax}\\right){sign}{}x^{{{n}}}\\{other}\\left({ax}\\right)",
        n - 1,
        if a == 1 { String::new() } else { a.to_string() }
    )
    .replace("x^{1}", "x");
    let mut b = Build::new("Derivative");
    b.text("Find $f'(x)$ for")
        .math(format!("f\\left(x\\right)={f}"));
    let mut e: Expr = expr_at(&["x"], d.clone(), x_samples(-1.5));
    e.tol = 1e-7;
    b.part_function("", "", "f'(x)=", e);
    b.hint("Product rule: $(uv)'=u'v+uv'$.")
        .hint(format!("Chain rule for the trig part: $\\frac{{d}}{{dx}}\\{trig}({ax})={sign}{}\\{other}({ax})$.", if a == 1 { String::new() } else { a.to_string() }).replace("=+", "="))
        .idea("A power times a trig function is a product, so the product rule splits the work: differentiate the power and keep the trig, then keep the power and differentiate the trig. The trig part needs the chain rule too, which brings out the factor from inside the bracket.")
        .step("Product rule.", format!("f'=\\left(x^{{{n}}}\\right)'\\{trig}\\left({ax}\\right)+x^{{{n}}}\\left(\\{trig}\\left({ax}\\right)\\right)'"))
        .why(format!("$u=x^{{{n}}}$ and $v=\\{trig}({ax})$; the rule is $(uv)'=u'v+uv'$."))
        .step(
            "Each derivative.",
            format!("\\left(x^{{{n}}}\\right)'={n}x^{{{}}},\\ \\left(\\{trig}\\left({ax}\\right)\\right)'={}{}\\{other}\\left({ax}\\right)", n - 1, if trig == "sin" { "" } else { "-" }, if a == 1 { String::new() } else { a.to_string() }).replace("x^{1}", "x"),
        )
        .why(format!("Chain rule on the trig part: the derivative of the inside ${ax}$ is ${a}$, and the derivative of {} is {}.", if trig == "sin" { "sine" } else { "cosine" }, if trig == "sin" { "cosine" } else { "minus sine" }))
        .step("Put them into the product rule.", format!("f'(x)={d}"))
        .verify(
            "Check at $x=0$: every term has a factor of $x$, so $f'(0)=0$; the graph of $f$ is flat at the origin.",
            format!("f'\\left(0\\right)=0"),
        );
    b.checks(
        vec![
            format!("f\\left(x\\right)={f}"),
            format!(
                "f'\\left(0.8\\right)-\\left({}\\right)",
                subst(&d, &[("x", "0.8")])
            ),
        ],
        0.0,
    );
    b.done_parts()
}

fn der_partial(r: &mut Rng) -> Done {
    let m = r.int(2, 3);
    let n = r.int(1, 3);
    let a = r.nonzero(-2, 2);
    let (p, qq) = (r.int(1, 2), r.int(-1, 2));
    let f = format!(
        "x^{{{m}}}y^{{{n}}}+e^{{{}xy}}",
        if a == 1 {
            String::new()
        } else if a == -1 {
            "-".into()
        } else {
            a.to_string()
        }
    )
    .replace("y^{1}", "y");
    // f_xy = m n x^{m−1} y^{n−1} + (a + a² x y) e^{axy}
    let poly = (m * n) as f64 * (p as f64).powi((m - 1) as i32) * (qq as f64).powi((n - 1) as i32);
    let k = a * p * qq;
    let mut ans = Lin::q(Q::int(poly as i64));
    ans.add(q(a + a * a * p * qq), exp(q(k)));
    let mut b = Build::new("Mixed Partial Derivative");
    b.text("For").math(format!("f\\left(x,y\\right)={f}"));
    b.part_number(
        "f_x",
        format!("Find $f_x({p},{qq})$."),
        &format!("f_{{x}}\\left({p},{qq}\\right)="),
        {
            let mut l = Lin::q(Q::int(
                (m as f64 * (p as f64).powi((m - 1) as i32) * (qq as f64).powi(n as i32)) as i64,
            ));
            l.add(q(a * qq), exp(q(k)));
            l.latex()
        },
        m as f64 * (p as f64).powi((m - 1) as i32) * (qq as f64).powi(n as i32)
            + (a * qq) as f64 * (k as f64).exp(),
    );
    b.part_number(
        "f_xy",
        format!("Find $f_{{xy}}({p},{qq})$."),
        &format!("f_{{xy}}\\left({p},{qq}\\right)="),
        ans.latex(),
        ans.value(),
    );
    b.hint("Differentiate in $x$ holding $y$ fixed, then the result in $y$ holding $x$ fixed.")
        .hint("$\\frac{\\partial}{\\partial y}\\left(aye^{axy}\\right)=ae^{axy}+a^2xye^{axy}$.")
        .idea("A partial derivative treats every other variable as a constant. So $f_x$ is an ordinary derivative in $x$ with $y$ frozen, and $f_{xy}$ then differentiates that result in $y$ with $x$ frozen. By Clairaut's theorem the order doesn't matter for smooth functions, so you can choose whichever order is easier.")
        .heading("Part 1: $f_x$")
        .step(
            "In $x$.",
            format!("f_{{x}}={m}x^{{{}}}y^{{{n}}}+{}ye^{{{}xy}}", m - 1, a, a)
                .replace("x^{1}", "x")
                .replace("y^{1}", "y"),
        )
        .why(format!("$y^{{{n}}}$ is a constant, so $x^{{{m}}}y^{{{n}}}$ differentiates like $x^{{{m}}}$. For $e^{{{a}xy}}$, the chain rule brings out $\\frac{{\\partial}}{{\\partial x}}({a}xy)={a}y$.").replace("y^{1}", "y"))
        .step(format!("At $({p},{qq})$."), format!("f_{{x}}\\left({p},{qq}\\right)={}", {
            let mut l = Lin::q(Q::int((m as f64 * (p as f64).powi((m - 1) as i32) * (qq as f64).powi(n as i32)) as i64));
            l.add(q(a * qq), exp(q(k)));
            l.latex()
        }))
        .heading("Part 2: $f_{xy}$")
        .step(
            "Then in $y$.",
            format!(
                "f_{{xy}}={}x^{{{}}}y^{{{}}}+\\left({a}+{}xy\\right)e^{{{a}xy}}",
                m * n,
                m - 1,
                n - 1,
                a * a
            )
            .replace("x^{1}", "x")
            .replace("y^{1}", "y")
            .replace("y^{0}", ""),
        )
        .why("The exponential term is a product of $y$ and $e^{axy}$, so it needs the product rule: $ae^{axy}+ay\\cdot axe^{axy}$.")
        .step(format!("At $({p},{qq})$."), ans.latex());
    b.verify(
        "Clairaut check: differentiating in $y$ first, then $x$, gives the same mixed partial.",
        format!("f_{{yx}}=f_{{xy}}={}", ans.latex()),
    );
    b.checks(
        vec![
            format!("F\\left(x,y\\right)={f}"),
            "G\\left(x,y\\right)=\\frac{\\partial}{\\partial x}F\\left(x,y\\right)".into(),
            "H\\left(x,y\\right)=\\frac{\\partial}{\\partial y}G\\left(x,y\\right)".into(),
            format!("H\\left({p},{qq}\\right)"),
        ],
        ans.value(),
    );
    b.done_parts()
}

fn directional(r: &mut Rng) -> Done {
    let (p, qq) = (r.int(1, 3), r.int(1, 3));
    let (u1, u2) = r.pick(&[
        (3i64, 4i64),
        (4, 3),
        (1, 1),
        (1, 2),
        (2, 1),
        (-3, 4),
        (5, 12),
    ]);
    let len2 = u1 * u1 + u2 * u2;
    let f = "x^{2}y+\\ln\\left(xy\\right)";
    // f_x = 2xy + 1/x, f_y = x² + 1/y
    let fx = q(2 * p * qq) + Q::new(1, p as i128);
    let fy = q(p * p) + Q::new(1, qq as i128);
    let dot = fx * q(u1) + fy * q(u2);
    let (k, rest) = sqrt_parts(q(len2));
    let ans = if rest == 1 {
        Lin::q(dot / k)
    } else {
        Lin::of(
            dot / (k * q(rest as i64)),
            named(format!("\\sqrt{{{rest}}}"), (rest as f64).sqrt()),
        )
    };
    let grad = (fx.f().powi(2) + fy.f().powi(2)).sqrt();
    let gsq = fx * fx + fy * fy;
    let mut b = Build::new("Directional Derivative");
    b.text(format!("Let $f(x,y)={f}$ and $P=({p},{qq})$."));
    b.part_number(
        "D_u f",
        format!(
            "Find the rate of change of $f$ at $P$ in the direction of $\\left({u1},{u2}\\right)$."
        ),
        "D_{u}f=",
        ans.latex(),
        ans.value(),
    );
    let (gk, grest) = sqrt_parts(gsq);
    let glatex = if grest == 1 {
        gk.latex()
    } else {
        gk.times(&format!("\\sqrt{{{grest}}}"))
    };
    b.part_number(
        "Steepest",
        "Find the largest rate of change of $f$ at $P$.",
        "\\left|\\nabla f\\right|=",
        glatex.clone(),
        grad,
    );
    b.hint("$D_uf=\\nabla f\\cdot\\frac{u}{|u|}$.")
        .hint("The largest rate is $|\\nabla f|$, in the direction of $\\nabla f$.")
        .idea("The gradient $\\nabla f$ collects the rates of change in the $x$ and $y$ directions. The rate in any other direction is the dot product of the gradient with a UNIT vector in that direction. Since $\\nabla f\\cdot\\hat u=|\\nabla f|\\cos\\theta$, the rate is largest when $\\hat u$ points along $\\nabla f$, and then it equals $|\\nabla f|$.")
        .heading("Part 1: the rate in a direction")
        .step("The gradient.", format!("\\nabla f=\\left(2xy+\\frac{{1}}{{x}},x^{{2}}+\\frac{{1}}{{y}}\\right)=\\left({},{}\\right)", fx.latex(), fy.latex()))
        .why("$f_x$: $x^{2}y\\to 2xy$, and $\\ln(xy)=\\ln x+\\ln y\\to\\frac{1}{x}$. $f_y$ the same way with $x$ fixed.")
        .step("Make the direction a unit vector.", format!("\\hat u=\\frac{{\\left({u1},{u2}\\right)}}{{\\sqrt{{{len2}}}}}"))
        .why("Without dividing by the length, a longer arrow in the same direction would give a bigger answer.")
        .step("Dot with the unit vector.", format!("\\frac{{{}\\cdot{u1}+{}\\cdot{}}}{{\\sqrt{{{len2}}}}}={}", fx.latex(), fy.latex(), if u2 < 0 { format!("\\left({u2}\\right)") } else { u2.to_string() }, ans.latex()))
        .heading("Part 2: the steepest rate")
        .step("Its length.", format!("\\left|\\nabla f\\right|=\\sqrt{{{}}}={glatex}\\approx {}", gsq.latex(), dec(grad)))
        .why("The steepest rate is in the direction of the gradient itself, where $\\cos\\theta=1$.");
    b.verify(
        "The rate in any direction can't beat the steepest rate.",
        format!(
            "{}\\approx {}\\le {}\\approx {}",
            ans.latex(),
            dec(ans.value()),
            glatex,
            dec(grad)
        ),
    );
    b.checks(
        vec![
            format!("F\\left(x,y\\right)={f}"),
            "G\\left(x,y\\right)=\\frac{\\partial}{\\partial x}F\\left(x,y\\right)".into(),
            "K\\left(x,y\\right)=\\frac{\\partial}{\\partial y}F\\left(x,y\\right)".into(),
            format!("\\frac{{{u1}G\\left({p},{qq}\\right)+{u2}K\\left({p},{qq}\\right)}}{{\\sqrt{{{len2}}}}}").replace("+-", "-"),
        ],
        ans.value(),
    );
    b.done_parts()
}

fn taylor(r: &mut Rng) -> Done {
    let a = r.nonzero(-2, 2);
    let bb = r.int(1, 3);
    let k = r.int(3, 6);
    // Coefficient of x^k in e^{ax}cos(bx) = Re((a+ib)^k)/k!
    let (mut re, mut im) = (1i64, 0i64);
    for _ in 0..k {
        let nre = re * a - im * bb;
        let nim = re * bb + im * a;
        re = nre;
        im = nim;
    }
    let ans = Q::new(re as i128, factorial(k));
    let f = format!(
        "e^{{{}x}}\\cos\\left({}\\right)",
        if a == 1 {
            String::new()
        } else if a == -1 {
            "-".into()
        } else {
            a.to_string()
        },
        if bb == 1 {
            "x".to_string()
        } else {
            format!("{bb}x")
        }
    );
    let mut b = Build::new("Taylor Coefficient");
    b.text(format!(
        "Find the coefficient of $x^{{{k}}}$ in the Maclaurin series of"
    ))
    .math(format!("f\\left(x\\right)={f}"));
    b.hint("$e^{ax}\\cos bx=\\Re\\,e^{(a+ib)x}$.")
        .hint(format!(
            "So the coefficient is $\\Re\\frac{{(a+ib)^{{{k}}}}}{{{k}!}}$."
        ))
        .idea("Multiplying the series of $e^{ax}$ and $\\cos bx$ term by term would work but is slow. Instead write $e^{ax}\\cos bx$ as the real part of the single exponential $e^{(a+ib)x}$, whose series is simply $\\sum\\frac{(a+ib)^{k}}{k!}x^{k}$. The coefficient you want is the real part of one complex power.")
        .step(
            "Write it as the real part of one exponential.",
            format!("f=\\Re\\,e^{{\\left({a}+{bb}i\\right)x}}"),
        )
        .why("Euler: $e^{(a+ib)x}=e^{ax}(\\cos bx+i\\sin bx)$.")
        .step(
            format!(
                "The $x^{{{k}}}$ term of $e^{{cx}}$ is $\\frac{{c^{{{k}}}}}{{{k}!}}x^{{{k}}}$."
            ),
            format!(
                "\\left({a}+{bb}i\\right)^{{{k}}}={}",
                if im == 0 {
                    re.to_string()
                } else {
                    format!("{re}{}i", signed(im.to_string()))
                }
            ),
        )
        .why("Multiply out one factor at a time, using $i^{2}=-1$.")
        .step("Real part over the factorial.", ans.latex());
    b.verify(
        format!("Same coefficient from the derivative: $\\frac{{f^{{({k})}}(0)}}{{{k}!}}$."),
        format!("\\frac{{{re}}}{{{}}}={}", factorial(k), ans.latex()),
    );
    b.checks(
        vec![
            format!("f\\left(x\\right)={f}"),
            format!("\\frac{{f^{{({k})}}\\left(0\\right)}}{{{}}}", factorial(k)),
        ],
        ans.f(),
    );
    b.done(&Lin::q(ans))
}

fn lagrange(r: &mut Rng) -> Done {
    let p = r.nonzero(-4, 4);
    let qq = r.nonzero(-4, 4);
    let rad = r.int(1, 5);
    // max of px + qy on x² + y² = r² is r√(p²+q²), at r(p,q)/√(p²+q²).
    let s = p * p + qq * qq;
    let (k, rest) = sqrt_parts(q(s));
    let max = if rest == 1 {
        Lin::q(q(rad) * k)
    } else {
        Lin::of(
            q(rad) * k,
            named(format!("\\sqrt{{{rest}}}"), (rest as f64).sqrt()),
        )
    };
    let xs = q(rad * p) / k;
    let xv = rad as f64 * p as f64 / (s as f64).sqrt();
    let x_at = if rest == 1 {
        Lin::q(xs)
    } else {
        Lin::of(
            xs / q(rest as i64),
            named(format!("\\sqrt{{{rest}}}"), (rest as f64).sqrt()),
        )
    };
    let g = format!("{}{}", q(p).times("x"), signed(q(qq).times("y")));
    let mut b = Build::new("Lagrange Multipliers");
    b.text(format!(
        "Find the largest value of $f(x,y)={g}$ on the circle $x^{{2}}+y^{{2}}={}$.",
        rad * rad
    ));
    b.part_number("x", "At which $x$ is it largest?", "x=", x_at.latex(), xv);
    b.part_number(
        "Max",
        "What is the largest value?",
        "f_{max}=",
        max.latex(),
        max.value(),
    );
    b.hint("Solve $\\nabla f=\\lambda\\nabla g$ with $g=x^2+y^2$: $(p,q)=\\lambda(2x,2y)$.")
        .hint("So $(x,y)$ is a multiple of $(p,q)$; put it on the circle.")
        .idea("At the highest point of $f$ on the circle, moving along the circle can't increase $f$, so the gradient of $f$ must be perpendicular to the circle. That means $\\nabla f$ is parallel to $\\nabla g$, the circle's normal: $\\nabla f=\\lambda\\nabla g$. For a linear $f$ the gradient is the constant arrow $(p,q)$, so the best point is where that arrow pierces the circle.")
        .heading("Part 1: where")
        .step(
            "Lagrange's condition.",
            format!("\\left({p},{qq}\\right)=2\\lambda\\left(x,y\\right)"),
        )
        .why("$\\nabla f=(p,q)$ and $\\nabla(x^{2}+y^{2})=(2x,2y)$.")
        .step(
            "On the circle, the point in the direction of $(p,q)$.",
            format!("\\left(x,y\\right)=\\frac{{{rad}}}{{\\sqrt{{{s}}}}}\\left({p},{qq}\\right)"),
        )
        .why(format!("$(x,y)=t({p},{qq})$, and $x^{{2}}+y^{{2}}={}$ gives $t^{{2}}\\cdot{s}={}$. Take $t>0$ for the maximum; $t<0$ gives the minimum.", rad * rad, rad * rad))
        .heading("Part 2: the largest value")
        .step("The value there.", {
            let first = format!(
                "{}\\sqrt{{{s}}}",
                if rad == 1 {
                    String::new()
                } else {
                    rad.to_string()
                }
            );
            if first == max.latex() {
                format!("f={first}")
            } else {
                format!("f={first}={}", max.latex())
            }
        });
    b.verify(
        "Cauchy-Schwarz gives the same bound with no calculus: $px+qy\\le\\sqrt{p^{2}+q^{2}}\\sqrt{x^{2}+y^{2}}$.",
        format!("{}\\le\\sqrt{{{s}}}\\cdot {rad}", g),
    );
    b.check(
        &[&format!(
            "{p}\\cdot\\frac{{{}}}{{\\sqrt{{{s}}}}}+{}\\cdot\\frac{{{}}}{{\\sqrt{{{s}}}}}",
            rad * p,
            q(qq).paren(),
            rad * qq
        )],
        max.value(),
    );
    b.done_parts()
}

// ---- Differential equations -------------------------------------------------

fn exact_eq(r: &mut Rng) -> Done {
    let a = r.nonzero(-3, 3);
    let bb = r.int(1, 4);
    let y0 = r.nonzero(-3, 3);
    // (2xy + a)dx + (x² + b)dy = 0 ⇒ x²y + ax + by = b·y0 ⇒ y = (b y0 − a x)/(x² + b)
    let c = bb * y0;
    let sol = format!("\\frac{{{c}{}}}{{x^{{2}}+{bb}}}", signed(q(-a).times("x")));
    let value = Q::new((c - a) as i128, (1 + bb) as i128);
    let mut b = Build::new("Exact Differential Equation");
    b.text("Solve").math(format!(
        "\\left(2xy{}\\right)dx+\\left(x^{{2}}+{bb}\\right)dy=0,\\ y\\left(0\\right)={y0}",
        signed(a.to_string())
    ));
    b.part_function(
        "Solve",
        "Find $y(x)$.",
        "y(x)=",
        expr_at(&["x"], sol.clone(), x_samples(-1.0)),
    );
    b.part_number("Find", "Find $y(1)$.", "y(1)=", value.latex(), value.f());
    b.hint(
        "Check exactness: $\\frac{\\partial M}{\\partial y}=2x=\\frac{\\partial N}{\\partial x}$.",
    )
    .hint("Find $F$ with $F_x=M$, $F_y=N$; the solutions are $F(x,y)=C$.")
    .idea("$M\\,dx+N\\,dy=0$ is exact when it is the total differential $dF$ of some function $F(x,y)$. Then the equation says $F$ doesn't change along a solution, so the solutions are the level curves $F(x,y)=C$. The test is $M_y=N_x$, because mixed partials of $F$ are equal.")
    .step("It is exact.", "M_{y}=2x=N_{x}")
    .why("$\\frac{\\partial}{\\partial y}(2xy+a)=2x$ and $\\frac{\\partial}{\\partial x}(x^{2}+b)=2x$.")
    .step(
        "Integrate $M$ in $x$ and match $N$.",
        format!("F=x^{{2}}y{}+{bb}y", signed(q(a).times("x"))),
    )
    .why(format!("$\\int (2xy{})dx=x^{{2}}y{}+h(y)$. Then $F_y=x^{{2}}+h'(y)$ must equal $x^{{2}}+{bb}$, so $h={bb}y$.", signed(a.to_string()), signed(q(a).times("x"))))
    .step(
        format!("$F(0,{y0})={c}$; solve for $y$."),
        format!("y={sol}"),
    )
    .step("Put in $x=1$.", value.latex());
    b.verify(
        "Put $x=0$ into the solution: it returns the starting value.",
        format!("y\\left(0\\right)=\\frac{{{c}}}{{{bb}}}={y0}"),
    );
    b.checks(vec![format!("Y\\left(x\\right)={sol}"), format!("\\left(2\\cdot0.7Y\\left(0.7\\right)+{}\\right)+\\left(0.49+{bb}\\right)Y'\\left(0.7\\right)", q(a).paren())], 0.0);
    b.done_parts()
}

fn airy(r: &mut Rng) -> Done {
    let k = r.int(1, 3);
    let n = 3 * k;
    // y'' = xy, y(0)=1, y'(0)=0: a_{3k} = a_{3k-3}/((3k)(3k−1))
    let mut c = Q::ONE;
    for j in 1..=k {
        c = c / (q(3 * j) * q(3 * j - 1));
    }
    let mut b = Build::new("Power Series Solution");
    b.text("The solution of")
        .math("y''=xy,\\ y\\left(0\\right)=1,\\ y'\\left(0\\right)=0")
        .text(format!(
            "is $y=\\sum a_{{n}}x^{{n}}$. Find $a_{{{n}}}$, the coefficient of $x^{{{n}}}$."
        ));
    b.hint("Put the series in: $\\sum n(n-1)a_nx^{n-2}=\\sum a_nx^{n+1}$.")
        .hint("Matching powers gives $a_{n+2}=\\frac{a_{n-1}}{(n+2)(n+1)}$, and $a_2=0$.")
        .idea("$y''=xy$ (Airy's equation) has no solution in elementary functions, but a power series works. Putting $y=\\sum a_nx^{n}$ in and matching the coefficient of each power of $x$ gives a recurrence that builds every coefficient from earlier ones. Here each coefficient comes from the one three places back, so only every third one is non-zero.")
        .step(
            "The recurrence.",
            "a_{n+2}=\\frac{a_{n-1}}{\\left(n+2\\right)\\left(n+1\\right)}",
        )
        .why("$y''=\\sum n(n-1)a_nx^{n-2}$ and $xy=\\sum a_nx^{n+1}$. Shift both sums so they show $x^{n}$, and the coefficients must be equal for every $n$.")
        .step(
            "From $a_0=1$, $a_1=0$, $a_2=0$, only every third coefficient is non-zero.",
            (1..=k)
                .map(|j| format!("a_{{{}}}", 3 * j))
                .collect::<Vec<_>>()
                .join(",\\ "),
        )
        .why("$a_0=y(0)=1$ and $a_1=y'(0)=0$. The constant term of $y''$ is $2a_2$, but $xy$ has no constant term, so $a_2=0$.")
        .step("Multiply out.", format!("a_{{{n}}}={}", c.latex()));
    b.verify(
        "The series also checks out at low order: $y\\approx 1+\\frac{x^{3}}{6}$ gives $y''\\approx x\\approx xy$ near $0$.",
        format!("a_{{3}}=\\frac{{1}}{{3\\cdot 2}}=\\frac{{1}}{{6}}"),
    );
    b.done(&Lin::q(c))
}

fn system3(r: &mut Rng) -> Done {
    let (a, bb, c) = loop {
        let a = r.int(-2, 1);
        let bb = r.int(-2, 1);
        let c = r.int(-2, 1);
        if a != bb && bb != c && a != c {
            break (a, bb, c);
        }
    };
    let (x0, y0, z0) = (r.int(-2, 2), r.int(-2, 2), r.nonzero(-2, 2));
    // z = z0 e^{ct}; y = Y1 e^{bt} + Y2 e^{ct}, Y2 = z0/(c−b), Y1 = y0 − Y2;
    // x = K e^{at} + X1 e^{bt} + X2 e^{ct}, X1 = Y1/(b−a), X2 = Y2/(c−a), K = x0 − X1 − X2.
    let y2 = q(z0) / q(c - bb);
    let y1 = q(y0) - y2;
    let x1 = y1 / q(bb - a);
    let x2 = y2 / q(c - a);
    let kk = q(x0) - x1 - x2;
    let term = |k: Q, l: i64| -> (String, Basis) {
        let e = if l == 0 {
            String::new()
        } else if l == 1 {
            "e^{t}".into()
        } else {
            format!("e^{{{l}t}}")
        };
        (k.times(&e), exp(q(l)))
    };
    let mut parts = Vec::new();
    let mut val = Lin::new();
    for (k, l) in [(kk, a), (x1, bb), (x2, c)] {
        if !k.is_zero() {
            parts.push(term(k, l).0);
            val.add(k, term(k, l).1);
        }
    }
    let sol = if parts.is_empty() {
        "0".to_string()
    } else {
        let mut s = parts[0].clone();
        for p in &parts[1..] {
            s.push_str(&signed(p.clone()));
        }
        s
    };
    let rhs = |k: i64, v: &str, extra: &str| {
        format!("{}{extra}", q(k).times(v))
            .replace("0x", "0")
            .replace("0y", "0")
            .replace("0z", "0")
    };
    let ex = rhs(a, "x", "+y");
    let ey = rhs(bb, "y", "+z");
    let ez = q(c).times("z");
    let mut b = Build::new("Three Coupled Equations");
    b.text("Solve")
        .math(format!("x'={ex},\\ y'={ey},\\ z'={ez}"))
        .text(format!("with $x(0)={x0}$, $y(0)={y0}$, $z(0)={z0}$."));
    b.part_function(
        "Solve",
        "Find $x(t)$.",
        "x(t)=",
        expr_at(&["t"], sol.clone(), TS.iter().map(|s| s.to_vec()).collect()),
    );
    b.part_number("Find", "Find $x(1)$.", "x(1)=", val.latex(), val.value());
    b.hint("The system is triangular: solve for $z$, then $y$, then $x$.")
        .hint("Each step is a first-order linear equation with an exponential input.")
        .idea("This system is triangular: $z$ involves only $z$, $y$ involves $y$ and $z$, and $x$ involves $x$ and $y$. So solve from the bottom up. Each step is a first-order linear equation with a sum of exponentials as input, and for an input $e^{ct}$ the response is $\\frac{e^{ct}}{c-a}$ times the input's size, as long as $c\\ne a$.")
        .step("$z$ on its own.", format!("z={}", terms(&[(q(z0), c)])))
        .why(format!("$z'={c}z$ is plain exponential growth or decay from $z(0)={z0}$."))
        .step(
            format!("Then $y'-{}y=z$.", q(bb).paren()),
            format!("y={}", terms(&[(y1, bb), (y2, c)])),
        )
        .why(format!("The forced part is $\\frac{{{z0}}}{{{c}-{}}}e^{{{c}t}}$; the free part $Ke^{{{bb}t}}$ is chosen so $y(0)={y0}$.", q(bb).paren()))
        .step(
            format!("Then $x'-{}x=y$.", q(a).paren()),
            format!("x={sol}"),
        )
        .why("Same again, one exponential at a time: each term $Ke^{\\lambda t}$ in $y$ gives $\\frac{K}{\\lambda-a}e^{\\lambda t}$ in $x$, plus a free $e^{at}$ term for the starting value.")
        .step("Put in $t=1$.", val.latex())
        .verify(
            "The eigenvalues of a triangular matrix are its diagonal entries, so only these three exponentials can appear.",
            format!("\\lambda={a},\\ {bb},\\ {c}"),
        );
    let defs = vec![
        format!("Z\\left(t\\right)={}e^{{{c}t}}", z0),
        format!(
            "Y\\left(t\\right)={}e^{{{bb}t}}+{}e^{{{c}t}}",
            y1.paren(),
            y2.paren()
        ),
        format!("X\\left(t\\right)={sol}"),
    ];
    for t in ["0.4", "1.1"] {
        let mut rows = defs.clone();
        rows.push(format!(
            "X'\\left({t}\\right)-{}X\\left({t}\\right)-Y\\left({t}\\right)",
            q(a).paren()
        ));
        b.checks(rows, 0.0);
    }
    b.checks(with(&defs, "X\\left(0\\right)"), x0 as f64);
    b.done_parts()
}

/// A sum of exponentials `k e^{lt}`, zeros left out.
fn terms(list: &[(Q, i64)]) -> String {
    let mut out = String::new();
    for &(k, l) in list {
        if k.is_zero() {
            continue;
        }
        let e = match l {
            0 => String::new(),
            1 => "e^{t}".into(),
            l => format!("e^{{{l}t}}"),
        };
        let t = k.times(&e);
        if out.is_empty() {
            out = t;
        } else {
            out.push_str(&signed(t));
        }
    }
    if out.is_empty() {
        "0".into()
    } else {
        out
    }
}

fn with(defs: &[String], last: &str) -> Vec<String> {
    let mut rows = defs.to_vec();
    rows.push(last.to_string());
    rows
}
