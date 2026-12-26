//! Reference orbits for zooming a typed fractal past f32: the GPU follows
//! each pixel's difference from one reference point whose orbit is worked
//! out here, so it must be one that lasts (doesn't escape early) and, for
//! very deep views, is worked out with more digits than f64 has.

use graph_expr::Recurrence;

/// Views narrower than this share of their distance from 0 (per pixel) go
/// by perturbation; above it plain f32 is sharp enough and quicker.
pub const DEEP_BELOW: f64 = 1e-5;

/// With extreme zoom on, pixels smaller than this move the view's centre
/// into a many-digit anchor (see `Anchor`).
pub const ANCHOR_BELOW: f64 = 1e-14;

/// The orbit of `p`, z_0 first, in f64, until it escapes or the iterations
/// run out. Settling fractals carry on to the end.
pub fn orbit_f64(
    r: &Recurrence,
    p: [f64; 2],
    iterations: u32,
    bailout2: f64,
    converge: bool,
) -> Vec<[f32; 2]> {
    let mut z = r.first(p);
    let mut prev = [0.0, 0.0];
    let mut out = Vec::with_capacity(iterations as usize + 1);
    out.push(z.map(|v| v as f32));
    for n in 0..iterations {
        let next = r.next(z, p, prev, n as f64);
        if !(next[0].is_finite() && next[1].is_finite()) {
            break;
        }
        prev = z;
        z = next;
        out.push(z.map(|v| v as f32));
        if !converge && z[0] * z[0] + z[1] * z[1] > bailout2 {
            break;
        }
    }
    out
}

/// A point of the view whose orbit lasts longest, nearest the middle
/// first, with its orbit. `orbit` works one out for a point given as its
/// offset from `center`.
pub fn choose_reference<T: Copy>(
    candidates: &[([f64; 2], T)],
    iterations: u32,
    orbit: &mut dyn FnMut(T) -> Vec<[f32; 2]>,
) -> Option<([f64; 2], Vec<[f32; 2]>)> {
    let mut best: Option<([f64; 2], Vec<[f32; 2]>)> = None;
    for &(offset, p) in candidates {
        let o = orbit(p);
        let full = o.len() > iterations as usize;
        if best.as_ref().is_none_or(|(_, b)| o.len() > b.len()) {
            best = Some((offset, o));
        }
        if full {
            break;
        }
    }
    best
}

/// Offsets from the middle of a view `half` wide and high (each way) to
/// try as references: the middle, then a spreading grid.
pub fn candidate_offsets(half: [f64; 2]) -> Vec<[f64; 2]> {
    let mut out = vec![[0.0, 0.0]];
    for ring in 1..=3 {
        let f = ring as f64 / 3.5;
        for (i, j) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            out.push([i as f64 * f * half[0], j as f64 * f * half[1]]);
        }
    }
    out
}

/// `v` as an f32 mantissa and a power of two.
pub fn mantissa_exponent(v: f64) -> (f32, i32) {
    if v == 0.0 || !v.is_finite() {
        return (v as f32, 0);
    }
    let e = v.abs().log2().floor() as i32;
    let m = v / 2f64.powi(e);
    (m as f32, e)
}

// ---- Extreme zoom: more digits than f64 ----

use astro_float::{BigFloat, Consts, RoundingMode, Sign};
use graph_expr::builtins::Builtin;
use graph_expr::compile::{Arg, BinOp, Op};
use graph_expr::Program;

const RM: RoundingMode = RoundingMode::ToEven;

/// Bits a number needs to place pixels `units_per_px` apart near 1, with
/// room to spare for the orbit's growth of errors.
pub fn bits_for(units_per_px: f64) -> usize {
    let below = (-units_per_px.abs().max(1e-300).log2()).max(0.0) as usize;
    (below + 128).div_ceil(64) * 64
}

/// `b` as the nearest f64 (from its top 64 bits).
pub fn big_to_f64(b: &BigFloat) -> f64 {
    if b.is_nan() {
        return f64::NAN;
    }
    if b.is_inf_pos() {
        return f64::INFINITY;
    }
    if b.is_inf_neg() {
        return f64::NEG_INFINITY;
    }
    if b.is_zero() {
        return 0.0;
    }
    let Some((m, _, s, e, _)) = b.as_raw_parts() else {
        return f64::NAN;
    };
    let top = m.last().copied().unwrap_or(0) as f64 / 2f64.powi(astro_float::WORD_BIT_SIZE as i32);
    let v = if e > 1100 {
        f64::INFINITY
    } else if e < -1100 {
        0.0
    } else {
        top * 2f64.powi(e)
    };
    if s == Sign::Neg {
        -v
    } else {
        v
    }
}

