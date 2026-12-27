//! Sums, products, powers, scripts and postfix forms.

use super::*;

impl Parser {
    pub(super) fn sum(&mut self) -> Result<Expr, String> {
        let mut e = self.term()?;
        loop {
            if self.eat(&Tok::Plus) {
                e = Expr::bin(Expr::Add, e, self.term()?);
            } else if self.eat(&Tok::Minus) {
                e = Expr::bin(Expr::Sub, e, self.term()?);
            } else {
                return Ok(e);
            }
        }
    }

    pub(super) fn term(&mut self) -> Result<Expr, String> {
        let mut e = self.unary()?;
        loop {
            if self.eat(&Tok::Mul) {
                e = Expr::bin(Expr::Mul, e, self.unary()?);
            } else if self.eat(&Tok::Cross) {
                e = Expr::Apply(CROSS.into(), vec![e, self.unary()?]);
            } else if self.eat(&Tok::VDot) {
                e = Expr::Apply(DOT.into(), vec![e, self.unary()?]);
            } else if self.eat(&Tok::Div) {
                e = Expr::bin(Expr::Div, e, self.unary()?);
            } else if self.starts_factor() {
                e = Expr::bin(Expr::Mul, e, self.power()?);
            } else {
                return Ok(e);
            }
        }
    }

    /// Whether the next tokens are the `dx` that closes an integral.
    pub(super) fn at_differential(&self) -> bool {
        self.integral_depth > 0
            && matches!(self.toks.get(self.pos), Some(Tok::Letter(d)) if d == "d")
            && matches!(self.toks.get(self.pos + 1), Some(Tok::Letter(_)))
    }

    pub(super) fn starts_factor(&self) -> bool {
        if self.at_differential() {
            return false;
        }
        match self.peek() {
            // `for` ends the body of a list comprehension.
            Some(Tok::OpName(n)) if n == "for" => false,
            Some(
                Tok::Num(_)
                | Tok::Letter(_)
                | Tok::OpName(_)
                | Tok::Frac
                | Tok::Binom
                | Tok::Sqrt
                | Tok::LParen
                | Tok::AbsOpen
                | Tok::LBrace
                | Tok::LBracket
                | Tok::MatrixOpen
                | Tok::LCurly
                | Tok::Sum
                | Tok::Prod
                | Tok::Int
                | Tok::Lim
                | Tok::Unit(_)
                | Tok::Unsupported(_),
            ) => true,
            Some(Tok::Pipe) => self.pipe_depth == 0,
            _ => false,
        }
    }

