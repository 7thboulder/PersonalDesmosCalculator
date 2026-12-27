//! Double and triple integrals: rectangles and boxes, regions between
//! curves, swapping the order, polar, cylindrical and spherical
//! coordinates, a change of variables, mass and centres of mass, and
//! moments of inertia. Every problem's check has the engine work out the
//! integral itself, numerically.

use super::exact::*;
use super::{template, Build, Done, Kind, Level, Rng, Template};

const M: Kind = Kind::Multiple;

pub(super) static TEMPLATES: [Template; 13] = [
    template(
        "mi-rect",
        M,
        Level::Easy,
        "Double integrals over rectangles",
        rect,
    ),
    template(
        "mi-rect-exp",
        M,
        Level::Easy,
        "Double integrals over rectangles",
        rect_exp,
    ),
    template(
        "mi-box",
        M,
        Level::Easy,
        "Triple integrals over boxes",
        boxed,
    ),
    template(
        "mi-triangle",
        M,
        Level::Medium,
        "Regions between curves",
        triangle,
    ),
    template("mi-swap", M, Level::Medium, "Changing the order", swap),
    template("mi-polar", M, Level::Medium, "Polar coordinates", polar),
    template(
        "mi-between",
        M,
        Level::Medium,
        "Regions between curves",
        between,
    ),
    template(
        "mi-tetra",
        M,
        Level::Hard,
        "Triple integrals over solids",
        tetra,
    ),
    template(
        "mi-cylindrical",
        M,
        Level::Hard,
        "Cylindrical coordinates",
        cylindrical,
    ),
    template(
        "mi-spherical",
        M,
        Level::Hard,
        "Spherical coordinates",
        spherical,
    ),
    template(
        "mi-centroid",
        M,
        Level::Hard,
        "Mass and centre of mass",
        centroid,
    ),
    template(
        "mi-jacobian",
        M,
        Level::Expert,
        "Change of variables",
        jacobian,
    ),
    template(
        "mi-inertia",
        M,
        Level::Expert,
        "Moments of inertia",
        inertia,
    ),
];

fn q(n: i64) -> Q {
    Q::int(n)
}

/// `x^{m}y^{n}` with the powers left out where 0 or 1.
fn mono(vars: &[(&str, i64)]) -> String {
    let mut s = String::new();
    for (v, p) in vars {
        match p {
            0 => {}
            1 => s.push_str(v),
            _ => s.push_str(&format!("{v}^{{{p}}}")),
        }
    }
    if s.is_empty() {
        "1".into()
    } else {
        s
    }
}

fn pw(a: Q, n: i64) -> Q {
    a.pow(n as i32)
}

// ---- Easy -------------------------------------------------------------------

fn rect(r: &mut Rng) -> Done {
    let (a, bb) = (r.int(0, 1), r.int(2, 3));
    let (c, d) = (r.int(0, 1), r.int(1, 3));
    let m = r.int(1, 3);
    let n = r.int(0, 2);
    let k = r.int(1, 4);
    let ix = (pw(q(bb), m + 1) - pw(q(a), m + 1)) / q(m + 1);
    let iy = (pw(q(d), n + 1) - pw(q(c), n + 1)) / q(n + 1);
    let ans = q(k) * ix * iy;
    let f = q(k).times(&mono(&[("x", m), ("y", n)]));
    let integral = format!("\\int_{{{a}}}^{{{bb}}}\\int_{{{c}}}^{{{d}}}{f}\\,dy\\,dx");
    let mut b = Build::new("Double Integral");
    b.text("Evaluate").math(integral.clone());
    b.hint("Integrate in $y$ first, holding $x$ fixed, then in $x$.")
        .hint("Over a rectangle a product $g(x)h(y)$ splits into $\\int g\\,dx\\cdot\\int h\\,dy$.")
        .step(
            "Integrate in $y$.",
            format!(
                "\\int_{{{c}}}^{{{d}}}{}\\,dy={}",
                mono(&[("y", n)]),
                iy.latex()
            ),
        )
        .step(
            "Then in $x$.",
            format!(
                "{}\\int_{{{a}}}^{{{bb}}}{}\\,dx={}\\cdot{}",
                (q(k) * iy).latex(),
                mono(&[("x", m)]),
                (q(k) * iy).latex(),
                ix.latex()
            ),
        )
        .step("Multiply.", ans.latex());
    b.check(&[&integral], ans.f());
    b.done(&Lin::q(ans))
}

