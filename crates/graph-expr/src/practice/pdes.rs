//! Partial differential equation templates: heat, wave and Laplace
//! equations by separation of variables (in one and two space
//! dimensions), Fourier coefficients, d'Alembert's formula, first-order
//! equations by characteristics, and modeling problems where the equation
//! is set up first. Each has its live simulation (or a surface) to open
//! once it is answered.

use super::kit::*;
use super::{template, Build, Done, Graph, Kind, Level, Rng, Template};
use std::f64::consts::PI;

const P: Kind = Kind::Pde;

pub(super) static TEMPLATES: [Template; 14] = [
    template(
        "pde-heat-sines",
        P,
        Level::Easy,
        "Heat equation",
        heat_sines,
    ),
    template(
        "pde-wave-sines",
        P,
        Level::Easy,
        "Wave equation",
        wave_sines,
    ),
    template(
        "pde-transport",
        P,
        Level::Easy,
        "Transport equation",
        transport,
    ),
    template(
        "pde-heat-insulated",
        P,
        Level::Medium,
        "Heat equation",
        heat_insulated,
    ),
    template(
        "pde-dalembert",
        P,
        Level::Medium,
        "Wave equation",
        dalembert,
    ),
    template(
        "pde-characteristics",
        P,
        Level::Medium,
        "Characteristics",
        characteristics,
    ),
    template(
        "pde-heat-steady",
        P,
        Level::Medium,
        "Heat equation",
        heat_steady,
    ),
    template(
        "pde-heat-fourier",
        P,
        Level::Hard,
        "Fourier series solutions",
        heat_fourier,
    ),
    template(
        "pde-wave-plucked",
        P,
        Level::Hard,
        "Fourier series solutions",
        wave_plucked,
    ),
    template(
        "pde-laplace-rect",
        P,
        Level::Hard,
        "Laplace's equation",
        laplace_rect,
    ),
    template(
        "pde-heat-2d",
        P,
        Level::Hard,
        "Heat equation in 2D",
        heat_2d,
    ),
    template(
        "pde-wave-2d",
        P,
        Level::Expert,
        "Wave equation in 2D",
        wave_2d,
    ),
    template(
        "pde-advection-diffusion",
        P,
        Level::Expert,
        "Advection-diffusion",
        advection_diffusion,
    ),
    template(
        "pde-heat-source",
        P,
        Level::Expert,
        "Heat equation",
        heat_source,
    ),
];

/// A rod or string from 0 to L: L = 1 (modes sin nπx) or π (sin nx).
#[derive(Clone, Copy)]
struct Span {
    pi: bool,
}

impl Span {
    fn len(self) -> f64 {
        if self.pi {
            PI
        } else {
            1.0
        }
    }
    fn len_tex(self) -> &'static str {
        if self.pi {
            "\\pi"
        } else {
            "1"
        }
    }
    /// The n-th mode's argument: `3x` or `3\pi x`.
    fn arg(self, n: i64) -> String {
        let k = if n == 1 { String::new() } else { n.to_string() };
        if self.pi {
            format!("{k}x")
        } else {
            format!("{k}\\pi x")
        }
    }
    /// The n-th mode's wavenumber, as a value.
    fn wn(self, n: i64) -> f64 {
        if self.pi {
            n as f64
        } else {
            n as f64 * PI
        }
    }
    /// `λt` in an exponent for the heat equation: `-9t` or `-0.9\pi^{2}t`.
    fn decay(self, k: f64, n: i64) -> String {
        let c = k * (n * n) as f64;
        if self.pi {
            format!("-{}", times(c, "t"))
        } else {
            format!("-{}", times(c, "\\pi^{2}t"))
        }
    }
    /// The n-th mode's frequency in time for the wave equation, as LaTeX
    /// times t: `2t`, `2\pi t`.
    fn freq(self, c: f64, n: i64) -> String {
        let w = c * n as f64;
        if self.pi {
            times(w, "t")
        } else {
            times(w, "\\pi t")
        }
    }
}

/// `c` times a term, written plainly at the start (`3e^…`) or after
/// another (`-2e^…`).
fn coef(c: f64, what: &str, first: bool) -> String {
    if first {
        times(c, what)
    } else {
        plus_times(c, what)
    }
}

/// Checks that `residual` (an expression in x, t and U's derivatives) is 0
/// at two points, with the solution `U(x,t)=sol`.
fn pde_checks(b: &mut Build, vars: &str, sol: &str, residual: &str, at: &[&str]) {
    for p in at {
        b.checks(
            vec![
                format!("U\\left({vars}\\right)={sol}"),
                format!("R\\left({vars}\\right)={residual}"),
                format!("R\\left({p}\\right)"),
            ],
            0.0,
        );
    }
}

fn d(var: &str, order: usize) -> String {
    if order == 1 {
        format!("\\frac{{\\partial}}{{\\partial {var}}}")
    } else {
        format!("\\frac{{\\partial^{{{order}}}}}{{\\partial {var}^{{{order}}}}}")
    }
}

fn u_of(vars: &str) -> String {
    format!("U\\left({vars}\\right)")
}

fn graph(rows: Vec<String>, range: [f64; 4]) -> Option<Graph> {
    Some(Graph {
        rows,
        three_d: false,
        range: Some(range),
    })
}

// ---- Easy -------------------------------------------------------------------

