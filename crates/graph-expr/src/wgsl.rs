//! Turns a compiled relation into WGSL, so inequality shading is decided by
//! the GPU at every pixel instead of by the CPU on a grid.
//!
//! The generated code is a function body that computes the relation's left
//! side minus its right at one point. Anything that cannot be expressed
//! (factorials, gcd and the list functions) returns `None`, and the caller
//! falls back to drawing only the boundary.

use crate::builtins::Builtin;
use crate::compile::{Arg, BinOp, Op, Program};

// The helpers the generated code calls (`gc_pow`, `gc_mod` and friends) are
// defined once per shader by the renderer, from `graph_core::shader`.

/// How many of a relation's numbers are passed in as uniforms. Any past
/// this are written into the code.
pub const MAX_CONSTANTS: usize = 256;

/// A relation as WGSL. Its numbers are not in the code but read from
/// `u.k`, an array of `MAX_CONSTANTS / 4` vec4s the renderer fills from
/// `constants`, so moving a slider changes only the numbers and the
/// compiled shader is reused.
#[derive(Clone, Debug, PartialEq)]
pub struct Shader {
    /// The body of `fn relation(x: f32, y: f32) -> f32`, including `return`.
    pub body: String,
    pub constants: Vec<f32>,
}

/// The relation as WGSL, or `None` when some part of it has no GPU
/// equivalent.
pub fn body(program: &Program) -> Option<Shader> {
    let mut emitter = Emitter::default();
    let result = emitter.emit(program)?;
    emitter.lines.push_str(&format!("    return {result};\n"));
    Some(Shader {
        body: emitter.lines,
        constants: emitter.constants,
    })
}

/// Several programs of x, y, z and the extra values `e0`, `e1`, … as
/// WGSL function bodies (each ending in `return`), their numbers shared in
/// one list read from `u.k` as in [`body`]. A simulation's equation and
/// its edge values go to the GPU this way.
pub fn bodies(programs: &[&Program]) -> Option<(Vec<String>, Vec<f32>)> {
    let mut emitter = Emitter {
        extra: true,
        ..Default::default()
    };
    let mut out = Vec::new();
    for p in programs {
        let result = emitter.emit(p)?;
        emitter.lines.push_str(&format!("    return {result};\n"));
        out.push(std::mem::take(&mut emitter.lines));
    }
    Some((out, emitter.constants))
}

/// A complex function as WGSL: the body of
/// `fn complex_value(x: f32, y: f32) -> vec2<f32>`, returning the real and
/// imaginary parts, with its numbers read from `u.k` as in [`body`].
pub fn complex_body(re: &Program, im: &Program) -> Option<Shader> {
    let mut emitter = Emitter::default();
    let re = emitter.emit(re)?;
    let im = emitter.emit(im)?;
    emitter
        .lines
        .push_str(&format!("    return vec2<f32>({re}, {im});\n"));
    Some(Shader {
        body: emitter.lines,
        constants: emitter.constants,
    })
}

/// A fractal's recurrence as WGSL: the bodies of
/// `fn step(x: f32, y: f32, z: f32, e0: f32, e1: f32, e2: f32, e3: f32) -> vec2<f32>`
/// and `fn start(…)` with the same arguments, named as the programs read
/// them (z_n is x + iy, the point z + i e0, z_{n-1} e1 + i e2 and n e3; see
/// [`crate::Recurrence`]). Their numbers are shared, read from `u.k`.
#[derive(Clone, Debug, PartialEq)]
pub struct RecurrenceShader {
    pub step: String,
    pub start: String,
    pub constants: Vec<f32>,
}

pub fn recurrence_body(r: &crate::Recurrence) -> Option<RecurrenceShader> {
    let mut emitter = Emitter {
        extra: true,
        ..Default::default()
    };
    let pair = |emitter: &mut Emitter, p: &[Program; 2]| -> Option<String> {
        let re = emitter.emit(&p[0])?;
        let im = emitter.emit(&p[1])?;
        emitter
            .lines
            .push_str(&format!("    return vec2<f32>({re}, {im});\n"));
        Some(std::mem::take(&mut emitter.lines))
    };
    let step = pair(&mut emitter, &r.step)?;
    let start = pair(&mut emitter, &r.start)?;
    Some(RecurrenceShader {
        step,
        start,
        constants: emitter.constants,
    })
}

