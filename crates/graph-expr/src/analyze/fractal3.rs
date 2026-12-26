//! 3D fractals, typed as a recurrence on 3D points: `p_{n+1} = p_n^8 + c`
//! is the Mandelbulb, `p_{n+1} = 2 spherefold(boxfold(p_n)) + c` the
//! Mandelbox and `p_{n+1} = qpow(p_n, 2) + c` with c a point a quaternion
//! Julia set. They work as flat ones do: with no row defining c, c is each
//! point of space and p starts at the origin (or at a `p_0 = …` row);
//! with c defined, p starts at each point. The renderer marches rays
//! through the box, so the row only says how a point moves.
//!
//! On 3D points `p^d` is the "triplex" power that makes the Mandelbulb:
//! p's distance from the origin to the power d, with both its angles
//! (from the z axis and around it) times d.

use super::*;

/// A 3D fractal: any recurrence `p_{n+1} = f(p_n, c)` on 3D points.
///
/// Its programs read p_n as `Arg::X`, `Arg::Y`, `Arg::Z`, the point of
/// space as `Arg::Extra(0)` to `Arg::Extra(2)`, and n as `Arg::Extra(3)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Recurrence3 {
    /// p_{n+1}: x, y, z.
    pub step: [Program; 3],
    /// p_0, which may read the point.
    pub start: [Program; 3],
    /// Set when the recurrence is `p^d + c` (a Mandelbulb, or a Julia
    /// bulb with c fixed), which has an exact distance estimate.
    pub bulb: Option<Bulb>,
}

/// `p^d + c`: from the origin with c each point, or from each point with
/// c fixed (`julia`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bulb {
    pub d: f64,
    pub julia: Option<[f64; 3]>,
}

/// Arguments a 3D recurrence's programs read; see [`Recurrence3`].
pub mod reads3 {
    use crate::compile::Arg;
    pub const P: [Arg; 3] = [Arg::X, Arg::Y, Arg::Z];
    pub const POINT: [Arg; 3] = [Arg::Extra(0), Arg::Extra(1), Arg::Extra(2)];
    pub const N: Arg = Arg::Extra(3);
}

impl Recurrence3 {
    /// The step on the CPU: p_{n+1} from p_n, the point and n.
    pub fn next(&self, p: [f64; 3], point: [f64; 3], n: f64) -> [f64; 3] {
        let values = [p[1], p[2], point[0], point[1], point[2], n];
        self.step.each_ref().map(|s| s.eval_n(p[0], &values))
    }

    /// p_0 at the point.
    pub fn first(&self, point: [f64; 3]) -> [f64; 3] {
        let values = [0.0, 0.0, point[0], point[1], point[2], 0.0];
        self.start.each_ref().map(|s| s.eval_n(0.0, &values))
    }

    /// How many steps the point takes to pass `bailout` (|p|²), up to
    /// `limit`; `None` if it never does.
    pub fn escape_time(&self, point: [f64; 3], limit: u32, bailout: f64) -> Option<u32> {
        let mut p = self.first(point);
        for n in 0..limit {
            p = self.next(p, point, n as f64);
            let r2 = p[0] * p[0] + p[1] * p[1] + p[2] * p[2];
            if !(r2 <= bailout) {
                return Some(n + 1);
            }
        }
        None
    }
}

impl Recurrence3 {
    /// How far the point is from the set, at least, in graph units: 0
    /// inside it. As the GPU's estimate, in f64: exact for a bulb, and for
    /// anything else from a second orbit started `h` away.
    pub fn distance(&self, c: [f64; 3], limit: u32, bailout: f64, h: f64) -> f64 {
        let size = |p: [f64; 3]| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        let growth = |r: f64, last: f64| {
            if last > 1.0001 && r > last {
                (r.ln() / last.ln()).clamp(1.0, 64.0)
            } else {
                2.0
            }
        };
        if let Some(b) = self.bulb {
            let (mut p, add) = match b.julia {
                Some(j) => (c, j),
                None => (c, c),
            };
            let mut dr = 1.0;
            let mut r = size(p);
            for _ in 0..limit {
                if r > bailout {
                    break;
                }
                dr = b.d * r.powf(b.d - 1.0) * dr + if b.julia.is_some() { 0.0 } else { 1.0 };
                let t = triplex_f64(p, r, b.d);
                p = [t[0] + add[0], t[1] + add[1], t[2] + add[2]];
                r = size(p);
            }
            return if r > bailout {
                0.5 * r.ln() * r / dr.max(1e-300)
            } else {
                0.0
            };
        }
        let k = h / 3f64.sqrt();
        let c2 = [c[0] + k, c[1] + k, c[2] + k];
        let (mut p, mut q) = (self.first(c), self.first(c2));
        let mut r = size(p);
        let mut last = r;
        for n in 0..limit {
            if r > bailout {
                break;
            }
            let np = self.next(p, c, n as f64);
            if !np.iter().all(|v| v.abs() < 1e30) {
                return h;
            }
            q = self.next(q, c2, n as f64);
            p = np;
            last = r;
            r = size(p);
        }
        if r <= bailout {
            return 0.0;
        }
        let dr = (size([q[0] - p[0], q[1] - p[1], q[2] - p[2]]) / h).max(1e-300);
        if !dr.is_finite() {
            return h;
        }
        if growth(r, last) < 1.5 {
            r / dr
        } else {
            0.5 * r.ln() * r / dr
        }
    }
}

