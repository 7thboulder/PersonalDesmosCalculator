//! Giac's answers back to LaTeX.

use super::*;

// ---------------------------------------------------------------------------
// Giac's answers back to LaTeX

#[derive(Clone, Debug, PartialEq)]
pub(super) enum G {
    Num(String),
    Sym(String),
    Neg(Box<G>),
    Add(Vec<G>),
    Mul(Vec<G>),
    Div(Box<G>, Box<G>),
    Pow(Box<G>, Box<G>),
    Call(String, Vec<G>),
    List(Vec<G>),
    Eq(Box<G>, Box<G>),
    Fact(Box<G>),
}

pub(super) struct Reader<'a> {
    s: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    pub(super) fn skip(&mut self) {
        while self.at < self.s.len() && self.s[self.at] == b' ' {
            self.at += 1;
        }
    }
    pub(super) fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.s.get(self.at).copied()
    }
    pub(super) fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    pub(super) fn top(&mut self) -> Result<G, String> {
        let a = self.sum()?;
        if self.eat(b'=') {
            let b = self.sum()?;
            return Ok(G::Eq(Box::new(a), Box::new(b)));
        }
        Ok(a)
    }
    pub(super) fn sum(&mut self) -> Result<G, String> {
        let mut terms = vec![self.product()?];
        loop {
            if self.eat(b'+') {
                terms.push(self.product()?);
            } else if self.peek() == Some(b'-') {
                self.at += 1;
                terms.push(G::Neg(Box::new(self.product()?)));
            } else {
                break;
            }
        }
        Ok(if terms.len() == 1 {
            terms.pop().unwrap()
        } else {
            G::Add(terms)
        })
    }
    pub(super) fn product(&mut self) -> Result<G, String> {
        let mut acc = self.unary()?;
        loop {
            if self.eat(b'*') {
                let next = self.unary()?;
                acc = match acc {
                    G::Mul(mut v) => {
                        v.push(next);
                        G::Mul(v)
                    }
                    other => G::Mul(vec![other, next]),
                };
            } else if self.eat(b'/') {
                let next = self.unary()?;
                acc = G::Div(Box::new(acc), Box::new(next));
            } else {
                break;
            }
        }
        // -2*x is -(2x), so it isn't written (-2)x.
        Ok(match acc {
            G::Mul(mut v) if matches!(v[0], G::Neg(_)) => {
                let G::Neg(first) = v.remove(0) else {
                    unreachable!()
                };
                v.insert(0, *first);
                G::Neg(Box::new(G::Mul(v)))
            }
            G::Div(a, b) if matches!(*a, G::Neg(_)) => {
                let G::Neg(a) = *a else { unreachable!() };
                G::Neg(Box::new(G::Div(a, b)))
            }
            other => other,
        })
    }
    pub(super) fn unary(&mut self) -> Result<G, String> {
        if self.eat(b'-') {
            return Ok(G::Neg(Box::new(self.unary()?)));
        }
        if self.eat(b'+') {
            return self.unary();
        }
        self.power()
    }
    pub(super) fn power(&mut self) -> Result<G, String> {
        let mut base = self.atom()?;
        while self.eat(b'!') {
            base = G::Fact(Box::new(base));
        }
        if self.eat(b'^') {
            let exp = self.unary()?;
            return Ok(G::Pow(Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }
    pub(super) fn atom(&mut self) -> Result<G, String> {
        // Giac writes square roots of constants as √2 or √pi.
        if self.peek() == Some(0xE2) && self.s[self.at..].starts_with("√".as_bytes()) {
            self.at += "√".len();
            let arg = self.atom()?;
            return Ok(G::Call("sqrt".into(), vec![arg]));
        }
        match self.peek() {
            Some(b'(') => {
                self.at += 1;
                let e = self.top()?;
                if !self.eat(b')') {
                    return Err("unbalanced ( in Giac's answer".into());
                }
                Ok(e)
            }
            Some(b'[') => {
                self.at += 1;
                Ok(G::List(self.items(b']')?))
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let start = self.at;
                while self.at < self.s.len()
                    && (self.s[self.at].is_ascii_digit() || self.s[self.at] == b'.')
                {
                    self.at += 1;
                }
                if self.at < self.s.len() && (self.s[self.at] == b'e' || self.s[self.at] == b'E') {
                    let mark = self.at;
                    self.at += 1;
                    if self.at < self.s.len()
                        && (self.s[self.at] == b'-' || self.s[self.at] == b'+')
                    {
                        self.at += 1;
                    }
                    if self.at < self.s.len() && self.s[self.at].is_ascii_digit() {
                        while self.at < self.s.len() && self.s[self.at].is_ascii_digit() {
                            self.at += 1;
                        }
                    } else {
                        self.at = mark;
                    }
                }
                Ok(G::Num(
                    String::from_utf8_lossy(&self.s[start..self.at]).into(),
                ))
            }
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let start = self.at;
                while self.at < self.s.len()
                    && (self.s[self.at].is_ascii_alphanumeric() || self.s[self.at] == b'_')
                {
                    self.at += 1;
                }
                let name = String::from_utf8_lossy(&self.s[start..self.at]).into_owned();
                // list[1,2] and set[1,2] are lists.
                if matches!(name.as_str(), "list" | "set" | "seq" | "poly1")
                    && self.peek() == Some(b'[')
                {
                    self.at += 1;
                    return Ok(G::List(self.items(b']')?));
                }
                if self.peek() == Some(b'(') {
                    self.at += 1;
                    return Ok(G::Call(name, self.items(b')')?));
                }
                Ok(G::Sym(name))
            }
            _ => Err("Giac's answer couldn't be read".into()),
        }
    }
    pub(super) fn items(&mut self, close: u8) -> Result<Vec<G>, String> {
        let mut out = Vec::new();
        if self.eat(close) {
            return Ok(out);
        }
        loop {
            out.push(self.top()?);
            if self.eat(b',') {
                continue;
            }
            if self.eat(close) {
                return Ok(out);
            }
            return Err("Giac's answer couldn't be read".into());
        }
    }
}

pub(super) fn read_giac(text: &str) -> Result<G, String> {
    let mut r = Reader {
        s: text.trim().as_bytes(),
        at: 0,
    };
    let g = r.top()?;
    r.skip();
    if r.at != r.s.len() {
        return Err("Giac's answer couldn't be read".into());
    }
    Ok(g)
}

pub(super) const GREEK: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi", "psi",
    "omega", "Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Upsilon", "Phi", "Psi",
    "Omega",
];