fn rect_exp(r: &mut Rng) -> Done {
    let a = r.int(1, 2);
    let bb = r.int(1, 3);
    // ∫₀ᵃ∫₀ᵇ x e^{xy} dy dx = ∫₀ᵃ (e^{bx} − 1) dx = (e^{ab} − 1)/b − a
    let mut ans = Lin::of(Q::new(1, bb as i128), exp(q(a * bb)));
    ans.add(Q::new(-1, bb as i128) - q(a), one());
    let integral = format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{{bb}}}xe^{{xy}}\\,dy\\,dx");
    let mut b = Build::new("Double Integral");
    b.text("Evaluate").math(integral.clone());
    b.hint("Do the $y$ integral first: $x$ is exactly what $e^{xy}$ needs.")
        .hint("$\\int_0^b xe^{xy}\\,dy=e^{bx}-1$.")
        .step(
            "Integrate in $y$.",
            format!(
                "\\int_{{0}}^{{{bb}}}xe^{{xy}}dy=\\left[e^{{xy}}\\right]_{{0}}^{{{bb}}}=e^{{{}}}-1",
                q(bb).times("x")
            ),
        )
        .step(
            "Then in $x$.",
            format!(
                "\\int_{{0}}^{{{a}}}\\left(e^{{{}}}-1\\right)dx={}",
                q(bb).times("x"),
                ans.latex()
            ),
        );
    b.check(&[&integral], ans.value());
    b.done(&ans)
}

fn boxed(r: &mut Rng) -> Done {
    let (a, bb, c) = (r.int(1, 3), r.int(1, 3), r.int(1, 2));
    let (p, qq, s) = (r.int(0, 2), r.int(0, 2), r.int(1, 2));
    let fx = pw(q(a), p + 1) / q(p + 1);
    let fy = pw(q(bb), qq + 1) / q(qq + 1);
    let fz = pw(q(c), s + 1) / q(s + 1);
    let ans = fx * fy * fz;
    let f = mono(&[("x", p), ("y", qq), ("z", s)]);
    let integral =
        format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{{bb}}}\\int_{{0}}^{{{c}}}{f}\\,dz\\,dy\\,dx");
    let mut b = Build::new("Triple Integral");
    b.text("Evaluate").math(integral.clone());
    b.hint("Integrate one variable at a time, innermost first.")
        .hint("Over a box, the integral of a product is the product of three single integrals.")
        .step("Split into three single integrals.", format!("\\int_{{0}}^{{{a}}}{}dx\\cdot\\int_{{0}}^{{{bb}}}{}dy\\cdot\\int_{{0}}^{{{c}}}{}dz", mono(&[("x", p)]), mono(&[("y", qq)]), mono(&[("z", s)])))
        .step("Each one.", format!("{}\\cdot{}\\cdot{}", fx.latex(), fy.latex(), fz.latex()))
        .step("Multiply.", ans.latex());
    b.check(&[&integral], ans.f());
    b.done(&Lin::q(ans))
}

// ---- Medium -----------------------------------------------------------------

