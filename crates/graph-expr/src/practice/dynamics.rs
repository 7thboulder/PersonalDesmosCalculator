//! Physical systems to model with differential equations: springs,
//! pendulums, circuits, drag, rockets, orbits, tanks and populations.
//! Each problem has parts: set up the equations (marked as the same
//! equations however they're written), solve them where there is a
//! formula (marked by sampling), then a number about the motion. The
//! motion is sampled so the panel can play it.

use super::exact::Q;
use super::kit::*;
use super::physics::{body, f, floor, rope};
use super::{template, Build, Done, Kind, Level, Rng, Template};
use crate::physics::scene::*;

const D: Kind = Kind::Dynamics;
const G: f64 = 9.8;

pub(super) static TEMPLATES: [Template; 22] = [
    template(
        "dyn-cooling",
        D,
        Level::Easy,
        "Newton's law of cooling",
        cooling,
    ),
    template("dyn-rc", D, Level::Easy, "RC circuits", rc),
    template("dyn-rl", D, Level::Easy, "RL circuits", rl),
    template("dyn-mixing", D, Level::Easy, "Mixing tanks", mixing),
    template("dyn-sho", D, Level::Easy, "Springs", sho),
    template("dyn-damped", D, Level::Medium, "Damped oscillators", damped),
    template("dyn-driven", D, Level::Medium, "Driven oscillators", driven),
    template("dyn-rlc", D, Level::Medium, "RLC circuits", rlc),
    template("dyn-pendulum", D, Level::Medium, "Pendulums", pendulum),
    template("dyn-drag-fall", D, Level::Medium, "Drag", drag_fall),
    template(
        "dyn-coupled2",
        D,
        Level::Hard,
        "Coupled oscillators",
        coupled2,
    ),
    template(
        "dyn-drag-projectile",
        D,
        Level::Hard,
        "Drag",
        drag_projectile,
    ),
    template("dyn-terminal", D, Level::Hard, "Drag", terminal),
    template("dyn-rocket", D, Level::Hard, "Rockets", rocket),
    template("dyn-two-tanks", D, Level::Hard, "Mixing tanks", two_tanks),
    template(
        "dyn-pendulum-large",
        D,
        Level::Hard,
        "Pendulums",
        pendulum_large,
    ),
    template(
        "dyn-resonance",
        D,
        Level::Hard,
        "Driven oscillators",
        resonance,
    ),
    template("dyn-orbit", D, Level::Hard, "Orbits", orbit),
    template(
        "dyn-predator-prey",
        D,
        Level::Hard,
        "Population models",
        predator_prey,
    ),
    template(
        "dyn-coupled3",
        D,
        Level::Expert,
        "Coupled oscillators",
        coupled3,
    ),
    template(
        "dyn-double-pendulum",
        D,
        Level::Expert,
        "Pendulums",
        double_pendulum,
    ),
    template("dyn-two-loop", D, Level::Expert, "RLC circuits", two_loop),
];

/// `coef·trig(w t)` as LaTeX: `0.3\cos\left(2t\right)`.
fn trig(coef: &str, f: &str, w: &str) -> String {
    format!(
        "{coef}\\{f}\\left({}\\right)",
        if w == "1" {
            "t".into()
        } else {
            format!("{w}t")
        }
    )
}

/// Rows checking that `residual` (with `{t}` for the time) is 0 at a few
/// times, with the solution defined in `defs`.
fn residual_checks(b: &mut Build, defs: &[String], residual: &str) {
    for t in ["0.4", "1.1", "1.9"] {
        let mut rows = defs.to_vec();
        rows.push(residual.replace("{t}", t));
        b.checks(rows, 0.0);
    }
}

fn with(defs: &[String], last: &str, want: f64) -> (Vec<String>, f64) {
    let mut rows = defs.to_vec();
    rows.push(last.to_string());
    (rows, want)
}

/// A block on a floor tied to a wall by a spring, for Physics mode.
fn spring_scene(m: f64, k: f64, masses: usize) -> Scene {
    let mut s = Scene {
        surfaces: vec![
            floor("s1", [-5.0, 0.0], [5.0 + 3.0 * masses as f64, 0.0]),
            Surface {
                id: "w1".into(),
                kind: SurfaceKind::Wall,
                a: [-5.0, 0.0],
                b: [-5.0, 2.5],
                ..Surface::default()
            },
        ],
        anchors: vec![Anchor {
            id: "k1".into(),
            at: [-5.0, 0.4],
        }],
        g: Field::new("9.8"),
        ..Scene::default()
    };
    for i in 0..masses {
        let id = format!("b{}", i + 1);
        s.bodies.push(Body {
            size: [1.0, 0.8],
            ..body(
                &id,
                &if masses > 1 {
                    (i + 1).to_string()
                } else {
                    String::new()
                },
                [-2.0 + 3.0 * i as f64, 0.4],
                m,
                Some("s1"),
            )
        });
        s.springs.push(Spring {
            id: format!("q{}", i + 1),
            name: String::new(),
            a: if i == 0 {
                Node::Anchor("k1".into())
            } else {
                Node::Body(format!("b{i}"))
            },
            b: Node::Body(id),
            k: f(k),
            stretch: Field::new(""),
        });
    }
    if masses > 1 {
        let right = -2.0 + 3.0 * masses as f64;
        s.surfaces.push(Surface {
            id: "w2".into(),
            kind: SurfaceKind::Wall,
            a: [right, 0.0],
            b: [right, 2.5],
            ..Surface::default()
        });
        s.anchors.push(Anchor {
            id: "k2".into(),
            at: [right, 0.4],
        });
        s.springs.push(Spring {
            id: format!("q{}", masses + 1),
            name: String::new(),
            a: Node::Body(format!("b{masses}")),
            b: Node::Anchor("k2".into()),
            k: f(k),
            stretch: Field::new(""),
        });
    }
    s
}

/// A ball on a rope from the ceiling, swung out by `deg`.
fn pendulum_scene(m: f64, len: f64, deg: f64) -> Scene {
    let l = len.clamp(1.0, 4.0);
    let (s, c) = deg.to_radians().sin_cos();
    Scene {
        bodies: vec![Body {
            shape: Shape::Ball,
            size: [0.6, 0.6],
            ..body("b1", "", [l * s, 4.0 - l * c], m, None)
        }],
        surfaces: vec![Surface {
            id: "s1".into(),
            kind: SurfaceKind::Ceiling,
            a: [-2.5, 4.0],
            b: [2.5, 4.0],
            ..Surface::default()
        }],
        anchors: vec![Anchor {
            id: "k1".into(),
            at: [0.0, 4.0],
        }],
        ropes: vec![rope(
            "r1",
            "",
            vec![Node::Anchor("k1".into()), Node::Body("b1".into())],
        )],
        g: Field::new("9.8"),
        ..Scene::default()
    }
}

// ---- Easy -------------------------------------------------------------------

fn cooling(r: &mut Rng) -> Done {
    let ta: f64 = r.pick(&[18.0, 20.0, 22.0, 25.0]);
    let t0: f64 = r.pick(&[70.0, 80.0, 90.0, 95.0]);
    let k: f64 = r.pick(&[0.05, 0.1, 0.2, 0.25]);
    let t1: f64 = r.pick(&[3.0, 5.0, 8.0, 10.0]);
    let d = t0 - ta;
    let sol = format!("{}+{}e^{{-{}t}}", num(ta), num(d), num(k));
    let value = ta + d * (-k * t1).exp();
    let mut b = Build::new("Cooling cup of coffee");
    b.text(format!(
        "A cup of coffee at ${}^\\circ$C is left in a room at ${}^\\circ$C. By Newton's law of cooling its temperature $T(t)$ (°C, after $t$ minutes) changes at a rate proportional to the difference from the room, with constant $k={}$ per minute.",
        num(t0), num(ta), num(k)
    ));
    b.part_equations(
        "Set up",
        "Write the differential equation for $T(t)$.",
        eqs(
            &[format!("T'=-{}\\left(T-{}\\right)", num(k), num(ta))],
            &["T"],
            &["t"],
            &[("k", k)],
        ),
    );
    b.part_function(
        "Solve",
        format!("Solve it with $T(0)={}$.", num(t0)),
        "T(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find the temperature after {} minutes.", num(t1)),
        &format!("T({})=", num(t1)),
        format!("{}+{}e^{{-{}}}", num(ta), num(d), num(k * t1)),
        value,
    );
    b.hint("The rate is $T'$; it is negative while the coffee is hotter than the room.")
        .hint("Let $u=T-T_{room}$: then $u'=-ku$, so $u$ decays exponentially.")
        .idea("Newton's law of cooling: the temperature changes at a rate proportional to the gap from room temperature, $T'=-k(T-T_{room})$. The gap $u=T-T_{room}$ obeys $u'=-ku$, plain exponential decay. So the coffee approaches room temperature quickly at first and more and more slowly, never quite reaching it.")
        .heading("Part 1: set up the equation")
        .step(
            "Newton's law of cooling.",
            format!("T'=-{}\\left(T-{}\\right)", num(k), num(ta)),
        )
        .why("The rate $T'$ is negative while the coffee is hotter than the room, so the minus sign makes it cool down; $k$ sets how fast.")
        .heading("Part 2: solve it")
        .step(
            format!(
                "With $u=T-{}$, $u'=-{}u$, so $u=Ce^{{-{}t}}$.",
                num(ta),
                num(k),
                num(k)
            ),
            format!("T={}+Ce^{{-{}t}}", num(ta), num(k)),
        )
        .why("The room temperature is a constant, so $u'=T'$; the equation for $u$ has no constant term, which is what makes it a pure exponential.")
        .step(
            format!("$T(0)={}$ gives $C={}$.", num(t0), num(d)),
            format!("T(t)={sol}"),
        )
        .why("At $t=0$ the exponential is $1$, so $C$ is the starting gap.")
        .heading("Part 3: the number")
        .step(
            format!("Put in $t={}$.", num(t1)),
            format!("T\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Sense check: the answer is between room temperature and the starting temperature, and the gap has shrunk by the factor $e^{-kt}$.",
            format!("{}<T\\left({}\\right)<{}", num(ta), num(t1), num(t0)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "X'\\left({{t}}\\right)+{}\\left(X\\left({{t}}\\right)-{}\\right)",
            num(k),
            num(ta)
        ),
    );
    let (rows, want) = with(&defs, "X\\left(0\\right)", t0);
    b.checks(rows, want);
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["T"],
        &|t| vec![ta + d * (-k * t).exp()],
        3.0 / k,
    ));
    b.done_parts()
}

fn rc(r: &mut Rng) -> Done {
    let res: f64 = r.pick(&[2.0, 4.0, 5.0, 10.0]);
    let cap: f64 = r.pick(&[0.1, 0.2, 0.5]);
    let v: f64 = r.pick(&[6.0, 9.0, 12.0]);
    let tau = res * cap;
    let t1 = r.pick(&[0.5, 1.0, 2.0]) * tau;
    let qmax = cap * v;
    let sol = format!(
        "{}\\left(1-e^{{-\\frac{{t}}{{{}}}}}\\right)",
        num(qmax),
        num(tau)
    );
    let i1 = v / res * (-t1 / tau).exp();
    let mut b = Build::new("Charging a capacitor");
    b.text(format!(
        "A {} V battery charges a {} F capacitor through a {} Ω resistor, starting uncharged. Let $q(t)$ be the charge on the capacitor (C) after $t$ seconds.",
        num(v), num(cap), num(res)
    ));
    let eq = format!("{}q'+\\frac{{q}}{{{}}}={}", num(res), num(cap), num(v));
    b.part_equations(
        "Set up",
        "Use Kirchhoff's voltage law to write the equation for $q(t)$.",
        eqs(
            &[eq.clone()],
            &["q"],
            &["t"],
            &[("R", res), ("C", cap), ("V", v)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve it with $q(0)=0$.",
        "q(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find the current $I=q'$ at $t={}$ s.", num(t1)),
        &format!("I({})=", num(t1)),
        format!("{}e^{{-{}}}", num(v / res), num(t1 / tau)),
        i1,
    );
    b.hint("Around the loop: battery voltage = voltage across the resistor ($RI=Rq'$) + across the capacitor ($q/C$).")
        .hint(format!("The time constant is $RC={}$ s.", num(tau)))
        .idea("Kirchhoff's voltage law says the battery's voltage is shared between the resistor ($RI=Rq'$) and the capacitor ($\\frac{q}{C}$). As the capacitor fills, its voltage rises and less is left to push current through the resistor, so the charging slows down: exponential approach to $q=CV$ with time constant $RC$.")
        .heading("Part 1: set up the equation")
        .step("Kirchhoff's voltage law.", eq)
        .why("The current is the rate charge arrives on the capacitor, $I=q'$, which turns the circuit law into a differential equation for $q$.")
        .heading("Part 2: solve it")
        .step("A first-order linear equation: the charge rises to $CV$ with time constant $RC$.", format!("q=CV+Ae^{{-\\frac{{t}}{{{}}}}}", num(tau)))
        .why(format!("Dividing by $R$: $q'+\\frac{{q}}{{RC}}=\\frac{{V}}{{R}}$. The constant solution is $q=CV$, and the rest decays like $e^{{-t/RC}}$ with $RC={}$ s.", num(tau)))
        .step("$q(0)=0$ gives $A=-CV$.", format!("q(t)={sol}"))
        .why("An uncharged capacitor at the start: $q(0)=0$.")
        .heading("Part 3: the number")
        .step("Differentiate for the current, and put in the time.", format!("I={}e^{{-\\frac{{t}}{{{}}}}}\\Rightarrow I\\left({}\\right)\\approx {}", num(v / res), num(tau), num(t1), dec(i1)))
        .verify(
            "At $t=0$ the capacitor has no voltage, so the whole battery drives the resistor: $I(0)=\\frac{V}{R}$. The current then only decays.",
            format!("I\\left(0\\right)=\\frac{{{}}}{{{}}}={}",  num(v), num(res), num(v / res)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X'\\left({{t}}\\right)+\\frac{{X\\left({{t}}\\right)}}{{{}}}-{}",
            num(res),
            num(cap),
            num(v)
        ),
    );
    let (rows, want) = with(&defs, &format!("X'\\left({}\\right)", num(t1)), i1);
    b.checks(rows, want);
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["q", "I"],
        &|t| vec![qmax * (1.0 - (-t / tau).exp()), v / res * (-t / tau).exp()],
        5.0 * tau,
    ));
    b.done_parts()
}