fn heat_sines(r: &mut Rng) -> Done {
    let sp = Span { pi: r.chance(0.5) };
    let k: f64 = if sp.pi {
        r.pick(&[0.5, 1.0, 2.0])
    } else {
        r.pick(&[0.1, 0.5, 1.0])
    };
    let a = r.int(1, 5) as f64;
    let bb = r.nonzero(-3, 3) as f64;
    let m = r.int(2, 3);
    let f0 = format!(
        "{}{}",
        coef(a, &format!("\\sin\\left({}\\right)", sp.arg(1)), true),
        coef(bb, &format!("\\sin\\left({}\\right)", sp.arg(m)), false)
    );
    let sol = format!(
        "{}{}",
        coef(
            a,
            &format!("e^{{{}}}\\sin\\left({}\\right)", sp.decay(k, 1), sp.arg(1)),
            true
        ),
        coef(
            bb,
            &format!("e^{{{}}}\\sin\\left({}\\right)", sp.decay(k, m), sp.arg(m)),
            false
        )
    );
    let u = |x: f64, t: f64| {
        a * (-k * sp.wn(1).powi(2) * t).exp() * (sp.wn(1) * x).sin()
            + bb * (-k * sp.wn(m).powi(2) * t).exp() * (sp.wn(m) * x).sin()
    };
    let x1 = sp.len() * r.pick(&[0.25, 0.5]);
    let x1t = if sp.pi {
        if x1 < 1.0 {
            "\\frac{\\pi}{4}"
        } else {
            "\\frac{\\pi}{2}"
        }
    } else if x1 < 0.3 {
        "0.25"
    } else {
        "0.5"
    };
    let t1: f64 = if sp.pi {
        r.pick(&[0.1, 0.2])
    } else {
        r.pick(&[0.01, 0.05])
    };
    let value = u(x1, t1);
    let mut b = Build::new("Heat equation on a rod");
    b.text(format!(
        "Solve $u_{{t}}={}u_{{xx}}$ for $0<x<{}$, $t>0$, with $u(0,t)=u({},t)=0$ and",
        num(k),
        sp.len_tex(),
        sp.len_tex()
    ))
    .math(format!("u\\left(x,0\\right)={f0}"));
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            xt_samples(sp.len(), [0.01, 0.05, 0.1, 0.02]),
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({x1t},{}\\right)$.", num(t1)),
        &format!("u\\left({x1t},{}\\right)=", num(t1)),
        subst(&sol, &[("x", x1t), ("t", &num(t1))]),
        value,
    );
    b.hint("Separate variables: each $\\sin(n\\pi x/L)$ decays on its own at rate $k(n\\pi/L)^2$.")
        .hint("The start is already a sum of two modes, so the solution is the same sum with each mode's decay.")
        .step("Separation of variables: $u=X(x)T(t)$ gives $X''=-\\lambda X$, $T'=-k\\lambda T$, with $X(0)=X(L)=0$.", "X_{n}=\\sin\\left(\\frac{n\\pi x}{L}\\right),\\ T_{n}=e^{-k\\left(\\frac{n\\pi}{L}\\right)^{2}t}")
        .step("Match the start term by term.", format!("u(x,t)={sol}"))
        .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}-{}{}",
            d("t", 1),
            u_of("x,t"),
            num(k),
            format!("{}{}", d("x", 2), u_of("x,t"))
        ),
        &["0.3,0.05", "1.1,0.2"],
    );
    b.checks(
        vec![
            format!("U\\left(x,t\\right)={sol}"),
            format!(
                "U\\left(0.7,0\\right)-\\left({}\\right)",
                subst(&f0, &[("x", "0.7")])
            ),
        ],
        0.0,
    );
    b.graph = graph(
        vec![
            format!("u_{{t}}={}u_{{xx}}", num(k)),
            "u\\left(0,t\\right)=0".into(),
            format!("u\\left({},t\\right)=0", sp.len_tex()),
            format!("u\\left(x,0\\right)={f0}"),
        ],
        [
            -0.1 * sp.len(),
            1.1 * sp.len(),
            -(a.abs() + bb.abs()) * 1.2,
            (a.abs() + bb.abs()) * 1.2,
        ],
    );
    b.done_parts()
}

fn wave_sines(r: &mut Rng) -> Done {
    let sp = Span { pi: r.chance(0.5) };
    let c: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let rho: f64 = r.pick(&[0.01, 0.02, 0.05]);
    let tension = c * c * rho;
    let n = r.int(1, 3);
    let a: f64 = r.pick(&[0.01, 0.02, 0.05]);
    let shape = format!("{}\\sin\\left({}\\right)", num(a), sp.arg(n));
    let sol = format!(
        "{}\\cos\\left({}\\right)\\sin\\left({}\\right)",
        num(a),
        sp.freq(c, n),
        sp.arg(n)
    );
    let u = |x: f64, t: f64| a * (c * sp.wn(n) * t).cos() * (sp.wn(n) * x).sin();
    let x1t = if sp.pi {
        "\\frac{\\pi}{3}"
    } else {
        "\\frac{1}{3}"
    };
    let x1 = sp.len() / 3.0;
    let t1: f64 = r.pick(&[0.1, 0.25, 0.4]);
    let value = u(x1, t1);
    let mut b = Build::new("Vibrating string");
    b.text(format!(
        "A string of length ${}$ m, tension {} N and mass {} kg per metre is fixed at both ends. It is pulled into the shape $u(x,0)={shape}$ and let go from rest. Let $u(x,t)$ be its displacement.",
        sp.len_tex(), num(tension), num(rho)
    ));
    let eq = format!("u_{{tt}}={}u_{{xx}}", num(c * c));
    b.part_equations(
        "Set up",
        "Write the wave equation for this string.",
        eqs(
            &[eq.clone()],
            &["u"],
            &["x", "t"],
            &[("T", tension), ("\\rho", rho)],
        ),
    );
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            xt_samples(sp.len(), [0.1, 0.3, 0.7, 1.2]),
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({x1t},{}\\right)$.", num(t1)),
        &format!("u\\left({x1t},{}\\right)=", num(t1)),
        subst(&sol, &[("x", x1t), ("t", &num(t1))]),
        value,
    );
    b.hint("The wave speed is $c=\\sqrt{T/\\rho}$.")
        .hint("A single mode $\\sin(n\\pi x/L)$ released from rest swings as $\\cos(cn\\pi t/L)$.")
        .step(
            "Newton's second law on a small piece of string.",
            format!(
                "{eq},\\ c=\\sqrt{{\\frac{{{}}}{{{}}}}}={}",
                num(tension),
                num(rho),
                num(c)
            ),
        )
        .step(
            "Separate variables; the start is one mode, from rest.",
            format!("u(x,t)={sol}"),
        )
        .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}-{}{}{}",
            d("t", 2),
            u_of("x,t"),
            num(c * c),
            d("x", 2),
            u_of("x,t")
        ),
        &["0.3,0.2", "0.8,0.9"],
    );
    b.graph = graph(
        vec![
            eq.clone(),
            "u\\left(0,t\\right)=0".into(),
            format!("u\\left({},t\\right)=0", sp.len_tex()),
            format!("u\\left(x,0\\right)={shape}"),
            "u_{t}\\left(x,0\\right)=0".into(),
        ],
        [-0.1 * sp.len(), 1.1 * sp.len(), -2.0 * a, 2.0 * a],
    );
    b.done_parts()
}

/// A starting shape: its LaTeX in x, and its value.
fn shape(r: &mut Rng) -> (&'static str, fn(f64) -> f64) {
    r.pick(&[
        ("e^{-x^{2}}", (|x: f64| (-x * x).exp()) as fn(f64) -> f64),
        ("\\frac{1}{1+x^{2}}", |x: f64| 1.0 / (1.0 + x * x)),
        ("\\sin\\left(x\\right)", |x: f64| x.sin()),
        ("xe^{-x^{2}}", |x: f64| x * (-x * x).exp()),
    ])
}

fn transport(r: &mut Rng) -> Done {
    let c = r.pick(&[1.0, 2.0, 3.0, -1.0, 0.5]);
    let (f, fv) = shape(r);
    let moved = format!("x{}", plus_times(-c, "t"));
    let sol = subst(f, &[("x", &moved)]);
    let x1: f64 = r.pick(&[0.0, 1.0, 2.0]);
    let t1: f64 = r.pick(&[0.5, 1.0]);
    let value = fv(x1 - c * t1);
    let mut b = Build::new("Transport equation");
    b.text(format!(
        "Solve $u_{{t}}{}=0$ for all $x$ and $t>0$, with",
        plus_times(c, "u_{x}")
    ))
    .math(format!("u\\left(x,0\\right)={f}"));
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            vec![
                vec![-1.0, 0.2],
                vec![0.3, 0.5],
                vec![1.4, 0.9],
                vec![2.2, 1.6],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({},{}\\right)$.", num(x1), num(t1)),
        &format!("u\\left({},{}\\right)=", num(x1), num(t1)),
        subst(&sol, &[("x", &num(x1)), ("t", &num(t1))]),
        value,
    );
    b.hint("Along lines $x-ct=$ constant, $u$ doesn't change.")
        .hint("So $u(x,t)=f(x-ct)$: the start slides along at speed $c$.")
        .step(
            "Characteristics: $\\frac{dx}{dt}=c$, and $\\frac{du}{dt}=0$ along them.",
            format!("x-{}=\\text{{const}}", times(c, "t")).replace("--", "+"),
        )
        .step("Carry the start along.", format!("u(x,t)={sol}"))
        .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}{}",
            d("t", 1),
            u_of("x,t"),
            plus_times(c, &format!("{}{}", d("x", 1), u_of("x,t")))
        ),
        &["0.3,0.2", "1.2,0.7"],
    );
    let mut rows = vec![
        format!("u_{{t}}{}=0", plus_times(c, "u_{x}")),
        format!("u\\left(x,0\\right)={f}"),
    ];
    if f.contains("\\sin") {
        rows.push("u\\left(-\\pi,t\\right)=u\\left(\\pi,t\\right)".into());
    }
    b.graph = graph(rows, [-10.0, 10.0, -1.5, 1.5]);
    b.done_parts()
}