fn triangle(r: &mut Rng) -> Done {
    let a = r.int(1, 3);
    let m = r.int(0, 2);
    let n = r.int(0, 2);
    // ∫₀ᵃ∫₀ˣ x^m y^n dy dx = a^{m+n+2}/((n+1)(m+n+2))
    let ans = pw(q(a), m + n + 2) / (q(n + 1) * q(m + n + 2));
    let f = mono(&[("x", m), ("y", n)]);
    let mut b = Build::new("Double Integral over a Triangle");
    b.text(format!(
        "Find $\\iint_R {f}\\,dA$, where $R$ is the triangle with corners $(0,0)$, $({a},0)$ and $({a},{a})$."
    ));
    b.hint("Describe $R$: for each $x$ from 0 to the right edge, $y$ runs from 0 up to the line $y=x$.")
        .hint(format!("So the integral is $\\int_0^{{{a}}}\\int_0^{{x}}{f}\\,dy\\,dx$."))
        .step("Set up the limits.", format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{x}}{f}\\,dy\\,dx"))
        .step("Integrate in $y$.", format!("\\int_{{0}}^{{{a}}}\\frac{{{}}}{{{}}}dx", mono(&[("x", m + n + 1)]), n + 1))
        .step("Then in $x$.", ans.latex());
    b.check(
        &[&format!(
            "\\int_{{0}}^{{{a}}}\\int_{{0}}^{{x}}{f}\\,dy\\,dx"
        )],
        ans.f(),
    );
    b.done(&Lin::q(ans))
}

fn swap(r: &mut Rng) -> Done {
    let a = r.int(1, 2);
    let cube = r.chance(0.5);
    let (integral, inner, ans, swapped) = if cube {
        // ∫₀^{a²}∫_{√y}^{a} e^{x³} dx dy = ∫₀ᵃ x² e^{x³} dx = (e^{a³} − 1)/3
        let mut l = Lin::of(Q::new(1, 3), exp(q(a * a * a)));
        l.add(Q::new(-1, 3), one());
        (
            format!(
                "\\int_{{0}}^{{{}}}\\int_{{\\sqrt{{y}}}}^{{{a}}}e^{{x^{{3}}}}\\,dx\\,dy",
                a * a
            ),
            "x^{2}e^{x^{3}}",
            l,
            format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{x^{{2}}}}e^{{x^{{3}}}}\\,dy\\,dx"),
        )
    } else {
        let mut l = Lin::of(Q::new(1, 2), exp(q(a * a)));
        l.add(Q::new(-1, 2), one());
        (
            format!("\\int_{{0}}^{{{a}}}\\int_{{y}}^{{{a}}}e^{{x^{{2}}}}\\,dx\\,dy"),
            "xe^{x^{2}}",
            l,
            format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{x}}e^{{x^{{2}}}}\\,dy\\,dx"),
        )
    };
    let mut b = Build::new("Change the Order of Integration");
    b.text("Evaluate (the inner integral has no elementary antiderivative as it stands)")
        .math(integral.clone());
    b.hint("Sketch the region, then describe it with $x$ on the outside instead.")
        .hint("After swapping, the inner integral in $y$ just multiplies by its length.")
        .step(
            "Swap the order: the same region, described with $x$ outside.",
            swapped,
        )
        .step(
            "Integrate in $y$.",
            format!("\\int_{{0}}^{{{a}}}{inner}\\,dx"),
        )
        .step("Substitute $u$ = the exponent.", ans.latex());
    b.check(&[&integral], ans.value());
    b.done(&ans)
}

fn polar(r: &mut Rng) -> Done {
    let rad = r.int(1, 3);
    let gauss = r.chance(0.5);
    let (what, ans, polar_form) = if gauss {
        // π(1 − e^{−R²})
        let mut l = Lin::of(Q::ONE, pi());
        l.add(
            -Q::ONE,
            named(
                format!("\\pi e^{{-{}}}", rad * rad),
                std::f64::consts::PI * (-(rad * rad) as f64).exp(),
            ),
        );
        (
            "e^{-\\left(x^{2}+y^{2}\\right)}",
            l,
            "\\int_{0}^{2\\pi}\\int_{0}^{R}e^{-r^{2}}r\\,dr\\,d\\theta"
                .replace('R', &rad.to_string()),
        )
    } else {
        let k = r.int(1, 2);
        // ∫∫ (x²+y²)^k = 2π R^{2k+2}/(2k+2)
        let l = Lin::of(Q::new(2, (2 * k + 2) as i128) * pw(q(rad), 2 * k + 2), pi());
        let f: &'static str = if k == 1 {
            "x^{2}+y^{2}"
        } else {
            "\\left(x^{2}+y^{2}\\right)^{2}"
        };
        (
            f,
            l,
            format!(
                "\\int_{{0}}^{{2\\pi}}\\int_{{0}}^{{{rad}}}r^{{{}}}r\\,dr\\,d\\theta",
                2 * k
            ),
        )
    };
    let mut b = Build::new("Double Integral in Polar Coordinates");
    b.text(format!(
        "Find $\\iint_D {what}\\,dA$, where $D$ is the disk $x^{{2}}+y^{{2}}\\le{}$.",
        rad * rad
    ));
    b.hint("Use polar coordinates: $x^2+y^2=r^2$ and $dA=r\\,dr\\,d\\theta$.")
        .hint(format!(
            "The disk is $0\\le r\\le{rad}$, $0\\le\\theta\\le2\\pi$."
        ))
        .step("Change to polar coordinates.", polar_form.clone())
        .step(
            "The $\\theta$ integral gives $2\\pi$; integrate in $r$.",
            ans.latex(),
        );
    b.check(
        &[&polar_form.replace("\\theta", "t").replace("dt", "dt")],
        ans.value(),
    );
    b.done(&ans)
}