fn rl(r: &mut Rng) -> Done {
    let l: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let res: f64 = r.pick(&[2.0, 4.0, 5.0, 10.0]);
    let v: f64 = r.pick(&[6.0, 10.0, 12.0, 20.0]);
    let k = res / l;
    let t1: f64 = r.pick(&[0.1, 0.2, 0.25, 0.5]);
    let imax = v / res;
    let sol = format!("{}\\left(1-e^{{-{}t}}\\right)", num(imax), num(k));
    let value = imax * (1.0 - (-k * t1).exp());
    let mut b = Build::new("Current in an RL circuit");
    b.text(format!(
        "A switch connects a {} V battery to a {} H inductor and a {} Ω resistor in series. Let $I(t)$ be the current (A) $t$ seconds later.",
        num(v), num(l), num(res)
    ));
    let eq = format!("{}I'+{}I={}", num(l), num(res), num(v));
    b.part_equations(
        "Set up",
        "Write the circuit's differential equation for $I(t)$.",
        eqs(
            &[eq.clone()],
            &["I"],
            &["t"],
            &[("L", l), ("R", res), ("V", v)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve it with $I(0)=0$.",
        "I(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find the current at $t={}$ s.", num(t1)),
        &format!("I({})=", num(t1)),
        format!("{}\\left(1-e^{{-{}}}\\right)", num(imax), num(k * t1)),
        value,
    );
    b.hint("The inductor's voltage is $LI'$, the resistor's $RI$; they add to the battery's.")
        .hint(format!("The current rises to $V/R={}$ A.", num(imax)))
        .idea("An inductor resists changes in current: its voltage is $LI'$. When the switch closes, the current can't jump, so it starts at $0$ and rises towards the steady value $\\frac{V}{R}$ (where $I'=0$ and the inductor does nothing), with time constant $\\frac{L}{R}$.")
        .heading("Part 1: set up the equation")
        .step("Kirchhoff's voltage law.", eq)
        .why("Around the loop, the battery voltage equals the inductor's $LI'$ plus the resistor's $RI$.")
        .heading("Part 2: solve it")
        .step(
            "Linear, first order: the steady current plus a decaying part.",
            format!("I={}+Ae^{{-{}t}}", num(imax), num(k)),
        )
        .why(format!("Setting $I'=0$ gives the steady current $\\frac{{V}}{{R}}={}$ A; the rest decays like $e^{{-Rt/L}}$ with $\\frac{{R}}{{L}}={}$.", num(imax), num(k)))
        .step("$I(0)=0$.", format!("I(t)={sol}"))
        .why("The current through an inductor can't change instantly, so it starts at $0$.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("I\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Sense check: the current is between $0$ and the steady value $\\frac{V}{R}$.",
            format!("0<I<{}", num(imax)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X'\\left({{t}}\\right)+{}X\\left({{t}}\\right)-{}",
            num(l),
            num(res),
            num(v)
        ),
    );
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["I"],
        &|t| vec![imax * (1.0 - (-k * t).exp())],
        5.0 / k,
    ));
    b.done_parts()
}

fn mixing(r: &mut Rng) -> Done {
    let vol: f64 = r.pick(&[100.0, 200.0, 500.0]);
    let rate: f64 = r.pick(&[2.0, 4.0, 5.0, 10.0]);
    let c: f64 = r.pick(&[0.1, 0.2, 0.5]);
    let a0: f64 = r.pick(&[0.0, 5.0, 10.0]);
    let t1: f64 = r.pick(&[10.0, 20.0, 30.0]);
    let k = rate / vol;
    let full = c * vol;
    // Starting at the final amount would leave nothing to change.
    let a0 = if a0 == full { 0.0 } else { a0 };
    let d = a0 - full;
    let sol = format!("{}{}e^{{-{}t}}", num(full), plus(d), num(k));
    let value = full + d * (-k * t1).exp();
    let mut b = Build::new("Salt in a mixing tank");
    b.text(format!(
        "A tank holds {} L of water with {} kg of salt dissolved. Brine with {} kg of salt per litre flows in at {} L/min, and the well-mixed water flows out at the same rate. Let $A(t)$ be the salt (kg) in the tank after $t$ minutes.",
        num(vol), num(a0), num(c), num(rate)
    ));
    let eq = format!(
        "A'={}-\\frac{{{}}}{{{}}}A",
        num(rate * c),
        num(rate),
        num(vol)
    );
    let mut e = eqs(&[eq.clone()], &["A"], &["t"], &[]);
    e.range = (0.1, 2.0);
    b.part_equations(
        "Set up",
        "Write the equation for $A(t)$: rate in minus rate out.",
        e,
    );
    b.part_function(
        "Solve",
        format!("Solve it with $A(0)={}$.", num(a0)),
        "A(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("How much salt is in the tank after {} minutes?", num(t1)),
        &format!("A({})=", num(t1)),
        format!("{}{}e^{{-{}}}", num(full), plus(d), num(k * t1)),
        value,
    );
    b.hint("Salt comes in at (concentration in) × (flow in) kg/min.")
        .hint(format!(
            "It leaves at $\\frac{{A}}{{{}}}$ kg per litre times {} L/min.",
            num(vol),
            num(rate)
        ))
        .idea("Track the amount of salt $A$, not the concentration. Salt flows in at (concentration in) × (flow rate) and flows out at (current concentration $\\frac{A}{V}$) × (flow rate). Because the outflow grows with $A$, the amount settles at the level where in and out balance: the tank's concentration matches the incoming one.")
        .heading("Part 1: set up the equation")
        .step("Rate in minus rate out.", eq)
        .why("The volume stays the same because flow in equals flow out, so the concentration leaving is $\\frac{A}{V}$ with a fixed $V$.")
        .heading("Part 2: solve it")
        .step(
            "Linear, first order: it settles at $A=cV$.",
            format!("A={}+Ce^{{-{}t}}", num(full), num(k)),
        )
        .why(format!("Setting $A'=0$: rate in = rate out at $A=cV={}$. The difference from that decays like $e^{{-rt/V}}$.", num(full)))
        .step(format!("$A(0)={}$.", num(a0)), format!("A(t)={sol}"))
        .why("At $t=0$ the exponential is $1$, which fixes the constant.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("A\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Sense check: the amount moves from its starting value towards the balance level and stays between them.",
            format!("A\\to {}\\text{{ kg as }}t\\to\\infty", num(full)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "X'\\left({{t}}\\right)-{}+{}X\\left({{t}}\\right)",
            num(rate * c),
            num(k)
        ),
    );
    b.motion = Some(motion_of(
        "tanks",
        vec![1.0, full.max(a0) * 1.2],
        &["A"],
        &|t| vec![full + d * (-k * t).exp()],
        4.0 / k,
    ));
    b.done_parts()
}

fn sho(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[0.5, 1.0, 2.0, 4.0]);
    let w: f64 = r.pick(&[1.0, 2.0, 3.0, 4.0]);
    let k = m * w * w;
    let x0: f64 = r.pick(&[0.1, 0.2, 0.3, 0.5]);
    let v0: f64 = r.pick(&[0.0, 0.4, -0.6, 1.2]);
    let t1: f64 = r.pick(&[0.5, 1.0, 1.5, 2.0]);
    let bv = v0 / w;
    let ws = num(w);
    let mut sol = trig(&num(x0), "cos", &ws);
    if bv != 0.0 {
        let c = if bv < 0.0 {
            format!("-\\frac{{{}}}{{{}}}", num(-v0), ws)
        } else {
            format!("+\\frac{{{}}}{{{}}}", num(v0), ws)
        };
        sol.push_str(&trig(&c, "sin", &ws));
    }
    let value = x0 * (w * t1).cos() + bv * (w * t1).sin();
    let wt = num(w * t1);
    let mut ans = format!("{}\\cos\\left({wt}\\right)", num(x0));
    if bv != 0.0 {
        ans.push_str(&format!(
            "{}\\frac{{{}}}{{{}}}\\sin\\left({wt}\\right)",
            if bv < 0.0 { "-" } else { "+" },
            num(v0.abs()),
            ws
        ));
    }
    let mut b = Build::new("Block on a spring");
    b.text(format!(
        "A {} kg block on a frictionless floor is joined to a wall by a spring with $k={}$ N/m. It starts {} m from equilibrium (stretched) with velocity {} m/s. Let $x(t)$ be its displacement from equilibrium (m).",
        num(m), num(k), num(x0), num(v0)
    ));
    let eq = format!("{}x''=-{}x", num(m), num(k));
    b.part_equations(
        "Set up",
        "Write Newton's second law for $x(t)$.",
        eqs(&[eq.clone()], &["x"], &["t"], &[("m", m), ("k", k)]),
    );
    b.part_function(
        "Solve",
        "Solve it with the starting conditions.",
        "x(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find $x({})$.", num(t1)),
        &format!("x({})=", num(t1)),
        ans,
        value,
    );
    b.hint("The spring pulls back with force $-kx$.")
        .hint(format!(
            "$\\omega=\\sqrt{{k/m}}={}$, so $x=A\\cos\\omega t+B\\sin\\omega t$.",
            ws
        ))
        .idea("A spring pulls back in proportion to the stretch, $F=-kx$, so the acceleration is always towards the middle and proportional to the distance from it. That's simple harmonic motion: $x''=-\\omega^{2}x$ with $\\omega=\\sqrt{k/m}$, solved by sines and cosines. The starting position sets the cosine part and the starting velocity sets the sine part.")
        .heading("Part 1: set up the equation")
        .step("Newton's second law: $mx''=-kx$.", eq)
        .why("The only horizontal force is the spring's, $-kx$; the minus sign means it always points back towards equilibrium.")
        .heading("Part 2: solve it")
        .step(
            "The characteristic roots are $\\pm i\\omega$.",
            format!("\\omega=\\sqrt{{\\frac{{{}}}{{{}}}}}={ws}", num(k), num(m)),
        )
        .why("$mr^{2}+k=0$ gives $r=\\pm i\\omega$; complex roots with no real part mean oscillation that never dies down.")
        .step(
            "$x(0)$ gives $A$; $x'(0)=B\\omega$ gives $B$.",
            format!("x(t)={sol}"),
        )
        .why("$x=A\\cos\\omega t+B\\sin\\omega t$: at $t=0$ only $A$ survives; differentiating, only $B\\omega$ survives.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("x\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Energy check: the swing never goes further than the amplitude $\\sqrt{x_0^{2}+(v_0/\\omega)^{2}}$.",
            format!("\\left|x\\right|\\le {}", dec((x0 * x0 + bv * bv).sqrt())),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X''\\left({{t}}\\right)+{}X\\left({{t}}\\right)",
            num(m),
            num(k)
        ),
    );
    let (rows, want) = with(&defs, "X'\\left(0\\right)", v0);
    b.checks(rows, want);
    b.scene = Some(spring_scene(m, k, 1));
    b.motion = Some(motion_of(
        "springs",
        vec![1.0, 0.0],
        &["x"],
        &|t| vec![x0 * (w * t).cos() + bv * (w * t).sin()],
        4.0 * std::f64::consts::TAU / w,
    ));
    b.done_parts()
}

// ---- Medium -----------------------------------------------------------------

