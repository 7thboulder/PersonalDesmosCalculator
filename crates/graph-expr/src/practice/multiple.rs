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
    let d = if d <= c { c + 1 } else { d };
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
        .idea("A double integral over a rectangle is two single integrals, one inside the other. Fubini's theorem says the order doesn't matter. When the integrand is a product $g(x)h(y)$, it even splits into a product of two separate integrals.")
        .step(
            "Integrate in $y$.",
            format!(
                "\\int_{{{c}}}^{{{d}}}{}\\,dy={}",
                mono(&[("y", n)]),
                iy.latex()
            ),
        )
        .why("Hold $x$ fixed: the $x$ factor is a constant for the inner integral.")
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
        .why("The inner result is a number times the $x$ factor, so integrate that over $x$.")
        .step("Multiply.", ans.latex());
    b.verify(
        "Size check: the answer is the rectangle's area times the average value of the integrand over it.",
        format!("\\left({bb}-{a}\\right)\\left({d}-{c}\\right)\\cdot\\overline{{f}}={}", ans.latex()),
    );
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
        .idea("$xe^{xy}$ is easy to integrate in $y$ (the $x$ in front is exactly the chain-rule factor) but awkward in $x$ (it needs parts). So choose the order that makes the inner integral easy: $y$ first.")
        .step(
            "Integrate in $y$.",
            format!(
                "\\int_{{0}}^{{{bb}}}xe^{{xy}}dy=\\left[e^{{xy}}\\right]_{{0}}^{{{bb}}}=e^{{{}}}-1",
                q(bb).times("x")
            ),
        )
        .why("$\\frac{\\partial}{\\partial y}e^{xy}=xe^{xy}$, so the antiderivative in $y$ is just $e^{xy}$.")
        .step(
            "Then in $x$: antiderivative first.",
            format!(
                "\\int\\left(e^{{{}}}-1\\right)dx=\\frac{{e^{{{}}}}}{{{bb}}}-x",
                q(bb).times("x"),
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
        )
        .why("Evaluate from $0$ to the top: at $x=0$ the exponential is $1$, which is where the extra constant comes from.");
    b.verify(
        "Positivity check: the integrand is positive on the rectangle, so the answer must be too.",
        format!("{}\\approx {}", ans.latex(), super::kit::dec(ans.value())),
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
        .idea("Over a box with an integrand that is a product $x^{p}y^{q}z^{s}$, the triple integral separates completely into three single integrals multiplied together. No order of integration needs choosing.")
        .step("Split into three single integrals.", format!("\\int_{{0}}^{{{a}}}{}dx\\cdot\\int_{{0}}^{{{bb}}}{}dy\\cdot\\int_{{0}}^{{{c}}}{}dz", mono(&[("x", p)]), mono(&[("y", qq)]), mono(&[("z", s)])))
        .why("Each factor depends on one variable only, and the limits are constants, so each factor can be pulled out of the integrals over the other variables.")
        .step("Each one.", format!("{}\\cdot{}\\cdot{}", fx.latex(), fy.latex(), fz.latex()))
        .why("Power rule on each: $\\int_0^{a}x^{p}dx=\\frac{a^{p+1}}{p+1}$.")
        .step("Multiply.", ans.latex());
    b.verify(
        "Size check: volume of the box times the average of the integrand.",
        format!(
            "{a}\\cdot{bb}\\cdot{c}\\cdot\\overline{{f}}={}",
            ans.latex()
        ),
    );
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
        .idea("For a region that isn't a rectangle, the limits of the inner integral depend on the outer variable. Sketch the triangle: for each $x$ between $0$ and $a$, $y$ runs from the bottom edge $0$ up to the slanted edge $y=x$.")
        .step("Set up the limits.", format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{x}}{f}\\,dy\\,dx"))
        .why("Draw a vertical line at a fixed $x$: it enters the triangle at $y=0$ and leaves at $y=x$.")
        .step("Integrate in $y$.", format!("\\int_{{0}}^{{{a}}}\\frac{{{}}}{{{}}}dx", mono(&[("x", m + n + 1)]), n + 1))
        .why(format!("$\\int_0^{{x}}y^{{{n}}}dy=\\frac{{x^{{{}}}}}{{{}}}$, then multiply by the $x$ factor.", n + 1, n + 1))
        .step("Then in $x$.", ans.latex());
    b.verify(
        "Same answer with the other order: $\\int_0^{a}\\int_y^{a}\\dots\\,dx\\,dy$ describes the same triangle.",
        format!("{}", ans.latex()),
    );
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
        .idea("$e^{x^{2}}$ (or $e^{x^{3}}$) has no elementary antiderivative, so the inner $dx$ integral is stuck. But the region can be described the other way round. With $x$ outside, the inner integral is in $y$, where the integrand is constant, and it produces exactly the factor that makes the $x$ integral a substitution.")
        .step(
            "Swap the order: the same region, described with $x$ outside.",
            swapped,
        )
        .why("Sketch it: the bounds describe a region between the $x$-axis and a curve; read it again with vertical slices instead of horizontal ones.")
        .step(
            "Integrate in $y$.",
            format!("\\int_{{0}}^{{{a}}}{inner}\\,dx"),
        )
        .why("The integrand doesn't involve $y$, so the inner integral is the integrand times the length of the slice.")
        .step("Substitute $u$ = the exponent.", ans.latex())
        .why("$\\frac{d}{dx}e^{x^{k}}=kx^{k-1}e^{x^{k}}$, which is the integrand up to the factor $k$.");
    b.verify(
        "Positivity check: the integrand is positive, and the region has positive area.",
        format!("{}\\approx {}", ans.latex(), super::kit::dec(ans.value())),
    );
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
        .idea("A disk is a rectangle in polar coordinates: $0\\le r\\le R$, $0\\le\\theta\\le 2\\pi$. And $x^{2}+y^{2}$ is simply $r^{2}$. The one thing to remember is the area element $dA=r\\,dr\\,d\\theta$: a small polar box has width $r\\,d\\theta$, not $d\\theta$.")
        .step("Change to polar coordinates.", polar_form.clone())
        .why("The extra $r$ is the Jacobian of $(r,\\theta)\\mapsto(r\\cos\\theta,r\\sin\\theta)$.")
        .step(
            "Nothing depends on $\\theta$, so its integral is a factor $2\\pi$.",
            polar_form.replace("\\int_{0}^{2\\pi}", "2\\pi").replace("\\,d\\theta", ""),
        )
        .step(
            "The $\\theta$ integral gives $2\\pi$; integrate in $r$.",
            ans.latex(),
        )
        .why(if gauss { "With $u=r^{2}$, $r\\,dr=\\frac{1}{2}du$: the $r$ from $dA$ is exactly what $e^{-r^{2}}$ needs." } else { "A plain power of $r$, one higher than the integrand's because of the $r$ in $dA$." });
    b.verify(
        "Letting the radius grow, the Gaussian version tends to $\\pi$, the famous $\\iint e^{-(x^{2}+y^{2})}dA=\\pi$ that gives $\\int e^{-x^{2}}dx=\\sqrt{\\pi}$.",
        format!("{}\\approx {}", ans.latex(), super::kit::dec(ans.value())),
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
    .idea("The region between two curves is bounded below by one and above by the other. First find where they cross, which gives the $x$ limits. Then for each $x$ the vertical slice runs from the lower curve to the upper one.")
    .step(
        "Where the curves meet.",
        format!("x^{{2}}={line}\\Rightarrow x=0,\\ {c}"),
    )
    .why("Between the crossings the line is above the parabola; check at a point in between.")
    .step("Set up the limits.", set.clone())
    .why("Inner limits are the curves, from bottom ($y=x^{2}$) to top; outer limits are the crossing points.")
    .step("Integrate in $y$, then in $x$.", ans.latex());
    b.verify(
        "With the integrand $1$, this would give the area between the curves, a useful sanity check of the limits.",
        format!("\\text{{area}}=\\int_{{0}}^{{{c}}}\\left({line}-x^{{2}}\\right)dx={}", Q::new((c * c * c) as i128, 6).latex()),
    );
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
        .idea("The solid is the corner cut off by the plane $\\frac{x}{a}+\\frac{y}{b}+\\frac{z}{c}=1$. Set up the limits from the inside out: $z$ from the floor up to the plane, then $y$ across the shadow triangle in the $xy$-plane, then $x$ along its base.")
        .step("Set up the limits.", set.clone())
        .step("Integrate in $z$: the height of the solid above each point.", format!("\\int_{{0}}^{{{a}}}\\int_{{0}}^{{{ytop}}}{}\\,dy\\,dx", if f == "1" { ztop.clone() } else if f == "x" { format!("x\\cdot {ztop}") } else { format!("\\frac{{1}}{{2}}\\left({ztop}\\right)^{{2}}") }))
        .why("For $z$ as the integrand, $\\int_0^{h}z\\,dz=\\frac{h^{2}}{2}$.")
        .why("Solve the plane for $z$ to get the top; setting $z=0$ gives the shadow's edge $y=b\\left(1-\\frac{x}{a}\\right)$.")
        .step(if f == "1" { "The volume of a tetrahedron is $\\frac{abc}{6}$." } else { "Integrate in $z$, then $y$, then $x$." }, ans.latex())
        .why("Then the remaining double integral over the shadow triangle, inner limits first.");
    b.verify(
        "The volume of this corner is one sixth of the box $a\\times b\\times c$.",
        format!(
            "V=\\frac{{{a}\\cdot{bb}\\cdot{c}}}{{6}}={}",
            Q::new((a * bb * c) as i128, 6).latex()
        ),
    );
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
        .idea("A cylinder is a box in cylindrical coordinates: $r$ from $0$ to $R$, $\\theta$ all the way round, $z$ from $0$ to $h$. The volume element is $r\\,dr\\,d\\theta\\,dz$, the polar $r$ again. With an integrand that is a product of separate pieces, the integral splits into three single integrals.")
        .step("Change coordinates.", set.clone())
        .why("$x^{2}+y^{2}=r^{2}$, and the extra $r$ comes from $dV=r\\,dr\\,d\\theta\\,dz$.")
        .step(
            "Split.",
            format!(
                "2\\pi\\cdot\\frac{{{}}}{{4}}\\cdot\\frac{{{}}}{{2}}",
                rad.pow(4),
                h * h
            ),
        )
        .why(format!("$\\int_0^{{2\\pi}}d\\theta=2\\pi$, $\\int_0^{{{rad}}}r^{{3}}dr=\\frac{{{rad}^{{4}}}}{{4}}$, $\\int_0^{{{h}}}z\\,dz=\\frac{{{h}^{{2}}}}{{2}}$."))
        .step("Multiply.", ans.latex());
    b.verify(
        "Size check: the cylinder's volume $\\pi R^{2}h$ times the average of $zr^{2}$.",
        format!("{}\\approx {}", ans.latex(), super::kit::dec(ans.value())),
    );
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
        .idea("A ball is a box in spherical coordinates: $\\rho$ from $0$ to $R$, $\\phi$ from $0$ to $\\pi$, $\\theta$ from $0$ to $2\\pi$, with $dV=\\rho^{2}\\sin\\phi\\,d\\rho\\,d\\phi\\,d\\theta$. A function of the distance from the centre only needs the $\\rho$ integral; the angles together just give $4\\pi$, the area of the unit sphere.")
        .step("Change coordinates.", set)
        .why("$x^{2}+y^{2}+z^{2}=\\rho^{2}$, and the volume element adds $\\rho^{2}\\sin\\phi$.")
        .step("The angles give $4\\pi$.", format!("4\\pi\\int_{{0}}^{{{rad}}}\\rho^{{{}}}d\\rho", 2 * k + 2))
        .why("$\\int_0^{\\pi}\\sin\\phi\\,d\\phi=2$ and $\\int_0^{2\\pi}d\\theta=2\\pi$.")
        .step("Integrate in $\\rho$.", ans.latex());
    b.verify(
        "With the integrand $1$ the same steps give $\\frac{4}{3}\\pi R^{3}$, the volume of a ball.",
        format!("{}", ans.latex()),
    );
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
        .idea("The centre of mass is the average position, weighted by density: $\\bar x=\\frac{\\iint x\\rho\\,dA}{\\iint\\rho\\,dA}$, and the same for $\\bar y$. So three double integrals over the same region: the mass and the two moments.")
        .step("Mass.", format!("{}={}", set(dens), mass.latex()))
        .why("Mass is the integral of the density over the region; the region is under $y=x^{2}$, so $y$ goes from $0$ to $x^{2}$.")
        .step("Moment about the $y$-axis, then divide.", format!("{}={}\\Rightarrow\\bar{{x}}={}", set(dx), mx.latex(), xbar.latex()))
        .why("Each bit of mass is weighted by its distance $x$ from the $y$-axis.")
        .step("Moment about the $x$-axis, then divide.", format!("{}={}\\Rightarrow\\bar{{y}}={}", set(dy), my.latex(), ybar.latex()))
        .why("Weighted by $y$ instead. Dividing by the mass turns the moments into average positions.");
    b.verify(
        "The centre of mass must lie inside the region's bounding box, and towards the side where more mass is.",
        format!("0<\\bar{{x}}={}<{a}", xbar.latex()),
    );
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
        .idea("The integrand and the region are both simple in $u=x+y$ and $v=x-y$: the region is a square in $u,v$ and the integrand is a product. Changing variables needs the Jacobian: areas in the $xy$-plane are $\\frac{1}{2}$ of areas in the $uv$-plane, because the map $(x,y)\\mapsto(u,v)$ has determinant $-2$.")
        .step("Change variables: $u=x+y$, $v=x-y$, $dA=\\frac{1}{2}du\\,dv$.", format!("\\frac{{1}}{{2}}\\int_{{-{a}}}^{{{a}}}u^{{{what}}}du\\int_{{-{a}}}^{{{a}}}e^{{v}}dv"))
        .why("$\\left|\\frac{\\partial(u,v)}{\\partial(x,y)}\\right|=\\left|\\det\\begin{pmatrix}1&1\\\\1&-1\\end{pmatrix}\\right|=2$, so $dA=\\frac{1}{2}du\\,dv$.")
        .step("Each single integral.", format!("\\frac{{1}}{{2}}\\cdot{}\\cdot\\left(e^{{{a}}}-e^{{-{a}}}\\right)", (q(2) * pw(q(a), what + 1) / q(what + 1)).latex()))
        .why("The region $|x+y|\\le a$, $|x-y|\\le a$ becomes the square $-a\\le u,v\\le a$, and the integrand splits.")
        .step("Simplify.", ans.latex());
    b.verify(
        "If the power of $u$ is odd, the $u$ integral is over a symmetric interval and gives $0$.",
        format!("{}", ans.latex()),
    );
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
        .idea("The moment of inertia about the $z$-axis adds up mass times squared distance from the axis: $I_z=\\iiint r^{2}\\,dV$ for unit density. Cylindrical coordinates fit, since the distance to the axis is just $r$. For a cone the radius grows with height, so the $r$ limit depends on $z$.")
        .step("Mass (= volume).", vol.latex())
        .why("With density $1$, mass and volume are the same number.")
        .step("Set up $I_z$.", set.clone())
        .why("The integrand $r^{2}$ is the squared distance to the axis, and the extra $r$ is from $dV$.")
        .step("Integrate.", format!("I_{{z}}={}", iz.latex()));
    b.verify(
        "Compare with the textbook formulas: $\\frac{1}{2}MR^{2}$ for a cylinder, $\\frac{3}{10}MR^{2}$ for a cone.",
        format!("I_{{z}}={}", iz.latex()),
    );
    b.check(&[&set.replace("\\theta", "t")], iz.value());
    b.done_parts()
}