fn between(r: &mut Rng) -> Done {
    // The region between y = x² and y = cx, 0 ≤ x ≤ c, integrand x or 1 or y.
    let c = r.int(1, 3);
    let f = r.pick(&["1", "x", "y"]);
    let ans = match f {
        // ∫₀ᶜ (cx − x²) dx = c³/6
        "1" => pw(q(c), 3) / q(6),
        // ∫₀ᶜ x(cx − x²) dx = c⁴/12
        "x" => pw(q(c), 4) / q(12),
        // ∫₀ᶜ ((cx)² − x⁴)/2 dx = (c⁵/3 − c⁵/5)/2 = c⁵/15
        _ => pw(q(c), 5) / q(15),
    };
    let line = if c == 1 {
        "x".to_string()
    } else {
        format!("{c}x")
    };
    let mut b = Build::new("Integral over the Region Between Two Curves");
    b.text(format!(
        "Let $R$ be the region between $y=x^{{2}}$ and $y={line}$. Find $\\iint_R {f}\\,dA$."
    ));
    let set = format!("\\int_{{0}}^{{{c}}}\\int_{{x^{{2}}}}^{{{line}}}{f}\\,dy\\,dx");
    b.hint(format!(
        "The curves meet at $x=0$ and $x={c}$; in between the line is on top."
    ))
    .hint(format!("So the integral is ${set}$."))
    .step(
        "Where the curves meet.",
        format!("x^{{2}}={line}\\Rightarrow x=0,\\ {c}"),
    )
    .step("Set up the limits.", set.clone())
    .step("Integrate in $y$, then in $x$.", ans.latex());
    b.check(&[&set], ans.f());
    b.done(&Lin::q(ans))
}

// ---- Hard -------------------------------------------------------------------

fn tetra(r: &mut Rng) -> Done {
    let (a, bb, c) = (r.int(1, 3), r.int(1, 3), r.int(1, 4));
    let f = r.pick(&["1", "x", "z"]);
    let abc = q(a * bb * c);
    let ans = match f {
        "1" => abc / q(6),
        "x" => abc * q(a) / q(24),
        _ => abc * q(c) / q(24),
    };
    let plane = format!("\\frac{{x}}{{{a}}}+\\frac{{y}}{{{bb}}}+\\frac{{z}}{{{c}}}\\le1")
        .replace("\\frac{x}{1}", "x")
        .replace("\\frac{y}{1}", "y")
        .replace("\\frac{z}{1}", "z");
    let ytop = format!("{bb}\\left(1-\\frac{{x}}{{{a}}}\\right)");
    let ztop = format!("{c}\\left(1-\\frac{{x}}{{{a}}}-\\frac{{y}}{{{bb}}}\\right)");
    let set = format!(
        "\\int_{{0}}^{{{a}}}\\int_{{0}}^{{{ytop}}}\\int_{{0}}^{{{ztop}}}{f}\\,dz\\,dy\\,dx"
    );
    let mut b = Build::new("Triple Integral over a Tetrahedron");
    b.text(format!(
        "Let $T$ be the solid $x,y,z\\ge0$, ${plane}$. Find $\\iiint_T {f}\\,dV$."
    ));
    b.hint("For each $x$, $y$ runs up to where the plane meets $z=0$; for each $(x,y)$, $z$ runs up to the plane.")
        .hint(format!("$\\int_0^{{{a}}}\\int_0^{{{ytop}}}\\int_0^{{{ztop}}}{f}\\,dz\\,dy\\,dx$"))
        .step("Set up the limits.", set.clone())
        .step(if f == "1" { "The volume of a tetrahedron is $\\frac{abc}{6}$." } else { "Integrate in $z$, then $y$, then $x$." }, ans.latex());
    b.check(&[&set], ans.f());
    b.done(&Lin::q(ans))
}