fn triplex_f64(p: [f64; 3], r: f64, d: f64) -> [f64; 3] {
    if r <= 0.0 {
        return [0.0; 3];
    }
    let theta = p[0].hypot(p[1]).atan2(p[2]) * d;
    let phi = p[1].atan2(p[0]) * d;
    let rd = r.powf(d);
    [
        rd * theta.sin() * phi.cos(),
        rd * theta.sin() * phi.sin(),
        rd * theta.cos(),
    ]
}

fn add(a: Low, b: Low) -> Low {
    bin(BinOp::Add, a, b)
}
fn sub(a: Low, b: Low) -> Low {
    bin(BinOp::Sub, a, b)
}
fn mul(a: Low, b: Low) -> Low {
    bin(BinOp::Mul, a, b)
}
fn div(a: Low, b: Low) -> Low {
    bin(BinOp::Div, a, b)
}
fn sq(a: &Low) -> Low {
    mul(a.clone(), a.clone())
}
fn call(f: Builtin, args: Vec<Low>) -> Low {
    shallow(Low::Call(f, args))
}
fn select(c: Low, then: Low, otherwise: Low) -> Low {
    Low::Select(Box::new(c), Box::new(then), Box::new(otherwise))
}
fn dot(p: &[Low; 3]) -> Low {
    add(add(sq(&p[0]), sq(&p[1])), sq(&p[2]))
}

/// The triplex power: |p|^d with p's angle from the z axis and its turn
/// about it both times d. 0 at the origin.
pub(super) fn triplex(p: [Low; 3], d: Low) -> [Low; 3] {
    let r2 = dot(&p);
    let r = call(Builtin::Sqrt, vec![r2.clone()]);
    let across = call(Builtin::Sqrt, vec![add(sq(&p[0]), sq(&p[1]))]);
    let theta = mul(d.clone(), call(Builtin::Arctan, vec![across, p[2].clone()]));
    let phi = mul(
        d.clone(),
        call(Builtin::Arctan, vec![p[1].clone(), p[0].clone()]),
    );
    let rd = bin(BinOp::Pow, r, d);
    let s = mul(rd.clone(), call(Builtin::Sin, vec![theta.clone()]));
    let out = [
        mul(s.clone(), call(Builtin::Cos, vec![phi.clone()])),
        mul(s, call(Builtin::Sin, vec![phi])),
        mul(rd, call(Builtin::Cos, vec![theta])),
    ];
    let away = bin(BinOp::Gt, r2, Low::Const(0.0));
    out.map(|v| select(away.clone(), v, Low::Const(0.0)))
}

/// p to the power d as the quaternion x + yi + zj. Such quaternions stay
/// in that 3D slice under powers, so this is a slice of a quaternion
/// Julia set when c is one too.
fn qpow(p: [Low; 3], d: Low) -> [Low; 3] {
    let [a, b, c] = p;
    if d == Low::Const(2.0) {
        // (a + v)² = a² − |v|² + 2av.
        return [
            sub(sq(&a), add(sq(&b), sq(&c))),
            mul(Low::Const(2.0), mul(a.clone(), b)),
            mul(Low::Const(2.0), mul(a, c)),
        ];
    }
    let v2 = add(sq(&b), sq(&c));
    let v = call(Builtin::Sqrt, vec![v2.clone()]);
    let r = call(Builtin::Sqrt, vec![add(sq(&a), v2.clone())]);
    let angle = mul(d.clone(), call(Builtin::Arctan, vec![v.clone(), a]));
    let rd = bin(BinOp::Pow, r, d);
    let along = select(
        bin(BinOp::Gt, v2, Low::Const(0.0)),
        div(mul(rd.clone(), call(Builtin::Sin, vec![angle.clone()])), v),
        Low::Const(0.0),
    );
    [
        mul(rd, call(Builtin::Cos, vec![angle])),
        mul(along.clone(), b),
        mul(along, c),
    ]
}

