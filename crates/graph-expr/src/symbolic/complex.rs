//! Real and imaginary parts of expressions with i in them, taking every
//! variable as real: what `real(…)`, `imag(…)` and `conj(…)` mean in Solve.

use super::sym::*;

/// (Re z, Im z), or None for a part of z this can't split (a function of a
/// complex argument other than e^z, sin, cos, sinh and cosh).
pub fn parts(z: &Sym) -> Option<(Sym, Sym)> {
    if !z.has("i") {
        return Some((z.clone(), n(0)));
    }
    Some(match z {
        Sym::Var(v) if v == "i" => (n(0), n(1)),
        Sym::Add(xs) => {
            let (mut re, mut im) = (Vec::new(), Vec::new());
            for x in xs {
                let (a, b) = parts(x)?;
                re.push(a);
                im.push(b);
            }
            (add(re), add(im))
        }
        Sym::Mul(xs) => {
            let mut acc = (n(1), n(0));
            for x in xs {
                acc = times(&acc, &parts(x)?);
            }
            acc
        }
        Sym::Pow(b, e) if **b == var("e") => {
            // e^(a+bi) = e^a (cos b + i sin b).
            let (a, t) = parts(e)?;
            let r = exp(a);
            (
                mul2(r.clone(), func(Func::Cos, t.clone())),
                mul2(r, func(Func::Sin, t)),
            )
        }
        Sym::Pow(b, e) => {
            let k = e.as_q().filter(|q| q.is_int() && q.n.abs() <= 12)?.n;
            let w = parts(b)?;
            let mut acc = (n(1), n(0));
            for _ in 0..k.abs() {
                acc = times(&acc, &w);
            }
            if k < 0 {
                // 1/(a+bi) = (a−bi)/(a²+b²)
                let (a, b) = acc;
                let size = add2(powi(a.clone(), 2), powi(b.clone(), 2));
                (div(a, size.clone()), neg(div(b, size)))
            } else {
                acc
            }
        }
        Sym::Fn(f, a) => {
            let (x, y) = parts(a)?;
            match f {
                // sin(x+iy) = sin x cosh y + i cos x sinh y
                Func::Sin => (
                    mul2(func(Func::Sin, x.clone()), func(Func::Cosh, y.clone())),
                    mul2(func(Func::Cos, x), func(Func::Sinh, y)),
                ),
                Func::Cos => (
                    mul2(func(Func::Cos, x.clone()), func(Func::Cosh, y.clone())),
                    neg(mul2(func(Func::Sin, x), func(Func::Sinh, y))),
                ),
                Func::Sinh => (
                    mul2(func(Func::Sinh, x.clone()), func(Func::Cos, y.clone())),
                    mul2(func(Func::Cosh, x), func(Func::Sin, y)),
                ),
                Func::Cosh => (
                    mul2(func(Func::Cosh, x.clone()), func(Func::Cos, y.clone())),
                    mul2(func(Func::Sinh, x), func(Func::Sin, y)),
                ),
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn times((a, b): &(Sym, Sym), (c, d): &(Sym, Sym)) -> (Sym, Sym) {
    (
        sub(mul2(a.clone(), c.clone()), mul2(b.clone(), d.clone())),
        add2(mul2(a.clone(), d.clone()), mul2(b.clone(), c.clone())),
    )
}