fn cylindrical(r: &mut Rng) -> Done {
    let rad = r.int(1, 3);
    let h = r.int(1, 4);
    // ∫∫∫ z(x²+y²) dV over the cylinder = 2π·R⁴/4·H²/2 = πR⁴H²/4
    let ans = Lin::of(pw(q(rad), 4) * pw(q(h), 2) / q(4), pi());
    let set = format!("\\int_{{0}}^{{2\\pi}}\\int_{{0}}^{{{rad}}}\\int_{{0}}^{{{h}}}zr^{{2}}\\cdot r\\,dz\\,dr\\,d\\theta");
    let mut b = Build::new("Triple Integral in Cylindrical Coordinates");
    b.text(format!(
        "Let $E$ be the solid cylinder $x^{{2}}+y^{{2}}\\le{}$, $0\\le z\\le{h}$. Find $\\iiint_E z\\left(x^{{2}}+y^{{2}}\\right)dV$.",
        rad * rad
    ));
    b.hint("Cylindrical coordinates: $x^2+y^2=r^2$, $dV=r\\,dz\\,dr\\,d\\theta$.")
        .hint("The limits are constants, so it splits into three single integrals.")
        .step("Change coordinates.", set.clone())
        .step(
            "Split.",
            format!(
                "2\\pi\\cdot\\frac{{{}}}{{4}}\\cdot\\frac{{{}}}{{2}}",
                rad.pow(4),
                h * h
            ),
        )
        .step("Multiply.", ans.latex());
    b.check(&[&set.replace("\\theta", "t")], ans.value());
    b.done(&ans)
}

fn spherical(r: &mut Rng) -> Done {
    let rad = r.int(1, 2);
    let k = r.int(0, 2);
    // ∫∫∫_{ball} ρ^{2k} dV = 4π R^{2k+3}/(2k+3)
    let ans = Lin::of(q(4) * pw(q(rad), 2 * k + 3) / q(2 * k + 3), pi());
    let f = match k {
        0 => "1".to_string(),
        1 => "x^{2}+y^{2}+z^{2}".to_string(),
        _ => "\\left(x^{2}+y^{2}+z^{2}\\right)^{2}".to_string(),
    };
    let set = format!("\\int_{{0}}^{{2\\pi}}\\int_{{0}}^{{\\pi}}\\int_{{0}}^{{{rad}}}\\rho^{{{}}}\\sin\\left(\\phi\\right)\\,d\\rho\\,d\\phi\\,d\\theta", 2 * k + 2);
    let mut b = Build::new("Triple Integral in Spherical Coordinates");
    b.text(format!(
        "Let $B$ be the ball $x^{{2}}+y^{{2}}+z^{{2}}\\le{}$. Find $\\iiint_B {f}\\,dV$.",
        rad * rad
    ));
    b.hint("Spherical coordinates: $x^2+y^2+z^2=\\rho^2$ and $dV=\\rho^2\\sin\\phi\\,d\\rho\\,d\\phi\\,d\\theta$.")
        .hint("The angles give $\\int_0^{2\\pi}d\\theta\\int_0^\\pi\\sin\\phi\\,d\\phi=4\\pi$.")
        .step("Change coordinates.", set)
        .step("The angles give $4\\pi$.", format!("4\\pi\\int_{{0}}^{{{rad}}}\\rho^{{{}}}d\\rho", 2 * k + 2))
        .step("Integrate in $\\rho$.", ans.latex());
    b.check(
        &[&format!("\\int_{{0}}^{{2\\pi}}\\int_{{0}}^{{\\pi}}\\int_{{0}}^{{{rad}}}p^{{{}}}\\sin\\left(s\\right)\\,dp\\,ds\\,dt", 2 * k + 2)],
        ans.value(),
    );
    b.done(&ans)
}