fn damped(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[1.0, 2.0]);
    let g: f64 = r.pick(&[0.5, 1.0, 1.5]);
    let w: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let c = 2.0 * m * g;
    let k = m * (g * g + w * w);
    let x0: f64 = r.pick(&[0.2, 0.4, 0.5]);
    let t1: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let ws = num(w);
    let bcoef = if w == 1.0 {
        num(g * x0)
    } else {
        format!("\\frac{{{}}}{{{ws}}}", num(g * x0))
    };
    let sol = format!(
        "e^{{-{}t}}\\left({}+{}\\right)",
        num(g),
        trig(&num(x0), "cos", &ws),
        trig(&bcoef, "sin", &ws)
    );
    let x = |t: f64| (-g * t).exp() * (x0 * (w * t).cos() + g * x0 / w * (w * t).sin());
    let value = x(t1);
    let mut b = Build::new("Damped spring");
    b.text(format!(
        "A {} kg mass on a spring ($k={}$ N/m) moves through oil that pulls back with force $-{}v$ N. It is pulled {} m from equilibrium and let go from rest. Let $x(t)$ be its displacement (m).",
        num(m), num(k), num(c), num(x0)
    ));
    let eq = format!("{}x''+{}x'+{}x=0", num(m), num(c), num(k));
    b.part_equations(
        "Set up",
        "Write the equation of motion.",
        eqs(
            &[eq.clone()],
            &["x"],
            &["t"],
            &[("m", m), ("k", k), ("c", c), ("b", c)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve it with $x(0)$ and $x'(0)=0$.",
        "x(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find $x({})$.", num(t1)),
        &format!("x({})=", num(t1)),
        format!(
            "e^{{-{}}}\\left({}\\cos\\left({}\\right)+{}\\sin\\left({}\\right)\\right)",
            num(g * t1),
            num(x0),
            num(w * t1),
            bcoef,
            num(w * t1)
        ),
        value,
    );
    b.hint("Spring force $-kx$, damping $-cx'$.")
        .hint(format!(
            "The characteristic roots are $-{}\\pm {}i$: underdamped.",
            num(g),
            ws
        ))
        .idea("Add a damping force $-cx'$ that opposes the motion. The characteristic equation $mr^{2}+cr+k=0$ now has complex roots with a negative real part $-\\gamma$: the block still oscillates, at a slightly lower frequency, but the swings shrink inside the envelope $e^{-\\gamma t}$.")
        .heading("Part 1: set up the equation")
        .step("Newton's second law.", eq)
        .why("Two forces: the spring's $-kx$ and the damper's $-cx'$, which is proportional to the speed and always against it.")
        .heading("Part 2: solve it")
        .step(
            "Characteristic equation.",
            format!(
                "{}r^{{2}}+{}r+{}=0\\Rightarrow r=-{}\\pm {}i",
                num(m),
                num(c),
                num(k),
                num(g),
                ws
            ),
        )
        .why(format!("The discriminant $c^{{2}}-4mk$ is negative (underdamped), so $r=-\\gamma\\pm\\omega i$ with $\\gamma=\\frac{{c}}{{2m}}={}$.", num(g)))
        .step(
            "$x(0)$ gives $A$; $x'(0)=0$ gives $-\\gamma A+\\omega B=0$.",
            format!("x(t)={sol}"),
        )
        .why("The product rule on $e^{-\\gamma t}(A\\cos\\omega t+B\\sin\\omega t)$ at $t=0$ gives $-\\gamma A+\\omega B$; released from rest, that is $0$.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("x\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Sense check: the size stays inside the decaying envelope.",
            format!("\\left|x\\right|\\le {}e^{{-{}t}}\\sqrt{{1+\\left(\\frac{{{}}}{{{}}}\\right)^{{2}}}}", num(x0), num(g), num(g), num(w)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X''\\left({{t}}\\right)+{}X'\\left({{t}}\\right)+{}X\\left({{t}}\\right)",
            num(m),
            num(c),
            num(k)
        ),
    );
    let (rows, want) = with(&defs, "X'\\left(0\\right)", 0.0);
    b.checks(rows, want);
    b.scene = Some(spring_scene(m, k, 1));
    b.motion = Some(motion_of(
        "springs",
        vec![1.0, 0.0],
        &["x"],
        &|t| vec![x(t)],
        4.0 / g,
    ));
    b.done_parts()
}

fn driven(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[1.0, 2.0]);
    let w: f64 = r.pick(&[2.0, 3.0, 4.0]);
    let big = loop {
        let o: f64 = r.pick(&[1.0, 2.0, 3.0, 5.0]);
        if o != w {
            break o;
        }
    };
    let f0: f64 = r.pick(&[2.0, 4.0, 6.0]);
    let k = m * w * w;
    let t1: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let amp = Q::new(f0 as i128, (m * (w * w - big * big)) as i128);
    let ws = num(w);
    let os = num(big);
    let sol = amp.times(&format!(
        "\\left(\\cos\\left({}\\right)-\\cos\\left({}\\right)\\right)",
        if big == 1.0 {
            "t".into()
        } else {
            format!("{os}t")
        },
        format!("{ws}t")
    ));
    let x = |t: f64| amp.f() * ((big * t).cos() - (w * t).cos());
    let value = x(t1);
    let mut b = Build::new("Driven spring");
    b.text(format!(
        "A {} kg mass on a spring ($k={}$ N/m, no friction) starts at rest at equilibrium. From $t=0$ a force ${}\\cos\\left({}\\right)$ N pushes it. Let $x(t)$ be its displacement (m).",
        num(m), num(k), num(f0), if big == 1.0 { "t".into() } else { format!("{os}t") }
    ));
    let eq = format!(
        "{}x''+{}x={}\\cos\\left({}\\right)",
        num(m),
        num(k),
        num(f0),
        if big == 1.0 {
            "t".into()
        } else {
            format!("{os}t")
        }
    );
    b.part_equations(
        "Set up",
        "Write the equation of motion.",
        eqs(&[eq.clone()], &["x"], &["t"], &[("m", m), ("k", k)]),
    );
    b.part_function(
        "Solve",
        "Solve it, starting from rest at $x=0$.",
        "x(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find $x({})$.", num(t1)),
        &format!("x({})=", num(t1)),
        amp.times(&format!(
            "\\left(\\cos\\left({}\\right)-\\cos\\left({}\\right)\\right)",
            num(big * t1),
            num(w * t1)
        )),
        value,
    );
    b.hint("Try a particular solution $A\\cos(\\Omega t)$ with the driving frequency $\\Omega$.")
        .hint(format!(
            "$A=\\frac{{F_0}}{{m(\\omega^2-\\Omega^2)}}$ with $\\omega={ws}$."
        ))
        .idea("A periodic push at frequency $\\Omega$ gives a steady response at the same frequency, $x_p=A\\cos\\Omega t$. Starting from rest, the natural oscillation at $\\omega$ is also excited, so the motion is the sum of the two. When $\\Omega$ is close to $\\omega$ that sum shows beats.")
        .heading("Part 1: set up the equation")
        .step("Newton's second law with the driving force.", eq)
        .why("The spring's force $-kx$ plus the external push $F_0\\cos\\Omega t$; there is no damping here.")
        .heading("Part 2: solve it")
        .step(
            "The particular solution.",
            format!(
                "x_p={}",
                amp.times(&format!(
                    "\\cos\\left({}\\right)",
                    if big == 1.0 {
                        "t".into()
                    } else {
                        format!("{os}t")
                    }
                ))
            ),
        )
        .why(format!("Put $A\\cos\\Omega t$ in: $(k-m\\Omega^{{2}})A=F_0$, so $A=\\frac{{F_0}}{{m(\\omega^{{2}}-\\Omega^{{2}})}}$. It grows as $\\Omega$ approaches $\\omega={ws}$."))
        .step(
            "Add $C_1\\cos\\omega t+C_2\\sin\\omega t$ and fit $x(0)=0$, $x'(0)=0$.",
            format!("x(t)={sol}"),
        )
        .why("At $t=0$: $C_1+A=0$; the velocity is $0$ automatically for cosines, so $C_2=0$.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("x\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Both cosines start at $1$, so the difference starts at $0$, as it should for a start from rest.",
            "x\\left(0\\right)=0".to_string(),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X''\\left({{t}}\\right)+{}X\\left({{t}}\\right)-{}\\cos\\left({}\\cdot{{t}}\\right)",
            num(m),
            num(k),
            num(f0),
            os
        ),
    );
    b.scene = Some(spring_scene(m, k, 1));
    b.motion = Some(motion_of(
        "springs",
        vec![1.0, 0.0],
        &["x"],
        &|t| vec![x(t)],
        20.0,
    ));
    b.done_parts()
}

fn rlc(r: &mut Rng) -> Done {
    let l: f64 = r.pick(&[1.0, 2.0]);
    let g: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let w: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let res = 2.0 * l * g;
    let inv_c = l * (g * g + w * w);
    let q0: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let t1: f64 = r.pick(&[0.5, 1.0, 1.5]);
    let ws = num(w);
    let bcoef = if w == 1.0 {
        num(g * q0)
    } else {
        format!("\\frac{{{}}}{{{ws}}}", num(g * q0))
    };
    let sol = format!(
        "e^{{-{}t}}\\left({}+{}\\right)",
        num(g),
        trig(&num(q0), "cos", &ws),
        trig(&bcoef, "sin", &ws)
    );
    let amp = q0 * (g * g + w * w) / w;
    let value = -amp * (-g * t1).exp() * (w * t1).sin();
    let c_tex = format!("\\frac{{1}}{{{}}}", num(inv_c));
    let mut b = Build::new("Discharging an RLC circuit");
    b.text(format!(
        "A capacitor of ${c_tex}$ F holding {} C discharges through a {} H inductor and a {} Ω resistor in series, with no current at first. Let $q(t)$ be the charge on the capacitor (C).",
        num(q0), num(l), num(res)
    ));
    let eq = format!("{}q''+{}q'+{}q=0", num(l), num(res), num(inv_c));
    b.part_equations(
        "Set up",
        "Write the circuit's equation for $q(t)$.",
        eqs(
            &[eq.clone()],
            &["q"],
            &["t"],
            &[("L", l), ("R", res), ("C", 1.0 / inv_c)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve it.",
        "q(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find the current $I=q'$ at $t={}$ s.", num(t1)),
        &format!("I({})=", num(t1)),
        format!(
            "-\\frac{{{}}}{{{ws}}}e^{{-{}}}\\sin\\left({}\\right)",
            num(q0 * (g * g + w * w)),
            num(g * t1),
            num(w * t1)
        ),
        value,
    );
    b.hint("$Lq''+Rq'+\\frac{q}{C}=0$: like a damped spring, with $L$ for mass, $R$ for damping and $1/C$ for stiffness.")
        .hint(format!("The roots are $-{}\\pm {ws}i$.", num(g)))
        .idea("An RLC circuit obeys the same equation as a damped spring: inductance $L$ plays the mass, resistance $R$ the damping, and $\\frac{1}{C}$ the stiffness. With a small resistance the charge sloshes back and forth between the plates while the oscillation decays.")
        .heading("Part 1: set up the equation")
        .step("Kirchhoff's voltage law.", eq)
        .why("The voltages around the loop add to zero: $LI'+RI+\\frac{q}{C}=0$, and $I=q'$.")
        .heading("Part 2: solve it")
        .step("Characteristic roots.", format!("r=-{}\\pm {ws}i", num(g)))
        .why(format!("$Lr^{{2}}+Rr+\\frac{{1}}{{C}}=0$; the real part $-\\frac{{R}}{{2L}}=-{}$ sets the decay.", num(g)))
        .step("Fit $q(0)$ and $q'(0)=0$.", format!("q(t)={sol}"))
        .why("$q'(0)=I(0)=0$: no current flows at the moment the circuit is closed.")
        .heading("Part 3: the number")
        .step("Differentiate: the cosine terms cancel.", format!("I=-\\frac{{{}}}{{{ws}}}e^{{-{}t}}\\sin\\left({ws}t\\right)\\approx {}\\text{{ at }}t={}", num(q0 * (g * g + w * w)), num(g), dec(value), num(t1)))
        .verify(
            "The minus sign means current flows to discharge the capacitor, and $I(0)=0$ as required.",
            "I\\left(0\\right)=0".to_string(),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X''\\left({{t}}\\right)+{}X'\\left({{t}}\\right)+{}X\\left({{t}}\\right)",
            num(l),
            num(res),
            num(inv_c)
        ),
    );
    let (rows, want) = with(&defs, &format!("X'\\left({}\\right)", num(t1)), value);
    b.checks(rows, want);
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["q", "I"],
        &|t| {
            let e = (-g * t).exp();
            vec![
                e * (q0 * (w * t).cos() + g * q0 / w * (w * t).sin()),
                -amp * e * (w * t).sin(),
            ]
        },
        4.0 / g,
    ));
    b.done_parts()
}