// ---- Medium -----------------------------------------------------------------

fn heat_insulated(r: &mut Rng) -> Done {
    let sp = Span { pi: r.chance(0.5) };
    let k: f64 = if sp.pi {
        r.pick(&[0.5, 1.0])
    } else {
        r.pick(&[0.1, 0.2, 0.5])
    };
    let a = r.int(10, 40) as f64;
    let bb = r.nonzero(-8, 8) as f64;
    let n = r.int(1, 2);
    let f0 = format!(
        "{}{}",
        num(a),
        coef(bb, &format!("\\cos\\left({}\\right)", sp.arg(n)), false)
    );
    let sol = format!(
        "{}{}",
        num(a),
        coef(
            bb,
            &format!("e^{{{}}}\\cos\\left({}\\right)", sp.decay(k, n), sp.arg(n)),
            false
        )
    );
    let u = |x: f64, t: f64| a + bb * (-k * sp.wn(n).powi(2) * t).exp() * (sp.wn(n) * x).cos();
    let x1t = if sp.pi {
        "\\frac{\\pi}{3}"
    } else {
        "\\frac{1}{3}"
    };
    let t1: f64 = if sp.pi { 0.2 } else { 0.05 };
    let value = u(sp.len() / 3.0, t1);
    let mut b = Build::new("Rod with insulated ends");
    b.text(format!(
        "A rod $0\\le x\\le{}$ has insulated ends, so $u_{{x}}(0,t)=u_{{x}}({},t)=0$, and its temperature obeys $u_{{t}}={}u_{{xx}}$. At the start",
        sp.len_tex(), sp.len_tex(), num(k)
    ))
    .math(format!("u\\left(x,0\\right)={f0}"));
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            xt_samples(sp.len(), [0.02, 0.05, 0.1, 0.3]),
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({x1t},{}\\right)$.", num(t1)),
        &format!("u\\left({x1t},{}\\right)=", num(t1)),
        subst(&sol, &[("x", x1t), ("t", &num(t1))]),
        value,
    );
    b.part_number(
        "Find",
        "What temperature does the whole rod settle to?",
        "u=",
        num(a),
        a,
    );
    b.hint("With insulated ends the modes are cosines, $\\cos(n\\pi x/L)$, including the constant $n=0$.")
        .hint("No heat escapes, so the rod settles to the average starting temperature.")
        .step("Separate variables with $X'(0)=X'(L)=0$: $X_{n}=\\cos\\frac{n\\pi x}{L}$, $n=0,1,2,…$", "X_{0}=1,\\ X_{n}=\\cos\\left(\\frac{n\\pi x}{L}\\right)")
        .step("Match the start; the constant term doesn't decay.", format!("u(x,t)={sol}"))
        .step("Put in the point.", format!("u\\approx {}", dec(value)))
        .step("As $t\\to\\infty$ only the constant is left.", format!("u\\to {}", num(a)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}-{}{}{}",
            d("t", 1),
            u_of("x,t"),
            num(k),
            d("x", 2),
            u_of("x,t")
        ),
        &["0.3,0.05", "1.1,0.2"],
    );
    b.graph = graph(
        vec![
            format!("u_{{t}}={}u_{{xx}}", num(k)),
            "u_{x}\\left(0,t\\right)=0".into(),
            format!("u_{{x}}\\left({},t\\right)=0", sp.len_tex()),
            format!("u\\left(x,0\\right)={f0}"),
        ],
        [
            -0.1 * sp.len(),
            1.1 * sp.len(),
            a - bb.abs() * 1.5,
            a + bb.abs() * 1.5,
        ],
    );
    b.done_parts()
}

fn dalembert(r: &mut Rng) -> Done {
    let c: f64 = r.pick(&[1.0, 2.0]);
    let v: f64 = r.pick(&[0.0, 1.0, 2.0]);
    let sine = r.chance(0.5);
    let cs = times(c, "t");
    let mut sol = format!(
        "\\frac{{e^{{-\\left(x-{cs}\\right)^{{2}}}}+e^{{-\\left(x+{cs}\\right)^{{2}}}}}}{{2}}"
    );
    let vel = if sine {
        "\\sin\\left(x\\right)"
    } else {
        "\\cos\\left(x\\right)"
    };
    if v != 0.0 {
        let k = v / (2.0 * c);
        if sine {
            sol.push_str(&format!(
                "{}\\left(\\cos\\left(x-{cs}\\right)-\\cos\\left(x+{cs}\\right)\\right)",
                plus(k).replace("+1\\", "+\\")
            ));
        } else {
            sol.push_str(&format!(
                "{}\\left(\\sin\\left(x+{cs}\\right)-\\sin\\left(x-{cs}\\right)\\right)",
                plus(k)
            ));
        }
    }
    let u = |x: f64, t: f64| {
        let g = |s: f64| (-s * s).exp();
        let base = (g(x - c * t) + g(x + c * t)) / 2.0;
        let k = v / (2.0 * c);
        base + if sine {
            k * ((x - c * t).cos() - (x + c * t).cos())
        } else {
            k * ((x + c * t).sin() - (x - c * t).sin())
        }
    };
    let x1: f64 = r.pick(&[0.0, 0.5, 1.0]);
    let t1: f64 = r.pick(&[0.5, 1.0]);
    let value = u(x1, t1);
    let mut b = Build::new("Wave on a long string");
    b.text(format!(
        "Solve $u_{{tt}}={}u_{{xx}}$ for all $x$, with",
        num(c * c)
    ))
    .math(format!(
        "u\\left(x,0\\right)=e^{{-x^{{2}}}},\\ u_{{t}}\\left(x,0\\right)={}",
        if v == 0.0 {
            "0".to_string()
        } else {
            times(v, vel)
        }
    ));
    b.part_function(
        "Solve",
        "Find $u(x,t)$ with d'Alembert's formula.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            vec![
                vec![-1.0, 0.2],
                vec![0.3, 0.5],
                vec![1.4, 0.9],
                vec![2.2, 1.6],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({},{}\\right)$.", num(x1), num(t1)),
        &format!("u\\left({},{}\\right)=", num(x1), num(t1)),
        subst(&sol, &[("x", &num(x1)), ("t", &num(t1))]),
        value,
    );
    b.hint("d'Alembert: $u=\\frac{f(x-ct)+f(x+ct)}{2}+\\frac{1}{2c}\\int_{x-ct}^{x+ct}g(s)\\,ds$.")
        .hint(format!("Here $c={}$.", num(c)))
        .step("d'Alembert's formula.", "u=\\frac{f\\left(x-ct\\right)+f\\left(x+ct\\right)}{2}+\\frac{1}{2c}\\int_{x-ct}^{x+ct}g\\left(s\\right)ds")
        .step("Put in $f$ and $g$ and integrate.", format!("u(x,t)={sol}"))
        .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}-{}{}{}",
            d("t", 2),
            u_of("x,t"),
            num(c * c),
            d("x", 2),
            u_of("x,t")
        ),
        &["0.3,0.2", "1.2,0.7"],
    );
    let mut rows = vec![
        format!("u_{{tt}}={}u_{{xx}}", num(c * c)),
        "u\\left(x,0\\right)=e^{-x^{2}}".into(),
    ];
    rows.push(format!(
        "u_{{t}}\\left(x,0\\right)={}",
        if v == 0.0 {
            "0".to_string()
        } else {
            times(v, vel)
        }
    ));
    b.graph = graph(rows, [-10.0, 10.0, -2.0, 2.0]);
    b.done_parts()
}