/// Each coordinate reflected back inside −L to L: 2·clamp(x) − x.
fn box_fold(p: [Low; 3], limit: Low) -> [Low; 3] {
    p.map(|x| {
        let clamped = call(
            Builtin::Max,
            vec![
                Low::Neg(Box::new(limit.clone())),
                call(Builtin::Min, vec![limit.clone(), x.clone()]),
            ],
        );
        sub(mul(Low::Const(2.0), clamped), x)
    })
}

/// Inside radius `fixed`, p is turned inside out (scaled by fixed²/|p|²),
/// and inside `min` scaled by the most that gives, fixed²/min².
fn sphere_fold(p: [Low; 3], min: Low, fixed: Low) -> [Low; 3] {
    let r2 = dot(&p);
    let f2 = sq(&fixed);
    let m2 = sq(&min);
    let k = select(
        bin(BinOp::Lt, r2.clone(), m2.clone()),
        div(f2.clone(), m2),
        select(
            bin(BinOp::Lt, r2.clone(), f2.clone()),
            div(f2, r2),
            Low::Const(1.0),
        ),
    );
    p.map(|x| mul(x, k.clone()))
}

/// The triplex power of a 3D point, for `p^d`.
pub(super) fn point_power(p: &Item, d: &Item) -> Option<Result<Item, String>> {
    let Item::Point3(a, b, c) = p else {
        return None;
    };
    Some(match d {
        Item::Num(d) => {
            let [x, y, z] = triplex([a.clone(), b.clone(), c.clone()], d.clone());
            Ok(Item::Point3(x, y, z))
        }
        _ => Err("A 3D point's power must be a number".into()),
    })
}