fn pendulum(r: &mut Rng) -> Done {
    let (len, w) = r.pick(&[(2.45, 2.0), (0.8, 3.5), (0.2, 7.0), (9.8, 1.0)]);
    let th: f64 = r.pick(&[0.05, 0.1, 0.15]);
    let m: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let ws = num(w);
    let sol = trig(&num(th), "cos", &ws);
    let period = std::f64::consts::TAU / w;
    let mut b = Build::new("Small swings of a pendulum");
    b.text(format!(
        "A {} kg bob hangs on a light string {} m long ($g=9.8$ m/s²). It is pulled aside to ${}$ rad and released from rest. Let $\\theta(t)$ be the string's angle from the vertical.",
        num(m), num(len), num(th)
    ));
    let eq = format!("\\theta''=-\\frac{{9.8}}{{{}}}\\theta", num(len));
    b.part_equations(
        "Set up",
        "Write the equation for $\\theta(t)$, using $\\sin\\theta\\approx\\theta$ for small angles.",
        eqs(&[eq.clone()], &["\\theta"], &["t"], &[("g", G), ("L", len)]),
    );
    b.part_function(
        "Solve",
        "Solve it.",
        "\\theta(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        "Find the period of the swings, in seconds.",
        "T=",
        two_pi_over(w),
        period,
    );
    b.hint(
        "Along the arc, gravity's pull is $-mg\\sin\\theta$ and the acceleration is $L\\theta''$.",
    )
    .hint(format!("$\\omega=\\sqrt{{g/L}}={ws}$."))
    .idea("Gravity's part along the arc is $-mg\\sin\\theta$, which pulls the bob back towards the bottom. For small swings $\\sin\\theta\\approx\\theta$, which turns the equation into simple harmonic motion with $\\omega=\\sqrt{g/L}$. The period $2\\pi\\sqrt{L/g}$ doesn't depend on the mass or on the (small) amplitude.")
    .heading("Part 1: set up the equation")
    .step(
        "Newton's second law along the arc, then $\\sin\\theta\\approx\\theta$.",
        eq,
    )
    .why("Along the arc $s=L\\theta$, so $mL\\theta''=-mg\\sin\\theta$; the mass cancels.")
    .heading("Part 2: solve it")
    .step(
        "Simple harmonic motion, released from rest.",
        format!("\\theta(t)={sol}"),
    )
    .why("Released from rest, so there is no sine term; the amplitude is the starting angle.")
    .heading("Part 3: the number")
    .step(
        "One swing there and back takes $2\\pi/\\omega$.",
        format!(
            "T=\\frac{{2\\pi}}{{{ws}}}={}\\approx {}",
            two_pi_over(w),
            dec(period)
        ),
    )
    .verify(
            "A longer pendulum swings more slowly: the period grows like $\\sqrt{L}$.",
            format!("T=2\\pi\\sqrt{{\\frac{{{}}}{{9.8}}}}\\approx {}", num(len), dec(period)),
        )
    .why("$\\cos(\\omega t)$ repeats when $\\omega t$ grows by $2\\pi$.");
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "X''\\left({{t}}\\right)+\\frac{{9.8}}{{{}}}X\\left({{t}}\\right)",
            num(len)
        ),
    );
    b.scene = Some(pendulum_scene(m, len, th.to_degrees()));
    b.motion = Some(motion_of(
        "pendulum",
        vec![len],
        &["\\theta"],
        &|t| vec![th * (w * t).cos()],
        3.0 * period,
    ));
    b.done_parts()
}

fn drag_fall(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[2.0, 5.0, 10.0]);
    let bb: f64 = r.pick(&[0.5, 1.0, 2.0, 4.0]);
    let t1: f64 = r.pick(&[2.0, 3.0, 5.0]);
    let k = bb / m;
    let vt = m * G / bb;
    let sol = format!("{}\\left(1-e^{{-{}t}}\\right)", num(vt), num(k));
    let dist = vt * (t1 - (1.0 - (-k * t1).exp()) / k);
    let mut b = Build::new("Falling with air resistance");
    b.text(format!(
        "A {} kg ball is dropped from rest. Air pushes back with force ${}v$ N, where $v$ is its speed (m/s). Take down as positive and $g=9.8$. Let $v(t)$ be its velocity.",
        num(m), num(bb)
    ));
    let eq = format!("{}v'={}-{}v", num(m), num(m * G), num(bb));
    b.part_equations(
        "Set up",
        "Write Newton's second law for $v(t)$.",
        eqs(
            &[eq.clone()],
            &["v"],
            &["t"],
            &[("m", m), ("g", G), ("b", bb)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve it with $v(0)=0$.",
        "v(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("How far has it fallen after {} s?", num(t1)),
        &format!("x({})=", num(t1)),
        format!(
            "{}\\left({}-\\frac{{1-e^{{-{}}}}}{{{}}}\\right)",
            num(vt),
            num(t1),
            num(k * t1),
            num(k)
        ),
        dist,
    );
    b.hint("Weight $mg$ down, drag $bv$ up.")
        .hint(format!(
            "The terminal velocity is $mg/b={}$ m/s; the distance is $\\int_0^t v\\,dt$.",
            num(vt)
        ))
        .idea("Air resistance proportional to speed means the faster it falls, the harder the air pushes back. The speed rises towards the terminal speed $v_T=\\frac{mg}{b}$, where drag balances weight. Velocity first, from a first-order linear equation, then integrate the velocity for the distance.")
        .heading("Part 1: set up the equation")
        .step("Newton's second law.", eq)
        .why("Down is positive: weight $mg$ down, drag $bv$ up.")
        .heading("Part 2: solve it")
        .step("Linear, first order, from rest.", format!("v(t)={sol}"))
        .why(format!("Setting $v'=0$ gives the terminal speed $\\frac{{mg}}{{b}}={}$; from rest, the speed approaches it like $1-e^{{-bt/m}}$.", num(vt)))
        .heading("Part 3: the distance")
        .step(
            "Integrate the velocity for the distance.",
            format!(
                "x(t)={}\\left(t-\\frac{{1-e^{{-{}t}}}}{{{}}}\\right)",
                num(vt),
                num(k),
                num(k)
            ),
        )
        .why("Distance is the area under the velocity curve; $x(0)=0$ fixes the constant.")
        .step(
            "Put in the time.",
            format!("x\\left({}\\right)\\approx {}", num(t1), dec(dist)),
        )
        .verify(
            "Sense check: it falls less far than with no air ($\\frac{1}{2}gt^{2}$) and less than at terminal speed the whole time.",
            format!("x<\\min\\left(\\frac{{1}}{{2}}\\cdot 9.8\\cdot{}^{{2}},\\ {}\\cdot{}\\right)", num(t1), num(vt), num(t1)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X'\\left({{t}}\\right)-{}+{}X\\left({{t}}\\right)",
            num(m),
            num(m * G),
            num(bb)
        ),
    );
    b.checks(
        with(
            &defs,
            &format!("\\int_{{0}}^{{{}}}X\\left(t\\right)dt", num(t1)),
            dist,
        )
        .0,
        dist,
    );
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["v"],
        &|t| vec![vt * (1.0 - (-k * t).exp())],
        4.0 / k,
    ));
    b.done_parts()
}

// ---- Hard -------------------------------------------------------------------

fn coupled2(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[1.0, 2.0]);
    let s: f64 = r.pick(&[1.0, 2.0]);
    let k = m * s * s;
    let a: f64 = r.pick(&[0.1, 0.2, 0.4]);
    let t1: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let half = num(a / 2.0);
    let w1 = if s == 1.0 {
        "t".to_string()
    } else {
        format!("{}t", num(s))
    };
    let w2 = if s == 1.0 {
        "\\sqrt{3}t".to_string()
    } else {
        format!("{}\\sqrt{{3}}t", num(s))
    };
    let x1 = format!("{half}\\left(\\cos\\left({w1}\\right)+\\cos\\left({w2}\\right)\\right)");
    let r3 = 3f64.sqrt();
    let x2v = |t: f64| a / 2.0 * ((s * t).cos() - (s * r3 * t).cos());
    let x1v = |t: f64| a / 2.0 * ((s * t).cos() + (s * r3 * t).cos());
    let value = x2v(t1);
    let mut b = Build::new("Two masses, three springs");
    b.text(format!(
        "Two {} kg blocks sit on a frictionless floor between two walls, joined wall–block–block–wall by three identical springs with $k={}$ N/m. Block 1 is pushed {} m to the right and both are let go from rest. Let $x_1(t)$ and $x_2(t)$ be their displacements from equilibrium (m, right positive).",
        num(m), num(k), num(a)
    ));
    let e1 = format!(
        "{}x_{{1}}''=-{}x_{{1}}+{}x_{{2}}",
        num(m),
        num(2.0 * k),
        num(k)
    );
    let e2 = format!(
        "{}x_{{2}}''={}x_{{1}}-{}x_{{2}}",
        num(m),
        num(k),
        num(2.0 * k)
    );
    b.part_equations(
        "Set up",
        "Write Newton's second law for each block.",
        eqs(
            &[e1.clone(), e2.clone()],
            &["x_{1}", "x_{2}"],
            &["t"],
            &[("m", m), ("k", k)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve for $x_1(t)$.",
        "x_{1}(t)=",
        expr(&["t"], x1.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find $x_2({})$.", num(t1)),
        &format!("x_{{2}}({})=", num(t1)),
        format!(
            "{half}\\left(\\cos\\left({}\\right)-\\cos\\left({}\\sqrt{{3}}\\right)\\right)",
            num(s * t1),
            num(s * t1)
        ),
        value,
    );
    b.hint("The middle spring stretches by $x_2-x_1$; the outer ones by $x_1$ and $-x_2$.")
        .hint("Add and subtract the equations: $x_1+x_2$ and $x_1-x_2$ each move at one frequency (the normal modes).")
        .idea("Each block feels its outer spring and the shared middle spring, so the two equations are coupled. Adding and subtracting them decouples them: $x_1+x_2$ (the blocks moving together, middle spring never stretched) swings at $\\omega=\\sqrt{k/m}$, and $x_1-x_2$ (moving opposite, middle spring working hard) at $\\sqrt{3k/m}$. These are the normal modes; any motion is a mix of them.")
        .heading("Part 1: set up the equations")
        .step("Forces on each block.", format!("{e1},\\ {e2}"))
        .why("The middle spring is stretched by $x_2-x_1$, so it pulls block 1 forward by $k(x_2-x_1)$ and block 2 back by the same amount.")
        .heading("Part 2: solve them")
        .step("Normal modes: in step ($\\omega=\\sqrt{k/m}$) and opposite ($\\omega=\\sqrt{3k/m}$).", format!("x_{{1}}+x_{{2}}={}\\cos\\left({w1}\\right),\\ x_{{1}}-x_{{2}}={}\\cos\\left({w2}\\right)", num(a), num(a)))
        .why("In step, the middle spring does nothing, so each block has only its outer spring: $\\omega^{2}=\\frac{k}{m}$. Opposite, the middle spring stretches twice as much, adding $2k$: $\\omega^{2}=\\frac{3k}{m}$.")
        .step("Half the sum and half the difference.", format!("x_{{1}}={x1}"))
        .why("$x_1=\\frac{(x_1+x_2)+(x_1-x_2)}{2}$ and $x_2=\\frac{(x_1+x_2)-(x_1-x_2)}{2}$.")
        .heading("Part 3: the number")
        .step("And $x_2$ at the time.", format!("x_{{2}}\\left({}\\right)\\approx {}", num(t1), dec(value)))
        .verify(
            "Only block 1 is pulled aside at the start, so $x_2(0)=\\frac{a}{2}(1-1)=0$. Energy then sloshes between the blocks (beats).",
            "x_{2}\\left(0\\right)=0".to_string(),
        );
    let defs = vec![
        format!("X\\left(t\\right)={x1}"),
        format!("Y\\left(t\\right)={half}\\left(\\cos\\left({w1}\\right)-\\cos\\left({w2}\\right)\\right)"),
    ];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X''\\left({{t}}\\right)+{}X\\left({{t}}\\right)-{}Y\\left({{t}}\\right)",
            num(m),
            num(2.0 * k),
            num(k)
        ),
    );
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}Y''\\left({{t}}\\right)-{}X\\left({{t}}\\right)+{}Y\\left({{t}}\\right)",
            num(m),
            num(k),
            num(2.0 * k)
        ),
    );
    b.checks(
        with(&defs, &format!("Y\\left({}\\right)", num(t1)), value).0,
        value,
    );
    b.scene = Some(spring_scene(m, k, 2));
    b.motion = Some(motion_of(
        "springs",
        vec![2.0, 1.0],
        &["x_{1}", "x_{2}"],
        &|t| vec![x1v(t), x2v(t)],
        30.0 / s,
    ));
    b.done_parts()
}

