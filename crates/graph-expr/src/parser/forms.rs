//! Sums and products with limits, limits, integrals, lists, matrices,
//! piecewise forms and subscripts.

use super::*;

impl Parser {
    /// `\sum_{n=1}^{10} body` after the `\sum`. The body runs over the
    /// product that follows, stopping at a `+` or `-`, as in Desmos.
    pub(super) fn repeat(&mut self, kind: Repeat) -> Result<Expr, String> {
        let what = if kind == Repeat::Sum {
            "sum"
        } else {
            "product"
        };
        let bounds_error = || format!("A {what} needs bounds, like n=1 below and 10 above");
        if !self.eat(&Tok::Underscore) || !self.eat(&Tok::LBrace) {
            return Err(bounds_error());
        }
        let var = match self.next() {
            Some(Tok::Letter(l)) => self.subscripted(l)?,
            _ => return Err(bounds_error()),
        };
        if !self.eat(&Tok::Eq) {
            return Err(bounds_error());
        }
        let lo = self.expr()?;
        self.expect(&Tok::RBrace)?;
        if !self.eat(&Tok::Caret) {
            return Err(bounds_error());
        }
        let hi = self.script()?;
        if self.peek().is_none() || !(self.starts_factor() || self.peek() == Some(&Tok::Minus)) {
            return Err(format!("This {what} needs something to add up"));
        }
        let body = self.term()?;
        Ok(Expr::Repeat(
            kind,
            var,
            Box::new(lo),
            Box::new(hi),
            Box::new(body),
        ))
    }