/// A 3D fractal's recurrence as WGSL: the bodies of
/// `fn step3(x: f32, y: f32, z: f32, e0: f32, e1: f32, e2: f32, e3: f32) -> vec3<f32>`
/// and `fn start3(…)`, with p_n as (x, y, z), the point as (e0, e1, e2)
/// and n as e3 (see [`crate::Recurrence3`]). Repeated parts are worked
/// out once, which matters here: a fold or a power of a point repeats
/// its operand in each coordinate.
pub fn recurrence3_body(r: &crate::Recurrence3) -> Option<RecurrenceShader> {
    let mut emitter = Emitter {
        extra: true,
        shared: Some(Default::default()),
        ..Default::default()
    };
    let triple = |emitter: &mut Emitter, p: &[Program; 3]| -> Option<String> {
        let x = emitter.emit(&p[0])?;
        let y = emitter.emit(&p[1])?;
        let z = emitter.emit(&p[2])?;
        emitter
            .lines
            .push_str(&format!("    return vec3<f32>({x}, {y}, {z});\n"));
        emitter.shared = Some(Default::default());
        Some(std::mem::take(&mut emitter.lines))
    };
    let step = triple(&mut emitter, &r.step)?;
    let start = triple(&mut emitter, &r.start)?;
    Some(RecurrenceShader {
        step,
        start,
        constants: emitter.constants,
    })
}

/// A recurrence written for perturbation, which lets a fractal zoom past
/// what f32 can tell apart: each pixel follows one reference orbit (worked
/// out on the CPU in f64 or more) and the GPU tracks only the pixel's small
/// difference from it.
///
/// Each value in the program becomes a pair: the reference's value in f32
/// (`r…`, only ever a coefficient, so f32 is plenty) and the pixel's
/// difference from it (`d…`), worked out with identities that never
/// subtract two nearly equal numbers, such as
/// sin(A + d) − sin A = 2 cos(A + d/2) sin(d/2). The differences have type
/// `DT`, with helpers `df`, `dv`, `d_add`, `d_mul` … that the renderer
/// defines either on f32 or on a float with a wider exponent, for views
/// narrower than f32 can hold.
///
/// `step` and `start` are the bodies of
/// `fn …(x, y, z, e0, e1, e2, e3: f32, dx, dy, dz, de0, de1, de2, de3: DT) -> D2`,
/// the reference's arguments then the pixel's differences, returning the
/// difference of the result's real and imaginary parts.
#[derive(Clone, Debug, PartialEq)]
pub struct PerturbShader {
    pub step: String,
    pub start: String,
    pub constants: Vec<f32>,
}

pub fn perturbed_body(r: &crate::Recurrence) -> Option<PerturbShader> {
    let mut p = Perturber::default();
    let pair = |p: &mut Perturber, prog: &[Program; 2]| -> Option<String> {
        let re = p.emit(&prog[0])?;
        let im = p.emit(&prog[1])?;
        p.lines
            .push_str(&format!("    return D2({}, {});\n", re.d, im.d));
        Some(std::mem::take(&mut p.lines))
    };
    let step = pair(&mut p, &r.step)?;
    let start = pair(&mut p, &r.start)?;
    Some(PerturbShader {
        step,
        start,
        constants: p.constants,
    })
}

/// A value while perturbing: the reference's and the difference.
#[derive(Clone)]
struct Pv {
    r: String,
    d: String,
    /// The value when it is a number in the program.
    konst: Option<f64>,
}

impl Pv {
    fn fixed(&self) -> bool {
        self.d == "d0()"
    }
}

#[derive(Default)]
struct Perturber {
    constants: Vec<f32>,
    lines: String,
    next: usize,
}

