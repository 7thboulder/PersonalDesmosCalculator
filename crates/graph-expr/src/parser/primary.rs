//! The smallest pieces of an expression: numbers, names, brackets and the
//! like.

use super::*;

impl Parser {
    pub(super) fn primary(&mut self) -> Result<Expr, String> {
        let tok = self.next().ok_or("Incomplete expression")?;
        match tok {
            Tok::Num(v) => Ok(Expr::Num(v)),
            Tok::Unit(text) => Ok(Expr::Unit(Box::new(crate::units::parse_unit(&text)?))),
            Tok::Letter(letter) if letter == "nabla" => {
                // ∇·F, ∇×F and ∇²f while Solve reads vectors.
                if self.eat(&Tok::VDot) {
                    return Ok(Expr::Apply("div".into(), vec![self.unary()?]));
                }
                if self.eat(&Tok::Cross) {
                    return Ok(Expr::Apply("curl".into(), vec![self.unary()?]));
                }
                if crate::lexer::vector_ops() && self.peek() == Some(&Tok::Caret) {
                    let two = |t: Option<&Tok>| matches!(t, Some(Tok::Num(v)) if *v == 2.0);
                    let at = |k: usize| self.toks.get(self.pos + k);
                    let used = if two(at(1)) {
                        2
                    } else if at(1) == Some(&Tok::LBrace)
                        && two(at(2))
                        && at(3) == Some(&Tok::RBrace)
                    {
                        4
                    } else {
                        0
                    };
                    if used > 0 {
                        self.pos += used;
                        return Ok(Expr::Apply(LAPLACIAN.into(), vec![self.term()?]));
                    }
                }
                // `\nabla f`: the gradient, a point of partial derivatives.
                if !(self.starts_factor() || self.peek() == Some(&Tok::Minus)) {
                    return Err("∇ needs something to take the gradient of".into());
                }
                // ∇F(a, b) · ∇G(a, b): a call is the whole body, so a dot
                // or cross after it stays outside.
                let call = matches!(self.toks.get(self.pos), Some(Tok::Letter(_)))
                    && self.toks.get(self.pos + 1) == Some(&Tok::LParen);
                let body = if call { self.unary()? } else { self.term()? };
                Ok(gradient(body))
            }
            // Only meaningful in the fraction of a partial derivative; a
            // stray one is caught once the whole row is read.
            Tok::Letter(letter) if letter == "partial" => Ok(Expr::Var(letter)),
            Tok::Letter(letter) => {
                // `H_{2n-1}`: a subscript holding an expression.
                if let Some(index) = self.subscript_expr()? {
                    let name = format!("{letter}_");
                    // `J_{n+1}(x)`: a Bessel function of order n+1.
                    if crate::builtins::bessel(&letter).is_some()
                        && self.peek() == Some(&Tok::LParen)
                    {
                        let mut args = vec![index];
                        args.extend(self.paren_args()?);
                        return Ok(Expr::Apply(name, args));
                    }
                    return Ok(Expr::Apply(name, vec![index]));
                }
                let name = self.subscripted(letter)?;
                // f^{(5)}(2): the fifth derivative of f at 2.
                if let Some((order, used)) = self.derivative_order(&name) {
                    self.pos += used;
                    let args = self.paren_args()?;
                    return Ok(Expr::Prime(name, order, args));
                }
                let mut primes = 0;
                while self.eat(&Tok::Prime) {
                    primes += 1;
                }
                if primes > 0 {
                    if self.peek() != Some(&Tok::LParen) {
                        return Err(format!(
                            "{name}{} needs an argument, like {name}{}(x)",
                            "'".repeat(primes as usize),
                            "'".repeat(primes as usize)
                        ));
                    }
                    let args = self.paren_args()?;
                    return Ok(Expr::Prime(name, primes, args));
                }
                if self.peek() == Some(&Tok::LParen) {
                    let args = self.paren_args()?;
                    return Ok(Expr::Apply(name, args));
                }
                Ok(Expr::Var(name))
            }
            Tok::OpName(name) => self.function(&name),
            Tok::Binom => {
                self.expect(&Tok::LBrace)?;
                let n = self.expr()?;
                self.expect(&Tok::RBrace)?;
                self.expect(&Tok::LBrace)?;
                let k = self.expr()?;
                self.expect(&Tok::RBrace)?;
                Ok(Expr::Call(Builtin::NCr, vec![n, k]))
            }
            Tok::Frac => {
                self.expect(&Tok::LBrace)?;
                let num = self.expr()?;
                self.expect(&Tok::RBrace)?;
                self.expect(&Tok::LBrace)?;
                let den = self.expr()?;
                self.expect(&Tok::RBrace)?;
                // `\frac{\partial f}{\partial x}`: what to differentiate is on
                // top, after the ∂.
                if let Some((d, body)) = leading_d(&num) {
                    if let Some(vars) = derivative_vars(&d, &den)? {
                        let partial = vars
                            .into_iter()
                            .rev()
                            .fold(body.clone(), |b, v| Expr::Derivative(v, Box::new(b)));
                        // ∂F/∂x(a, b): at a point, right after the fraction.
                        if matches!(body, Expr::Var(_)) && self.peek() == Some(&Tok::LParen) {
                            let args = match self.primary()? {
                                Expr::Point(a, b) => vec![*a, *b],
                                Expr::Point3(a, b, c) => vec![*a, *b, *c],
                                e => vec![e],
                            };
                            let mut all = vec![partial];
                            all.extend(args);
                            return Ok(Expr::Apply(PARTIAL_AT.into(), all));
                        }
                        return Ok(partial);
                    }
                }
                if let Some(vars) = derivative_vars(&num, &den)? {
                    if self.peek().is_none()
                        || !(self.starts_factor() || self.peek() == Some(&Tok::Minus))
                    {
                        return Err(format!("d/d{} needs something to differentiate", vars[0]));
                    }
                    let body = self.term()?;
                    // The variable next to the body is the first one used.
                    return Ok(vars
                        .into_iter()
                        .rev()
                        .fold(body, |b, v| Expr::Derivative(v, Box::new(b))));
                }
                Ok(Expr::bin(Expr::Div, num, den))
            }
            Tok::Sqrt => {
                let index = if self.eat(&Tok::LBracket) {
                    let index = self.expr()?;
                    self.expect(&Tok::RBracket)?;
                    Some(index)
                } else {
                    None
                };
                self.expect(&Tok::LBrace)?;
                let radicand = self.expr()?;
                self.expect(&Tok::RBrace)?;
                Ok(match index {
                    Some(n) => Expr::Call(Builtin::Root, vec![n, radicand]),
                    None => Expr::Call(Builtin::Sqrt, vec![radicand]),
                })
            }
            Tok::LParen => {
                let e = self.expr()?;
                if e.is_action() {
                    // `(a \to 1, b \to 2)` groups actions.
                    let mut actions = vec![e];
                    while self.eat(&Tok::Comma) {
                        actions.push(self.expr()?);
                    }
                    self.expect(&Tok::RParen)?;
                    return Ok(Expr::Actions(actions));
                }
                if self.eat(&Tok::Comma) {
                    let y = self.expr()?;
                    if self.eat(&Tok::Comma) {
                        let z = self.expr()?;
                        if self.peek() == Some(&Tok::Comma) {
                            return Err("Points have at most three coordinates".into());
                        }
                        self.expect(&Tok::RParen)?;
                        return Ok(Expr::Point3(Box::new(e), Box::new(y), Box::new(z)));
                    }
                    self.expect(&Tok::RParen)?;
                    return Ok(Expr::Point(Box::new(e), Box::new(y)));
                }
                self.expect(&Tok::RParen)?;
                Ok(e)
            }
            Tok::AbsOpen => {
                let e = self.expr()?;
                self.expect(&Tok::AbsClose)?;
                Ok(Expr::Call(Builtin::Abs, vec![e]))
            }
            Tok::Pipe => {
                self.pipe_depth += 1;
                let e = self.expr();
                self.pipe_depth -= 1;
                let e = e?;
                self.expect(&Tok::Pipe)?;
                Ok(Expr::Call(Builtin::Abs, vec![e]))
            }
            Tok::LBrace => {
                let e = self.expr()?;
                self.expect(&Tok::RBrace)?;
                Ok(e)
            }
            Tok::LBracket => self.list(),
            Tok::MatrixOpen => self.matrix(),
            Tok::LCurly => self.piecewise(),
            Tok::Sum => self.repeat(Repeat::Sum),
            Tok::Prod => self.repeat(Repeat::Product),
            Tok::Int => self.integral(),
            Tok::Lim => self.limit(),
            Tok::Unsupported(name) if name == "langle" => {
                Err("⟨a, b⟩ is a vector for Solve; on the graph write it as a point, (a, b)".into())
            }
            Tok::Unsupported(name) if name == "iint" || name == "oiint" => {
                Err("A surface integral: press Solve to work it out".into())
            }
            Tok::Unsupported(name) if name == "oint" => {
                Err("A contour integral: press Solve to work it out".into())
            }
            Tok::Unsupported(name) => Err(format!("'\\{name}' isn't supported yet")),
            Tok::EmptySet => Ok(Expr::List(Vec::new())),
            Tok::NumSet(_) => {
                Err("A number system is a set: use it after ∈, as in n ∈ ℕ, or in ∀n∈ℕ".into())
            }
            other => Err(unexpected(&other)),
        }
    }
}