fn drag_projectile(r: &mut Rng) -> Done {
    let k: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let u: f64 = r.pick(&[10.0, 15.0, 20.0]);
    let w: f64 = r.pick(&[10.0, 15.0, 20.0]);
    let t1: f64 = r.pick(&[0.5, 1.0, 1.5]);
    let ks = num(k);
    let xsol = format!("{}\\left(1-e^{{-{ks}t}}\\right)", num(u / k));
    let big = (w + G / k) / k;
    let y = |t: f64| big * (1.0 - (-k * t).exp()) - G / k * t;
    let value = y(t1);
    let mut b = Build::new("Projectile with air resistance");
    b.text(format!(
        "A ball is thrown from the origin with velocity $({}, {})$ m/s. Air resistance is $-bv$ per unit mass with $b/m={ks}$ per second, acting on each component, and $g=9.8$. Let $x(t)$, $y(t)$ be its position (m).",
        num(u), num(w)
    ));
    let e1 = format!("x''=-{ks}x'");
    let e2 = format!("y''=-9.8-{ks}y'");
    b.part_equations(
        "Set up",
        "Write the equations of motion for $x$ and $y$.",
        eqs(
            &[e1.clone(), e2.clone()],
            &["x", "y"],
            &["t"],
            &[("g", G), ("k", k)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve for $x(t)$.",
        "x(t)=",
        expr(&["t"], xsol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find the height $y({})$.", num(t1)),
        &format!("y({})=", num(t1)),
        format!(
            "{}\\left(1-e^{{-{}}}\\right)-{}",
            num(big),
            num(k * t1),
            num(G / k * t1)
        ),
        value,
    );
    b.hint("Each component is a first-order equation in its velocity.")
        .hint(format!(
            "Vertically the velocity tends to $-g/k=-{}$ m/s.",
            num(G / k)
        ))
        .idea("With drag proportional to velocity, $\\vec F=-k m\\vec v$, the horizontal and vertical motions still separate, because each component of drag only depends on that component of velocity. Each direction is a first-order linear equation for its velocity: solve for the velocity, then integrate for the position.")
        .heading("Part 1: set up the equations")
        .step(
            "Newton's second law per component.",
            format!("{e1},\\ {e2}"),
        )
        .why("Per unit mass: horizontally only drag $-kx'$; vertically gravity $-g$ and drag $-ky'$.")
        .heading("Part 2: solve them")
        .step(
            format!("Horizontally: $x'={}e^{{-{ks}t}}$, then integrate.", num(u)),
            format!("x(t)={xsol}"),
        )
        .why("$x''=-kx'$ means the horizontal speed decays exponentially; it never quite stops, but the distance levels off at $\\frac{u}{k}$.")
        .step(
            format!(
                "Vertically: $y'=\\left({}+{}\\right)e^{{-{ks}t}}-{}$, then integrate.",
                num(w),
                num(G / k),
                num(G / k)
            ),
            format!(
                "y(t)={}\\left(1-e^{{-{ks}t}}\\right)-{}t",
                num(big),
                num(G / k)
            ),
        )
        .why("The vertical speed tends to the terminal value $-\\frac{g}{k}$ (falling). The constant is fixed by the launch speed.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("y\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "With no drag it would be at $wt-\\frac{1}{2}gt^{2}$; drag only takes height away, so the answer must be lower.",
            format!("y<{}\\cdot{}-4.9\\cdot{}^{{2}}={}", num(w), num(t1), num(t1), num(w * t1 - 4.9 * t1 * t1)),
        );
    let defs = vec![
        format!("X\\left(t\\right)={xsol}"),
        format!(
            "Y\\left(t\\right)={}\\left(1-e^{{-{ks}t}}\\right)-{}t",
            num(big),
            num(G / k)
        ),
    ];
    residual_checks(
        &mut b,
        &defs,
        &format!("X''\\left({{t}}\\right)+{ks}X'\\left({{t}}\\right)"),
    );
    residual_checks(
        &mut b,
        &defs,
        &format!("Y''\\left({{t}}\\right)+9.8+{ks}Y'\\left({{t}}\\right)"),
    );
    b.checks(with(&defs, "Y'\\left(0\\right)", w).0, w);
    let land = {
        let mut t = 0.01;
        while y(t) > 0.0 && t < 100.0 {
            t += 0.01;
        }
        t
    };
    b.motion = Some(motion_of(
        "path",
        vec![],
        &["x", "y"],
        &|t| vec![u / k * (1.0 - (-k * t).exp()), y(t).max(0.0)],
        land,
    ));
    b.done_parts()
}

fn terminal(r: &mut Rng) -> Done {
    let (m, vt) = r.pick(&[
        (1.0, 7.0),
        (2.0, 14.0),
        (5.0, 35.0),
        (0.5, 7.0),
        (4.0, 14.0),
    ]);
    let kk = m * G / (vt * vt);
    let t1: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let rate = G / vt;
    let sol = format!("{}\\tanh\\left({}t\\right)", num(vt), num(rate));
    let value = vt * (rate * t1).tanh();
    let mut b = Build::new("Falling with quadratic drag");
    b.text(format!(
        "A {} kg object falls from rest. Air pushes back with force ${}v^{{2}}$ N at speed $v$. Take down as positive, $g=9.8$. Let $v(t)$ be its velocity (m/s).",
        num(m), num(kk)
    ));
    let eq = format!("{}v'={}-{}v^{{2}}", num(m), num(m * G), num(kk));
    let mut e = eqs(
        &[eq.clone()],
        &["v"],
        &["t"],
        &[("m", m), ("g", G), ("k", kk)],
    );
    e.range = (0.1, 2.0);
    b.part_equations("Set up", "Write Newton's second law for $v(t)$.", e);
    b.part_function(
        "Solve",
        "Solve it with $v(0)=0$.",
        "v(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("Find its speed after {} s.", num(t1)),
        &format!("v({})=", num(t1)),
        format!("{}\\tanh\\left({}\\right)", num(vt), num(rate * t1)),
        value,
    );
    b.hint(format!(
        "Terminal velocity: $mg=kv^2$ gives $v_T={}$ m/s.",
        num(vt)
    ))
    .hint("Separate: $\\int\\frac{dv}{v_T^2-v^2}=\\int\\frac{g}{v_T^2}dt$, which gives artanh.")
    .idea("Quadratic drag $kv^{2}$ grows fast with speed, and the falling object approaches the terminal speed $v_T$ where drag equals weight. The equation $v'=g\\left(1-\\frac{v^{2}}{v_T^{2}}\\right)$ is separable, and partial fractions (or the artanh integral) give $v=v_T\\tanh\\frac{gt}{v_T}$.")
    .heading("Part 1: set up the equation")
    .step("Newton's second law.", eq)
    .why("Down is positive: weight $mg$ down, drag $kv^{2}$ up.")
    .heading("Part 2: solve it")
    .step(
        "Divide by $m$ and separate.",
        format!(
            "\\frac{{dv}}{{{}-v^{{2}}}}=\\frac{{9.8}}{{{}}}dt",
            num(vt * vt),
            num(vt * vt)
        ),
    )
    .why("Setting $v'=0$ gives $v_T^{2}=\\frac{mg}{k}$; dividing by $m$ writes the equation in terms of $v_T$.")
    .step(
        "Integrate: $\\frac{1}{v_T}\\operatorname{artanh}\\frac{v}{v_T}=\\frac{g}{v_T^2}t$.",
        format!("v(t)={sol}"),
    )
    .why("$\\int\\frac{dv}{v_T^{2}-v^{2}}=\\frac{1}{v_T}\\operatorname{artanh}\\frac{v}{v_T}$, and $v(0)=0$ means no constant.")
    .heading("Part 3: the number")
    .step(
        "Put in the time.",
        format!("v\\left({}\\right)\\approx {}", num(t1), dec(value)),
    )
    .verify(
            "Early on $\\tanh x\\approx x$, so $v\\approx gt$ like free fall; later $\\tanh\\to 1$, so $v\\to v_T$.",
            format!("v\\left({}\\right)<v_T={}", num(t1), num(vt)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X'\\left({{t}}\\right)-{}+{}X\\left({{t}}\\right)^{{2}}",
            num(m),
            num(m * G),
            num(kk)
        ),
    );
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["v"],
        &|t| vec![vt * (rate * t).tanh()],
        4.0 / rate,
    ));
    b.done_parts()
}

fn rocket(r: &mut Rng) -> Done {
    // The thrust must beat the weight at the start, or it never lifts off.
    let (m0, al, u) = loop {
        let m0: f64 = r.pick(&[100.0, 200.0, 500.0]);
        let al: f64 = r.pick(&[1.0, 2.0, 5.0]);
        let u: f64 = r.pick(&[1000.0, 2000.0, 2500.0]);
        if u * al > 1.5 * G * m0 {
            break (m0, al, u);
        }
    };
    let mut t1: f64 = r.pick(&[10.0, 20.0]);
    while al * t1 > 0.6 * m0 {
        t1 /= 2.0;
    }
    let left = m0 - al * t1;
    let value = u * (m0 / left).ln() - G * t1;
    let ratio = Q::new(m0 as i128, left as i128);
    let mut b = Build::new("Rocket burning fuel");
    b.text(format!(
        "A rocket of mass {} kg sits on the ground and fires straight up, burning {} kg of fuel per second, which leaves at {} m/s relative to the rocket. Its mass is $m(t)={}-{}t$. Take $g=9.8$ and let $v(t)$ be its speed (m/s).",
        num(m0), num(al), num(u), num(m0), if al == 1.0 { String::new() } else { num(al) }
    ));
    let mt = format!("\\left({}-{}\\right)", num(m0), times(al, "t"));
    let eq = format!("{mt}v'={}-9.8{mt}", num(u * al));
    let mut e = eqs(&[eq.clone()], &["v"], &["t"], &[("g", G), ("u", u)]);
    e.range = (0.1, 2.0);
    b.part_equations(
        "Set up",
        "Write the rocket equation (thrust minus weight) for $v(t)$.",
        e,
    );
    let sol = format!(
        "{}\\ln\\left(\\frac{{{}}}{{{}-{}}}\\right)-9.8t",
        num(u),
        num(m0),
        num(m0),
        times(al, "t")
    );
    b.part_function(
        "Solve",
        "Solve it with $v(0)=0$.",
        "v(t)=",
        expr(
            &["t"],
            sol.clone(),
            &[&[1.0], &[3.0], &[7.0], &[12.0], &[18.0]],
        ),
    );
    b.part_number(
        "Find",
        format!("Find its speed after {} s.", num(t1)),
        &format!("v({})=", num(t1)),
        format!(
            "{}\\ln\\left({}\\right)-{}",
            num(u),
            ratio.latex(),
            num(G * t1)
        ),
        value,
    );
    b.hint("Thrust is (burn rate) × (exhaust speed); weight is $m(t)g$.")
        .hint("Divide by $m(t)$: $v'=\\frac{u\\alpha}{m_0-\\alpha t}-g$, then integrate.")
        .idea("A rocket pushes exhaust backwards and the exhaust pushes it forwards: the thrust is (mass burnt per second) × (exhaust speed). Unlike a car, the rocket gets lighter as it burns, so the same thrust gives more and more acceleration. Dividing by the changing mass and integrating gives the rocket equation with a logarithm, minus the speed lost to gravity.")
        .heading("Part 1: set up the equation")
        .step("Thrust minus weight equals $m(t)v'$.", eq)
        .why("Newton's second law for the rocket body: thrust $u\\alpha$ up, weight $m(t)g$ down.")
        .heading("Part 2: solve it")
        .step(
            "Divide by $m(t)$ and integrate from 0.",
            format!("v(t)={sol}"),
        )
        .why("$\\int_0^{t}\\frac{u\\alpha}{m_0-\\alpha s}ds=u\\ln\\frac{m_0}{m_0-\\alpha t}$; the gravity part integrates to $gt$.")
        .heading("Part 3: the number")
        .step(
            "Put in the time.",
            format!("v\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .verify(
            "Lift-off check: the thrust beats the starting weight, so $v'(0)>0$.",
            format!("{}>9.8\\cdot{}", num(u * al), num(m0)),
        );
    let defs = vec![format!("X\\left(t\\right)={sol}")];
    for t in ["1", "5", "9"] {
        let mut rows = defs.clone();
        rows.push(format!(
            "\\left({}-{}\\cdot{t}\\right)X'\\left({t}\\right)-{}+9.8\\left({}-{}\\cdot{t}\\right)",
            num(m0),
            num(al),
            num(u * al),
            num(m0),
            num(al)
        ));
        b.checks(rows, 0.0);
    }
    b.motion = Some(motion_of(
        "plot",
        vec![],
        &["v"],
        &|t| vec![u * (m0 / (m0 - al * t)).ln() - G * t],
        (m0 * 0.6 / al).min(60.0),
    ));
    b.done_parts()
}

fn two_tanks(r: &mut Rng) -> Done {
    let rate: f64 = r.pick(&[5.0, 10.0]);
    let (v1, v2) = r.pick(&[
        (50.0, 100.0),
        (100.0, 50.0),
        (25.0, 50.0),
        (50.0, 25.0),
        (100.0, 200.0),
    ]);
    let a0: f64 = r.pick(&[10.0, 20.0, 30.0]);
    let t1: f64 = r.pick(&[5.0, 10.0]);
    let k1 = rate / v1;
    let k2 = rate / v2;
    let c = Q::new((rate * 1000.0) as i128, (v1 * 1000.0) as i128)
        / (Q::new((rate * 1000.0) as i128, (v2 * 1000.0) as i128)
            - Q::new((rate * 1000.0) as i128, (v1 * 1000.0) as i128));
    let coef = c * Q::int(a0 as i64);
    let sol = coef.times(&format!(
        "\\left(e^{{-{}t}}-e^{{-{}t}}\\right)",
        num(k1),
        num(k2)
    ));
    let a2 = |t: f64| coef.f() * ((-k1 * t).exp() - (-k2 * t).exp());
    let value = a2(t1);
    let tmax = (k1 / k2).ln() / (k1 - k2);
    let mut b = Build::new("Two tanks in a row");
    b.text(format!(
        "Tank 1 holds {} L of water with {} kg of salt; tank 2 holds {} L of fresh water. Fresh water flows into tank 1 at {} L/min, the mixture flows from tank 1 into tank 2 at {} L/min, and out of tank 2 at {} L/min. Let $A_1(t)$, $A_2(t)$ be the salt (kg) in each tank.",
        num(v1), num(a0), num(v2), num(rate), num(rate), num(rate)
    ));
    let e1 = format!("A_{{1}}'=-\\frac{{{}}}{{{}}}A_{{1}}", num(rate), num(v1));
    let e2 = format!(
        "A_{{2}}'=\\frac{{{}}}{{{}}}A_{{1}}-\\frac{{{}}}{{{}}}A_{{2}}",
        num(rate),
        num(v1),
        num(rate),
        num(v2)
    );
    let mut e = eqs(&[e1.clone(), e2.clone()], &["A_{1}", "A_{2}"], &["t"], &[]);
    e.range = (0.1, 2.0);
    b.part_equations("Set up", "Write the equations for $A_1$ and $A_2$.", e);
    b.part_function(
        "Solve",
        "Solve for $A_2(t)$.",
        "A_{2}(t)=",
        expr(&["t"], sol.clone(), &TS),
    );
    b.part_number(
        "Find",
        format!("How much salt is in tank 2 after {} min?", num(t1)),
        &format!("A_{{2}}({})=", num(t1)),
        coef.times(&format!(
            "\\left(e^{{-{}}}-e^{{-{}}}\\right)",
            num(k1 * t1),
            num(k2 * t1)
        )),
        value,
    );
    b.part_number(
        "Find",
        "When does tank 2 hold the most salt (minutes)?",
        "t=",
        format!(
            "\\frac{{\\ln\\left({}\\right)}}{{{}}}",
            Q::new((k1 * 1000.0).round() as i128, (k2 * 1000.0).round() as i128).latex(),
            num(k1 - k2)
        ),
        tmax,
    );
    b.hint("Each tank: rate in minus rate out; what leaves tank 1 goes into tank 2.")
        .hint("Solve for $A_1$ first, then $A_2$ is first-order linear with $A_1$ as its input.")
        .idea("Tank 1 receives clean water, so its salt simply drains away exponentially. Everything that leaves tank 1 flows into tank 2, so tank 1's solution is tank 2's input. Tank 2 first fills with salt, then drains: its amount rises, peaks where in = out, and falls.")
        .heading("Part 1: set up the equations")
        .step("Rates in and out.", format!("{e1},\\ {e2}"))
        .why("Each outflow carries (amount ÷ volume) × flow rate; tank 1's outflow appears with a plus sign in tank 2's equation.")
        .heading("Part 2: solve them")
        .step(
            "Tank 1 just drains.",
            format!("A_{{1}}={}e^{{-{}t}}", num(a0), num(k1)),
        )
        .why("Its equation doesn't involve $A_2$, so solve it on its own.")
        .step(
            "Tank 2, with an integrating factor and $A_2(0)=0$.",
            format!("A_{{2}}(t)={sol}"),
        )
        .why("$A_2'+k_2A_2=k_1A_1(t)$ is linear with an exponential input, so $A_2$ is a difference of two exponentials, starting at $0$.")
        .heading("Part 3: the number")
        .step(
            format!("$A_2$ is largest where $A_2'=0$: $k_1e^{{-k_1t}}=k_2e^{{-k_2t}}$."),
            format!("t=\\frac{{\\ln(k_1/k_2)}}{{k_1-k_2}}\\approx {}", dec(tmax)),
        )
        .verify(
            "At the peak, salt enters tank 2 exactly as fast as it leaves, so $A_2'=0$ there.",
            format!("t_{{max}}=\\frac{{\\ln\\left(k_1/k_2\\right)}}{{k_1-k_2}}\\approx {}", dec(tmax)),
        );
    let defs = vec![
        format!("X\\left(t\\right)={}e^{{-{}t}}", num(a0), num(k1)),
        format!("Y\\left(t\\right)={sol}"),
    ];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "Y'\\left({{t}}\\right)-{}X\\left({{t}}\\right)+{}Y\\left({{t}}\\right)",
            num(k1),
            num(k2)
        ),
    );
    b.checks(with(&defs, "Y\\left(0\\right)", 0.0).0, 0.0);
    b.checks(with(&defs, &format!("Y'\\left({tmax}\\right)"), 0.0).0, 0.0);
    b.motion = Some(motion_of(
        "tanks",
        vec![2.0, a0],
        &["A_{1}", "A_{2}"],
        &|t| vec![a0 * (-k1 * t).exp(), a2(t)],
        6.0 / k1.min(k2),
    ));
    b.done_parts()
}