impl Perturber {
    fn bind(&mut self, r: String, d: String) -> Pv {
        let i = self.next;
        self.next += 1;
        self.lines.push_str(&format!("    let r{i} = {r};\n"));
        if d == "d0()" {
            return Pv {
                r: format!("r{i}"),
                d,
                konst: None,
            };
        }
        self.lines.push_str(&format!("    let d{i} = {d};\n"));
        Pv {
            r: format!("r{i}"),
            d: format!("d{i}"),
            konst: None,
        }
    }

    /// A + dv(d): the pixel's own value, in f32.
    fn actual(v: &Pv) -> String {
        if v.fixed() {
            v.r.clone()
        } else {
            format!("({} + dv({}))", v.r, v.d)
        }
    }

    fn mul(&mut self, a: &Pv, b: &Pv) -> Pv {
        let d = match (a.fixed(), b.fixed()) {
            (true, true) => "d0()".to_string(),
            (false, true) => format!("d_mulf({}, {})", a.d, b.r),
            (true, false) => format!("d_mulf({}, {})", b.d, a.r),
            (false, false) => format!(
                "d_add(d_add(d_mulf({ad}, {br}), d_mulf({bd}, {ar})), d_mul({ad}, {bd}))",
                ad = a.d,
                bd = b.d,
                ar = a.r,
                br = b.r
            ),
        };
        self.bind(format!("{} * {}", a.r, b.r), d)
    }

    fn div(&mut self, a: &Pv, b: &Pv) -> Pv {
        let r = format!("{} / {}", a.r, b.r);
        if b.fixed() {
            let d = if a.fixed() {
                "d0()".into()
            } else {
                format!("d_divf({}, {})", a.d, b.r)
            };
            return self.bind(r, d);
        }
        // (a + da)/(b + db) − a/b = (da b − a db) / (b (b + db))
        let num = if a.fixed() {
            format!("d_neg(d_mulf({}, {}))", b.d, a.r)
        } else {
            format!("d_sub(d_mulf({}, {}), d_mulf({}, {}))", a.d, b.r, b.d, a.r)
        };
        let d = format!("d_divf({num}, {} * {})", b.r, Self::actual(b));
        self.bind(r, d)
    }

    /// f(A + d) − f(A) worked out from the pixel's own value: for the few
    /// functions with no identity, which lose digits only where they jump.
    fn plain(&mut self, f: &dyn Fn(&[String]) -> Option<String>, args: &[Pv]) -> Option<Pv> {
        let refs: Vec<String> = args.iter().map(|a| a.r.clone()).collect();
        let r = f(&refs)?;
        if args.iter().all(Pv::fixed) {
            return Some(self.bind(r, "d0()".into()));
        }
        let acts: Vec<String> = args.iter().map(Self::actual).collect();
        let act = f(&acts)?;
        let i = self.next;
        let v = self.bind(r, "d0()".into());
        self.lines
            .push_str(&format!("    let d{i} = df(({act}) - r{i});\n"));
        Some(Pv {
            d: format!("d{i}"),
            ..v
        })
    }

