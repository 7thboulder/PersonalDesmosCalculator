//! Helpers for simulations, orbits, ODE fields and heat maps.

use super::*;

/// A simulation in the plane as a color map's grid: its coordinates, its
/// values (joined ends repeat their first row or column), its color scale
/// and opacity. A polar one's coordinates are radii and angles.
pub(super) fn sim_grid(
    sim: &crate::pdesim::Sim,
    opacity: f32,
) -> (Vec<f64>, Vec<f64>, Vec<f64>, f64, f32) {
    use graph_expr::pdesim::Side;
    if sim.spec.polar {
        let (rs, thetas, values) = sim.polar_grid();
        return (rs, thetas, values, sim.scale, opacity);
    }
    let wrap_x = matches!(sim.spec.sides[0], Side::Periodic);
    let wrap_y = matches!(sim.spec.sides[2], Side::Periodic);
    let mut xs = sim.xs.clone();
    let mut ys = sim.ys.clone();
    if wrap_x {
        xs.push(sim.spec.domain[0][1]);
    }
    if wrap_y {
        ys.push(sim.spec.domain[1][1]);
    }
    let (nx, ny) = (xs.len(), ys.len());
    let mut values = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        let j = if j == sim.ny { 0 } else { j };
        for i in 0..nx {
            let i = if i == sim.nx { 0 } else { i };
            values.push(sim.at(i, j));
        }
    }
    (xs, ys, values, sim.scale, opacity)
}

/// The orbit of z → z² + c from `z`, in f64, until it escapes or has
/// taken `iterations` steps.
pub(super) fn orbit(mut z: [f64; 2], c: [f64; 2], iterations: u32, power: u32) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(iterations as usize + 1);
    out.push(z.map(|v| v as f32));
    for _ in 0..iterations {
        let mut w = [1.0, 0.0];
        for _ in 0..power {
            w = [w[0] * z[0] - w[1] * z[1], w[0] * z[1] + w[1] * z[0]];
        }
        z = [w[0] + c[0], w[1] + c[1]];
        out.push(z.map(|v| v as f32));
        if z[0] * z[0] + z[1] * z[1] > 4096.0 {
            break;
        }
    }
    out
}

pub(super) type Fn1<'a> = Box<dyn Fn(f64, &[f64]) -> f64 + Sync + 'a>;
pub(super) type Fn3<'a> = Box<dyn Fn(f64, f64, f64) -> f64 + Sync + 'a>;

/// A differential equation's programs as the functions graph-core calls.
pub(super) enum OdeFns<'a> {
    One(Fn1<'a>),
    Two(Fn3<'a>, Fn3<'a>),
    Many(usize, Box<graph_expr::chaos::Flow<'a>>),
}

impl<'a> OdeFns<'a> {
    pub(super) fn of(ode: &'a Ode) -> Self {
        match ode {
            Ode::Explicit { f, .. } | Ode::Implicit { f, .. } => {
                OdeFns::One(Box::new(move |x, ys| f.eval_n(x, ys)))
            }
            // A system's programs read t as z.
            Ode::System { f, g } => OdeFns::Two(
                Box::new(move |t, x, y| f.eval3(x, y, t)),
                Box::new(move |t, x, y| g.eval3(x, y, t)),
            ),
            Ode::System3 { .. } => OdeFns::Many(3, ode.flow().expect("a system is a flow")),
        }
    }

    pub(super) fn equation(&'a self, ode: &Ode) -> Equation<'a> {
        match (self, ode) {
            (OdeFns::One(f), Ode::Explicit { order, .. }) => Equation::Explicit {
                order: *order,
                f: f.as_ref(),
            },
            (OdeFns::One(f), Ode::Implicit { order, .. }) => Equation::Implicit {
                order: *order,
                f: f.as_ref(),
            },
            (OdeFns::Two(f, g), Ode::System { f: pf, g: pg }) => Equation::System {
                f: f.as_ref(),
                g: g.as_ref(),
                autonomous: !(pf.uses_z() || pg.uses_z()),
            },
            (OdeFns::Many(n, f), _) => Equation::Flow {
                n: *n,
                f: f.as_ref(),
            },
            _ => unreachable!("made by OdeFns::of"),
        }
    }
}

/// A vector field in space as lines: its arrows, and its flow lines
/// when the row's menu shows flow without arrows or turns streamlines on.
pub(super) fn field_3d(
    view: &View3,
    field: &GraphField3,
    scale: f32,
    out: &mut Vec<three::LineVertex>,
) {
    let [p, q, r] = &field.f;
    let f = |x: f64, y: f64, z: f64| [p.eval3(x, y, z), q.eval3(x, y, z), r.eval3(x, y, z)];
    let style = &field.style;
    let width = field.width * scale * 0.6;
    let [cr, cg, cb, ca] = field.color;
    let tint = |share: f64| {
        if style.magnitude {
            vector::strength_color(share, ca)
        } else {
            [cr, cg, cb, ca]
        }
    };
    if style.arrows {
        for a in vector::arrows_3d(&f, view, style) {
            let color = tint(a.strength);
            three::path_3d(view, &[a.tail, a.head], width, &|_| color, out);
            for w in a.wings {
                three::path_3d(view, &[a.head, w], width, &|_| color, out);
            }
        }
    }
    if style.flow && (style.streamlines || !style.arrows) {
        let lines = vector::streamlines_3d(&f, view, style.density);
        let strongest = lines
            .iter()
            .flatten()
            .map(|p| {
                let v = f(p[0], p[1], p[2]);
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            })
            .filter(|m| m.is_finite())
            .fold(0.0, f64::max);
        for line in &lines {
            let color = |k: usize| {
                if !style.magnitude || strongest <= 0.0 {
                    return [cr, cg, cb, ca * 0.8];
                }
                let v = f(line[k][0], line[k][1], line[k][2]);
                tint((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() / strongest)
            };
            three::path_3d(view, line, width, &color, out);
        }
    }
}

/// How opaque a heat map is at its strongest.
pub(super) const HEAT_OPACITY: f32 = 0.7;
/// How strongly a simulation in the plane colors it at full size.
pub(super) const SIM_OPACITY: f32 = 0.85;

/// The value a heat map shows at full color: the size most of the view's
/// values stay under, so one spike does not wash the rest out.
pub(super) fn heat_scale(program: &Program, [x0, x1, y0, y1]: [f64; 4]) -> f64 {
    let mut sizes = Vec::with_capacity(625);
    for i in 0..25 {
        for j in 0..25 {
            let x = x0 + (x1 - x0) * (i as f64 + 0.5) / 25.0;
            let y = y0 + (y1 - y0) * (j as f64 + 0.5) / 25.0;
            let v = program.eval2(x, y).abs();
            if v.is_finite() {
                sizes.push(v);
            }
        }
    }
    if sizes.is_empty() {
        return 1.0;
    }
    sizes.sort_by(f64::total_cmp);
    let s = sizes[sizes.len() * 9 / 10];
    if s > 0.0 {
        s
    } else {
        1.0
    }
}

/// Whether a row carries on the one above: it starts with a relation.
pub(super) fn is_step(latex: &str) -> bool {
    let t = latex.trim_start();
    t.starts_with('=')
        || t.starts_with('<')
        || t.starts_with('>')
        || ["\\le", "\\ge", "\\lt", "\\gt", "\\leq", "\\geq"]
            .iter()
            .any(|c| {
                t.strip_prefix(c)
                    .is_some_and(|r| !r.starts_with(|ch: char| ch.is_ascii_alphabetic()))
            })
}