/// The complete elliptic integral K(k) (modulus k), by the AGM.
pub(super) fn ellip_k(k: f64) -> f64 {
    let (mut a, mut b) = (1.0f64, (1.0 - k * k).sqrt());
    for _ in 0..40 {
        let (a2, b2) = ((a + b) / 2.0, (a * b).sqrt());
        a = a2;
        b = b2;
    }
    std::f64::consts::PI / (2.0 * a)
}

fn pendulum_large(r: &mut Rng) -> Done {
    let len: f64 = r.pick(&[0.5, 1.0, 2.0, 2.45]);
    let deg: f64 = r.pick(&[60.0, 90.0, 120.0, 150.0]);
    let th0 = (deg as f64).to_radians();
    let w = (G / len).sqrt();
    let period = 4.0 / w * ellip_k((th0 / 2.0).sin());
    let small = std::f64::consts::TAU / w;
    let mut b = Build::new("A pendulum swinging high");
    b.text(format!(
        "A pendulum {} m long ($g=9.8$) is released from rest at {}° from the vertical. Let $\\theta(t)$ be its angle (rad). The swings are too big for $\\sin\\theta\\approx\\theta$.",
        num(len), num(deg)
    ));
    let eq = format!(
        "\\theta''=-\\frac{{9.8}}{{{}}}\\sin\\left(\\theta\\right)",
        num(len)
    );
    b.part_equations(
        "Set up",
        "Write the full equation for $\\theta(t)$.",
        eqs(&[eq.clone()], &["\\theta"], &["t"], &[("g", G), ("L", len)]),
    );
    b.part_number(
        "Find",
        "Find the period, in seconds, to 4 decimal places (numerically, or with an elliptic integral).",
        "T=",
        dec(period),
        (period * 1e4).round() / 1e4,
    );
    b.hint("Energy: $\\frac{1}{2}L\\theta'^2=g(\\cos\\theta-\\cos\\theta_0)$ gives $\\theta'$ at each angle.")
        .hint("A quarter period is $\\int_0^{\\theta_0}\\frac{d\\theta}{\\theta'}$, or $T=4\\sqrt{L/g}\\,K(\\sin\\frac{\\theta_0}{2})$.")
        .idea("For big swings $\\sin\\theta\\approx\\theta$ is no longer good, and the equation has no solution in elementary functions. But energy is conserved, which gives the angular speed at every angle. The time for a quarter swing is then $\\int\\frac{d\\theta}{\\theta'}$, which a substitution turns into the complete elliptic integral $K$. High swings take longer than the small-angle formula says.")
        .heading("Part 1: set up the equation")
        .step("Newton's second law along the arc.", eq)
        .why("Gravity's part along the arc is $-mg\\sin\\theta$; with $s=L\\theta$ the mass cancels.")
        .heading("Part 2: solve it")
        .step("Energy gives the speed at each angle.", format!("\\theta'^{{2}}=\\frac{{2\\cdot 9.8}}{{{}}}\\left(\\cos\\theta-\\cos\\theta_{{0}}\\right)", num(len)))
        .why("Kinetic energy gained equals the drop in height $L(\\cos\\theta-\\cos\\theta_0)$ times $mg$; it starts from rest at $\\theta_0$.")
        .step("The period is four quarter-swings; with $\\sin\\frac{\\theta}{2}=k\\sin\\phi$, $k=\\sin\\frac{\\theta_0}{2}$, it becomes an elliptic integral.", format!("T=4\\sqrt{{\\frac{{{}}}{{9.8}}}}K\\left({}\\right)\\approx {}", num(len), dec((th0 / 2.0).sin()), dec(period)))
        .why("The substitution removes the square-root blow-up at the turning point, leaving $K(k)=\\int_0^{\\pi/2}\\frac{d\\phi}{\\sqrt{1-k^{2}\\sin^{2}\\phi}}$.")
        .heading("Part 3: compare")
        .step("Compare: small swings would take", format!("2\\pi\\sqrt{{\\frac{{{}}}{{9.8}}}}\\approx {}", num(len), dec(small)))
        .verify(
            "The large-swing period is longer than $2\\pi\\sqrt{L/g}$, because near the top the bob moves slowly.",
            format!("{}>{}", dec(period), dec(small)),
        );
    b.motion = Some(motion(
        "pendulum",
        vec![len],
        &["\\theta"],
        &|_, y| vec![y[1], -w * w * y[0].sin()],
        &[th0, 0.0],
        3.0 * period,
        &[0],
    ));
    b.done_parts()
}

fn resonance(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[1.0, 2.0]);
    let k = m * r.pick::<f64>(&[4.0, 9.0, 16.0, 25.0]);
    let c: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let f0: f64 = r.pick(&[1.0, 2.0, 5.0]);
    let om: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let a = f0 / ((k - m * om * om).powi(2) + (c * om).powi(2)).sqrt();
    let inside = (k - m * om * om).powi(2) + (c * om).powi(2);
    let wr2 = k / m - c * c / (2.0 * m * m);
    let mut b = Build::new("Resonance of a damped spring");
    b.text(format!(
        "A {} kg mass on a spring ($k={}$ N/m) with damping force $-{}v$ N is pushed by ${}\\cos(\\Omega t)$ N. Let $x(t)$ be its displacement (m).",
        num(m), num(k), num(c), num(f0)
    ));
    let eq = format!(
        "{}x''+{}x'+{}x={}\\cos\\left(\\Omega t\\right)",
        num(m),
        num(c),
        num(k),
        num(f0)
    );
    let mut e = eqs(
        &[eq.clone()],
        &["x"],
        &["t"],
        &[("m", m), ("k", k), ("c", c), ("b", c), ("F", f0)],
    );
    e.consts.push(("\\Omega".into(), 1.3));
    b.part_equations(
        "Set up",
        "Write the equation of motion (with $\\Omega$ as a letter).",
        e,
    );
    b.part_number(
        "Find",
        format!(
            "Once the start has died away, find the amplitude of the swings when $\\Omega={}$.",
            num(om)
        ),
        "A=",
        format!("\\frac{{{}}}{{\\sqrt{{{}}}}}", num(f0), num(inside)),
        a,
    );
    b.part_number(
        "Find",
        "Which driving frequency $\\Omega$ gives the largest amplitude?",
        "\\Omega=",
        format!("\\sqrt{{{}}}", num(wr2)),
        wr2.sqrt(),
    );
    b.hint("The steady state is $x_p=A\\cos(\\Omega t-\\delta)$.")
        .hint("Put $x_p$ in: $A=\\frac{F_0}{\\sqrt{(k-m\\Omega^2)^2+(c\\Omega)^2}}$; maximise it by minimising the root.")
        .idea("Driven at frequency $\\Omega$, a damped spring settles into a steady oscillation at that frequency, whatever the start. Its amplitude depends on how close $\\Omega$ is to the natural frequency: the spring term $k-m\\Omega^{2}$ nearly cancels there, so only damping limits the response. That peak is resonance.")
        .heading("Part 1: set up the equation")
        .step("Newton's second law.", eq)
        .why("Spring $-kx$, damping $-cx'$, and the periodic push $F_0\\cos\\Omega t$.")
        .heading("Part 2: the amplitude")
        .step("Steady-state amplitude.", format!("A=\\frac{{{}}}{{\\sqrt{{\\left({}-{}\\Omega^{{2}}\\right)^{{2}}+\\left({}\\Omega\\right)^{{2}}}}}}", num(f0), num(k), num(m), num(c)))
        .why("Put $x_p=A\\cos(\\Omega t-\\delta)$ in: the cosine and sine parts give $(k-m\\Omega^{2})$ and $c\\Omega$, which add like the sides of a right triangle.")
        .step(format!("At $\\Omega={}$.", num(om)), format!("A=\\frac{{{}}}{{\\sqrt{{{}}}}}\\approx {}", num(f0), num(inside), dec(a)))
        .heading("Part 3: the peak")
        .step("The root is smallest where its derivative in $\\Omega^2$ is 0.", format!("\\Omega^{{2}}=\\frac{{k}}{{m}}-\\frac{{c^{{2}}}}{{2m^{{2}}}}={}", num(wr2)))
        .verify(
            "With no damping the peak would be at the natural frequency $\\frac{k}{m}$; damping moves it a little lower.",
            format!("\\Omega^{{2}}={}<\\frac{{k}}{{m}}={}", num(wr2), num(k / m)),
        )
        .why("Write the square as a quadratic in $\\Omega^{2}$ and find its vertex. Damping shifts the peak slightly below $\\sqrt{k/m}$.");
    let wd = om;
    let ph = (c * wd).atan2(k - m * wd * wd);
    b.motion = Some(motion(
        "springs",
        vec![1.0, 0.0],
        &["x"],
        &|t, y| vec![y[1], (f0 * (wd * t).cos() - c * y[1] - k * y[0]) / m],
        &[0.0, 0.0],
        30.0,
        &[0],
    ));
    let _ = ph;
    b.done_parts()
}