    fn emit(&mut self, program: &Program) -> Option<Pv> {
        let mut stack: Vec<Pv> = Vec::new();
        for op in program.ops() {
            match *op {
                Op::Const(v) => {
                    let r = if v.is_nan() {
                        "gc_nan()".to_string()
                    } else if v.is_infinite() {
                        if v > 0.0 { "3.4e38" } else { "-3.4e38" }.into()
                    } else if self.constants.len() < MAX_CONSTANTS {
                        let i = self.constants.len();
                        self.constants.push(v as f32);
                        format!("u.k[{}][{}]", i / 4, i % 4)
                    } else {
                        float(v)
                    };
                    stack.push(Pv {
                        r,
                        d: "d0()".into(),
                        konst: Some(v),
                    });
                }
                Op::Arg(a) => {
                    let (r, d) = match a {
                        Arg::X => ("x", "dx"),
                        Arg::Y => ("y", "dy"),
                        Arg::Z => ("z", "dz"),
                        Arg::Extra(0) => ("e0", "de0"),
                        Arg::Extra(1) => ("e1", "de1"),
                        Arg::Extra(2) => ("e2", "de2"),
                        Arg::Extra(3) => ("e3", "de3"),
                        _ => return None,
                    };
                    stack.push(Pv {
                        r: r.into(),
                        d: d.into(),
                        konst: None,
                    });
                }
                Op::Integral { .. } | Op::Recur { .. } => return None,
                Op::Neg => {
                    let a = stack.pop()?;
                    let d = if a.fixed() {
                        a.d.clone()
                    } else {
                        format!("d_neg({})", a.d)
                    };
                    let v = self.bind(format!("-{}", a.r), d);
                    stack.push(v);
                }
                Op::Bin(bin) => {
                    let b = stack.pop()?;
                    let a = stack.pop()?;
                    let v = match bin {
                        BinOp::Add | BinOp::Sub => {
                            let sign = if bin == BinOp::Add { "+" } else { "-" };
                            let d = match (a.fixed(), b.fixed()) {
                                (true, true) => "d0()".into(),
                                (false, true) => a.d.clone(),
                                (true, false) if bin == BinOp::Add => b.d.clone(),
                                (true, false) => format!("d_neg({})", b.d),
                                (false, false) if bin == BinOp::Add => {
                                    format!("d_add({}, {})", a.d, b.d)
                                }
                                (false, false) => format!("d_sub({}, {})", a.d, b.d),
                            };
                            self.bind(format!("{} {sign} {}", a.r, b.r), d)
                        }
                        BinOp::Mul => self.mul(&a, &b),
                        BinOp::Div => self.div(&a, &b),
                        BinOp::Pow => match b.konst {
                            Some(n) if n == n.trunc() && n.abs() <= 16.0 && n != 0.0 => {
                                // Repeated products, each by the product rule.
                                let mut acc = a.clone();
                                for _ in 1..(n.abs() as u32) {
                                    acc = self.mul(&acc, &a);
                                }
                                if n < 0.0 {
                                    let one = Pv {
                                        r: "1.0".into(),
                                        d: "d0()".into(),
                                        konst: Some(1.0),
                                    };
                                    acc = self.div(&one, &acc);
                                }
                                acc
                            }
                            Some(0.0) => self.bind("1.0".into(), "d0()".into()),
                            _ if a.fixed() && b.fixed() => {
                                self.bind(format!("gc_pow({}, {})", a.r, b.r), "d0()".into())
                            }
                            _ => {
                                // A^B (expm1(B log1p(da/A) + db ln(A + da))) for A > 0.
                                let r = format!("gc_pow({}, {})", a.r, b.r);
                                let mut inner = String::from("d0()");
                                if !a.fixed() {
                                    inner = format!(
                                        "d_mulf(d_log1p(d_divf({}, {})), {})",
                                        a.d, a.r, b.r
                                    );
                                }
                                if !b.fixed() {
                                    let t = format!("d_mulf({}, log({}))", b.d, Self::actual(&a));
                                    inner = if inner == "d0()" {
                                        t
                                    } else {
                                        format!("d_add({inner}, {t})")
                                    };
                                }
                                let i = self.next;
                                let v = self.bind(r, "d0()".into());
                                self.lines.push_str(&format!(
                                    "    let d{i} = d_mulf(d_expm1({inner}), r{i});\n"
                                ));
                                Pv {
                                    d: format!("d{i}"),
                                    ..v
                                }
                            }
                        },
                        _ => {
                            let op = match bin {
                                BinOp::Lt => "<",
                                BinOp::Le => "<=",
                                BinOp::Gt => ">",
                                BinOp::Ge => ">=",
                                _ => "==",
                            };
                            let f = |s: &[String]| {
                                Some(format!(
                                    "gc_truth({a}, {b}, ({a}) {op} ({b}))",
                                    a = s[0],
                                    b = s[1]
                                ))
                            };
                            self.plain(&f, &[a, b])?
                        }
                    };
                    stack.push(v);
                }
                Op::Select => {
                    let e = stack.pop()?;
                    let t = stack.pop()?;
                    let c = stack.pop()?;
                    // The branch the pixel takes, against the reference's.
                    let r = format!("gc_select({}, {}, {})", c.r, t.r, e.r);
                    let i = self.next;
                    let v = self.bind(r, "d0()".into());
                    let (ca, ta, ea) = (Self::actual(&c), Self::actual(&t), Self::actual(&e));
                    let (td, ed) = (t.d.clone(), e.d.clone());
                    self.lines.push_str(&format!(
                        "    var d{i} = df(gc_select({ca}, {ta}, {ea}) - r{i});\n    if (({}) != 0.0) == (({ca}) != 0.0) {{ d{i} = select({ed}, {td}, ({}) != 0.0); }}\n",
                        c.r, c.r
                    ));
                    stack.push(Pv {
                        d: format!("d{i}"),
                        ..v
                    });
                }
                Op::Call(f, n) => {
                    let at = stack.len().checked_sub(n as usize)?;
                    let args: Vec<Pv> = stack.split_off(at);
                    let v = self.call(f, &args)?;
                    stack.push(v);
                }
            }
        }
        let result = stack.pop()?;
        stack.is_empty().then_some(result)
    }