fn characteristics(r: &mut Rng) -> Done {
    let a: f64 = r.pick(&[1.0, 2.0, 0.5, -1.0]);
    let (f, fv) = r.pick(&[
        ("x^{2}", (|x: f64| x * x) as fn(f64) -> f64),
        ("\\sin\\left(x\\right)", |x: f64| x.sin()),
        ("e^{-x^{2}}", |x: f64| (-x * x).exp()),
    ]);
    let inner = format!("xe^{{{}}}", times(-a, "t"));
    let sol = subst(f, &[("x", &inner)]);
    let x1: f64 = r.pick(&[1.0, 2.0]);
    let t1: f64 = r.pick(&[0.5, 1.0]);
    let value = fv(x1 * (-a * t1).exp());
    let mut b = Build::new("Method of characteristics");
    b.text(format!(
        "Solve $u_{{t}}+{}u_{{x}}=0$ for $t>0$, with",
        times(a, "x")
    ))
    .math(format!("u\\left(x,0\\right)={f}"));
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            vec![
                vec![-1.0, 0.2],
                vec![0.3, 0.5],
                vec![1.4, 0.9],
                vec![2.2, 1.6],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({},{}\\right)$.", num(x1), num(t1)),
        &format!("u\\left({},{}\\right)=", num(x1), num(t1)),
        subst(&sol, &[("x", &num(x1)), ("t", &num(t1))]),
        value,
    );
    b.hint(format!(
        "The characteristics solve $\\frac{{dx}}{{dt}}={}$.",
        times(a, "x")
    ))
    .hint(format!(
        "So $x=x_{{0}}e^{{{}}}$ and $u$ is constant along each: $u=f(x_0)$.",
        times(a, "t")
    ))
    .step(
        "Characteristic curves.",
        format!(
            "\\frac{{dx}}{{dt}}={}\\Rightarrow x_{{0}}={inner}",
            times(a, "x")
        ),
    )
    .step(
        "$u$ keeps its starting value along each curve.",
        format!("u(x,t)={sol}"),
    )
    .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}+{}{}{}",
            d("t", 1),
            u_of("x,t"),
            times(a, "x"),
            d("x", 1),
            u_of("x,t")
        ),
        &["0.3,0.2", "1.2,0.7"],
    );
    b.graph = graph(
        vec![
            format!("u_{{t}}+{}u_{{x}}=0", times(a, "x")),
            format!("u\\left(x,0\\right)={f}"),
        ],
        [-5.0, 5.0, -1.5, 4.0],
    );
    b.done_parts()
}

fn heat_steady(r: &mut Rng) -> Done {
    let len: f64 = r.pick(&[1.0, 2.0]);
    let k: f64 = r.pick(&[0.1, 0.25, 0.5]);
    let t_left = r.int(0, 4) as f64 * 10.0;
    let t_right = r.int(5, 10) as f64 * 10.0;
    let a = r.nonzero(-20, 20) as f64;
    let slope = (t_right - t_left) / len;
    let lx = if len == 1.0 {
        "\\pi x".to_string()
    } else {
        "\\frac{\\pi x}{2}".to_string()
    };
    let steady = format!("{}{}", num(t_left), plus_times(slope, "x"));
    let rate = k * (PI / len).powi(2);
    let rate_tex = if len == 1.0 {
        times(k, "\\pi^{2}t")
    } else {
        format!("\\frac{{{}\\pi^{{2}}t}}{{4}}", num(k))
    };
    let sol = format!(
        "{steady}{}",
        coef(
            a,
            &format!("e^{{-{rate_tex}}}\\sin\\left({lx}\\right)"),
            false
        )
    );
    let f0 = format!(
        "{steady}{}",
        coef(a, &format!("\\sin\\left({lx}\\right)"), false)
    );
    let u = |x: f64, t: f64| t_left + slope * x + a * (-rate * t).exp() * (PI * x / len).sin();
    let t1: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let x1 = len / 2.0;
    let value = u(x1, t1);
    let mut b = Build::new("Rod with ends held at two temperatures");
    b.text(format!(
        "A metal rod {} m long has thermal diffusivity {} m²/s. Its left end is held at ${}^\\circ$C and its right end at ${}^\\circ$C. At the start its temperature is",
        num(len), num(k), num(t_left), num(t_right)
    ))
    .math(format!("u\\left(x,0\\right)={f0}"));
    let eq = format!("u_{{t}}={}u_{{xx}}", num(k));
    b.part_equations(
        "Set up",
        "Write the equation the rod's temperature $u(x,t)$ obeys.",
        eqs(
            &[eq.clone()],
            &["u"],
            &["x", "t"],
            &[("k", k), ("\\alpha", k)],
        ),
    );
    b.part_function(
        "Steady state",
        "Find the temperature the rod settles to.",
        "u_{s}(x)=",
        expr(&["x"], steady.clone(), &[&[0.2], &[0.7], &[1.3]]),
    );
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            xt_samples(len, [0.05, 0.2, 0.5, 1.0]),
        ),
    );
    b.part_number(
        "Find",
        format!("Find the temperature at the middle after {} s.", num(t1)),
        &format!("u\\left({},{}\\right)=", num(x1), num(t1)),
        subst(&sol, &[("x", &num(x1)), ("t", &num(t1))]),
        value,
    );
    b.hint("The steady state has $u_{xx}=0$: a straight line between the end temperatures.")
        .hint("Subtract it: $v=u-u_s$ has zero ends and solves the heat equation, so it is a sum of decaying sine modes.")
        .step("Heat equation.", eq.clone())
        .step("Steady state: $u_s''=0$ with the end values.", format!("u_{{s}}={steady}"))
        .step("$v=u-u_s$ starts as one sine mode and decays.", format!("u(x,t)={sol}"))
        .step("Put in the middle.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}-{}{}{}",
            d("t", 1),
            u_of("x,t"),
            num(k),
            d("x", 2),
            u_of("x,t")
        ),
        &["0.3,0.05", "0.7,0.2"],
    );
    b.graph = graph(
        vec![
            eq,
            format!("u\\left(0,t\\right)={}", num(t_left)),
            format!("u\\left({},t\\right)={}", num(len), num(t_right)),
            format!("u\\left(x,0\\right)={f0}"),
        ],
        [
            -0.1 * len,
            1.1 * len,
            t_left.min(t_right) - a.abs() - 10.0,
            t_left.max(t_right) + a.abs() + 10.0,
        ],
    );
    b.done_parts()
}