fn orbit(r: &mut Rng) -> Done {
    let f: f64 = r.pick(&[0.8, 0.9, 1.1, 1.2]);
    let gm = 4.0 * std::f64::consts::PI.powi(2);
    let a = 1.0 / (2.0 - f * f);
    let period = a.powf(1.5);
    let other = 2.0 * a - 1.0;
    let mut b = Build::new("A planet's orbit");
    b.text(format!(
        "In units of AU and years, the Sun's pull gives $GM=4\\pi^{{2}}$. A planet starts at $(1,0)$ with velocity $(0,{}\\cdot2\\pi)$ AU/year. Let $(x(t), y(t))$ be its position.",
        num(f)
    ));
    let r3 = "\\left(x^{2}+y^{2}\\right)^{\\frac{3}{2}}";
    let e1 = format!("x''=-\\frac{{4\\pi^{{2}}x}}{{{r3}}}");
    let e2 = format!("y''=-\\frac{{4\\pi^{{2}}y}}{{{r3}}}");
    let mut e = eqs(&[e1.clone(), e2.clone()], &["x", "y"], &["t"], &[]);
    e.range = (0.3, 1.5);
    b.part_equations(
        "Set up",
        "Write Newton's law of gravitation for $x$ and $y$.",
        e,
    );
    b.part_number(
        "Find",
        "Find its period, in years.",
        "T=",
        format!(
            "\\left(\\frac{{1}}{{{}}}\\right)^{{\\frac{{3}}{{2}}}}",
            num(2.0 - f * f)
        ),
        period,
    );
    b.part_number(
        "Find",
        format!(
            "Find its {} distance from the Sun (AU).",
            if f > 1.0 { "greatest" } else { "smallest" }
        ),
        "r=",
        format!("\\frac{{2}}{{{}}}-1", num(2.0 - f * f)),
        other,
    );
    b.hint("Energy per unit mass $\\frac{v^2}{2}-\\frac{GM}{r}=-\\frac{GM}{2a}$ gives the semi-major axis $a$.")
        .hint("Kepler's third law in these units: $T^2=a^3$. The start is one end of the ellipse; the other end is $2a-1$ away.")
        .idea("Gravity pulls towards the sun with strength $\\frac{GM}{r^{2}}$, and the orbit is an ellipse. Two conserved quantities do the work: energy fixes the semi-major axis $a$ (the vis-viva equation), and Kepler's third law then gives the period. In units of AU and years, $GM=4\\pi^{2}$ and $T^{2}=a^{3}$.")
        .heading("Part 1: set up the equations")
        .step("Gravity points to the origin with size $GM/r^2$.", format!("{e1},\\ {e2}"))
        .why("The force is $-\\frac{GM}{r^{2}}$ along $\\frac{\\vec r}{r}$, so each component is $-GM\\frac{x}{r^{3}}$.")
        .heading("Part 2: the orbit's size")
        .step("Vis-viva at the start: $v^2=GM\\left(\\frac{2}{r}-\\frac{1}{a}\\right)$.", format!("a=\\frac{{1}}{{2-{}}}={}", num(f * f), dec(a)))
        .why("At $r=1$ with speed $v=f\\cdot 2\\pi$, $v^{2}=4\\pi^{2}\\left(2-\\frac{1}{a}\\right)$ gives $\\frac{1}{a}=2-f^{2}$.")
        .step("Kepler's third law.", format!("T=a^{{\\frac{{3}}{{2}}}}\\approx {}", dec(period)))
        .why("$T^{2}=\\frac{4\\pi^{2}}{GM}a^{3}=a^{3}$ in these units.")
        .heading("Part 3: the other end")
        .step("The start is at one end of the major axis.", format!("r=2a-1\\approx {}", dec(other)))
        .verify(
            format!("Launched {} than circular speed, the planet is at its {} point, so the far end is {}.", if f > 1.0 { "faster" } else { "slower" }, if f > 1.0 { "closest" } else { "farthest" }, if f > 1.0 { "further out" } else { "further in" }),
            format!("r={}", dec(other)),
        );
    b.motion = Some(motion(
        "path",
        vec![1.0],
        &["x", "y"],
        &|_, s| {
            let r3 = (s[0] * s[0] + s[1] * s[1]).powf(1.5);
            vec![s[2], s[3], -gm * s[0] / r3, -gm * s[1] / r3]
        },
        &[1.0, 0.0, 0.0, f * std::f64::consts::TAU],
        period * 1.05,
        &[0, 1],
    ));
    b.done_parts()
}

fn predator_prey(r: &mut Rng) -> Done {
    let a: f64 = r.pick(&[1.0, 0.8, 1.2]);
    let bb: f64 = r.pick(&[0.5, 0.4]);
    let c: f64 = r.pick(&[0.75, 1.0, 0.6]);
    let d: f64 = r.pick(&[0.25, 0.2]);
    let x0: f64 = r.pick(&[2.0, 3.0, 5.0]);
    let y0: f64 = r.pick(&[1.0, 2.0]);
    let t1: f64 = r.pick(&[1.0, 2.0, 3.0]);
    let rhs =
        move |_: f64, s: &[f64]| vec![a * s[0] - bb * s[0] * s[1], -c * s[1] + d * s[0] * s[1]];
    let at = rk4_at(&rhs, &[x0, y0], 0.0, t1);
    let value = (at[0] * 1e4).round() / 1e4;
    let mut b = Build::new("Foxes and rabbits");
    b.text(format!(
        "Rabbits $x(t)$ and foxes $y(t)$ (thousands, $t$ in years): rabbits grow at rate {} per year on their own, and are eaten at rate ${}xy$; foxes die off at rate {} on their own, and grow by ${}xy$. At the start there are {} thousand rabbits and {} thousand foxes.",
        num(a), num(bb), num(c), num(d), num(x0), num(y0)
    ));
    let e1 = format!("x'={}-{}xy", times(a, "x"), num(bb));
    let e2 = format!("y'=-{}+{}xy", times(c, "y"), num(d));
    let mut e = eqs(&[e1.clone(), e2.clone()], &["x", "y"], &["t"], &[]);
    e.range = (0.1, 2.0);
    b.part_equations("Set up", "Write the Lotka–Volterra equations.", e);
    b.part_number(
        "Find",
        "At the non-zero equilibrium, how many rabbits are there (thousands)?",
        "x=",
        Q::new((c * 100.0).round() as i128, (d * 100.0).round() as i128).latex(),
        c / d,
    );
    b.part_number(
        "Find",
        format!("Find $x({})$ numerically, to 4 decimal places.", num(t1)),
        &format!("x({})=", num(t1)),
        dec(value),
        value,
    );
    b.hint("Equilibrium: both rates are 0 with $x,y\\neq0$.")
        .hint("There is no formula for $x(t)$: step the system forward numerically (RK4, or an ODE row in the calculator).")
        .idea("In the Lotka-Volterra model rabbits $x$ grow on their own and are eaten when they meet foxes (the $xy$ term); foxes die out on their own and grow by eating. The equations have no formula solution, but they have an equilibrium where both stay constant, and the populations cycle around it. A number at a given time needs a numerical method.")
        .heading("Part 1: set up the equations")
        .step("The model.", format!("{e1},\\ {e2}"))
        .why("Meetings between rabbits and foxes happen at a rate proportional to $xy$: that term takes rabbits away and adds foxes.")
        .heading("Part 2: the equilibrium")
        .step("$y'=0$ with $y\\ne0$ gives $x=c/d$; $x'=0$ gives $y=a/b$.", format!("\\left(x,y\\right)=\\left({},{}\\right)", num(c / d), num(a / bb)))
        .why("At the equilibrium both rates are $0$; the populations circle around this point.")
        .heading("Part 3: the number")
        .step("Numerically (RK4, small steps).", format!("x\\left({}\\right)\\approx {}", num(t1), dec(value)))
        .verify(
            "Conserved quantity check: $V=dx-c\\ln x+by-a\\ln y$ stays the same along the solution, which is why the orbits are closed loops.",
            format!("x\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .why("RK4 takes four slope samples per step and combines them; with small steps it is very accurate for smooth equations like these.");
    b.motion = Some(motion(
        "plot",
        vec![],
        &["x", "y"],
        &rhs,
        &[x0, y0],
        20.0,
        &[0, 1],
    ));
    b.done_parts()
}

// ---- Expert -----------------------------------------------------------------

fn coupled3(r: &mut Rng) -> Done {
    let m: f64 = r.pick(&[1.0, 2.0]);
    let s: f64 = r.pick(&[1.0, 2.0]);
    let k = m * s * s;
    let a: f64 = r.pick(&[0.2, 0.4]);
    let t1: f64 = r.pick(&[1.0, 2.0]);
    let r2 = 2f64.sqrt();
    let w = [s * (2.0 - r2).sqrt(), s * r2, s * (2.0 + r2).sqrt()];
    let sc = if s == 1.0 { String::new() } else { num(s) };
    let wl = [
        format!("{sc}\\sqrt{{2-\\sqrt{{2}}}}t"),
        format!("{sc}\\sqrt{{2}}t"),
        format!("{sc}\\sqrt{{2+\\sqrt{{2}}}}t"),
    ];
    let q = num(a / 4.0);
    let h = num(a / 2.0);
    let x1 = format!(
        "{q}\\cos\\left({}\\right)+{h}\\cos\\left({}\\right)+{q}\\cos\\left({}\\right)",
        wl[0], wl[1], wl[2]
    );
    let x3 = format!(
        "{q}\\cos\\left({}\\right)-{h}\\cos\\left({}\\right)+{q}\\cos\\left({}\\right)",
        wl[0], wl[1], wl[2]
    );
    let x3v = |t: f64| {
        a / 4.0 * (w[0] * t).cos() - a / 2.0 * (w[1] * t).cos() + a / 4.0 * (w[2] * t).cos()
    };
    let value = x3v(t1);
    let mut b = Build::new("Three masses, four springs");
    b.text(format!(
        "Three {} kg blocks sit in a row between two walls on a frictionless floor, joined by four identical springs ($k={}$ N/m): wall, block 1, block 2, block 3, wall. Block 1 is pushed {} m right and all are let go from rest. Let $x_1, x_2, x_3$ be their displacements (m).",
        num(m), num(k), num(a)
    ));
    let e = [
        format!(
            "{}x_{{1}}''=-{}x_{{1}}+{}x_{{2}}",
            num(m),
            num(2.0 * k),
            num(k)
        ),
        format!(
            "{}x_{{2}}''={}x_{{1}}-{}x_{{2}}+{}x_{{3}}",
            num(m),
            num(k),
            num(2.0 * k),
            num(k)
        ),
        format!(
            "{}x_{{3}}''={}x_{{2}}-{}x_{{3}}",
            num(m),
            num(k),
            num(2.0 * k)
        ),
    ];
    b.part_equations(
        "Set up",
        "Write Newton's second law for each block.",
        eqs(
            &e,
            &["x_{1}", "x_{2}", "x_{3}"],
            &["t"],
            &[("m", m), ("k", k)],
        ),
    );
    b.part_function(
        "Solve",
        "Solve for $x_1(t)$.",
        "x_{1}(t)=",
        expr(&["t"], x1.clone(), &TS),
    );
    let ans = format!(
        "{q}\\cos\\left({}\\right)-{h}\\cos\\left({}\\right)+{q}\\cos\\left({}\\right)",
        format!("{}\\cdot{}", wl[0].strip_suffix('t').unwrap(), num(t1)),
        format!("{}\\cdot{}", wl[1].strip_suffix('t').unwrap(), num(t1)),
        format!("{}\\cdot{}", wl[2].strip_suffix('t').unwrap(), num(t1))
    );
    b.part_number(
        "Find",
        format!("Find $x_3({})$.", num(t1)),
        &format!("x_{{3}}({})=", num(t1)),
        ans,
        value,
    );
    b.hint("The matrix of the system is $\\frac{k}{m}$ times $\\begin{pmatrix}-2&1&0\\\\1&-2&1\\\\0&1&-2\\end{pmatrix}$.")
        .hint("Its eigenvalues are $-(2-\\sqrt2)$, $-2$, $-(2+\\sqrt2)$ with eigenvectors $(1,\\sqrt2,1)$, $(1,0,-1)$, $(1,-\\sqrt2,1)$.")
        .idea("Three equal masses joined by four equal springs have three normal modes: shapes that move in step at a single frequency. They come from the eigenvectors of the stiffness matrix: $(1,\\sqrt2,1)$ all together (slowest), $(1,0,-1)$ ends opposite with the middle still, and $(1,-\\sqrt2,1)$ alternating (fastest). Split the start into modes, let each swing at its own frequency, and add.")
        .heading("Part 1: set up the equations")
        .step("Newton's second law for each block.", e.join(",\\ "))
        .why("Each inner spring stretches by the difference of its neighbours' displacements; the outer springs by $x_1$ and $-x_3$.")
        .heading("Part 2: solve them")
        .step("Normal modes: $\\omega^2=\\frac{k}{m}(2-\\sqrt2),\\ 2\\frac{k}{m},\\ \\frac{k}{m}(2+\\sqrt2)$.", format!("\\omega={}\\sqrt{{2-\\sqrt{{2}}}},\\ {}\\sqrt{{2}},\\ {}\\sqrt{{2+\\sqrt{{2}}}}", sc, sc, sc))
        .why("The matrix is $\\frac{k}{m}\\begin{pmatrix}2&-1&0\\\\-1&2&-1\\\\0&-1&2\\end{pmatrix}$, with eigenvalues $2-\\sqrt2$, $2$, $2+\\sqrt2$.")
        .step("Write the start as a mix of the modes.", format!("\\left({},0,0\\right)=\\frac{{{}}}{{4}}\\left(1,\\sqrt{{2}},1\\right)+\\frac{{{}}}{{2}}\\left(1,0,-1\\right)+\\frac{{{}}}{{4}}\\left(1,-\\sqrt{{2}},1\\right)", num(a), num(a), num(a), num(a)))
        .why("The modes are orthogonal, so each weight is (start · mode) ÷ (mode · mode).")
        .step("Each mode swings at its own frequency.", format!("x_{{1}}={x1},\\ x_{{3}}={x3}"))
        .heading("Part 3: the number")
        .step("Put in the time.", format!("x_{{3}}\\left({}\\right)\\approx {}", num(t1), dec(value)))
        .verify(
            "At $t=0$ every cosine is $1$, so $x_3(0)=\\frac{a}{4}-\\frac{a}{2}+\\frac{a}{4}=0$: only block 1 was pulled aside.",
            "x_{3}\\left(0\\right)=0".to_string(),
        );
    let defs = vec![
        format!("X\\left(t\\right)={x1}"),
        format!("Y\\left(t\\right)=\\frac{{{}\\sqrt{{2}}}}{{4}}\\left(\\cos\\left({}\\right)-\\cos\\left({}\\right)\\right)", num(a), wl[0], wl[2]),
        format!("W\\left(t\\right)={x3}"),
    ];
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}X''\\left({{t}}\\right)+{}X\\left({{t}}\\right)-{}Y\\left({{t}}\\right)",
            num(m),
            num(2.0 * k),
            num(k)
        ),
    );
    residual_checks(&mut b, &defs, &format!("{}Y''\\left({{t}}\\right)-{}X\\left({{t}}\\right)+{}Y\\left({{t}}\\right)-{}W\\left({{t}}\\right)", num(m), num(k), num(2.0 * k), num(k)));
    residual_checks(
        &mut b,
        &defs,
        &format!(
            "{}W''\\left({{t}}\\right)-{}Y\\left({{t}}\\right)+{}W\\left({{t}}\\right)",
            num(m),
            num(k),
            num(2.0 * k)
        ),
    );
    b.scene = Some(spring_scene(m, k, 3));
    b.motion = Some(motion_of(
        "springs",
        vec![3.0, 1.0],
        &["x_{1}", "x_{2}", "x_{3}"],
        &|t| {
            let c = |i: usize| (w[i] * t).cos();
            vec![
                a / 4.0 * c(0) + a / 2.0 * c(1) + a / 4.0 * c(2),
                a * r2 / 4.0 * (c(0) - c(2)),
                x3v(t),
            ]
        },
        40.0 / s,
    ));
    b.done_parts()
}