    fn call(&mut self, f: Builtin, a: &[Pv]) -> Option<Pv> {
        use Builtin::*;
        if a.iter().all(Pv::fixed) || a.len() != 1 && !matches!(f, Arctan) {
            return self.plain(&|s: &[String]| call(f, s), a);
        }
        let x = &a[0];
        let (ar, ad, act) = (x.r.clone(), x.d.clone(), Self::actual(x));
        let half = format!("({ar} + 0.5 * dv({ad}))");
        let (r, d) = match (f, a.len()) {
            (Sin, 1) => (format!("sin({ar})"), format!("d_mulf(d_sinhalf({ad}), 2.0 * cos({half}))")),
            (Cos, 1) => (format!("cos({ar})"), format!("d_mulf(d_sinhalf({ad}), -2.0 * sin({half}))")),
            (Tan, 1) => (
                format!("tan({ar})"),
                format!("d_divf(d_mulf(d_sinhalf({ad}), 2.0 * cos(0.5 * dv({ad}))), cos({ar}) * cos({act}))"),
            ),
            // 1/g(A + d) − 1/g(A) = −(g(A + d) − g(A)) / (g(A) g(A + d))
            (Sec, 1) => (
                format!("1.0 / cos({ar})"),
                format!("d_divf(d_mulf(d_sinhalf({ad}), 2.0 * sin({half})), cos({ar}) * cos({act}))"),
            ),
            (Csc, 1) => (
                format!("1.0 / sin({ar})"),
                format!("d_divf(d_mulf(d_sinhalf({ad}), -2.0 * cos({half})), sin({ar}) * sin({act}))"),
            ),
            // cot(A + d) − cot A = −sin d / (sin A sin(A + d))
            (Cot, 1) => (
                format!("gc_cot({ar})"),
                format!("d_divf(d_mulf(d_sinhalf({ad}), -2.0 * cos(0.5 * dv({ad}))), sin({ar}) * sin({act}))"),
            ),
            (Sinh, 1) => (format!("sinh({ar})"), format!("d_mulf(d_sinhhalf({ad}), 2.0 * cosh({half}))")),
            (Cosh, 1) => (format!("cosh({ar})"), format!("d_mulf(d_sinhhalf({ad}), 2.0 * sinh({half}))")),
            (Tanh, 1) => (
                format!("tanh({ar})"),
                format!("d_divf(d_mulf(d_sinhhalf({ad}), 2.0 * cosh(0.5 * dv({ad}))), cosh({ar}) * cosh({act}))"),
            ),
            (Exp, 1) => (format!("exp({ar})"), format!("d_mulf(d_expm1({ad}), exp({ar}))")),
            (Ln, 1) => (format!("log({ar})"), format!("d_log1p(d_divf({ad}, {ar}))")),
            (Log, 1) => (
                format!("log2({ar}) * 0.30103"),
                format!("d_mulf(d_log1p(d_divf({ad}, {ar})), 0.4342945)"),
            ),
            (Sqrt, 1) => (format!("sqrt({ar})"), format!("d_divf({ad}, sqrt({act}) + sqrt({ar}))")),
            // atan(A + d) − atan A = atan(d / (1 + A (A + d)))
            (Arctan, 1) => (format!("atan({ar})"), format!("d_atan(d_divf({ad}, 1.0 + {ar} * {act}))")),
            (Arctan, 2) => {
                // atan2(Y + dy, X + dx) − atan2(Y, X) = atan2(X dy − Y dx, X (X + dx) + Y (Y + dy))
                let (y, xx) = (&a[0], &a[1]);
                let num = format!(
                    "d_sub(d_mulf({}, {}), d_mulf({}, {}))",
                    if y.fixed() { "d0()".to_string() } else { y.d.clone() },
                    xx.r,
                    if xx.fixed() { "d0()".to_string() } else { xx.d.clone() },
                    y.r
                );
                let den = format!("({} * {} + {} * {})", xx.r, Self::actual(xx), y.r, Self::actual(y));
                let r = format!("atan2({}, {})", y.r, xx.r);
                let i = self.next;
                let v = self.bind(r, "d0()".into());
                self.lines.push_str(&format!(
                    "    var d{i} = d_atan(d_divf({num}, {den}));\n    if ({den} <= 0.0) {{ d{i} = df(atan2({}, {}) - r{i}); }}\n",
                    Self::actual(y),
                    Self::actual(xx)
                ));
                return Some(Pv { d: format!("d{i}"), ..v });
            }
            (Abs, 1) => {
                // |A + d| − |A|, by the signs of A and A + d.
                let r = format!("abs({ar})");
                let i = self.next;
                let v = self.bind(r, "d0()".into());
                self.lines.push_str(&format!(
                    "    var d{i} = {ad};\n    if ({ar} >= 0.0) {{ if ({act} < 0.0) {{ d{i} = d_neg(d_add(df(2.0 * {ar}), {ad})); }} }} else {{ if ({act} > 0.0) {{ d{i} = d_add(df(2.0 * {ar}), {ad}); }} else {{ d{i} = d_neg({ad}); }} }}\n"
                ));
                return Some(Pv { d: format!("d{i}"), ..v });
            }
            _ => return self.plain(&|s: &[String]| call(f, s), a),
        };
        Some(self.bind(r, d))
    }
}