    pub(super) fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(&Tok::Minus) {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Plus) {
            return self.unary();
        }
        self.power()
    }

    pub(super) fn power(&mut self) -> Result<Expr, String> {
        let base = self.postfix()?;
        if self.eat(&Tok::Caret) {
            let exponent = self.script()?;
            let mut e = Expr::bin(Expr::Pow, base, exponent);
            while self.eat(&Tok::Bang) {
                e = Expr::Factorial(Box::new(e));
            }
            return Ok(e);
        }
        Ok(base)
    }

    /// The contents of a superscript or subscript: `{...}` or one token.
    pub(super) fn script(&mut self) -> Result<Expr, String> {
        if self.eat(&Tok::LBrace) {
            let e = self.expr()?;
            self.expect(&Tok::RBrace)?;
            return Ok(e);
        }
        match self.next() {
            Some(Tok::Num(v)) => Ok(Expr::Num(v)),
            Some(Tok::Letter(l)) => Ok(Expr::Var(l)),
            Some(Tok::Minus) => Ok(Expr::Neg(Box::new(self.script()?))),
            Some(t) => Err(unexpected(&t)),
            None => Err("Incomplete expression".into()),
        }
    }

    pub(super) fn postfix(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        loop {
            if self.eat(&Tok::Bang) {
                e = Expr::Factorial(Box::new(e));
            } else if self.eat(&Tok::Percent) {
                // 15% is 15/100, and 15% of 80 is 15/100 times 80.
                e = Expr::bin(Expr::Div, e, Expr::Num(100.0));
                let of_name = matches!(self.peek(), Some(Tok::OpName(n)) if n == "of");
                let of_letters = matches!(self.peek(), Some(Tok::Letter(l)) if l == "o")
                    && matches!(self.toks.get(self.pos + 1), Some(Tok::Letter(l)) if l == "f");
                if of_name || of_letters {
                    self.pos += if of_name { 1 } else { 2 };
                    let of = self.power()?;
                    e = Expr::bin(Expr::Mul, e, of);
                }
            } else if self.peek() == Some(&Tok::LBracket) && indexable(&e) {
                self.pos += 1;
                if let Some(mask) = self.filter() {
                    e = Expr::Filter(Box::new(e), Box::new(mask));
                    continue;
                }
                // `L[3...]`: from the third element to the last.
                if let Some(start) = self.open_range() {
                    let end = Expr::Call(Builtin::Length, vec![e.clone()]);
                    e = Expr::Index(
                        Box::new(e),
                        Box::new(Expr::Range(Box::new(start), None, Box::new(end))),
                    );
                    continue;
                }
                let index = match self.list()? {
                    Expr::List(mut items) if items.len() == 1 => items.remove(0),
                    other => other,
                };
                e = Expr::Index(Box::new(e), Box::new(index));
            } else if self.eat(&Tok::Dot) {
                // `T.p`, `T.pleft`, `T.conf(0.95).lower`, `T.null(2).p`:
                // values read off a test or an interval.
                if let Some((prop, len)) = self.test_prop() {
                    use crate::ast::TestProp;
                    self.pos += len;
                    // `T.conf(c).lower`: the bound of the interval at level c.
                    if let Expr::Shape(ShapeFn::TestValue(TestProp::Conf), parts) = &e {
                        if matches!(prop, TestProp::Lower | TestProp::Upper) {
                            e = Expr::Shape(ShapeFn::TestValue(prop), parts.clone());
                            continue;
                        }
                    }
                    if matches!(prop, TestProp::Null | TestProp::Conf) {
                        let args = self.paren_args()?;
                        if args.len() != 1 {
                            return Err("Try T.null(v), or T.conf(0.95).lower".into());
                        }
                        let mut all = vec![e];
                        all.extend(args);
                        e = Expr::Shape(ShapeFn::TestValue(prop), all);
                    } else {
                        e = Expr::Shape(ShapeFn::TestValue(prop), vec![e]);
                    }
                    continue;
                }
                e = match self.next() {
                    Some(Tok::Letter(l)) if l == "x" => Expr::Coord(Box::new(e), Coord::X),
                    Some(Tok::Letter(l)) if l == "y" => Expr::Coord(Box::new(e), Coord::Y),
                    Some(Tok::Letter(l)) if l == "z" => Expr::Coord(Box::new(e), Coord::Z),
                    Some(Tok::OpName(n)) if n == "length" => Expr::Call(Builtin::Length, vec![e]),
                    Some(Tok::OpName(n)) if crate::ast::Method::from_name(&n).is_some() => {
                        let method = crate::ast::Method::from_name(&n).expect("checked");
                        let mut args = vec![e];
                        if self.peek() == Some(&Tok::LParen) {
                            // `D.random()` takes nothing.
                            if self.toks.get(self.pos + 1) == Some(&Tok::RParen) {
                                self.pos += 2;
                            } else {
                                args.extend(self.paren_args()?);
                            }
                        } else if method != crate::ast::Method::Random {
                            return Err(format!("Try .{n}(x)"));
                        }
                        Expr::Shape(ShapeFn::Method(method), args)
                    }
                    // L.sort, L.max, L.mean(), L.count: any function whose
                    // first argument is a list, as Desmos allows.
                    Some(Tok::OpName(n)) if ShapeFn::from_name(&n).is_some() || builtins::from_name(&n).is_some() => {
                        let mut args = vec![e];
                        if self.peek() == Some(&Tok::LParen) {
                            if self.toks.get(self.pos + 1) == Some(&Tok::RParen) {
                                self.pos += 2;
                            } else {
                                args.extend(self.paren_args()?);
                            }
                        }
                        match ShapeFn::from_name(&n) {
                            Some(shape) => Expr::Shape(shape, args),
                            None => {
                                let b = builtins::from_name(&n).expect("checked");
                                let arity = b.arity();
                                if args.len() < arity.min || args.len() > arity.max {
                                    return Err(format!("'.{n}' doesn't fit here: try {n}(...) instead"));
                                }
                                Expr::Call(b, args)
                            }
                        }
                    }
                    _ => {
                        return Err(
                            "Only .x, .y, .z, .length, .pdf, .cdf, .random or a list function such as .sort or .max can follow a '.'"
                                .into(),
                        )
                    }
                };
            } else if self.peek() == Some(&Tok::Prime) {
                return Err("Only functions can be differentiated with ', like f'(x)".into());
            } else {
                return Ok(e);
            }
        }
    }

    /// A test value's name right after a '.', as letters or an operator
    /// name, with how many tokens it takes (the longest name that fits).
    pub(super) fn test_prop(&self) -> Option<(crate::ast::TestProp, usize)> {
        use crate::ast::TestProp;
        if let Some(Tok::OpName(n)) = self.peek() {
            return TestProp::from_name(n).map(|p| (p, 1));
        }
        let mut word = String::new();
        let mut best = None;
        for (i, t) in self.toks[self.pos..].iter().enumerate().take(8) {
            match t {
                Tok::Letter(l) if l.len() == 1 => word.push_str(l),
                _ => break,
            }
            let len = i + 1;
            if let Some(p) = TestProp::from_name(&word) {
                best = Some((p, len));
            }
        }
        // A lone .x, .y, .z stays a coordinate; .p is a test's p-value
        // only, since points have no .p.
        best
    }

    /// The start of `L[3...]`, with the closing bracket eaten. None (and
    /// nothing eaten) for anything else.
    pub(super) fn open_range(&mut self) -> Option<Expr> {
        let start = self.pos;
        if let Ok(first) = self.expr() {
            if self.eat(&Tok::Dots) && self.eat(&Tok::RBracket) {
                return Some(first);
            }
        }
        self.pos = start;
        None
    }

    /// The condition in `L[L > 0]`, as `{L > 0: 1}`, with the closing
    /// bracket eaten. None (and nothing eaten) when the brackets hold an
    /// index instead.
    pub(super) fn filter(&mut self) -> Option<Expr> {
        let start = self.pos;
        match self.comparison() {
            Ok(c) if !c.relations.is_empty() && self.eat(&Tok::RBracket) => {
                Some(Expr::Piecewise(vec![(c, Expr::Num(1.0))], None))
            }
            _ => {
                self.pos = start;
                None
            }
        }
    }

    /// `^{(n)}` then `(` after a function's name: the order n and the
    /// tokens it takes, not counting the bracket.
    pub(super) fn derivative_order(&self, name: &str) -> Option<(u32, usize)> {
        if matches!(name, "x" | "y" | "z" | "t" | "e") {
            return None;
        }
        let rest = self.toks.get(self.pos..)?;
        let whole =
            |v: &f64| (v.fract() == 0.0 && *v >= 1.0 && *v <= 100_000.0).then_some(*v as u32);
        match rest {
            [Tok::Caret, Tok::LBrace, Tok::LParen, Tok::Num(v), Tok::RParen, Tok::RBrace, Tok::LParen, ..] => {
                Some((whole(v)?, 6))
            }
            [Tok::Caret, Tok::LParen, Tok::Num(v), Tok::RParen, Tok::LParen, ..] => {
                Some((whole(v)?, 4))
            }
            _ => None,
        }
    }
}