    /// `\lim_{x\to c} body` after the `\lim`, with `c^+` or `c^-` for one
    /// side. The body runs over the following term, as a sum's does. It is
    /// worked out numerically: see [`crate::limit`].
    pub(super) fn limit(&mut self) -> Result<Expr, String> {
        let form = || "A limit needs a variable and a point, like \\lim_{x\\to 0}".to_string();
        if !self.eat(&Tok::Underscore) || self.peek() != Some(&Tok::LBrace) {
            return Err(form());
        }
        let open = self.pos;
        let mut depth = 0;
        let mut close = None;
        for (i, t) in self.toks.iter().enumerate().skip(open) {
            match t {
                Tok::LBrace => depth += 1,
                Tok::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close = close.ok_or_else(form)?;
        // The side: c^+ or c^{+} from above, c^- or c^{-} from below.
        let (side, cut) = match &self.toks[open + 1..close] {
            [.., Tok::Caret, Tok::Plus] => (1, 2),
            [.., Tok::Caret, Tok::Minus] => (-1, 2),
            [.., Tok::Caret, Tok::LBrace, Tok::Plus, Tok::RBrace] => (1, 4),
            [.., Tok::Caret, Tok::LBrace, Tok::Minus, Tok::RBrace] => (-1, 4),
            _ => (0, 0),
        };
        self.toks.drain(close - cut..close);
        self.pos = open + 1;
        let var = match self.next() {
            Some(Tok::Letter(l)) => self.subscripted(l)?,
            _ => return Err(form()),
        };
        if !self.eat(&Tok::Arrow) {
            return Err(form());
        }
        if self.peek() == Some(&Tok::RBrace) {
            return Err("A limit needs the point it goes to".into());
        }
        let point = self.expr()?;
        self.expect(&Tok::RBrace)?;
        if self.peek().is_none() || !(self.starts_factor() || self.peek() == Some(&Tok::Minus)) {
            return Err("This limit needs something to take the limit of".into());
        }
        let body = self.term()?;
        Ok(crate::limit::numeric(&var, point, side, body))
    }

    /// `\int_a^b body dx` after the `\int`. The body runs to the `dx`.
    pub(super) fn integral(&mut self) -> Result<Expr, String> {
        let bounds_error = || "An integral needs bounds, like 0 below and 1 above".to_string();
        let empty = |p: &Parser, at: usize| {
            matches!(
                (p.toks.get(at), p.toks.get(at + 1)),
                (Some(Tok::LBrace), Some(Tok::RBrace))
            )
        };
        // No bounds, or the empty ones the editor leaves: \int_{ }^{ }.
        let indefinite = || Expr::Var(crate::ast::INDEFINITE.into());
        let (lo, hi) = if self.peek() != Some(&Tok::Underscore) {
            (indefinite(), indefinite())
        } else if empty(self, self.pos + 1)
            && self.toks.get(self.pos + 3) == Some(&Tok::Caret)
            && empty(self, self.pos + 4)
        {
            self.pos += 6;
            (indefinite(), indefinite())
        } else {
            self.pos += 1;
            let lo = self.script()?;
            if !self.eat(&Tok::Caret) {
                return Err(bounds_error());
            }
            (lo, self.script()?)
        };
        self.integral_depth += 1;
        let body = if self.at_differential() {
            Ok(Expr::Num(1.0))
        } else {
            self.expr()
        };
        self.integral_depth -= 1;
        let body = body?;
        let var = match (self.next(), self.next()) {
            (Some(Tok::Letter(d)), Some(Tok::Letter(v))) if d == "d" => self.subscripted(v)?,
            _ => return Err("An integral ends with the variable, like dx".into()),
        };
        Ok(Expr::Integral(
            var,
            Box::new(lo),
            Box::new(hi),
            Box::new(body),
        ))
    }

    /// The rest of a list after its `[`: `]`, `1, 2]`, `1...10]`,
    /// `1, 3, ..., 11]` or `n^2 for n = [1...5]]`.
    /// The `n = [1...5], m = [1, 2]` after `for`.
    pub(super) fn generators(&mut self) -> Result<Vec<(String, Expr)>, String> {
        let mut generators = Vec::new();
        loop {
            let name = match self.next() {
                Some(Tok::Letter(l)) => self.subscripted(l)?,
                _ => return Err("'for' needs a variable, like n=[1...5]".into()),
            };
            self.expect(&Tok::Eq)?;
            generators.push((name, self.sum()?));
            // Another generator follows a comma only as `name =`.
            let more = self.peek() == Some(&Tok::Comma)
                && matches!(self.toks.get(self.pos + 1), Some(Tok::Letter(_)))
                && self.toks[self.pos + 2..]
                    .iter()
                    .take_while(|t| !matches!(t, Tok::Comma | Tok::RBracket | Tok::RParen))
                    .any(|t| *t == Tok::Eq);
            if !more {
                break;
            }
            self.pos += 1;
        }
        Ok(generators)
    }

    /// A matrix typed in place, after its `\begin{bmatrix}`: entries split
    /// by `&` and rows by `\\`. It reads as the list of its rows, as
    /// `[[1, 2], [3, 4]]` does, and an empty entry is 0, as in a matrix row.
    pub(super) fn matrix(&mut self) -> Result<Expr, String> {
        let mut rows = vec![Vec::new()];
        loop {
            let entry = match self.peek() {
                Some(Tok::Amp | Tok::RowBreak | Tok::MatrixClose) => Expr::Num(0.0),
                _ => self.expr()?,
            };
            rows.last_mut().expect("a row").push(entry);
            match self.next() {
                Some(Tok::Amp) => {}
                Some(Tok::RowBreak) => rows.push(Vec::new()),
                Some(Tok::MatrixClose) => break,
                _ => return Err("This matrix isn't finished".into()),
            }
        }
        if rows.iter().any(|r| r.len() != rows[0].len()) {
            return Err("Every row of a matrix needs the same number of entries".into());
        }
        Ok(Expr::List(rows.into_iter().map(Expr::List).collect()))
    }

    pub(super) fn list(&mut self) -> Result<Expr, String> {
        if self.eat(&Tok::RBracket) {
            return Ok(Expr::List(Vec::new()));
        }
        let mut items = vec![self.expr()?];
        if self.eat(&Tok::Dots) {
            let end = self.expr()?;
            self.expect(&Tok::RBracket)?;
            return Ok(Expr::Range(Box::new(items.remove(0)), None, Box::new(end)));
        }
        if matches!(items[0], Expr::Comprehension(..)) && self.eat(&Tok::RBracket) {
            return Ok(items.remove(0));
        }
        while self.eat(&Tok::Comma) {
            if self.eat(&Tok::Dots) {
                // [1, 3, ..., 11]: the first two elements set the step.
                self.eat(&Tok::Comma);
                let end = self.expr()?;
                self.expect(&Tok::RBracket)?;
                if items.len() != 2 {
                    return Err("A range like [1, 3, ..., 11] starts with two elements".into());
                }
                let second = items.pop().expect("two items");
                let first = items.pop().expect("two items");
                return Ok(Expr::Range(
                    Box::new(first),
                    Some(Box::new(second)),
                    Box::new(end),
                ));
            }
            items.push(self.expr()?);
            if self.eat(&Tok::Dots) {
                // [1, 3...11]
                let end = self.expr()?;
                self.expect(&Tok::RBracket)?;
                if items.len() != 2 {
                    return Err("A range like [1, 3, ..., 11] starts with two elements".into());
                }
                let second = items.pop().expect("two items");
                let first = items.pop().expect("two items");
                return Ok(Expr::Range(
                    Box::new(first),
                    Some(Box::new(second)),
                    Box::new(end),
                ));
            }
        }
        self.expect(&Tok::RBracket)?;
        Ok(Expr::List(items))
    }

    /// The rest of a piecewise definition after its `{`.
    pub(super) fn piecewise(&mut self) -> Result<Expr, String> {
        let mut branches = Vec::new();
        let mut otherwise = None;
        if self.peek() == Some(&Tok::RCurly) {
            return Err("Empty piecewise definition".into());
        }
        loop {
            if otherwise.is_some() {
                return Err(
                    "The value for everything else comes last in a piecewise definition".into(),
                );
            }
            // A condition can be a statement: {x ∈ [0, 2]}, {x ∈ ℤ},
            // {x > 0 ∧ x < 1}.
            let start = self.pos;
            let statement = self.prop();
            let mut c = match statement {
                Ok(Prop::Cmp(c)) => c,
                Ok(p) if matches!(self.peek(), Some(Tok::Colon | Tok::Comma | Tok::RCurly)) => {
                    crate::logic::restriction(&p)?
                }
                _ => {
                    self.pos = start;
                    self.comparison()?
                }
            };
            if c.relations.is_empty() {
                otherwise = Some(Box::new(c.operands.remove(0)));
            } else {
                let value = if self.eat(&Tok::Colon) {
                    self.expr()?
                } else {
                    Expr::Num(1.0)
                };
                branches.push((c, value));
            }
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RCurly)?;
        if branches.is_empty() {
            return Err("A piecewise definition needs a condition, like {x<0: 1}".into());
        }
        Ok(Expr::Piecewise(branches, otherwise))
    }

    /// A subscript that holds more than letters and digits, as in
    /// `H_{2n-1}` or `a_{(n+1)}`, read as an expression. None (and nothing
    /// eaten) when there is no subscript or it is a plain name like `a_{12}`.
    pub(super) fn subscript_expr(&mut self) -> Result<Option<Expr>, String> {
        if self.peek() != Some(&Tok::Underscore)
            || self.toks.get(self.pos + 1) != Some(&Tok::LBrace)
        {
            return Ok(None);
        }
        let mut i = self.pos + 2;
        let mut plain = true;
        loop {
            match self.toks.get(i) {
                Some(Tok::RBrace) => break,
                Some(Tok::Letter(l)) if l.len() == 1 => {}
                Some(Tok::Num(v)) if v.fract() == 0.0 && *v >= 0.0 => {}
                Some(_) => {
                    plain = false;
                    break;
                }
                None => break,
            }
            i += 1;
        }
        if plain {
            return Ok(None);
        }
        self.pos += 2;
        let e = self.expr()?;
        self.expect(&Tok::RBrace)?;
        Ok(Some(e))
    }

    /// Reads an optional subscript after a letter: `a_1`, `x_{12}`, `a_{bc}`.
    pub(super) fn subscripted(&mut self, letter: String) -> Result<String, String> {
        if !self.eat(&Tok::Underscore) {
            return Ok(letter);
        }
        let mut sub = String::new();
        let mut push = |tok: Tok| -> Result<(), String> {
            match tok {
                Tok::Letter(l) if l.len() == 1 => sub.push_str(&l),
                Tok::Num(v) if v.fract() == 0.0 && v >= 0.0 => {
                    sub.push_str(&format!("{}", v as u64))
                }
                _ => return Err("Subscripts can only contain letters and digits".into()),
            }
            Ok(())
        };
        if self.eat(&Tok::LBrace) {
            loop {
                match self.next() {
                    Some(Tok::RBrace) => break,
                    Some(tok) => push(tok)?,
                    None => return Err("Incomplete expression".into()),
                }
            }
        } else {
            push(self.next().ok_or("Incomplete expression")?)?;
        }
        if sub.is_empty() {
            return Err("Empty subscript".into());
        }
        Ok(format!("{letter}_{sub}"))
    }

    pub(super) fn paren_args(&mut self) -> Result<Vec<Expr>, String> {
        self.expect(&Tok::LParen)?;
        let mut args = vec![self.expr()?];
        while self.eat(&Tok::Comma) {
            args.push(self.expr()?);
        }
        self.expect(&Tok::RParen)?;
        Ok(args)
    }
}