// ---- Hard -------------------------------------------------------------------

fn heat_fourier(r: &mut Rng) -> Done {
    let k: f64 = r.pick(&[1.0, 0.5]);
    let (f, bn, bnv): (String, &str, fn(f64) -> f64) = match r.int(0, 2) {
        0 => {
            let c0 = r.int(1, 5) as f64;
            let fv: fn(f64) -> f64 = match c0 as i64 {
                1 => |n| 2.0 * (1.0 - (-1f64).powf(n)) / (n * PI),
                2 => |n| 4.0 * (1.0 - (-1f64).powf(n)) / (n * PI),
                3 => |n| 6.0 * (1.0 - (-1f64).powf(n)) / (n * PI),
                4 => |n| 8.0 * (1.0 - (-1f64).powf(n)) / (n * PI),
                _ => |n| 10.0 * (1.0 - (-1f64).powf(n)) / (n * PI),
            };
            let tex: &str = match c0 as i64 {
                1 => "\\frac{2\\left(1-\\left(-1\\right)^{n}\\right)}{n\\pi}",
                2 => "\\frac{4\\left(1-\\left(-1\\right)^{n}\\right)}{n\\pi}",
                3 => "\\frac{6\\left(1-\\left(-1\\right)^{n}\\right)}{n\\pi}",
                4 => "\\frac{8\\left(1-\\left(-1\\right)^{n}\\right)}{n\\pi}",
                _ => "\\frac{10\\left(1-\\left(-1\\right)^{n}\\right)}{n\\pi}",
            };
            (num(c0), tex, fv)
        }
        1 => (
            "x\\left(\\pi-x\\right)".into(),
            "\\frac{4\\left(1-\\left(-1\\right)^{n}\\right)}{\\pi n^{3}}",
            |n| 4.0 * (1.0 - (-1f64).powf(n)) / (PI * n * n * n),
        ),
        _ => ("x".into(), "\\frac{2\\left(-1\\right)^{n+1}}{n}", |n| {
            2.0 * (-1f64).powf(n + 1.0) / n
        }),
    };
    let t1: f64 = r.pick(&[0.5, 1.0]);
    let x1t = "\\frac{\\pi}{2}";
    let series = |x: f64, t: f64| {
        (1..4000)
            .map(|n| {
                let n = n as f64;
                bnv(n) * (-k * n * n * t).exp() * (n * x).sin()
            })
            .sum::<f64>()
    };
    let value = series(PI / 2.0, t1);
    let decay = if k == 1.0 {
        "n^{2}t".to_string()
    } else {
        format!("{}n^{{2}}t", num(k))
    };
    let mut b = Build::new("Heat equation with a Fourier series");
    b.text(format!(
        "Solve $u_{{t}}={}u_{{xx}}$ for $0<x<\\pi$ with $u(0,t)=u(\\pi,t)=0$ and",
        if k == 1.0 { String::new() } else { num(k) }
    ))
    .math(format!("u\\left(x,0\\right)={f}"));
    b.part_function(
        "Coefficients",
        "The solution is $u=\\sum_{n=1}^{\\infty}b_{n}e^{-kn^{2}t}\\sin(nx)$. Find $b_n$.",
        "b_{n}=",
        expr(&["n"], bn, &[&[1.0], &[2.0], &[3.0], &[4.0], &[7.0]]),
    );
    let ans = format!(
        "\\sum_{{n=1}}^{{\\infty}}{}e^{{-{}}}\\sin\\left(\\frac{{n\\pi}}{{2}}\\right)",
        format!("\\left({bn}\\right)"),
        subst(&decay, &[("t", &num(t1))])
    );
    b.part_number(
        "Find",
        format!(
            "Find $u\\left({x1t},{}\\right)$ to 4 decimal places.",
            num(t1)
        ),
        &format!("u\\left({x1t},{}\\right)=", num(t1)),
        ans,
        value,
    );
    b.hint("$b_n=\\frac{2}{\\pi}\\int_0^\\pi f(x)\\sin(nx)\\,dx$.")
        .hint("At $t>0$ the terms shrink like $e^{-kn^2t}$, so a few terms give 4 decimal places.")
        .step(
            "Separation of variables with zero ends.",
            format!("u=\\sum_{{n=1}}^{{\\infty}}b_{{n}}e^{{-{decay}}}\\sin\\left(nx\\right)"),
        )
        .step(
            "The sine coefficients of the start.",
            format!(
                "b_{{n}}=\\frac{{2}}{{\\pi}}\\int_{{0}}^{{\\pi}}{f}\\sin\\left(nx\\right)dx={bn}"
            ),
        )
        .step(
            "Sum the series at the point.",
            format!("u\\left({x1t},{}\\right)\\approx {}", num(t1), dec(value)),
        );
    for n in ["1", "2", "3"] {
        b.checks(
            vec![format!(
                "\\frac{{2}}{{\\pi}}\\int_{{0}}^{{\\pi}}{}\\sin\\left({n}x\\right)dx",
                if f.len() > 2 {
                    format!("\\left({f}\\right)")
                } else {
                    f.clone()
                }
            )],
            bnv(n.parse().unwrap()),
        );
    }
    b.graph = graph(
        vec![
            format!("u_{{t}}={}u_{{xx}}", num(k)),
            "u\\left(0,t\\right)=0".into(),
            "u\\left(\\pi,t\\right)=0".into(),
            format!("u\\left(x,0\\right)={f}"),
        ],
        [-0.3, 3.5, -1.0, 6.0],
    );
    b.done_parts()
}

/// The plucked string's odd, 2-periodic shape, height h at the middle.
fn plucked(h: f64, x: f64) -> f64 {
    let x = x.rem_euclid(2.0);
    let (s, x) = if x > 1.0 { (-1.0, 2.0 - x) } else { (1.0, x) };
    s * h * (1.0 - (2.0 * x - 1.0).abs())
}

