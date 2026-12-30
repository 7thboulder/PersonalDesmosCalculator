//! Function calls and their arguments.

use super::*;

impl Parser {
    pub(super) fn function(&mut self, name: &str) -> Result<Expr, String> {
        // Desmos 3D's sphere(C, r): the surface over u and v from 0 to 1.
        if name == "sphere" {
            if self.peek() != Some(&Tok::LParen) {
                return Err("Try sphere(C, r), with C the centre".into());
            }
            let args = self.paren_args()?;
            let [centre, r] = args.as_slice() else {
                return Err("Try sphere(C, r), with C the centre".into());
            };
            let (cx, cy, cz) = match centre {
                Expr::Point(a, b) => ((**a).clone(), (**b).clone(), Expr::Num(0.0)),
                Expr::Point3(a, b, c) => ((**a).clone(), (**b).clone(), (**c).clone()),
                c => (
                    Expr::Coord(Box::new(c.clone()), Coord::X),
                    Expr::Coord(Box::new(c.clone()), Coord::Y),
                    Expr::Coord(Box::new(c.clone()), Coord::Z),
                ),
            };
            let pi = || Expr::Var("pi".into());
            let mul = |a: Expr, b: Expr| Expr::bin(Expr::Mul, a, b);
            let polar = mul(pi(), Expr::Var("u".into()));
            let around = mul(mul(Expr::Num(2.0), pi()), Expr::Var("v".into()));
            let call = |b: Builtin, e: &Expr| Expr::Call(b, vec![e.clone()]);
            let sin_u = call(Builtin::Sin, &polar);
            let x = mul(r.clone(), mul(sin_u.clone(), call(Builtin::Cos, &around)));
            let y = mul(r.clone(), mul(sin_u, call(Builtin::Sin, &around)));
            let z = mul(r.clone(), call(Builtin::Cos, &polar));
            return Ok(Expr::Point3(
                Box::new(Expr::bin(Expr::Add, cx, x)),
                Box::new(Expr::bin(Expr::Add, cy, y)),
                Box::new(Expr::bin(Expr::Add, cz, z)),
            ));
        }
        if let Some(shape) = ShapeFn::from_name(name) {
            if self.peek() != Some(&Tok::LParen) {
                return Err(format!("Function '{name}' needs parentheses"));
            }
            // `mandelbrot()`, `random()` and `normaldist()` need nothing more.
            let bare = matches!(
                shape,
                ShapeFn::Mandelbrot | ShapeFn::Random | ShapeFn::Dist(_)
            );
            if bare && self.toks.get(self.pos + 1) == Some(&Tok::RParen) {
                self.pos += 2;
                return Ok(Expr::Shape(shape, Vec::new()));
            }
            return Ok(Expr::Shape(shape, self.paren_args()?));
        }
        // cdf(D, x) and pdf(D, x): D.cdf(x) and D.pdf(x) written as calls.
        if let Some(method @ (crate::ast::Method::Cdf | crate::ast::Method::Pdf)) =
            crate::ast::Method::from_name(name)
        {
            if self.peek() != Some(&Tok::LParen) {
                return Err(format!(
                    "Try {name}(D, x), with D a distribution like normaldist(0, 1)"
                ));
            }
            let args = self.paren_args()?;
            if args.len() < 2 {
                return Err(format!(
                    "Try {name}(D, x), with D a distribution like normaldist(0, 1)"
                ));
            }
            return Ok(Expr::Shape(ShapeFn::Method(method), args));
        }
        if name == "tone" {
            return Err(
                "tone() plays a sound in Desmos; this calculator doesn't play sounds".into(),
            );
        }
        // div(F) and curl(F) of a vector field: worked out once every
        // row's definitions are known (see `analyze::vector_ops`).
        if name == "div" || name == "curl" {
            let args = if self.peek() == Some(&Tok::LParen) {
                self.paren_args()?
            } else {
                vec![self.bare_argument(name)?]
            };
            if args.len() != 1 {
                return Err(format!("{name} takes one vector field, like {name}(F)"));
            }
            return Ok(Expr::Apply(name.to_owned(), args));
        }
        // proj, comp and grad while Solve reads vectors: proj(a, b) or
        // proj_b a, the projection of a onto b.
        // In the calculator, proj also draws the projection (see
        // `matrix::visuals`).
        if (crate::lexer::vector_ops() && matches!(name, "proj" | "comp" | "grad"))
            || name == "proj"
        {
            if name != "grad" && self.eat(&Tok::Underscore) {
                let onto = if self.eat(&Tok::LBrace) {
                    let e = self.expr()?;
                    self.expect(&Tok::RBrace)?;
                    e
                } else {
                    self.primary()?
                };
                let of = self.term()?;
                return Ok(Expr::Apply(name.to_owned(), vec![of, onto]));
            }
            let args = if self.peek() == Some(&Tok::LParen) {
                self.paren_args()?
            } else {
                vec![self.bare_argument(name)?]
            };
            return Ok(Expr::Apply(name.to_owned(), args));
        }
        // Matrix functions are worked out before anything else, by name.
        if crate::matrix::is_function(name) {
            if self.peek() != Some(&Tok::LParen) {
                return Err(format!(
                    "Function '{name}' needs parentheses, like {name}(A)"
                ));
            }
            return Ok(Expr::Apply(name.to_owned(), self.paren_args()?));
        }
        let mut builtin =
            builtins::from_name(name).ok_or_else(|| format!("'{name}' isn't supported yet"))?;
        let mut power = None;
        let mut base = None;
        if self.eat(&Tok::Caret) {
            let exponent = self.script()?;
            match (exponent.as_literal(), builtin.inverse()) {
                (Some(-1.0), Some(inverse)) => builtin = inverse,
                _ => power = Some(exponent),
            }
        }
        if builtin == Builtin::Log && self.eat(&Tok::Underscore) {
            base = Some(self.script()?);
            builtin = Builtin::LogBase;
        }
        // Li_s(x): the order is the subscript.
        if builtin == Builtin::Polylog {
            if !self.eat(&Tok::Underscore) {
                return Err("Li needs its order as a subscript, like Li_2(x)".into());
            }
            base = Some(self.script()?);
        }
        let mut args = if self.peek() == Some(&Tok::LParen) {
            self.paren_args()?
        } else {
            vec![self.bare_argument(name)?]
        };
        if let Some(base) = base {
            if args.len() != 1 {
                return Err(format!("Function '{name}' takes 1 argument"));
            }
            args.insert(0, base);
        }
        let arity = builtin.arity();
        if args.len() < arity.min || args.len() > arity.max {
            return Err(match (arity.min, arity.max) {
                (1, 1) => format!("Function '{name}' takes 1 argument"),
                (min, max) if min == max => format!("Function '{name}' takes {min} arguments"),
                (min, usize::MAX) => format!("Function '{name}' needs at least {min} argument"),
                (min, max) => format!("Function '{name}' takes {min} to {max} arguments"),
            });
        }
        let call = Expr::Call(builtin, args);
        Ok(match power {
            Some(p) => Expr::bin(Expr::Pow, call, p),
            None => call,
        })
    }

    /// `\sin 2x` takes the product that follows, stopping at another named
    /// function, so `\sin x\cos x` is sin(x)·cos(x).
    pub(super) fn bare_argument(&mut self, name: &str) -> Result<Expr, String> {
        if self.peek().is_none() || !(self.starts_factor() || self.peek() == Some(&Tok::Minus)) {
            return Err(format!("Function '{name}' needs an argument"));
        }
        let mut e = if self.eat(&Tok::Minus) {
            Expr::Neg(Box::new(self.power()?))
        } else {
            self.power()?
        };
        while self.starts_factor() && !matches!(self.peek(), Some(Tok::OpName(_))) {
            e = Expr::bin(Expr::Mul, e, self.power()?);
        }
        Ok(e)
    }
}