pub(super) struct Printer<'a> {
    pub(super) names: &'a Names,
}

impl Printer<'_> {
    pub(super) fn sym(&self, s: &str) -> Result<String, String> {
        Ok(match s {
            "pi" => "\\pi".into(),
            "e" => "e".into(),
            "i" => "i".into(),
            "inf" | "infinity" | "plus_inf" => "\\infty".into(),
            "minus_inf" => "-\\infty".into(),
            "undef" => return Err("Giac's answer is undefined".into()),
            "euler_gamma" => "\\gamma".into(),
            _ => {
                let name = self.names.original(s).unwrap_or(s);
                if let Some(rest) = name.strip_prefix("QQ") {
                    return Ok(name_latex(rest));
                }
                let (base, sub) = match name.split_once('_') {
                    Some((b, sub)) => (b, Some(sub)),
                    None => (name, None),
                };
                let base = if crate::lexer::accented(base) {
                    crate::format::letter_latex(base)
                } else if GREEK.contains(&base) {
                    format!("\\{base}")
                } else if base.chars().count() > 1 {
                    format!("\\operatorname{{{base}}}")
                } else {
                    base.to_owned()
                };
                match sub {
                    Some(sub) => format!("{base}_{{{sub}}}"),
                    None => base,
                }
            }
        })
    }

    pub(super) fn paren(&self, g: &G) -> Result<String, String> {
        Ok(format!("\\left({}\\right)", self.latex(g)?))
    }

    /// Whether `g` needs brackets as a factor of a product.
    pub(super) fn loose(g: &G) -> bool {
        matches!(g, G::Add(_) | G::Neg(_) | G::Eq(..))
    }

    pub(super) fn latex(&self, g: &G) -> Result<String, String> {
        Ok(match g {
            G::Num(n) => n.clone(),
            G::Sym(s) => self.sym(s)?,
            G::Neg(a) => match &**a {
                G::Add(_) => format!("-{}", self.paren(a)?),
                _ => format!("-{}", self.latex(a)?),
            },
            G::Add(terms) => {
                let mut out = String::new();
                for (k, t) in terms.iter().enumerate() {
                    let piece = self.latex(t)?;
                    if k > 0 && !piece.starts_with('-') {
                        out.push('+');
                    }
                    out.push_str(&piece);
                }
                out
            }
            G::Mul(factors) => {
                // A leading -1 is a minus sign.
                let mut out = String::new();
                let mut prev_num = false;
                for (k, f) in factors.iter().enumerate() {
                    let piece = if Self::loose(f) || (k > 0 && matches!(f, G::Num(_)) && false) {
                        self.paren(f)?
                    } else {
                        self.latex(f)?
                    };
                    let is_num = matches!(f, G::Num(_))
                        || matches!(f, G::Div(a, _) if matches!(**a, G::Num(_)));
                    if k > 0
                        && (is_num || prev_num && piece.starts_with(|c: char| c.is_ascii_digit()))
                    {
                        out.push_str("\\cdot ");
                    }
                    out.push_str(&piece);
                    prev_num = is_num;
                }
                out
            }
            G::Div(a, b) => format!("\\frac{{{}}}{{{}}}", self.latex(a)?, self.latex(b)?),
            G::Pow(a, b) => {
                if let (G::Call(f, args), true) = (&**a, true) {
                    // sin(x)^2 is \sin^2(x).
                    if args.len() == 1
                        && matches!(
                            f.as_str(),
                            "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" | "ln"
                        )
                    {
                        if let G::Num(n) = &**b {
                            return Ok(format!(
                                "\\{f}^{{{n}}}\\left({}\\right)",
                                self.latex(&args[0])?
                            ));
                        }
                    }
                }
                let base = match &**a {
                    G::Num(n) if !n.contains('.') => n.clone(),
                    G::Sym(_) => self.latex(a)?,
                    // exp(u)^3 is (e^u)^3, not e^{u}^{3}.
                    G::Call(f, _) if f == "exp" => self.paren(a)?,
                    G::Call(..) => self.latex(a)?,
                    _ => self.paren(a)?,
                };
                // x^(1/2) is √x.
                if let G::Div(n, d) = &**b {
                    if **n == G::Num("1".into()) && **d == G::Num("2".into()) {
                        return Ok(format!("\\sqrt{{{}}}", self.latex(a)?));
                    }
                }
                format!("{base}^{{{}}}", self.latex(b)?)
            }
            G::Fact(a) => match &**a {
                G::Num(_) | G::Sym(_) => format!("{}!", self.latex(a)?),
                _ => format!("{}!", self.paren(a)?),
            },
            G::Eq(a, b) => format!("{}={}", self.latex(a)?, self.latex(b)?),
            G::List(items) => format!(
                "\\left[{}\\right]",
                items
                    .iter()
                    .map(|i| self.latex(i))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(",")
            ),
            G::Call(f, args) => self.call(f, args)?,
        })
    }

    pub(super) fn call(&self, f: &str, args: &[G]) -> Result<String, String> {
        let arg = |k: usize| -> Result<String, String> {
            args.get(k)
                .map_or(Err("missing argument".into()), |a| self.latex(a))
        };
        let all = || -> Result<String, String> {
            Ok(args
                .iter()
                .map(|a| self.latex(a))
                .collect::<Result<Vec<_>, _>>()?
                .join(","))
        };
        let wrap = |name: &str| -> Result<String, String> {
            Ok(format!("{name}\\left({}\\right)", all()?))
        };
        Ok(match f {
            "sqrt" => format!("\\sqrt{{{}}}", arg(0)?),
            "exp" => match arg(0)?.as_str() {
                "1" => "e".to_owned(),
                a => format!("e^{{{a}}}"),
            },
            "abs" => format!("\\left|{}\\right|", arg(0)?),
            "sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" | "ln" | "sec" | "csc" | "cot" => {
                wrap(&format!("\\{f}"))?
            }
            "asin" | "acos" | "atan" => wrap(&format!("\\arc{}", &f[1..]))?,
            "asinh" | "acosh" | "atanh" => wrap(&format!("\\operatorname{{ar{}}}", &f[1..]))?,
            "log10" => wrap("\\log")?,
            "Gamma" => wrap("\\Gamma")?,
            "Psi" => wrap("\\psi")?,
            "Beta" => wrap("B")?,
            "Zeta" => wrap("\\zeta")?,
            "erf" | "erfc" | "Si" | "Ci" | "Ei" | "sign" | "floor" | "ceil" | "max" | "min" => {
                wrap(&format!("\\operatorname{{{f}}}"))?
            }
            "Li" => wrap("\\operatorname{li}")?,
            "LambertW" => wrap("W")?,
            "Airy_Ai" => wrap("\\operatorname{Ai}")?,
            "Airy_Bi" => wrap("\\operatorname{Bi}")?,
            "BesselJ" | "BesselY" | "BesselI" | "BesselK" if args.len() == 2 => {
                format!("{}_{{{}}}\\left({}\\right)", &f[6..], arg(0)?, arg(1)?)
            }
            "factorial" => self.latex(&G::Fact(Box::new(args[0].clone())))?,
            "comb" => format!("\\binom{{{}}}{{{}}}", arg(0)?, arg(1)?),
            "Heaviside" => wrap("H")?,
            "Dirac" => wrap("\\delta")?,
            "order_size" => return Err("order_size".into()),
            "rootof" | "piecewise" | "when" | "ifte" | "integrate" | "sum" | "limit" => {
                return Err(format!("Giac answered with {f}, which can't be shown yet"))
            }
            other => {
                // A function the person defined.
                if let Some(name) = self.names.original(other) {
                    format!("{}\\left({}\\right)", name_latex(name), all()?)
                } else {
                    wrap(&format!("\\operatorname{{{other}}}"))?
                }
            }
        })
    }
}