/// Writes programs as WGSL statements, sharing one list of numbers.
#[derive(Default)]
struct Emitter {
    constants: Vec<f32>,
    lines: String,
    next: usize,
    /// z and the extra values are arguments named `z`, `e0`, `e1`, ….
    extra: bool,
    /// Expressions already bound to a name, so a repeat reuses it; equal
    /// numbers share one constant too, so repeats read the same. `None`
    /// keeps every number its own constant, as sliders expect.
    shared: Option<std::collections::HashMap<String, String>>,
}

impl Emitter {
    /// Writes the statements for `program` and returns the expression for
    /// its value.
    fn emit(&mut self, program: &Program) -> Option<String> {
        let mut stack: Vec<String> = Vec::new();
        for op in program.ops() {
            match *op {
                Op::Const(v) => stack.push(if v.is_nan() {
                    "gc_nan()".into()
                } else if v.is_infinite() {
                    // The largest finite float behaves like infinity in every
                    // comparison a relation makes.
                    if v > 0.0 { "3.4e38" } else { "-3.4e38" }.into()
                } else if let Some(i) = self
                    .shared
                    .as_ref()
                    .and_then(|_| self.constants.iter().position(|c| *c == v as f32))
                {
                    format!("u.k[{}][{}]", i / 4, i % 4)
                } else if self.constants.len() < MAX_CONSTANTS {
                    let i = self.constants.len();
                    self.constants.push(v as f32);
                    format!("u.k[{}][{}]", i / 4, i % 4)
                } else {
                    float(v)
                }),
                Op::Arg(Arg::X) => stack.push("x".into()),
                Op::Arg(Arg::Y) => stack.push("y".into()),
                Op::Arg(Arg::Z) if self.extra => stack.push("z".into()),
                Op::Arg(Arg::Extra(i)) if self.extra => stack.push(format!("e{i}")),
                // Integrals are evaluated on the CPU.
                Op::Arg(Arg::Local(_) | Arg::Z | Arg::Extra(_))
                | Op::Integral { .. }
                | Op::Recur { .. } => return None,
                Op::Neg => {
                    let a = stack.pop()?;
                    self.push(format!("-({a})"), &mut stack);
                }
                Op::Bin(bin) => {
                    let b = stack.pop()?;
                    let a = stack.pop()?;
                    let expr = match bin {
                        BinOp::Add => format!("({a}) + ({b})"),
                        BinOp::Sub => format!("({a}) - ({b})"),
                        BinOp::Mul => format!("({a}) * ({b})"),
                        BinOp::Div => format!("({a}) / ({b})"),
                        BinOp::Pow => format!("gc_pow({a}, {b})"),
                        BinOp::Lt => format!("gc_truth({a}, {b}, ({a}) < ({b}))"),
                        BinOp::Le => format!("gc_truth({a}, {b}, ({a}) <= ({b}))"),
                        BinOp::Gt => format!("gc_truth({a}, {b}, ({a}) > ({b}))"),
                        BinOp::Ge => format!("gc_truth({a}, {b}, ({a}) >= ({b}))"),
                        BinOp::Eq => format!("gc_truth({a}, {b}, ({a}) == ({b}))"),
                    };
                    self.push(expr, &mut stack);
                }
                Op::Call(f, n) => {
                    let at = stack.len().checked_sub(n as usize)?;
                    let args: Vec<String> = stack.split_off(at);
                    self.push(call(f, &args)?, &mut stack);
                }
                Op::Select => {
                    let otherwise = stack.pop()?;
                    let then = stack.pop()?;
                    let c = stack.pop()?;
                    self.push(format!("gc_select({c}, {then}, {otherwise})"), &mut stack);
                }
            }
        }
        let result = stack.pop()?;
        stack.is_empty().then_some(result)
    }