/// The middle of an extreme zoom's view, with as many digits as it needs:
/// the viewport then keeps only the (small) offset from it, so its f64
/// numbers stay exact however deep the view goes.
#[derive(Clone, Debug)]
pub struct Anchor {
    pub x: BigFloat,
    pub y: BigFloat,
}

impl Anchor {
    pub fn new(p: [f64; 2]) -> Anchor {
        Anchor {
            x: BigFloat::from_f64(p[0], 128),
            y: BigFloat::from_f64(p[1], 128),
        }
    }

    /// From decimal text, such as a view typed for the headless renderer.
    pub fn parse(x: &str, y: &str, bits: usize) -> Option<Anchor> {
        let mut cc = Consts::new().ok()?;
        let read = |s: &str, cc: &mut Consts| {
            let v = BigFloat::parse(s.trim(), astro_float::Radix::Dec, bits, RM, cc);
            (!v.is_nan()).then_some(v)
        };
        Some(Anchor {
            x: read(x, &mut cc)?,
            y: read(y, &mut cc)?,
        })
    }

    /// The anchor moved by `by`, kept with `bits` bits.
    pub fn shifted(&self, by: [f64; 2], bits: usize) -> Anchor {
        let bits = bits.max(self.bits());
        Anchor {
            x: self.x.add(&BigFloat::from_f64(by[0], bits), bits, RM),
            y: self.y.add(&BigFloat::from_f64(by[1], bits), bits, RM),
        }
    }

    pub fn bits(&self) -> usize {
        self.x.mantissa_max_bit_len().unwrap_or(128)
    }

    pub fn to_f64(&self) -> [f64; 2] {
        [big_to_f64(&self.x), big_to_f64(&self.y)]
    }

    /// How far this point is from `other`, as f64.
    pub fn minus(&self, other: &Anchor) -> [f64; 2] {
        let bits = self.bits().max(other.bits());
        [
            big_to_f64(&self.x.sub(&other.x, bits, RM)),
            big_to_f64(&self.y.sub(&other.y, bits, RM)),
        ]
    }

    /// The point as decimal text with enough digits for `bits`.
    pub fn text(&self) -> [String; 2] {
        let show = |v: &BigFloat| {
            let mut cc = Consts::new().ok();
            cc.as_mut()
                .and_then(|cc| v.format(astro_float::Radix::Dec, RM, cc).ok())
                .unwrap_or_else(|| big_to_f64(v).to_string())
        };
        [show(&self.x), show(&self.y)]
    }
}

/// Works out a recurrence's programs with `bits`-bit numbers. Functions it
/// doesn't know go through f64, which only matters at the points where
/// they are used.
pub struct BigEval {
    bits: usize,
    cc: Consts,
}

impl BigEval {
    pub fn new(bits: usize) -> Option<BigEval> {
        Some(BigEval {
            bits,
            cc: Consts::new().ok()?,
        })
    }

    fn num(&self, v: f64) -> BigFloat {
        BigFloat::from_f64(v, self.bits)
    }

    fn truth(&self, b: bool) -> BigFloat {
        self.num(if b { 1.0 } else { 0.0 })
    }

    /// The program's value for arguments z_re, z_im, p_re, p_im, prev_re,
    /// prev_im, n (see `graph_expr::recurrence_reads`).
    pub fn eval(&mut self, program: &Program, args: &[BigFloat; 7]) -> BigFloat {
        let mut stack: Vec<BigFloat> = Vec::with_capacity(16);
        for op in program.ops() {
            match *op {
                Op::Const(v) => stack.push(self.num(v)),
                Op::Arg(a) => stack.push(match a {
                    Arg::X => args[0].clone(),
                    Arg::Y => args[1].clone(),
                    Arg::Z => args[2].clone(),
                    Arg::Extra(i) if (i as usize) < 4 => args[3 + i as usize].clone(),
                    _ => return self.num(f64::NAN),
                }),
                Op::Neg => {
                    let v = stack.pop().unwrap_or_else(|| self.num(f64::NAN));
                    stack.push(v.neg());
                }
                Op::Bin(op) => {
                    let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else {
                        return self.num(f64::NAN);
                    };
                    let v = self.binary(op, &a, &b);
                    stack.push(v);
                }
                Op::Call(f, n) => {
                    let n = n as usize;
                    if stack.len() < n {
                        return self.num(f64::NAN);
                    }
                    let args = stack.split_off(stack.len() - n);
                    let v = self.call(f, &args);
                    stack.push(v);
                }
                Op::Select => {
                    let (Some(otherwise), Some(then), Some(c)) =
                        (stack.pop(), stack.pop(), stack.pop())
                    else {
                        return self.num(f64::NAN);
                    };
                    stack.push(if c.is_nan() {
                        self.num(f64::NAN)
                    } else if !c.is_zero() {
                        then
                    } else {
                        otherwise
                    });
                }
                // Integrals and recursion inside a fractal's step: f64.
                Op::Integral { .. } | Op::Recur { .. } => return self.num(f64::NAN),
            }
        }
        stack.pop().unwrap_or_else(|| self.num(f64::NAN))
    }