impl Env {
    /// `boxfold`, `spherefold` and `qpow`, each on 3D points.
    pub(super) fn fold_move(&self, f: ShapeFn, args: Vec<Val>, problems: &mut Problems) -> Val {
        let (name, usage, defaults): (&str, &str, &[f64]) = match f {
            ShapeFn::BoxFold => (
                "boxfold",
                "boxfold(p) or boxfold(p, L), with p a 3D point",
                &[1.0],
            ),
            ShapeFn::SphereFold => (
                "spherefold",
                "spherefold(p), or spherefold(p, r_min, r_fixed), with p a 3D point",
                &[0.5, 1.0],
            ),
            _ => (
                "qpow",
                "qpow(p, d): the 3D point p as a quaternion, to the power d",
                &[],
            ),
        };
        let given = args.len().saturating_sub(1);
        let fits = match f {
            ShapeFn::QPow => given == 1,
            _ => given == 0 || given == defaults.len(),
        };
        if args.is_empty() || !fits {
            problems.error(format!("Try {usage}"));
            return Val::nan();
        }
        let mut args = args;
        if given == 0 {
            args.extend(defaults.iter().map(|v| Val::num(Low::Const(*v))));
        }
        self.broadcast(&args, problems, |items| {
            let Item::Point3(a, b, c) = items[0] else {
                return Err(format!("'{name}' works on 3D points. Try {usage}"));
            };
            let p = [a.clone(), b.clone(), c.clone()];
            let nums = items[1..]
                .iter()
                .map(|i| match i {
                    Item::Num(l) => Ok(l.clone()),
                    _ => Err(format!("Try {usage}")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let [x, y, z] = match f {
                ShapeFn::BoxFold => box_fold(p, nums[0].clone()),
                ShapeFn::SphereFold => sphere_fold(p, nums[0].clone(), nums[1].clone()),
                _ => qpow(p, nums[0].clone()),
            };
            Ok(Item::Point3(x, y, z))
        })
    }

    /// A row `p_{n+1} = f(p_n, c)` in a 3D graph. With no row defining c,
    /// c is each point of space and p starts at `start` (a row `p_0 = …`)
    /// or the origin; otherwise p starts at each point. x, y and z read
    /// the point too.
    pub(super) fn recurrence3_row(
        &mut self,
        id: u64,
        letter: &str,
        index: &str,
        rhs: &Expr,
        start: Option<&Expr>,
    ) -> RowAnalysis {
        use reads3::*;
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let point3 = |a: [Arg; 3]| Val {
            items: vec![Item::Point3(Low::Arg(a[0]), Low::Arg(a[1]), Low::Arg(a[2]))],
            list: false,
        };
        let c_is_point = !self.vars.contains_key("c");
        let mut point: HashMap<String, Val> = HashMap::new();
        if c_is_point {
            point.insert("c".into(), point3(POINT));
        }
        for (name, arg) in [("x", POINT[0]), ("y", POINT[1]), ("z", POINT[2])] {
            if !self.vars.contains_key(name) && name != letter {
                point.insert(name.into(), Val::num(Low::Arg(arg)));
            }
        }
        let mut bindings = point.clone();
        bindings.insert(format!("{letter}_{index}"), point3(P));
        if !self.vars.contains_key(letter) && !["x", "y", "z"].contains(&letter) {
            bindings.insert(letter.to_owned(), point3(P));
        }
        if !self.vars.contains_key(index) {
            bindings.insert(index.to_owned(), Val::num(Low::Arg(N)));
        }
        let key = format!("{letter}_");
        let mut previous = false;
        rhs.visit_names(&mut |n, applied| previous |= applied && n == key);
        if previous {
            return RowAnalysis::error(
                id,
                format!("A 3D fractal's formula can use {letter}_{index}, not other terms"),
            );
        }
        let mut problems = Problems::default();
        let step = self.lower(rhs, &bindings, NO_FREE, &mut problems);
        let start_val = start.map(|e| self.lower(e, &point, NO_FREE, &mut problems));
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        if row.error.is_some() {
            return row;
        }
        let parts = |v: &Val, what: &str| -> Result<[Low; 3], String> {
            match v.items.as_slice() {
                [Item::Point3(a, b, c)] if !v.list => Ok([a.clone(), b.clone(), c.clone()]),
                [Item::Num(Low::Const(z))] if !v.list && *z == 0.0 => {
                    Ok([0.0; 3].map(Low::Const))
                }
                _ => Err(format!(
                    "{what} must be one 3D point, such as (x, y, z) — in a 3D graph {letter} is a point"
                )),
            }
        };
        let compiled = (|| {
            let step = parts(&step, &format!("{letter}_{{{index}+1}}"))?;
            let reads_point = |l: &Low| POINT.iter().any(|a| l.uses(*a));
            let step_reads_point = step.iter().any(reads_point);
            let start = match &start_val {
                Some(v) => parts(v, &format!("{letter}_0"))?,
                None if c_is_point && step_reads_point => [0.0; 3].map(Low::Const),
                None => POINT.map(Low::Arg),
            };
            if !(step_reads_point || start.iter().any(reads_point)) {
                return Err(format!(
                    "Nothing here changes across space: leave c undefined so c is each point, or start {letter}_0 at (x, y, z)"
                ));
            }
            let zero = start
                .iter()
                .all(|l| matches!(l.clone().fold(), Low::Const(v) if v == 0.0));
            let compile = |l: &[Low; 3]| -> Result<[Program; 3], String> {
                Ok([
                    Program::compile(&l[0])?,
                    Program::compile(&l[1])?,
                    Program::compile(&l[2])?,
                ])
            };
            Ok::<_, String>((compile(&step)?, compile(&start)?, zero))
        })();
        let (step, start_programs, zero) = match compiled {
            Ok(v) => v,
            Err(e) => {
                row.error = Some(e);
                return row;
            }
        };
        let bulb = self.bulb_form(rhs, letter, index).and_then(|d| {
            if c_is_point {
                (zero || start.is_none()).then_some(Bulb { d, julia: None })
            } else if start.is_none() {
                let mut p = Problems::default();
                match self.constant(&Expr::Var("c".into()), &mut p) {
                    Some(Value::Point3(c)) => Some(Bulb { d, julia: Some(c) }),
                    _ => None,
                }
            } else {
                None
            }
        });
        let recurrence = Recurrence3 {
            step,
            start: start_programs,
            bulb,
        };
        if crate::wgsl::recurrence3_body(&recurrence).is_none() {
            row.error = Some(
                "This formula can't run on the graphics card; use arithmetic and the usual functions"
                    .into(),
            );
            return row;
        }
        row.fractals.push(Fractal::Recurrence3(recurrence));
        row
    }

    /// `p^d + c` (either way round), with d a number of at least 1 that
    /// doesn't change across space (a slider is fine).
    fn bulb_form(&mut self, rhs: &Expr, letter: &str, index: &str) -> Option<f64> {
        let Expr::Add(a, b) = rhs else { return None };
        let (pow, c) = match (a.as_ref(), b.as_ref()) {
            (p @ Expr::Pow(..), c) | (c, p @ Expr::Pow(..)) => (p, c),
            _ => return None,
        };
        let Expr::Pow(base, d) = pow else { return None };
        let is_p = match base.as_ref() {
            Expr::Var(v) => {
                *v == format!("{letter}_{index}")
                    || (v == letter && !self.vars.contains_key(letter))
            }
            _ => false,
        };
        if !(is_p && matches!(c, Expr::Var(c) if c == "c")) {
            return None;
        }
        let mut problems = Problems::default();
        match self.constant(d, &mut problems) {
            Some(Value::Number(d)) if (1.0..=64.0).contains(&d) => Some(d),
            _ => None,
        }
    }
}