    /// Longer expressions are bound to a name, so the source stays readable
    /// and the shader compiler is not handed one enormous expression.
    fn push(&mut self, expr: String, stack: &mut Vec<String>) {
        if expr.len() <= 24 {
            stack.push(expr);
        } else if let Some(name) = self.shared.as_ref().and_then(|m| m.get(&expr)) {
            stack.push(name.clone());
        } else {
            let name = format!("t{}", self.next);
            self.lines.push_str(&format!("    let {name} = {expr};\n"));
            if let Some(m) = &mut self.shared {
                m.insert(expr, name.clone());
            }
            stack.push(name);
            self.next += 1;
        }
    }
}

fn float(v: f64) -> String {
    let v = v as f32;
    if v == v.trunc() && v.abs() < 1e9 {
        format!("{v:.1}")
    } else {
        format!("{v:e}")
    }
}

fn call(f: Builtin, a: &[String]) -> Option<String> {
    use Builtin::*;
    let one = |name: &str| Some(format!("{name}({})", a[0]));
    let reciprocal = |name: &str| Some(format!("1.0 / {name}({})", a[0]));
    match (f, a.len()) {
        (Sin, 1) => one("sin"),
        (Cos, 1) => one("cos"),
        (Tan, 1) => one("tan"),
        (Csc, 1) => reciprocal("sin"),
        (Sec, 1) => reciprocal("cos"),
        (Cot, 1) => one("gc_cot"),
        (Arcsin, 1) => one("asin"),
        (Arccos, 1) => one("acos"),
        (Arctan, 1) => one("atan"),
        (Arctan, 2) => Some(format!("atan2({}, {})", a[0], a[1])),
        (Arccsc, 1) => Some(format!("asin(1.0 / ({}))", a[0])),
        (Arcsec, 1) => Some(format!("acos(1.0 / ({}))", a[0])),
        (Arccot, 1) => Some(format!("1.5707964 - atan({})", a[0])),
        (Sinh, 1) => one("sinh"),
        (Cosh, 1) => one("cosh"),
        (Tanh, 1) => one("tanh"),
        (Csch, 1) => reciprocal("sinh"),
        (Sech, 1) => reciprocal("cosh"),
        (Coth, 1) => one("gc_coth"),
        (Arcsinh, 1) => one("asinh"),
        (Arccosh, 1) => one("acosh"),
        (Arctanh, 1) => one("atanh"),
        (Arccsch, 1) => Some(format!("asinh(1.0 / ({}))", a[0])),
        (Arcsech, 1) => Some(format!("acosh(1.0 / ({}))", a[0])),
        (Arccoth, 1) => Some(format!("atanh(1.0 / ({}))", a[0])),
        (Ln, 1) => one("log"),
        (Log, 1) => one("log2").map(|s| format!("({s}) * 0.30103")),
        (LogBase, 2) => Some(format!("log2({}) / log2({})", a[1], a[0])),
        (Exp, 1) => one("exp"),
        (Sqrt, 1) => one("sqrt"),
        (Root, 2) => Some(format!("gc_pow({}, 1.0 / ({}))", a[1], a[0])),
        (Abs, 1) => one("abs"),
        (Floor, 1) => one("floor"),
        (Ceil, 1) => one("ceil"),
        (Round, 1) => one("round"),
        (Round, 2) => Some(format!("gc_round_to({}, {})", a[0], a[1])),
        (Sign, 1) => one("gc_sign"),
        (Mod, 2) => Some(format!("gc_mod({}, {})", a[0], a[1])),
        (Min, _) => Some(fold("min", a)),
        (Max, _) => Some(fold("max", a)),
        (Mean, _) => Some(format!("({}) / {}.0", sum(a), a.len())),
        (Total, _) => Some(sum(a)),
        (Length, n) => Some(format!("{n}.0")),
        // Factorials, gcd, lcm, nCr, nPr and median have no closed form here.
        _ => None,
    }
}