fn wave_plucked(r: &mut Rng) -> Done {
    let c: f64 = r.pick(&[1.0, 2.0]);
    let h: f64 = r.pick(&[0.02, 0.05, 0.1]);
    let x1: f64 = r.pick(&[0.25, 0.5]);
    let t1: f64 = r.pick(&[0.1, 0.2, 0.3]);
    let value = (plucked(h, x1 - c * t1) + plucked(h, x1 + c * t1)) / 2.0;
    let bn = format!(
        "\\frac{{{}\\sin\\left(\\frac{{n\\pi}}{{2}}\\right)}}{{n^{{2}}\\pi^{{2}}}}",
        num(8.0 * h)
    );
    let f0 = format!("{}\\left(1-\\left|2x-1\\right|\\right)", num(h));
    let mut b = Build::new("Plucked string");
    b.text(format!(
        "A string on $0\\le x\\le1$, fixed at both ends, with $u_{{tt}}={}u_{{xx}}$, is plucked at its middle to height {} and let go from rest:",
        num(c * c), num(h)
    ))
    .math(format!("u\\left(x,0\\right)={f0}"));
    b.part_function(
        "Coefficients",
        "The solution is $u=\\sum b_{n}\\cos(cn\\pi t)\\sin(n\\pi x)$. Find $b_n$.",
        "b_{n}=",
        expr(
            &["n"],
            bn.clone(),
            &[&[1.0], &[2.0], &[3.0], &[5.0], &[6.0]],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({},{}\\right)$ exactly.", num(x1), num(t1)),
        &format!("u\\left({},{}\\right)=", num(x1), num(t1)),
        num((value * 1e9).round() / 1e9),
        value,
    );
    b.hint("$b_n=2\\int_0^1 f(x)\\sin(n\\pi x)\\,dx$; split the integral at the peak.")
        .hint("The series converges slowly. d'Alembert's formula with the odd, period-2 extension of the shape gives the exact value.")
        .step("Separation of variables, released from rest.", "u=\\sum_{n=1}^{\\infty}b_{n}\\cos\\left(cn\\pi t\\right)\\sin\\left(n\\pi x\\right)")
        .step("The sine coefficients.", format!("b_{{n}}={bn}"))
        .step("The same solution as two half-waves moving apart: $u=\\frac{F(x-ct)+F(x+ct)}{2}$, $F$ the odd periodic extension.", format!("u\\left({},{}\\right)=\\frac{{F\\left({}\\right)+F\\left({}\\right)}}{{2}}={}", num(x1), num(t1), num(x1 - c * t1), num(x1 + c * t1), num(value)));
    b.checks(
        vec![format!(
            "2\\int_{{0}}^{{1}}{f0}\\sin\\left(3\\pi x\\right)dx"
        )],
        8.0 * h * (1.5 * PI).sin() / (9.0 * PI * PI),
    );
    b.graph = graph(
        vec![
            format!("u_{{tt}}={}u_{{xx}}", num(c * c)),
            "u\\left(0,t\\right)=0".into(),
            "u\\left(1,t\\right)=0".into(),
            format!("u\\left(x,0\\right)={f0}"),
            "u_{t}\\left(x,0\\right)=0".into(),
        ],
        [-0.1, 1.1, -2.0 * h, 2.0 * h],
    );
    b.done_parts()
}

fn laplace_rect(r: &mut Rng) -> Done {
    let hgt: f64 = r.pick(&[1.0, 2.0]);
    let n = r.int(1, 2);
    let a = r.int(1, 5) as f64;
    let arg = if n == 1 {
        "\\pi".to_string()
    } else {
        format!("{n}\\pi")
    };
    let sol = format!(
        "{}\\frac{{\\sin\\left({arg} x\\right)\\sinh\\left({arg} y\\right)}}{{\\sinh\\left({}\\right)}}",
        times(a, ""),
        if hgt == 1.0 { arg.clone() } else { format!("{}\\pi", n * 2) }
    );
    let w = n as f64 * PI;
    let u = |x: f64, y: f64| a * (w * x).sin() * (w * y).sinh() / (w * hgt).sinh();
    let x1: f64 = r.pick(&[0.25, 0.5]);
    let y1 = hgt / 2.0;
    let value = u(x1, y1);
    let mut b = Build::new("Laplace's equation on a rectangle");
    b.text(format!(
        "Solve $u_{{xx}}+u_{{yy}}=0$ on $0<x<1$, $0<y<{}$, with $u=0$ on the bottom and sides and",
        num(hgt)
    ))
    .math(format!(
        "u\\left(x,{}\\right)={}\\sin\\left({arg} x\\right)",
        num(hgt),
        times(a, "")
    ));
    b.part_function(
        "Solve",
        "Find $u(x,y)$.",
        "u(x,y)=",
        expr_at(
            &["x", "y"],
            sol.clone(),
            vec![
                vec![0.13, 0.2 * hgt],
                vec![0.37, 0.5 * hgt],
                vec![0.61, 0.7 * hgt],
                vec![0.88, 0.9 * hgt],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Find $u\\left({},{}\\right)$.", num(x1), num(y1)),
        &format!("u\\left({},{}\\right)=", num(x1), num(y1)),
        subst(&sol, &[("x", &num(x1)), ("y", &num(y1))]),
        value,
    );
    b.hint("Separate: $X''=-\\lambda X$ with zero sides gives $\\sin(n\\pi x)$; then $Y''=n^2\\pi^2Y$ with $Y(0)=0$ gives $\\sinh(n\\pi y)$.")
        .hint("Scale so the top edge matches.")
        .step("Separation of variables.", "u=\\sum b_{n}\\sin\\left(n\\pi x\\right)\\sinh\\left(n\\pi y\\right)")
        .step("Only one mode is on the top edge; divide by its sinh there.", format!("u(x,y)={sol}"))
        .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,y",
        &sol,
        &format!("{}{}+{}{}", d("x", 2), u_of("x,y"), d("y", 2), u_of("x,y")),
        &["0.3,0.4", "0.7,0.8"],
    );
    b.graph = Some(Graph {
        rows: vec![format!(
            "z={sol}\\left\\{{0\\le x\\le1\\right\\}}\\left\\{{0\\le y\\le{}\\right\\}}",
            num(hgt)
        )],
        three_d: true,
        range: None,
    });
    b.done_parts()
}

fn heat_2d(r: &mut Rng) -> Done {
    let k: f64 = r.pick(&[0.05, 0.1, 0.2]);
    let a = r.int(1, 5) as f64;
    let bb = r.nonzero(-3, 3) as f64;
    let (m, n) = r.pick(&[(2i64, 1i64), (1, 2), (2, 2), (3, 1)]);
    let mode = |m: i64, n: i64| {
        format!(
            "\\sin\\left({}\\pi x\\right)\\sin\\left({}\\pi y\\right)",
            if m == 1 { String::new() } else { m.to_string() },
            if n == 1 { String::new() } else { n.to_string() }
        )
    };
    let rate = |m: i64, n: i64| times(k * (m * m + n * n) as f64, "\\pi^{2}t");
    let f0 = format!(
        "{}{}",
        coef(a, &mode(1, 1), true),
        coef(bb, &mode(m, n), false)
    );
    let sol = format!(
        "{}{}",
        coef(a, &format!("e^{{-{}}}{}", rate(1, 1), mode(1, 1)), true),
        coef(bb, &format!("e^{{-{}}}{}", rate(m, n), mode(m, n)), false)
    );
    let u = |x: f64, y: f64, t: f64| {
        let md = |m: i64, n: i64| {
            (m as f64 * PI * x).sin()
                * (n as f64 * PI * y).sin()
                * (-k * ((m * m + n * n) as f64) * PI * PI * t).exp()
        };
        a * md(1, 1) + bb * md(m, n)
    };
    let t1: f64 = r.pick(&[0.1, 0.2, 0.5]);
    let (x1, y1) = r.pick(&[(0.5, 0.5), (0.25, 0.5), (0.25, 0.25)]);
    let value = u(x1, y1, t1);
    let mut b = Build::new("Cooling square plate");
    b.text(format!(
        "A square metal plate $0\\le x,y\\le1$ (m) with thermal diffusivity {} m²/s has its edges held at 0°C. Its temperature starts as",
        num(k)
    ))
    .math(format!("u\\left(x,y,0\\right)={f0}"));
    let eq = format!("u_{{t}}={}\\left(u_{{xx}}+u_{{yy}}\\right)", num(k));
    b.part_equations(
        "Set up",
        "Write the equation the plate's temperature $u(x,y,t)$ obeys.",
        eqs(
            &[eq.clone()],
            &["u"],
            &["x", "y", "t"],
            &[("k", k), ("\\alpha", k)],
        ),
    );
    b.part_function(
        "Solve",
        "Find $u(x,y,t)$.",
        "u(x,y,t)=",
        expr_at(
            &["x", "y", "t"],
            sol.clone(),
            vec![
                vec![0.13, 0.4, 0.05],
                vec![0.37, 0.8, 0.1],
                vec![0.61, 0.2, 0.2],
                vec![0.88, 0.6, 0.02],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!(
            "Find $u\\left({},{},{}\\right)$.",
            num(x1),
            num(y1),
            num(t1)
        ),
        &format!("u\\left({},{},{}\\right)=", num(x1), num(y1), num(t1)),
        subst(&sol, &[("x", &num(x1)), ("y", &num(y1)), ("t", &num(t1))]),
        value,
    );
    b.hint("The modes are $\\sin(m\\pi x)\\sin(n\\pi y)$; each decays at rate $k\\pi^2(m^2+n^2)$.")
        .hint("The start is already two modes.")
        .step("The heat equation in two dimensions.", eq.clone())
        .step("Separate: $u=X(x)Y(y)T(t)$.", "u_{mn}=\\sin\\left(m\\pi x\\right)\\sin\\left(n\\pi y\\right)e^{-k\\pi^{2}\\left(m^{2}+n^{2}\\right)t}")
        .step("Match the start.", format!("u={sol}"))
        .step("Put in the point.", format!("u\\approx {}", dec(value)));
    pde_checks(
        &mut b,
        "x,y,t",
        &sol,
        &format!(
            "{}{}-{}\\left({}{}+{}{}\\right)",
            d("t", 1),
            u_of("x,y,t"),
            num(k),
            d("x", 2),
            u_of("x,y,t"),
            d("y", 2),
            u_of("x,y,t")
        ),
        &["0.3,0.4,0.05", "0.7,0.2,0.1"],
    );
    b.graph = graph(
        vec![
            eq,
            "u\\left(0,y,t\\right)=0".into(),
            "u\\left(1,y,t\\right)=0".into(),
            "u\\left(x,0,t\\right)=0".into(),
            "u\\left(x,1,t\\right)=0".into(),
            format!("u\\left(x,y,0\\right)={f0}"),
        ],
        [-0.1, 1.1, -0.1, 1.1],
    );
    b.done_parts()
}

// ---- Expert -----------------------------------------------------------------

fn wave_2d(r: &mut Rng) -> Done {
    let c: f64 = r.pick(&[1.0, 2.0]);
    let rho: f64 = r.pick(&[0.1, 0.2, 0.5]);
    let tension = c * c * rho;
    let (m, n) = r.pick(&[(1i64, 1i64), (1, 2), (2, 1), (2, 2), (1, 3)]);
    let a: f64 = r.pick(&[0.01, 0.02, 0.05]);
    let s = (m * m + n * n) as i64;
    let root = if s == 1 {
        String::new()
    } else {
        format!("\\sqrt{{{s}}}")
    };
    let mode = format!(
        "\\sin\\left({}\\pi x\\right)\\sin\\left({}\\pi y\\right)",
        if m == 1 { String::new() } else { m.to_string() },
        if n == 1 { String::new() } else { n.to_string() }
    );
    let sol = format!(
        "{}\\cos\\left({}{root}\\pi t\\right){mode}",
        num(a),
        if c == 1.0 { String::new() } else { num(c) }
    );
    let w = c * PI * (s as f64).sqrt();
    let u = |x: f64, y: f64, t: f64| {
        a * (w * t).cos() * (m as f64 * PI * x).sin() * (n as f64 * PI * y).sin()
    };
    let freq = w / (2.0 * PI);
    let mut b = Build::new("Vibrating square drum");
    b.text(format!(
        "A square drum skin $0\\le x,y\\le1$ (m) has tension {} N/m and mass {} kg/m², and is clamped at its edges. It is pushed into the shape ${}$ and let go from rest.",
        num(tension), num(rho), format!("u(x,y,0)={}{mode}", num(a))
    ));
    let eq = format!("u_{{tt}}={}\\left(u_{{xx}}+u_{{yy}}\\right)", num(c * c));
    b.part_equations(
        "Set up",
        "Write the wave equation for the drum skin $u(x,y,t)$.",
        eqs(
            &[eq.clone()],
            &["u"],
            &["x", "y", "t"],
            &[("T", tension), ("\\rho", rho)],
        ),
    );
    b.part_function(
        "Solve",
        "Find $u(x,y,t)$.",
        "u(x,y,t)=",
        expr_at(
            &["x", "y", "t"],
            sol.clone(),
            vec![
                vec![0.13, 0.4, 0.05],
                vec![0.37, 0.8, 0.3],
                vec![0.61, 0.2, 0.7],
                vec![0.88, 0.6, 1.1],
            ],
        ),
    );
    b.part_number(
        "Find",
        "How many times a second does it vibrate (Hz)?",
        "f=",
        format!(
            "\\frac{{{}{}}}{{2}}",
            if c == 1.0 { String::new() } else { num(c) },
            if s == 1 {
                "1".into()
            } else {
                format!("\\sqrt{{{s}}}")
            }
        ),
        freq,
    );
    b.part_number(
        "Find",
        "Find $u\\left(0.25,0.25,0.1\\right)$.",
        "u\\left(0.25,0.25,0.1\\right)=",
        subst(&sol, &[("x", "0.25"), ("y", "0.25"), ("t", "0.1")]),
        u(0.25, 0.25, 0.1),
    );
    b.hint("$c^2=T/\\rho$, and $u_{tt}=c^2\\nabla^2u$.")
        .hint(format!("The mode $\\sin(m\\pi x)\\sin(n\\pi y)$ oscillates at $\\omega=c\\pi\\sqrt{{m^2+n^2}}$; here $m={m}$, $n={n}$."))
        .step("The wave equation in two dimensions.", format!("{eq},\\ c=\\sqrt{{\\frac{{{}}}{{{}}}}}={}", num(tension), num(rho), num(c)))
        .step("One mode, from rest.", format!("u={sol}"))
        .step("Frequency in Hz is $\\omega/2\\pi$.", format!("f=\\frac{{c\\sqrt{{{s}}}}}{{2}}\\approx {}", dec(freq)));
    pde_checks(
        &mut b,
        "x,y,t",
        &sol,
        &format!(
            "{}{}-{}\\left({}{}+{}{}\\right)",
            d("t", 2),
            u_of("x,y,t"),
            num(c * c),
            d("x", 2),
            u_of("x,y,t"),
            d("y", 2),
            u_of("x,y,t")
        ),
        &["0.3,0.4,0.05", "0.7,0.2,0.3"],
    );
    b.graph = graph(
        vec![
            eq,
            "u\\left(0,y,t\\right)=0".into(),
            "u\\left(1,y,t\\right)=0".into(),
            "u\\left(x,0,t\\right)=0".into(),
            "u\\left(x,1,t\\right)=0".into(),
            format!("u\\left(x,y,0\\right)={}{mode}", num(a)),
            "u_{t}\\left(x,y,0\\right)=0".into(),
        ],
        [-0.1, 1.1, -0.1, 1.1],
    );
    b.done_parts()
}

fn advection_diffusion(r: &mut Rng) -> Done {
    let v: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let k: f64 = r.pick(&[0.05, 0.1, 0.25]);
    let t1: f64 = r.pick(&[1.0, 2.0, 4.0]);
    let spread = format!("1+{}", times(4.0 * k, "t"));
    let sol = format!(
        "\\frac{{1}}{{\\sqrt{{{spread}}}}}e^{{-\\frac{{\\left(x-{}\\right)^{{2}}}}{{{spread}}}}}",
        times(v, "t")
    );
    let peak = 1.0 / (1.0 + 4.0 * k * t1).sqrt();
    let mut b = Build::new("Dye in a river");
    b.text(format!(
        "Dye is poured into a river that flows at {} m/s. The dye spreads by diffusion with coefficient {} m²/s as it is carried along. At $t=0$ its concentration along the river is $u(x,0)=e^{{-x^{{2}}}}$. Let $u(x,t)$ be the concentration.",
        num(v), num(k)
    ));
    let eq = format!("u_{{t}}+{}={}u_{{xx}}", times(v, "u_{x}"), num(k));
    b.part_equations(
        "Set up",
        "Write the advection-diffusion equation for $u(x,t)$.",
        eqs(
            &[eq.clone()],
            &["u"],
            &["x", "t"],
            &[("v", v), ("D", k), ("k", k)],
        ),
    );
    b.part_function(
        "Solve",
        "Find $u(x,t)$.",
        "u(x,t)=",
        expr_at(
            &["x", "t"],
            sol.clone(),
            vec![
                vec![-1.0, 0.2],
                vec![0.3, 0.5],
                vec![1.4, 0.9],
                vec![2.2, 1.6],
            ],
        ),
    );
    b.part_number(
        "Find",
        format!("Where is the dye most concentrated at $t={}$ (m)?", num(t1)),
        "x=",
        num(v * t1),
        v * t1,
    );
    b.part_number(
        "Find",
        format!("What is the greatest concentration at $t={}$?", num(t1)),
        "u_{max}=",
        format!("\\frac{{1}}{{\\sqrt{{{}}}}}", num(1.0 + 4.0 * k * t1)),
        peak,
    );
    b.hint("In a frame moving with the river, $\\xi=x-vt$, it is the plain heat equation.")
        .hint("A Gaussian $e^{-x^2}$ stays Gaussian: its width grows as $1+4kt$ and its height falls to keep the total.")
        .step("Carried at speed $v$, spread at rate $k$.", eq.clone())
        .step("Move with the river: $\\xi=x-vt$ turns it into $u_t=ku_{\\xi\\xi}$.", "u_{t}=ku_{\\xi\\xi}")
        .step("The heat kernel from a Gaussian start.", format!("u={sol}"))
        .step("The peak rides at $x=vt$ with height $1/\\sqrt{1+4kt}$.", format!("x={},\\ u_{{max}}\\approx {}", num(v * t1), dec(peak)));
    pde_checks(
        &mut b,
        "x,t",
        &sol,
        &format!(
            "{}{}+{}{}{}-{}{}{}",
            d("t", 1),
            u_of("x,t"),
            num(v),
            d("x", 1),
            u_of("x,t"),
            num(k),
            d("x", 2),
            u_of("x,t")
        ),
        &["0.3,0.2", "1.2,0.7"],
    );
    b.graph = graph(
        vec![eq, "u\\left(x,0\\right)=e^{-x^{2}}".into()],
        [-5.0, 15.0, -0.2, 1.2],
    );
    b.done_parts()
}

fn heat_source(r: &mut Rng) -> Done {
    let k: f64 = r.pick(&[0.1, 0.5, 1.0]);
    let q: f64 = r.pick(&[1.0, 2.0, 4.0]);
    let t1: f64 = r.pick(&[0.1, 0.2, 0.5]);
    let c = q / (2.0 * k);
    let steady = format!("{}x\\left(1-x\\right)", num(c));
    let value = {
        let s: f64 = (1..400)
            .map(|n| {
                let n = n as f64;
                4.0 * (1.0 - (-1f64).powf(n)) / (n * n * n * PI.powi(3))
                    * (-k * n * n * PI * PI * t1).exp()
                    * (n * PI / 2.0).sin()
            })
            .sum();
        c * (0.25 - s)
    };
    let mut b = Build::new("Rod heated from inside");
    b.text(format!(
        "A rod $0\\le x\\le1$ with diffusivity {} has its ends held at 0°C and starts at 0°C. A current heats it evenly, raising its temperature at {} °C/s on top of diffusion. Let $u(x,t)$ be its temperature.",
        num(k), num(q)
    ));
    let eq = format!("u_{{t}}={}u_{{xx}}+{}", num(k), num(q));
    b.part_equations(
        "Set up",
        "Write the heat equation with the source.",
        eqs(
            &[eq.clone()],
            &["u"],
            &["x", "t"],
            &[("k", k), ("q", q), ("Q", q)],
        ),
    );
    b.part_function(
        "Steady state",
        "Find the temperature it settles to.",
        "u_{s}(x)=",
        expr(&["x"], steady.clone(), &[&[0.2], &[0.5], &[0.8]]),
    );
    let ans = format!(
        "{}\\left(\\frac{{1}}{{4}}-\\sum_{{n=1}}^{{\\infty}}\\frac{{4\\left(1-\\left(-1\\right)^{{n}}\\right)}}{{n^{{3}}\\pi^{{3}}}}e^{{-{}n^{{2}}\\pi^{{2}}}}\\sin\\left(\\frac{{n\\pi}}{{2}}\\right)\\right)",
        num(c), num(k * t1)
    );
    b.part_number(
        "Find",
        format!(
            "Find the temperature at the middle at $t={}$, to 4 decimal places.",
            num(t1)
        ),
        &format!("u\\left(0.5,{}\\right)=", num(t1)),
        ans,
        value,
    );
    b.hint("The steady state solves $ku_s''+q=0$ with zero ends.")
        .hint("$v=u-u_s$ solves the plain heat equation with zero ends and starts at $-u_s$: expand $x(1-x)$ in sines.")
        .step("Heat equation plus a source.", eq)
        .step("Steady state: $u_s''=-q/k$.", format!("u_{{s}}={steady}"))
        .step("Sine series of the start of $v$: $x(1-x)=\\sum\\frac{4(1-(-1)^n)}{n^3\\pi^3}\\sin(n\\pi x)$.", format!("u={}\\left(x\\left(1-x\\right)-\\sum_{{n=1}}^{{\\infty}}\\frac{{4\\left(1-\\left(-1\\right)^{{n}}\\right)}}{{n^{{3}}\\pi^{{3}}}}e^{{-{}n^{{2}}\\pi^{{2}}t}}\\sin\\left(n\\pi x\\right)\\right)", num(c), num(k)))
        .step("At the middle.", format!("u\\approx {}", dec(value)));
    b.graph = graph(
        vec![
            format!("u_{{t}}={}u_{{xx}}+{}", num(k), num(q)),
            "u\\left(0,t\\right)=0".into(),
            "u\\left(1,t\\right)=0".into(),
            "u\\left(x,0\\right)=0".into(),
        ],
        [-0.1, 1.1, -0.1, c * 0.25 * 1.5 + 0.1],
    );
    b.done_parts()
}