    fn binary(&mut self, op: BinOp, a: &BigFloat, b: &BigFloat) -> BigFloat {
        let p = self.bits;
        let cmp = |a: &BigFloat, b: &BigFloat| a.cmp(b);
        match op {
            BinOp::Add => a.add(b, p, RM),
            BinOp::Sub => a.sub(b, p, RM),
            BinOp::Mul => a.mul(b, p, RM),
            BinOp::Div => a.div(b, p, RM),
            BinOp::Pow => self.pow(a, b),
            BinOp::Lt => cmp(a, b).map_or(self.num(f64::NAN), |c| self.truth(c < 0)),
            BinOp::Le => cmp(a, b).map_or(self.num(f64::NAN), |c| self.truth(c <= 0)),
            BinOp::Gt => cmp(a, b).map_or(self.num(f64::NAN), |c| self.truth(c > 0)),
            BinOp::Ge => cmp(a, b).map_or(self.num(f64::NAN), |c| self.truth(c >= 0)),
            BinOp::Eq => cmp(a, b).map_or(self.num(f64::NAN), |c| self.truth(c == 0)),
        }
    }

    fn pow(&mut self, a: &BigFloat, b: &BigFloat) -> BigFloat {
        let p = self.bits;
        let e = big_to_f64(b);
        if e.fract() == 0.0 && e.abs() <= 64.0 {
            let v = a.powi(e.abs() as usize, p, RM);
            return if e < 0.0 { v.reciprocal(p, RM) } else { v };
        }
        if a.is_positive() && !a.is_zero() {
            let l = a.ln(p, RM, &mut self.cc);
            return l.mul(b, p, RM).exp(p, RM, &mut self.cc);
        }
        self.num(BinOp::Pow.apply(big_to_f64(a), e))
    }

    fn call(&mut self, f: Builtin, args: &[BigFloat]) -> BigFloat {
        let p = self.bits;
        let cc = &mut self.cc;
        let one = BigFloat::from_f64(1.0, p);
        let inv = |v: BigFloat| one.div(&v, p, RM);
        match (f, args) {
            (Builtin::Sin, [a]) => a.sin(p, RM, cc),
            (Builtin::Cos, [a]) => a.cos(p, RM, cc),
            (Builtin::Tan, [a]) => a.tan(p, RM, cc),
            (Builtin::Csc, [a]) => inv(a.sin(p, RM, cc)),
            (Builtin::Sec, [a]) => inv(a.cos(p, RM, cc)),
            (Builtin::Cot, [a]) => inv(a.tan(p, RM, cc)),
            (Builtin::Arcsin, [a]) => a.asin(p, RM, cc),
            (Builtin::Arccos, [a]) => a.acos(p, RM, cc),
            (Builtin::Arctan, [a]) => a.atan(p, RM, cc),
            (Builtin::Arctan, [y, x]) => {
                if x.is_zero() && y.is_zero() {
                    return BigFloat::from_f64(0.0, p);
                }
                if x.is_zero() {
                    let half = cc.pi(p, RM).div(&BigFloat::from_f64(2.0, p), p, RM);
                    return if y.is_negative() { half.neg() } else { half };
                }
                let t = y.div(x, p, RM).atan(p, RM, cc);
                if x.is_positive() {
                    t
                } else if y.is_negative() {
                    t.sub(&cc.pi(p, RM), p, RM)
                } else {
                    t.add(&cc.pi(p, RM), p, RM)
                }
            }
            (Builtin::Sinh, [a]) => a.sinh(p, RM, cc),
            (Builtin::Cosh, [a]) => a.cosh(p, RM, cc),
            (Builtin::Tanh, [a]) => a.tanh(p, RM, cc),
            (Builtin::Csch, [a]) => inv(a.sinh(p, RM, cc)),
            (Builtin::Sech, [a]) => inv(a.cosh(p, RM, cc)),
            (Builtin::Coth, [a]) => inv(a.tanh(p, RM, cc)),
            (Builtin::Arcsinh, [a]) => a.asinh(p, RM, cc),
            (Builtin::Arccosh, [a]) => a.acosh(p, RM, cc),
            (Builtin::Arctanh, [a]) => a.atanh(p, RM, cc),
            (Builtin::Exp, [a]) => a.exp(p, RM, cc),
            (Builtin::Ln, [a]) => a.ln(p, RM, cc),
            (Builtin::Log, [a]) => a.log10(p, RM, cc),
            (Builtin::Sqrt, [a]) => a.sqrt(p, RM),
            (Builtin::Abs, [a]) => a.abs(),
            (Builtin::Sign, [a]) => {
                if a.is_zero() {
                    BigFloat::from_f64(0.0, p)
                } else {
                    a.signum()
                }
            }
            (Builtin::Floor, [a]) => a.floor(),
            (Builtin::Ceil, [a]) => a.ceil(),
            (Builtin::Min, [a, b]) => match a.cmp(b) {
                Some(c) if c <= 0 => a.clone(),
                Some(_) => b.clone(),
                None => BigFloat::from_f64(f64::NAN, p),
            },
            (Builtin::Max, [a, b]) => match a.cmp(b) {
                Some(c) if c >= 0 => a.clone(),
                Some(_) => b.clone(),
                None => BigFloat::from_f64(f64::NAN, p),
            },
            _ => {
                let values: Vec<f64> = args.iter().map(big_to_f64).collect();
                BigFloat::from_f64(f.eval(&values), p)
            }
        }
    }