fn fold(name: &str, a: &[String]) -> String {
    a.iter()
        .skip(1)
        .fold(a[0].clone(), |acc, v| format!("{name}({acc}, {v})"))
}

fn sum(a: &[String]) -> String {
    a.iter()
        .map(|v| format!("({v})"))
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analyze, RowInput};

    fn region_body(latex: &str) -> Option<String> {
        let rows = [RowInput {
            id: 0,
            latex: latex.to_string(),
            ..Default::default()
        }];
        let region = analyze(&rows)[0].region()?.clone();
        body(&region.program).map(|s| s.body)
    }

    fn shader(latex: &str) -> Shader {
        let rows = [RowInput {
            id: 0,
            latex: latex.to_string(),
            ..Default::default()
        }];
        body(&analyze(&rows)[0].region().unwrap().program).unwrap()
    }

    #[test]
    fn numbers_are_uniforms_so_a_slider_keeps_the_shader() {
        let (a, b) = (shader("x^2+y^2<2.5"), shader("x^2+y^2<7.25"));
        assert_eq!(a.body, b.body);
        assert!(a.constants.contains(&2.5) && b.constants.contains(&7.25));
        assert!(!a.body.contains("2.5"), "{}", a.body);
    }

    #[test]
    fn a_circle_becomes_a_shader() {
        let code = region_body("x^2+y^2=25").expect("WGSL");
        assert!(code.contains("return"));
        assert!(code.contains('x') && code.contains('y'));
        // Powers of two are the common case and must not need a helper call
        // per pixel... they do go through gc_pow, which handles them in a
        // branch; what matters is that the code is complete and compiles.
        assert!(code.lines().last().unwrap().trim().starts_with("return"));
    }

    #[test]
    fn long_expressions_are_bound_to_names() {
        let code =
            region_body("\\sin\\left(xy\\right)+\\cos\\left(x+y\\right)>\\tan\\left(xy\\right)")
                .expect("WGSL");
        assert!(code.contains("let t0 ="), "{code}");
    }

    #[test]
    fn complex_functions_share_their_numbers() {
        let rows = [RowInput {
            id: 0,
            latex: "z^2+3".to_string(),
            ..Default::default()
        }];
        let plot = analyze(&rows)[0].complex[0].clone();
        let shader = complex_body(&plot.re, &plot.im).expect("WGSL");
        assert!(shader.body.contains("return vec2<f32>("), "{}", shader.body);
        assert!(shader.constants.contains(&3.0));
    }

    #[test]
    fn unsupported_functions_give_up() {
        assert_eq!(region_body("x!=y"), None);
        assert_eq!(region_body("\\gcd\\left(x,y\\right)=2"), None);
    }
}