fn centroid(r: &mut Rng) -> Done {
    // Lamina under y = x² for 0 ≤ x ≤ a, density x or 1.
    let a = r.int(1, 3);
    let dens = r.pick(&["1", "x"]);
    let (mass, mx, my) = if dens == "1" {
        // m = a³/3, ∫∫x = a⁴/4, ∫∫y = ∫ x⁴/2 = a⁵/10
        (pw(q(a), 3) / q(3), pw(q(a), 4) / q(4), pw(q(a), 5) / q(10))
    } else {
        // m = a⁴/4, ∫∫x·x = a⁵/5, ∫∫y·x = ∫ x⁵/2 = a⁶/12
        (pw(q(a), 4) / q(4), pw(q(a), 5) / q(5), pw(q(a), 6) / q(12))
    };
    let xbar = mx / mass;
    let ybar = my / mass;
    let mut b = Build::new("Centre of Mass of a Lamina");
    b.text(format!(
        "A thin plate covers the region under $y=x^{{2}}$ for $0\\le x\\le{a}$ (above the $x$-axis), with density ${}$.",
        if dens == "1" { "\\rho=1".to_string() } else { "\\rho=x".to_string() }
    ));
    b.part_number("Mass", "Find its mass.", "m=", mass.latex(), mass.f());
    b.part_number(
        "x̄",
        "Find the $x$-coordinate of its centre of mass.",
        "\\bar{x}=",
        xbar.latex(),
        xbar.f(),
    );
    b.part_number(
        "ȳ",
        "Find the $y$-coordinate of its centre of mass.",
        "\\bar{y}=",
        ybar.latex(),
        ybar.f(),
    );
    let set = |g: &str| format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{x^{{2}}}}{g}\\,dy\\,dx");
    let dx = if dens == "1" { "x" } else { "x^{2}" };
    let dy = if dens == "1" { "y" } else { "xy" };
    b.hint("$m=\\iint\\rho\\,dA$, $\\bar x=\\frac{1}{m}\\iint x\\rho\\,dA$, $\\bar y=\\frac{1}{m}\\iint y\\rho\\,dA$.")
        .hint(format!("Each is $\\int_0^{{{a}}}\\int_0^{{x^2}}\\dots\\,dy\\,dx$."))
        .step("Mass.", format!("{}={}", set(dens), mass.latex()))
        .step("Moment about the $y$-axis, then divide.", format!("{}={}\\Rightarrow\\bar{{x}}={}", set(dx), mx.latex(), xbar.latex()))
        .step("Moment about the $x$-axis, then divide.", format!("{}={}\\Rightarrow\\bar{{y}}={}", set(dy), my.latex(), ybar.latex()));
    b.check(&[&set(dens)], mass.f())
        .check(&[&set(dx)], mx.f())
        .check(&[&set(dy)], my.f());
    b.done_parts()
}

// ---- Expert -----------------------------------------------------------------