    /// The orbit of the point `p`, z_0 first, kept as f32 for the GPU,
    /// until it escapes or the iterations run out.
    pub fn orbit(
        &mut self,
        r: &Recurrence,
        p: &Anchor,
        iterations: u32,
        bailout2: f64,
        converge: bool,
    ) -> Vec<[f32; 2]> {
        let zero = self.num(0.0);
        let mut args: [BigFloat; 7] = [
            zero.clone(),
            zero.clone(),
            p.x.clone(),
            p.y.clone(),
            zero.clone(),
            zero.clone(),
            zero.clone(),
        ];
        let z = [self.eval(&r.start[0], &args), self.eval(&r.start[1], &args)];
        let mut out = Vec::with_capacity(iterations as usize + 1);
        let f = |z: &[BigFloat; 2]| [big_to_f64(&z[0]), big_to_f64(&z[1])];
        let mut zf = f(&z);
        out.push(zf.map(|v| v as f32));
        [args[0], args[1]] = z;
        for n in 0..iterations {
            args[6] = self.num(n as f64);
            let next = [self.eval(&r.step[0], &args), self.eval(&r.step[1], &args)];
            let nf = f(&next);
            if !(nf[0].is_finite() && nf[1].is_finite()) {
                break;
            }
            let [re, im] = next;
            args[4] = std::mem::replace(&mut args[0], re);
            args[5] = std::mem::replace(&mut args[1], im);
            zf = nf;
            out.push(zf.map(|v| v as f32));
            if !converge && zf[0] * zf[0] + zf[1] * zf[1] > bailout2 {
                break;
            }
        }
        out
    }
}

/// `mandelbrot()` (no `julia`) or `julia(c)` as the recurrence
/// z_{n+1} = z_n^2 + c, for extreme zoom.
pub fn twin(julia: Option<[f64; 2]>) -> Option<Recurrence> {
    let mut latex = vec!["z_{n+1}=z_n^2+c".to_string()];
    if let Some(c) = julia {
        latex.push(format!(
            "c=\\left({}\\right)+\\left({}\\right)i",
            c[0], c[1]
        ));
    }
    let inputs: Vec<graph_expr::RowInput> = latex
        .into_iter()
        .enumerate()
        .map(|(i, latex)| graph_expr::RowInput {
            id: i as u64,
            latex,
            ..Default::default()
        })
        .collect();
    graph_expr::analyze(&inputs)
        .into_iter()
        .next()?
        .fractals
        .into_iter()
        .find_map(|f| match f {
            graph_expr::Fractal::Recurrence(r) => Some(r),
            _ => None,
        })
}

/// A reference orbit worked out with more digits than f64, and what it
/// was worked out for.
pub struct CachedOrbit {
    /// The formula, bailout and digits.
    pub key: u64,
    pub point: Anchor,
    pub orbit: Vec<[f32; 2]>,
    /// How many steps it was worked out for: an orbit that ends sooner
    /// escaped, and serves any number of steps.
    pub iterations: u32,
    /// Whether it was the best of the candidates tried (so worth keeping
    /// even though it ends early).
    pub chosen: bool,
}