fn double_pendulum(r: &mut Rng) -> Done {
    let len: f64 = r.pick(&[0.5, 1.0, 2.0]);
    let q = G / len;
    let a1: f64 = r.pick(&[0.3, 0.5, 1.0, 1.5]);
    let a2: f64 = r.pick(&[0.0, 0.5, -0.5, 1.0]);
    let t1: f64 = r.pick(&[0.5, 1.0, 1.5]);
    let rhs = move |_: f64, s: &[f64]| {
        let (t1, t2, w1, w2) = (s[0], s[1], s[2], s[3]);
        let d = t1 - t2;
        // 2θ1'' + θ2'' cos d = -θ2'^2 sin d - 2q sin θ1
        // θ1'' cos d + θ2'' = θ1'^2 sin d - q sin θ2
        let r1 = -w2 * w2 * d.sin() - 2.0 * q * t1.sin();
        let r2 = w1 * w1 * d.sin() - q * t2.sin();
        let c = d.cos();
        let det = 2.0 - c * c;
        vec![w1, w2, (r1 - c * r2) / det, (2.0 * r2 - c * r1) / det]
    };
    let at = rk4_at(&rhs, &[a1, a2, 0.0, 0.0], 0.0, t1);
    let value = (at[0] * 1e4).round() / 1e4;
    let qs = num(q);
    let e1 = format!("2\\theta_{{1}}''+\\theta_{{2}}''\\cos\\left(\\theta_{{1}}-\\theta_{{2}}\\right)+\\theta_{{2}}'^{{2}}\\sin\\left(\\theta_{{1}}-\\theta_{{2}}\\right)+{}\\sin\\left(\\theta_{{1}}\\right)=0", num(2.0 * q));
    let e2 = format!("\\theta_{{2}}''+\\theta_{{1}}''\\cos\\left(\\theta_{{1}}-\\theta_{{2}}\\right)-\\theta_{{1}}'^{{2}}\\sin\\left(\\theta_{{1}}-\\theta_{{2}}\\right)+{qs}\\sin\\left(\\theta_{{2}}\\right)=0");
    let mut b = Build::new("Double pendulum");
    b.text(format!(
        "Two equal bobs hang one below the other on light rods, each {} m long ($g=9.8$). The upper rod starts at ${}$ rad and the lower at ${}$ rad from the vertical, both at rest. Let $\\theta_1(t)$, $\\theta_2(t)$ be the rods' angles.",
        num(len), num(a1), num(a2)
    ));
    b.part_equations(
        "Set up",
        "Write the two equations of motion (Lagrange's equations are the easiest way).",
        eqs(
            &[e1.clone(), e2.clone()],
            &["\\theta_{1}", "\\theta_{2}"],
            &["t"],
            &[("g", G), ("L", len)],
        ),
    );
    b.part_number(
        "Find",
        format!(
            "Find $\\theta_1({})$ numerically, to 4 decimal places.",
            num(t1)
        ),
        &format!("\\theta_{{1}}({})=", num(t1)),
        dec(value),
        value,
    );
    b.hint("With masses $m$ and lengths $L$: $T=\\frac{1}{2}mL^2\\left(2\\theta_1'^2+\\theta_2'^2+2\\theta_1'\\theta_2'\\cos(\\theta_1-\\theta_2)\\right)$, $V=-mgL(2\\cos\\theta_1+\\cos\\theta_2)$.")
        .hint("Solve the two equations for $\\theta_1''$ and $\\theta_2''$ at each step, then step forward with RK4.")
        .idea("A double pendulum is a classic chaotic system: tiny changes in the start grow quickly, and there is no formula for the motion. Lagrange's method gives the equations most cleanly: write the kinetic and potential energy in the two angles and apply $\\frac{d}{dt}\\frac{\\partial L}{\\partial\\theta'}=\\frac{\\partial L}{\\partial\\theta}$. Then solve numerically.")
        .heading("Part 1: set up the equations")
        .step("Lagrange's equations, divided by $mL^2$.", format!("{e1},\\ {e2}"))
        .why("Forces in the rods never have to be found: Lagrange's equations only use energies, and the rods do no work.")
        .heading("Part 2: solve them")
        .step("They are linear in $\\theta_1''$, $\\theta_2''$: solve that 2×2 system each step (its determinant is $2-\\cos^2(\\theta_1-\\theta_2)>0$).", "\\theta_{1}''=\\frac{r_{1}-\\cos\\left(\\Delta\\right)r_{2}}{2-\\cos^{2}\\left(\\Delta\\right)}")
        .why("Both angular accelerations appear in both equations, so solve the pair at each step. The determinant never vanishes, so this always works.")
        .heading("Part 3: the number")
        .step("Numerically (RK4, small steps).", format!("\\theta_{{1}}\\left({}\\right)\\approx {}", num(t1), dec(value)))
        .verify(
            "Energy check: with no friction, $T+V$ stays at its starting value; a good numerical solution keeps it nearly constant.",
            format!("\\theta_{{1}}\\left({}\\right)\\approx {}", num(t1), dec(value)),
        )
        .why("Because of chaos, the step size matters more here than usual: halving it should not change the answer to the digits shown.");
    b.motion = Some(motion(
        "double",
        vec![len, len],
        &["\\theta_{1}", "\\theta_{2}"],
        &rhs,
        &[a1, a2, 0.0, 0.0],
        15.0,
        &[0, 1],
    ));
    b.done_parts()
}

fn two_loop(r: &mut Rng) -> Done {
    let v: f64 = r.pick(&[10.0, 12.0, 20.0]);
    let l1: f64 = r.pick(&[1.0, 2.0]);
    let l2: f64 = r.pick(&[1.0, 0.5]);
    let rr: f64 = r.pick(&[2.0, 4.0, 5.0]);
    let r2: f64 = r.pick(&[1.0, 2.0, 4.0]);
    let t1: f64 = r.pick(&[0.5, 1.0]);
    let rhs = move |_: f64, s: &[f64]| {
        vec![
            (v - rr * (s[0] - s[1])) / l1,
            (-r2 * s[1] - rr * (s[1] - s[0])) / l2,
        ]
    };
    let at = rk4_at(&rhs, &[0.0, 0.0], 0.0, t1);
    let value = (at[1] * 1e4).round() / 1e4;
    let i1 = v / r2 + v / rr;
    let mut b = Build::new("Two-loop circuit");
    b.text(format!(
        "Loop 1 has a {} V battery and a {} H inductor; a {} Ω resistor is shared with loop 2, which also has a {} H inductor and a {} Ω resistor. Let $I_1(t)$ be the current in loop 1 and $I_2(t)$ in loop 2 (A), both 0 when the switch closes; the shared resistor carries $I_1-I_2$.",
        num(v), num(l1), num(rr), num(l2), num(r2)
    ));
    let e1 = format!(
        "{}I_{{1}}'+{}\\left(I_{{1}}-I_{{2}}\\right)={}",
        num(l1),
        num(rr),
        num(v)
    );
    let e2 = format!(
        "{}I_{{2}}'+{}I_{{2}}+{}\\left(I_{{2}}-I_{{1}}\\right)=0",
        num(l2),
        num(r2),
        num(rr)
    );
    b.part_equations(
        "Set up",
        "Use Kirchhoff's voltage law around each loop.",
        eqs(&[e1.clone(), e2.clone()], &["I_{1}", "I_{2}"], &["t"], &[]),
    );
    b.part_number(
        "Find",
        "What current does $I_1$ settle to (A)?",
        "I_{1}=",
        format!(
            "{}+{}",
            Q::new(v as i128, r2 as i128).latex(),
            Q::new(v as i128, rr as i128).latex()
        ),
        i1,
    );
    b.part_number(
        "Find",
        format!("Find $I_2({})$, to 4 decimal places.", num(t1)),
        &format!("I_{{2}}({})=", num(t1)),
        dec(value),
        value,
    );
    b.hint("Each loop: the battery's voltage equals the drops $L I'$ and $R\\times$(current through it) around it.")
        .hint("In the steady state the inductors carry no voltage ($I'=0$).")
        .idea("Treat each loop with Kirchhoff's voltage law, using loop currents: the shared resistor carries the difference $I_1-I_2$. That gives two coupled first-order equations because of the inductors. Long after switching on, the currents stop changing, the inductors act like plain wires, and the circuit becomes simple resistor arithmetic.")
        .heading("Part 1: set up the equations")
        .step("Kirchhoff's voltage law, loop by loop.", format!("{e1},\\ {e2}"))
        .why("Inductor voltage $LI'$, resistor voltage $R\\times$(current through it); the shared resistor sees $I_1-I_2$.")
        .heading("Part 2: the steady state")
        .step("Steady state: $I'=0$.", format!("{}\\left(I_{{1}}-I_{{2}}\\right)={},\\ {}I_{{2}}={}\\left(I_{{1}}-I_{{2}}\\right)\\Rightarrow I_{{2}}={},\\ I_{{1}}={}", num(rr), num(v), num(r2), num(rr), num(v / r2), num(i1)))
        .why("With $I'=0$ the equations are algebraic: solve the two linear equations.")
        .heading("Part 3: the number")
        .step("A linear system with constant input: eigenvalues of its matrix, or step it numerically.", format!("I_{{2}}\\left({}\\right)\\approx {}", num(t1), dec(value)))
        .verify(
            format!("Sense check: $I_2$ starts at $0$ (inductors stop the current jumping) and heads for its steady value {}.", num(v / r2)),
            format!("I_{{2}}\\left(0\\right)=0,\\ I_{{2}}\\to {}", num(v / r2)),
        )
        .why("$\\vec I'=A\\vec I+\\vec b$: the solution is the steady state plus a mix of $e^{\\lambda t}$ terms from the eigenvalues of $A$, all negative, so it settles.");
    b.motion = Some(motion(
        "plot",
        vec![],
        &["I_{1}", "I_{2}"],
        &rhs,
        &[0.0, 0.0],
        8.0 * (l1 + l2) / r2.min(rr),
        &[0, 1],
    ));
    b.done_parts()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The large-swing period by the AGM agrees with stepping the
    /// equation until the bob stops at the other side.
    #[test]
    fn elliptic_period_matches_simulation() {
        let (len, th0) = (1.0, 2.0f64);
        let w2 = G / len;
        let period = 4.0 / w2.sqrt() * ellip_k((th0 / 2.0).sin());
        // Half a period: from rest to rest.
        let h = 1e-4;
        let (mut t, mut y) = (0.0, [th0, 0.0]);
        loop {
            let prev = y[1];
            let f = |y: [f64; 2]| [y[1], -w2 * y[0].sin()];
            let k1 = f(y);
            let k2 = f([y[0] + h / 2.0 * k1[0], y[1] + h / 2.0 * k1[1]]);
            let k3 = f([y[0] + h / 2.0 * k2[0], y[1] + h / 2.0 * k2[1]]);
            let k4 = f([y[0] + h * k3[0], y[1] + h * k3[1]]);
            y = [
                y[0] + h / 6.0 * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]),
                y[1] + h / 6.0 * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]),
            ];
            t += h;
            if t > 0.1 && prev < 0.0 && y[1] >= 0.0 {
                break;
            }
        }
        assert!((2.0 * t - period).abs() < 1e-3, "{} vs {}", 2.0 * t, period);
    }
}

/// 2π/ω in lowest terms, for ω a decimal with a small denominator.
fn two_pi_over(w: f64) -> String {
    for q in 1..=20i128 {
        let p = (w * q as f64).round();
        if p != 0.0 && (p - w * q as f64).abs() < 1e-9 {
            return Q::new(2 * q, p as i128).times("\\pi");
        }
    }
    format!("\\frac{{2\\pi}}{{{}}}", num(w))
}