/// A series: the terms, and O(x^n) for the `x^n*order_size(x)` term.
pub(super) fn series_latex(g: &G, p: &Printer) -> Result<String, String> {
    let is_order = |t: &G| match t {
        G::Mul(fs) => fs
            .iter()
            .any(|f| matches!(f, G::Call(n, _) if n == "order_size")),
        _ => false,
    };
    let terms: Vec<G> = match g {
        G::Add(ts) => ts.clone(),
        other => vec![other.clone()],
    };
    let mut out = String::new();
    for t in &terms {
        let piece = if is_order(t) {
            let G::Mul(fs) = t else { unreachable!() };
            let rest: Vec<G> = fs
                .iter()
                .filter(|f| !matches!(f, G::Call(n, _) if n == "order_size"))
                .cloned()
                .collect();
            let inner = if rest.len() == 1 {
                rest[0].clone()
            } else {
                G::Mul(rest)
            };
            format!("O\\left({}\\right)", p.latex(&inner)?)
        } else {
            p.latex(t)?
        };
        if !out.is_empty() && !piece.starts_with('-') {
            out.push('+');
        }
        out.push_str(&piece);
    }
    Ok(out)
}

/// Giac's answer (in its own syntax) in LaTeX that this crate can read.
pub fn latex_of(text: &str, names: &Names) -> Result<String, String> {
    let g = read_giac(text)?;
    let p = Printer { names };
    p.latex(&g).or_else(|e| {
        if e == "order_size" {
            series_latex(&g, &p)
        } else {
            Err(e)
        }
    })
}

/// Giac's own LaTeX, tidied for MathQuill, for answers `latex_of` can't
/// write.
pub(super) fn tidy_tex(tex: &str, names: &Names) -> String {
    let mut s = tex.trim().trim_matches('$').trim().to_owned();
    for (from, to) in [
        ("\\mathrm{", "\\operatorname{"),
        ("\\mbox{", "\\text{"),
        ("\\displaystyle", ""),
        ("\\,", " "),
    ] {
        s = s.replace(from, to);
    }
    let mut names: Vec<(&String, &String)> = names.back.iter().collect();
    names.sort_by_key(|(g, _)| std::cmp::Reverse(g.len()));
    for (g, original) in names {
        // Giac's LaTeX writes QQx as \mathrm{QQx}.
        let escaped = g.replace('_', "\\_");
        let to = name_latex(original);
        for from in [
            format!("\\operatorname{{{escaped}}}"),
            escaped.clone(),
            g.clone(),
        ] {
            s = s.replace(&from, &to);
        }
    }
    s
}