fn jacobian(r: &mut Rng) -> Done {
    let a = r.int(1, 2);
    let m = r.int(1, 3);
    // Over |x|+|y| ≤ a, u = x+y, v = x−y in [−a, a]², dA = du dv / 2.
    // ∫∫ (x+y)^{m}e^{x−y} = ½ ∫u^m du ∫e^v dv.
    let um = if m % 2 == 1 {
        Q::ZERO
    } else {
        q(2) * pw(q(a), m + 1) / q(m + 1)
    };
    let (ans, what) = if um.is_zero() {
        // Odd power: use (x+y)^{m+1}.
        let m1 = m + 1;
        let um = q(2) * pw(q(a), m1 + 1) / q(m1 + 1);
        let mut l = Lin::of(um / q(2), exp(q(a)));
        l.add(-um / q(2), exp(q(-a)));
        (l, m1)
    } else {
        let mut l = Lin::of(um / q(2), exp(q(a)));
        l.add(-um / q(2), exp(q(-a)));
        (l, m)
    };
    let f = format!("\\left(x+y\\right)^{{{what}}}e^{{x-y}}");
    let mut b = Build::new("Change of Variables");
    b.text(format!(
        "Let $R$ be the square $|x|+|y|\\le{a}$. Find $\\iint_R {f}\\,dA$."
    ));
    b.hint("Let $u=x+y$, $v=x-y$: the square becomes $-a\\le u,v\\le a$.")
        .hint("$\\left|\\frac{\\partial(x,y)}{\\partial(u,v)}\\right|=\\frac{1}{2}$.")
        .step("Change variables: $u=x+y$, $v=x-y$, $dA=\\frac{1}{2}du\\,dv$.", format!("\\frac{{1}}{{2}}\\int_{{-{a}}}^{{{a}}}u^{{{what}}}du\\int_{{-{a}}}^{{{a}}}e^{{v}}dv"))
        .step("Each single integral.", format!("\\frac{{1}}{{2}}\\cdot{}\\cdot\\left(e^{{{a}}}-e^{{-{a}}}\\right)", (q(2) * pw(q(a), what + 1) / q(what + 1)).latex()))
        .step("Simplify.", ans.latex());
    b.check(&[&format!("\\int_{{-{a}}}^{{{a}}}\\int_{{-\\left({a}-\\left|x\\right|\\right)}}^{{{a}-\\left|x\\right|}}{f}\\,dy\\,dx")], ans.value());
    b.done(&ans)
}

fn inertia(r: &mut Rng) -> Done {
    let rad = r.int(1, 3);
    let h = r.int(1, 4);
    let cone = r.chance(0.5);
    let (vol, iz, shape) = if cone {
        // Solid cone, vertex at origin up to height H, radius R at the top.
        (Lin::of(pw(q(rad), 2) * q(h) / q(3), pi()), Lin::of(pw(q(rad), 4) * q(h) / q(10), pi()), format!("the solid cone $\\sqrt{{x^{{2}}+y^{{2}}}}\\le\\frac{{{rad}z}}{{{h}}}$, $0\\le z\\le{h}$"))
    } else {
        (
            Lin::of(pw(q(rad), 2) * q(h), pi()),
            Lin::of(pw(q(rad), 4) * q(h) / q(2), pi()),
            format!(
                "the solid cylinder $x^{{2}}+y^{{2}}\\le{}$, $0\\le z\\le{h}$",
                rad * rad
            ),
        )
    };
    let mut b = Build::new("Moment of Inertia of a Solid");
    b.text(format!("A solid of density 1 fills {shape}."));
    b.part_number("Mass", "Find its mass.", "m=", vol.latex(), vol.value());
    b.part_number(
        "I_z",
        "Find its moment of inertia about the $z$-axis, $I_z=\\iiint\\left(x^2+y^2\\right)dV$.",
        "I_{z}=",
        iz.latex(),
        iz.value(),
    );
    let top = if cone {
        format!("\\frac{{{rad}z}}{{{h}}}")
    } else {
        rad.to_string()
    };
    let set = format!("\\int_{{0}}^{{2\\pi}}\\int_{{0}}^{{{h}}}\\int_{{0}}^{{{top}}}r^{{2}}\\cdot r\\,dr\\,dz\\,d\\theta");
    b.hint("Cylindrical coordinates: $x^2+y^2=r^2$, $dV=r\\,dr\\,dz\\,d\\theta$.")
        .hint(if cone {
            "At height $z$ the cone's radius is $Rz/H$."
        } else {
            "The limits are all constants."
        })
        .step("Mass (= volume).", vol.latex())
        .step("Set up $I_z$.", set.clone())
        .step("Integrate.", format!("I_{{z}}={}", iz.latex()));
    b.check(&[&set.replace("\\theta", "t")], iz.value());
    b.done_parts()
}
