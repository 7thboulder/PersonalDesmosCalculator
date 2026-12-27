//! Giac, the computer algebra system behind Solve's hardest problems: what
//! to ask it, written in its own language, and its answers back in LaTeX,
//! each checked numerically by this crate's own evaluator.
//!
//! Nothing here runs Giac. The app sends `Plan::setup` and `Plan::command`
//! to its Giac worker and hands the answer to `finish`.

use std::collections::{HashMap, HashSet};

use crate::ast::{Condition, Expr, Relation, Repeat, Statement};

mod extra;
use crate::builtins::{self, Builtin};
use crate::symbolic::{Choice, Report, Step};
use crate::{analyze_angles, Cache, Mode, RowInput, Value};

thread_local! {
    static DEGREES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` (planning a problem and finishing it) with angles in degrees
/// when `on`, as Desmos's degree mode has them: Giac works in degrees and
/// the answers are checked in degrees.
pub fn in_degrees<T>(on: bool, f: impl FnOnce() -> T) -> T {
    let before = DEGREES.with(|d| d.replace(on));
    let out = f();
    DEGREES.with(|d| d.set(before));
    out
}

fn degrees() -> bool {
    DEGREES.with(|d| d.get())
}

/// Whether LaTeX uses a trig function, whose meaning degree mode changes.
pub fn uses_angles(latex: &str) -> bool {
    [
        r"\sin", r"\cos", r"\tan", r"\csc", r"\sec", r"\cot", r"\arc", "{arc", "{sec", "{csc",
        "{cot",
    ]
    .iter()
    .any(|t| latex.contains(t))
}

/// Whether a degree-mode problem can be solved in radians and its answers
/// turned into degrees afterwards: one unknown, found only inside sin, cos,
/// tan, csc, sec or cot as a plain multiple (`3x`, `x/2`), and no inverse
/// trig. Then x radians solves it exactly when 180x/π degrees does.
pub fn radians_then_degrees(latex: &str) -> bool {
    use Builtin::*;
    let Ok(Statement::Relation(lhs, Relation::Eq, rhs)) = crate::parse(latex) else {
        return false;
    };
    let mut names = HashSet::new();
    for side in [&lhs, &rhs] {
        side.visit_names(&mut |n, call| {
            if !call && !matches!(n, "pi" | "e") {
                names.insert(n.to_owned());
            }
        });
    }
    if names.len() != 1 {
        return false;
    }
    let u = names.into_iter().next().unwrap();
    fn constant(e: &Expr) -> bool {
        let mut ok = true;
        e.visit_names(&mut |n, _| ok &= matches!(n, "pi" | "e"));
        ok
    }
    fn multiple(e: &Expr, u: &str) -> bool {
        match e {
            Expr::Var(n) => n == u,
            Expr::Neg(a) => multiple(a, u),
            Expr::Add(a, b) | Expr::Sub(a, b) => multiple(a, u) && multiple(b, u),
            Expr::Mul(a, b) => (constant(a) && multiple(b, u)) || (multiple(a, u) && constant(b)),
            Expr::Div(a, b) => multiple(a, u) && constant(b),
            _ => false,
        }
    }
    fn fine(e: &Expr, u: &str) -> bool {
        match e {
            Expr::Var(n) => n != u,
            Expr::Num(_) => true,
            Expr::Call(Arcsin | Arccos | Arctan | Arccsc | Arcsec | Arccot, _) => false,
            Expr::Call(Sin | Cos | Tan | Csc | Sec | Cot, args) => {
                args.len() == 1 && multiple(&args[0], u)
            }
            Expr::Call(_, args) => args.iter().all(|a| fine(a, u)),
            Expr::Neg(a) => fine(a, u),
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b) => fine(a, u) && fine(b, u),
            _ => false,
        }
    }
    fine(&lhs, &u) && fine(&rhs, &u)
}

/// `s` with erf(iu) written as i erfi(u) and erfi(iu) as i erf(u), so the
/// i's cancel. None when nothing changed.
fn real_erf(s: &crate::symbolic::sym::Sym) -> Option<crate::symbolic::sym::Sym> {
    use crate::symbolic::sym::{add, func, mul, mul2, pow, var, Func, Sym};
    fn go(s: &Sym, hit: &mut bool) -> Sym {
        match s {
            Sym::Add(xs) => add(xs.iter().map(|x| go(x, hit)).collect()),
            Sym::Mul(xs) => mul(xs.iter().map(|x| go(x, hit)).collect()),
            Sym::Pow(a, b) => pow(go(a, hit), go(b, hit)),
            Sym::Fn(f @ (Func::Erf | Func::Erfi), a) => {
                let i = var("i");
                let rest = match &**a {
                    Sym::Mul(fs) if fs.iter().filter(|f| **f == i).count() == 1 => {
                        Some(mul(fs.iter().filter(|f| **f != i).cloned().collect()))
                    }
                    a if *a == i => Some(crate::symbolic::sym::n(1)),
                    _ => None,
                };
                match rest {
                    Some(u) => {
                        *hit = true;
                        let other = if *f == Func::Erf {
                            Func::Erfi
                        } else {
                            Func::Erf
                        };
                        mul2(i, func(other, u))
                    }
                    None => func(*f, go(a, hit)),
                }
            }
            Sym::Fn(f, a) => func(*f, go(a, hit)),
            other => other.clone(),
        }
    }
    let mut hit = false;
    let out = go(s, &mut hit);
    hit.then_some(out)
}

/// A number Giac printed as `1.99e-27` without the e: rounding noise is 0,
/// and anything else is written out (`e-27` would read as Euler's e).
fn plain_decimal(s: &str) -> String {
    match s.parse::<f64>() {
        Ok(v) if s.contains('e') && v.abs() < 1e-12 => "0".into(),
        Ok(v) if s.contains('e') => {
            let exp = v.abs().log10().floor() as i32;
            let mant = v / 10f64.powi(exp);
            format!("{}\\times10^{{{exp}}}", (mant * 1e9).round() / 1e9)
        }
        _ => s.to_owned(),
    }
}

/// Whether Giac's answer has one of its integer parameters `n_0`, `n_1`...
fn has_integer_parameter(text: &str) -> bool {
    integer_parameters_as(text, "\u{1}") != text
}

/// `text` with each of Giac's integer parameters `n_0`, `n_1`... renamed.
fn integer_parameters_as(text: &str, name: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let starts = b[i] == b'n'
            && b.get(i + 1) == Some(&b'_')
            && b.get(i + 2).is_some_and(u8::is_ascii_digit)
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'));
        if starts {
            let mut j = i + 2;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j == b.len() || !(b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                out.push_str(name);
                i = j;
                continue;
            }
        }
        let c = text[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// How names in the problem are written for Giac. Every name the person
/// wrote gets a `QQ` in front, so `D`, `E` or `beta` can't clash with one of
/// Giac's own commands; Giac's answers have it taken off again.
#[derive(Clone, Debug, Default)]
pub struct Names {
    back: HashMap<String, String>,
}

impl Names {
    fn var(&mut self, name: &str) -> String {
        match name {
            "pi" => return "pi".into(),
            "e" => return "e".into(),
            "i" => return "i".into(),
            "infty" | "infinity" => return "inf".into(),
            _ => {}
        }
        // No underscores: Giac reads _s, _t, _m and so on as units.
        let giac: String = format!(
            "QQ{}",
            name.chars()
                .map(|c| if c.is_ascii_alphanumeric() {
                    c.to_string()
                } else if c == crate::lexer::HAT {
                    "QH".into()
                } else if c == crate::lexer::BAR {
                    "QB".into()
                } else if c == crate::lexer::VEC {
                    "QV".into()
                } else {
                    "QU".into()
                })
                .collect::<String>()
        );
        self.back.insert(giac.clone(), name.to_owned());
        giac
    }

    /// The name `name` has in Giac's answers, as `var` gives it.
    fn var_back(&self, name: &str) -> String {
        self.back
            .iter()
            .find(|(_, o)| o.as_str() == name)
            .map_or_else(|| name.to_owned(), |(g, _)| g.clone())
    }

    fn original(&self, giac: &str) -> Option<&str> {
        self.back.get(giac).map(String::as_str)
    }
}

/// What a plan asks, so its answer can be written out and checked.
#[derive(Clone, Debug)]
enum Kind {
    Antiderivative {
        var: String,
        body: String,
    },
    Definite {
        question: String,
    },
    /// `question` works the derivative out numerically.
    Derivative {
        var: String,
        question: String,
    },
    Sum {
        question: String,
        /// For a bound at ∞: whether it's a product, its variable, and the
        /// name of the partial sum's last index when the command also asks
        /// for the partial sum up to it and its limit.
        infinite: Option<(bool, String, Option<String>)>,
    },
    Limit {
        var: String,
        body: String,
        point: Option<f64>,
        dir: i8,
        /// A two-sided limit at a finite point, asked as both one-sided
        /// limits: `point_latex` is the point as written.
        both: Option<String>,
    },
    Solve {
        var: String,
        lhs: String,
        rhs: String,
    },
    Ode {
        dep: String,
        var: String,
        /// Both sides in Giac's syntax, for the check.
        sides: (String, String),
        dep_giac: String,
    },
    Rewrite {
        var: Option<String>,
        original: String,
    },
    Series {
        var: String,
        original: String,
    },
    Laplace {
        inverse: bool,
        var: String,
        original: String,
    },
    /// The Z-transform Σ f(n) z⁻ⁿ, or back from z.
    ZTransform {
        inverse: bool,
        var: String,
        original: String,
    },
    /// Several equations; `residuals` are each one's left side minus its
    /// right, in LaTeX, for the check.
    System {
        vars: Vec<String>,
        residuals: Vec<String>,
    },
    Inequality {
        var: String,
        question: String,
    },
    /// A closed form for `call`, such as `f(n)` or `a_n`.
    Recurrence {
        call: String,
        var: String,
        check: Option<extra::RecurrenceCheck>,
    },
    Matrix {
        what: String,
        original: String,
    },
    Fourier {
        var: String,
        original: String,
    },
    /// Several equivalent forms, of which the tidiest is the answer.
    Nicest {
        var: Option<String>,
        original: String,
    },
}

/// What to ask Giac for one problem.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Definitions from the other rows or live lines, run first.
    pub setup: Vec<String>,
    /// The command whose answer is the result.
    pub command: String,
    pub op: String,
    pub choices: Vec<Choice>,
    names: Names,
    kind: Kind,
    /// The problem as written, for the working.
    question: String,
    /// The other rows, for the numeric check.
    others: Vec<String>,
    /// What a restriction on the row lets Giac assume, as written.
    assumed: Option<String>,
}

impl Plan {
    /// A system's equations as one comma list, so Solve can try them by
    /// hand first.
    pub fn system_equations(&self) -> Option<String> {
        matches!(self.kind, Kind::System { .. }).then(|| self.question.replace(",\\quad ", ","))
    }
}

// ---------------------------------------------------------------------------
// LaTeX to Giac

struct Writer<'a> {
    names: &'a mut Names,
    /// Functions the other rows define.
    funcs: &'a HashSet<String>,
    /// Names the other rows set, as `a = 3` does.
    vars: &'a HashSet<String>,
}

impl Writer<'_> {
    /// `e` written the way answers are, for the numeric checks.
    fn latex(&mut self, e: &Expr) -> Result<String, String> {
        let g = self.expr(e)?;
        latex_of(&g, self.names)
    }
}

/// A decimal written exactly, so Giac keeps exact arithmetic: 0.25 is 25/100.
fn exact(v: f64) -> String {
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let text = format!("{v}");
    match text.split_once('.') {
        Some((whole, frac)) if !text.contains('e') => {
            let digits = format!("{}{}", whole.trim_start_matches('-'), frac);
            let digits = digits.trim_start_matches('0');
            let sign = if v < 0.0 { "-" } else { "" };
            format!(
                "({sign}{}/1{})",
                if digits.is_empty() { "0" } else { digits },
                "0".repeat(frac.len())
            )
        }
        _ => format!("({text})"),
    }
}

impl Writer<'_> {
    fn expr(&mut self, e: &Expr) -> Result<String, String> {
        // `x(12-2x)^2` with x not a function is x·(12-2x)^2.
        if let Some(m) = e.product_power(&|n| {
            self.funcs.contains(n) || crate::matrix::is_function(n) || builtins::letter_function(n)
        }) {
            return self.expr(&m);
        }
        Ok(match e {
            Expr::Num(v) => exact(*v),
            Expr::Var(name) => {
                // y' and y'' in a differential equation.
                let primes = name.chars().rev().take_while(|c| *c == '\'').count();
                if primes > 0 {
                    let base = &name[..name.len() - primes];
                    format!("{}{}", self.names.var(base), "'".repeat(primes))
                } else if let Some(call) = (!self.vars.contains(name))
                    .then(|| crate::subscripts::as_call(name, &|n| self.funcs.contains(n)))
                    .flatten()
                {
                    // H_5 with only H_n = … written is H at 5.
                    self.expr(&call)?
                } else {
                    self.names.var(name)
                }
            }
            Expr::Neg(a) => format!("(-{})", self.expr(a)?),
            Expr::Add(a, b) => format!("({}+{})", self.expr(a)?, self.expr(b)?),
            Expr::Sub(a, b) => format!("({}-{})", self.expr(a)?, self.expr(b)?),
            Expr::Mul(a, b) => format!("({}*{})", self.expr(a)?, self.expr(b)?),
            Expr::Div(a, b) => format!("({}/{})", self.expr(a)?, self.expr(b)?),
            Expr::Pow(a, b) => {
                if **a == Expr::Var("e".into()) {
                    format!("exp({})", self.expr(b)?)
                } else {
                    format!("({}^{})", self.expr(a)?, self.expr(b)?)
                }
            }
            Expr::Factorial(a) => format!("factorial({})", self.expr(a)?),
            Expr::Call(f, args) => self.call(*f, args)?,
            Expr::Apply(name, args)
                if !self.funcs.contains(name) && crate::matrix::is_function(name) =>
            {
                let giac = match name.as_str() {
                    "transpose" => "tran",
                    "eigenvalues" => "eigenvals",
                    "eigenvectors" => "eigenvects",
                    "identity" => "idn",
                    other => other,
                };
                format!("{giac}({})", self.list(args)?)
            }
            Expr::Apply(name, args) => {
                if self.funcs.contains(name) {
                    let args = self.list(args)?;
                    format!("{}({args})", self.names.var(name))
                } else if let Some(b) = builtins::from_letter(name, args.len()) {
                    self.call(b, args)?
                } else if let Some(b) = name
                    .strip_suffix('_')
                    .and_then(builtins::bessel)
                    .filter(|_| args.len() == 2)
                {
                    // J_{n+1}(x): the order is the first argument.
                    format!("{}({})", giac_bessel(b)?, self.list(args)?)
                } else if name.ends_with('_') {
                    return Err(crate::subscripts::undefined(name));
                } else if let Some((b, order)) = name
                    .split_once('_')
                    .and_then(|(letter, sub)| Some((builtins::bessel(letter)?, sub)))
                    .filter(|_| args.len() == 1)
                {
                    let order = match order.parse::<f64>() {
                        Ok(v) => exact(v),
                        Err(_) => self.names.var(order),
                    };
                    let mut all = vec![];
                    all.push(order);
                    all.push(self.expr(&args[0])?);
                    format!("{}({})", giac_bessel(b)?, all.join(","))
                } else if name == "u" && args.len() == 1 && !self.vars.contains("u") {
                    // u(t − c): the unit step.
                    format!("Heaviside({})", self.expr(&args[0])?)
                } else if args.len() == 1 {
                    // a(x+1) is a product when a isn't a function.
                    format!("({}*{})", self.names.var(name), self.expr(&args[0])?)
                } else {
                    return Err(format!("'{name}' is not defined"));
                }
            }
            // δ⁽ᵏ⁾(x) and H'(x) = δ(x), when no row defines δ or H.
            Expr::Prime(name, k, args)
                if (name == "delta" || name == "H")
                    && args.len() == 1
                    && !self.funcs.contains(name)
                    && !self.vars.contains(name) =>
            {
                let order = *k - u32::from(name == "H");
                format!("Dirac({},{order})", self.expr(&args[0])?)
            }
            Expr::Prime(name, k, args) => {
                format!(
                    "{}{}({})",
                    self.names.var(name),
                    "'".repeat(*k as usize),
                    self.list(args)?
                )
            }
            Expr::Integral(v, lo, hi, body) => {
                let var = self.names.var(v);
                let body = self.expr(body)?;
                if matches!(&**lo, Expr::Var(n) if n == crate::ast::INDEFINITE) {
                    format!("integrate({body},{var})")
                } else {
                    format!(
                        "integrate({body},{var},{},{})",
                        self.expr(lo)?,
                        self.expr(hi)?
                    )
                }
            }
            Expr::Derivative(v, body) => {
                // ∂f/∂x of a bare letter: Solve's own algebra reads it (or
                // says it is a PDE); Giac would take f as a constant.
                if let Expr::Var(n) = &**body {
                    let independent = matches!(
                        n.as_str(),
                        "x" | "y" | "z" | "t" | "r" | "theta" | "s" | "n"
                    );
                    if self.funcs.contains(n) || (!independent && !self.vars.contains(n)) {
                        return Err(format!("∂{n}/∂{v} is left to Solve's own algebra"));
                    }
                }
                format!("diff({},{})", self.expr(body)?, self.names.var(v))
            }
            Expr::Repeat(kind, v, lo, hi, body) => format!(
                "{}({},{},{},{})",
                if *kind == Repeat::Sum {
                    "sum"
                } else {
                    "product"
                },
                self.expr(body)?,
                self.names.var(v),
                self.expr(lo)?,
                self.expr(hi)?
            ),
            Expr::List(items) => format!("[{}]", self.list(items)?),
            _ => return Err("Giac can't take this kind of expression yet".into()),
        })
    }

    fn list(&mut self, items: &[Expr]) -> Result<String, String> {
        Ok(items
            .iter()
            .map(|a| self.expr(a))
            .collect::<Result<Vec<_>, _>>()?
            .join(","))
    }

    fn call(&mut self, f: Builtin, args: &[Expr]) -> Result<String, String> {
        use Builtin::*;
        let a = self.list(args)?;
        let one = |name: &str| format!("{name}({a})");
        Ok(match f {
            Sin | Cos | Tan | Sinh | Cosh | Tanh | Exp | Sqrt | Abs | Floor | Ceil | Sign | Ln
            | Erf | Erfc | Si | Ci | Ei | Min | Max => one(&format!("{f:?}").to_lowercase()),
            Csc => format!("(1/sin({a}))"),
            Sec => format!("(1/cos({a}))"),
            Cot => format!("(1/tan({a}))"),
            Arcsin => one("asin"),
            Arccos => one("acos"),
            Arctan if args.len() == 1 => one("atan"),
            Arctan => one("atan2"),
            Arcsinh => one("asinh"),
            Arccosh => one("acosh"),
            Arctanh => one("atanh"),
            Log => one("log10"),
            LogBase => {
                let base = self.expr(&args[0])?;
                let x = self.expr(&args[1])?;
                format!("(ln({x})/ln({base}))")
            }
            Root => {
                let n = self.expr(&args[0])?;
                let x = self.expr(&args[1])?;
                format!("surd({x},{n})")
            }
            Factorial => one("factorial"),
            NCr => one("comb"),
            NPr => one("perm"),
            Gamma => one("Gamma"),
            Digamma => one("Psi"),
            Beta => one("Beta"),
            Zeta => one("Zeta"),
            Erfi => format!("(-i*erf(i*({a})))"),
            Li => one("Li"),
            LambertW => one("LambertW"),
            AiryAi => one("Airy_Ai"),
            AiryBi => one("Airy_Bi"),
            BesselJ | BesselY | BesselI | BesselK => format!("{}({a})", giac_bessel(f)?),
            Dirac => one("Dirac"),
            Heaviside => one("Heaviside"),
            Sinc => one("sinc"),
            Rect => format!("(Heaviside(({a})+1/2)-Heaviside(({a})-1/2))"),
            Tri => format!("((1-abs({a}))*(Heaviside(({a})+1)-Heaviside(({a})-1)))"),
            Legendre => one("legendre"),
            Hermite => one("hermite"),
            ChebyshevT => one("tchebyshev1"),
            ChebyshevU => one("tchebyshev2"),
            GammaLower => one("igamma"),
            GammaUpper => {
                let s = self.expr(&args[0])?;
                format!("(Gamma({s})-igamma({a}))")
            }
            other => return Err(format!("Giac can't work with {} yet", other.name())),
        })
    }
}

fn giac_bessel(b: Builtin) -> Result<&'static str, String> {
    Ok(match b {
        Builtin::BesselJ => "BesselJ",
        Builtin::BesselY => "BesselY",
        Builtin::BesselI => "BesselI",
        Builtin::BesselK => "BesselK",
        Builtin::Legendre => "legendre",
        Builtin::ChebyshevT => "tchebyshev1",
        Builtin::ChebyshevU => "tchebyshev2",
        other => return Err(format!("Giac can't work with {} yet", other.name())),
    })
}

// ---------------------------------------------------------------------------
// Planning

fn choice(op: &str, label: &str) -> Choice {
    Choice {
        op: op.into(),
        label: label.into(),
    }
}

/// The names an expression reads, without constants.
fn free_names(e: &Expr) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    e.visit_names(&mut |n, function| {
        let n = n.trim_end_matches('\'');
        if !function
            && !matches!(n, "pi" | "e" | "i" | "infty")
            && n != crate::ast::INDEFINITE
            && !out.iter().any(|o| o == n)
        {
            out.push(n.to_owned());
        }
    });
    out
}

/// The variable to work in: x if it's there, then t, then the only one.
fn main_var(names: &[String]) -> String {
    for v in ["x", "t", "s", "n", "y", "z"] {
        if names.iter().any(|n| n == v) {
            return v.into();
        }
    }
    names.first().cloned().unwrap_or_else(|| "x".into())
}

/// `\lim_{x\to a}` at the start of `latex`: the variable, the point (with
/// ^{+} or ^{-} for one side) and the rest.
pub(crate) fn split_limit(latex: &str) -> Option<(String, String, i8, String)> {
    let rest = latex.trim_start().strip_prefix("\\lim_")?;
    let inner = rest.strip_prefix('{')?;
    let (sub, body) = {
        let mut depth = 1;
        let mut end = None;
        for (i, c) in inner.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        (&inner[..end], &inner[end + 1..])
    };
    let at = sub.find("\\to")?;
    let var = sub[..at].trim().to_owned();
    let mut point = sub[at + 3..].trim().to_owned();
    let mut dir = 0;
    for (suffix, d) in [("^{+}", 1), ("^+", 1), ("^{-}", -1), ("^-", -1)] {
        if let Some(p) = point.strip_suffix(suffix) {
            point = p.trim().to_owned();
            dir = d;
            break;
        }
    }
    Some((var, point, dir, body.trim().to_owned()))
}

/// What to ask Giac for `latex`, given the other rows and the operation
/// asked for (an `op` of `giac:…`), if any.
pub fn plan(latex: &str, others: &[String], op: Option<&str>) -> Result<Plan, String> {
    let mut names = Names::default();
    // Definitions in the other rows: values and functions.
    let mut defs: Vec<Statement> = others.iter().filter_map(|o| crate::parse(o).ok()).collect();
    // `H_n = …` also defines H with any subscript, as the function `H_`.
    let indexed =
        crate::subscripts::functions(defs.iter().filter_map(crate::subscripts::var_definition));
    for (name, (param, body)) in indexed {
        defs.push(Statement::Relation(
            Expr::Apply(name, vec![Expr::Var(param)]),
            Relation::Eq,
            body,
        ));
    }
    let vars: HashSet<String> = defs
        .iter()
        .filter_map(|d| crate::subscripts::var_definition(d).map(|(n, _)| n.to_owned()))
        .collect();
    let funcs: HashSet<String> = defs
        .iter()
        .filter_map(|d| match d {
            Statement::Relation(Expr::Apply(f, _), Relation::Eq, _) => Some(f.clone()),
            _ => None,
        })
        .collect();

    let mut question = latex.trim().to_owned();
    let mut conditions = Vec::new();
    let kind;
    let command;
    let mut choices = Vec::new();
    let mut chosen = op.and_then(|o| o.strip_prefix("giac:")).map(str::to_owned);
    let used: Vec<String>;

    if let Some(system) = extra::plan_system(
        latex,
        others,
        chosen.as_deref(),
        &extra::Context {
            defs: &defs,
            funcs: &funcs,
            vars: &vars,
            conditions: &[],
        },
    ) {
        return system;
    }
    if let Some((var_latex, point_latex, dir, body_latex)) = split_limit(latex) {
        let var = match crate::parse(&var_latex) {
            Ok(Statement::Expr(Expr::Var(v))) => v,
            _ => return Err("A limit needs a variable, like \\lim_{x\\to 0}".into()),
        };
        let point = match crate::parse(&point_latex) {
            Ok(Statement::Expr(e)) => e,
            _ => return Err("A limit needs a point it goes to".into()),
        };
        let body = match crate::parse(&body_latex) {
            Ok(Statement::Expr(e)) => e,
            Ok(_) => return Err("Take the limit of an expression".into()),
            Err(e) => return Err(e),
        };
        used = free_names(&body);
        let mut w = Writer {
            names: &mut names,
            funcs: &funcs,
            vars: &vars,
        };
        let v = w.names.var(&var);
        let p = w.expr(&point)?;
        let b = w.expr(&body)?;
        let point_value = number_of(&point_latex, others);
        // Both sides of a finite point, so a limit whose sides disagree
        // can say so and give each one.
        let both = dir == 0
            && !point_latex.contains("\\infty")
            && point_value.is_none_or(|v| v.is_finite());
        command = if both {
            format!("[limit({b},{v},{p},-1),limit({b},{v},{p},1)]")
        } else if dir == 0 {
            format!("limit({b},{v},{p})")
        } else {
            format!("limit({b},{v},{p},{dir})")
        };
        kind = Kind::Limit {
            var,
            body: body_latex,
            point: point_value,
            dir,
            both: both.then_some(point_latex),
        };
        chosen = Some("limit".into());
    } else {
        let statement = crate::parse(latex)?;
        let (statement, found) = extra::take_restriction(statement);
        conditions = found;
        if let Some(special) = extra::plan(
            &statement,
            latex,
            others,
            chosen.as_deref(),
            &extra::Context {
                defs: &defs,
                funcs: &funcs,
                vars: &vars,
                conditions: &conditions,
            },
        ) {
            return special;
        }
        match statement {
            Statement::Expr(e) => {
                used = free_names(&e);
                let var = main_var(&used);
                let mut w = Writer {
                    names: &mut names,
                    funcs: &funcs,
                    vars: &vars,
                };
                let g = w.expr(&e)?;
                let v = w.names.var(&var);
                // Integrating an integral, or simplifying a sum, is working
                // it out.
                if matches!(
                    (&e, chosen.as_deref()),
                    (Expr::Integral(..), Some("integrate" | "simplify"))
                        | (Expr::Derivative(..), Some("diff" | "simplify"))
                        | (Expr::Repeat(..), Some("sum" | "simplify"))
                ) {
                    chosen = None;
                }
                match (&e, chosen.as_deref()) {
                    (Expr::Integral(iv, lo, ..), None) => {
                        if matches!(&**lo, Expr::Var(n) if n == crate::ast::INDEFINITE) {
                            let Expr::Integral(_, _, _, body) = &e else {
                                unreachable!()
                            };
                            kind = Kind::Antiderivative {
                                var: iv.clone(),
                                body: w.latex(body)?,
                            };
                        } else {
                            kind = Kind::Definite {
                                question: latex.into(),
                            };
                        }
                        command = g;
                        chosen = Some("integrate".into());
                    }
                    (Expr::Derivative(dv, _), None) => {
                        kind = Kind::Derivative {
                            var: dv.clone(),
                            question: latex.into(),
                        };
                        command = format!("simplify({g})");
                        chosen = Some("diff".into());
                    }
                    (Expr::Repeat(rk, rv, lo, hi, body), None) => {
                        let inf = |e: &Expr| crate::symbolic::convert::infinity(e);
                        let product = *rk == Repeat::Product;
                        if inf(lo).is_some() || inf(hi).is_some() {
                            // To ∞ from a finite start: also the partial sum
                            // up to N, and its limit, for when Giac can't do
                            // the infinite one at once (as for products).
                            let partial = (inf(hi) == Some(f64::INFINITY) && inf(lo).is_none())
                                .then(|| {
                                    let n = ["N", "M", "K"]
                                        .into_iter()
                                        .find(|n| !used.iter().any(|u| u == n))
                                        .unwrap_or("N");
                                    let gn = w.names.var(n);
                                    let op = if product { "product" } else { "sum" };
                                    let (b, gv, a) = (w.expr(body), w.names.var(rv), w.expr(lo));
                                    match (b, a) {
                                        (Ok(b), Ok(a)) => Some((n.to_owned(), b, gv, a, op, gn)),
                                        _ => None,
                                    }
                                })
                                .flatten();
                            command = match &partial {
                                // Each part on its own, so one that fails
                                // leaves the others.
                                Some((_, b, gv, a, op, gn)) => format!(
                                    "[try{{simplify({g})}}catch(e){{undef}},try{{simplify({op}({b},{gv},{a},{gn}))}}catch(e){{undef}},try{{limit(simplify({op}({b},{gv},{a},{gn})),{gn},inf)}}catch(e){{undef}}]"
                                ),
                                None => format!("[try{{simplify({g})}}catch(e){{undef}}]"),
                            };
                            kind = Kind::Sum {
                                question: latex.into(),
                                infinite: Some((product, rv.clone(), partial.map(|p| p.0))),
                            };
                        } else {
                            kind = Kind::Sum {
                                question: latex.into(),
                                infinite: None,
                            };
                            command = format!("simplify({g})");
                        }
                        chosen = Some("sum".into());
                    }
                    (_, what) => {
                        let what = what.unwrap_or("simplify").to_owned();
                        command = match what.as_str() {
                            "factor" => format!("factor({g})"),
                            "expand" => format!("expand({g})"),
                            "partfrac" => format!("partfrac({g},{v})"),
                            "series" => format!("series({g},{v},0,6)"),
                            // The transform works in plain t and s, so the
                            // answer is in s (or t) whatever the row's
                            // variable was called.
                            "laplace" => {
                                let from = if used.iter().any(|n| n == "t") {
                                    w.names.var("t")
                                } else {
                                    v.clone()
                                };
                                format!("laplace(subst({g},{from}=t),t,s)")
                            }
                            "ilaplace" => format!("ilaplace(subst({g},{v}=s),s,t)"),
                            "ztrans" => {
                                let from = if used.iter().any(|n| n == "n") {
                                    w.names.var("n")
                                } else {
                                    v.clone()
                                };
                                format!("ztrans(subst({g},{from}=n),n,z)")
                            }
                            "iztrans" => {
                                let from = if used.iter().any(|n| n == "z") {
                                    w.names.var("z")
                                } else {
                                    v.clone()
                                };
                                format!("invztrans(subst({g},{from}=z),z,n)")
                            }
                            "integrate" => format!("integrate({g},{v})"),
                            "nicest" => format!(
                                "[simplify({g}),factor({g}),normal({g}),partfrac({g},{v}),expand({g}),tcollect({g}),simplify(texpand({g}))]"
                            ),
                            "diff" => format!("diff({g},{v})"),
                            _ => format!("simplify({g})"),
                        };
                        kind = match what.as_str() {
                            "series" => Kind::Series {
                                var: var.clone(),
                                original: latex.into(),
                            },
                            "laplace" | "ilaplace" => Kind::Laplace {
                                inverse: what == "ilaplace",
                                var: if what == "laplace" && used.iter().any(|n| n == "t") {
                                    "t".into()
                                } else {
                                    var.clone()
                                },
                                original: latex.into(),
                            },
                            "ztrans" | "iztrans" => Kind::ZTransform {
                                inverse: what == "iztrans",
                                var: if what == "ztrans" && used.iter().any(|n| n == "n") {
                                    "n".into()
                                } else if what == "iztrans" && used.iter().any(|n| n == "z") {
                                    "z".into()
                                } else {
                                    var.clone()
                                },
                                original: latex.into(),
                            },
                            "nicest" => Kind::Nicest {
                                var: (!used.is_empty()).then(|| var.clone()),
                                original: latex.into(),
                            },
                            "integrate" => Kind::Antiderivative {
                                var: var.clone(),
                                body: latex.into(),
                            },
                            "diff" => Kind::Derivative {
                                var: var.clone(),
                                question: format!(
                                    "\\frac{{d}}{{d{}}}\\left({latex}\\right)",
                                    name_latex(&var)
                                ),
                            },
                            _ => Kind::Rewrite {
                                var: (!used.is_empty()).then(|| var.clone()),
                                original: latex.into(),
                            },
                        };
                        question = match what.as_str() {
                            "integrate" => format!("\\int {latex}\\ d{}", name_latex(&var)),
                            "diff" => format!(
                                "\\frac{{d}}{{d{}}}\\left({latex}\\right)",
                                name_latex(&var)
                            ),
                            "laplace" => format!("\\mathcal{{L}}\\left\\{{{latex}\\right\\}}"),
                            "ilaplace" => {
                                format!("\\mathcal{{L}}^{{-1}}\\left\\{{{latex}\\right\\}}")
                            }
                            "ztrans" => format!("\\mathcal{{Z}}\\left\\{{{latex}\\right\\}}"),
                            "iztrans" => {
                                format!("\\mathcal{{Z}}^{{-1}}\\left\\{{{latex}\\right\\}}")
                            }
                            _ => latex.into(),
                        };
                        chosen = Some(what);
                        let vl = name_latex(&var);
                        if !used.is_empty() {
                            choices = vec![
                                choice("giac:simplify", "Simplify"),
                                choice("giac:factor", "Factor"),
                                choice("giac:expand", "Expand"),
                                choice("giac:partfrac", "Partial fractions"),
                                choice("giac:series", &format!("Series in ${vl}$")),
                                choice("giac:integrate", &format!("Integrate in ${vl}$")),
                                choice("giac:diff", &format!("Differentiate in ${vl}$")),
                            ];
                            // The transform from any variable but s (t when
                            // it's there), and back from s.
                            if used.iter().any(|n| n != "s") {
                                choices.push(choice("giac:laplace", "Laplace transform"));
                            }
                            if used.iter().any(|n| n == "s") {
                                choices.push(choice("giac:ilaplace", "Inverse Laplace transform"));
                            }
                            // Sequences in n, and back from z.
                            if used.iter().any(|n| n == "n" || n == "k") {
                                choices.push(choice("giac:ztrans", "Z-transform"));
                            }
                            if used.iter().any(|n| n == "z") {
                                choices.push(choice("giac:iztrans", "Inverse Z-transform"));
                            }
                        }
                    }
                }
            }
            Statement::Relation(Expr::Apply(..), Relation::Eq, _) => {
                return Err(
                    "That line defines a function; Solve works on the lines that use it".into(),
                );
            }
            Statement::Relation(a, Relation::Eq, b) => {
                let both = Expr::Sub(Box::new(a.clone()), Box::new(b.clone()));
                used = free_names(&both);
                let mut has_prime = None;
                both.visit_names(&mut |n, _| {
                    if n.ends_with('\'') {
                        has_prime = Some(n.trim_end_matches('\'').to_owned());
                    }
                });
                let mut w = Writer {
                    names: &mut names,
                    funcs: &funcs,
                    vars: &vars,
                };
                let (ga, gb) = (w.expr(&a)?, w.expr(&b)?);
                if let Some(dep) = has_prime {
                    // Giac reads ⌊x⌋ as a constant here and answers wrongly.
                    let mut steps_fn = false;
                    both.walk(&mut |e| {
                        if matches!(
                            e,
                            Expr::Call(
                                crate::builtins::Builtin::Floor | crate::builtins::Builtin::Ceil,
                                _
                            )
                        ) {
                            steps_fn = true;
                        }
                    });
                    if steps_fn {
                        return Err("Solve can't solve a differential equation with ⌊x⌋ or ⌈x⌉ in it exactly yet; the graph still draws it numerically".into());
                    }
                    let others: Vec<String> = used.iter().filter(|n| **n != dep).cloned().collect();
                    let var = main_var(&others);
                    let (gv, gd) = (w.names.var(&var), w.names.var(&dep));
                    command = format!("desolve({ga}={gb},{gv},{gd})");
                    kind = Kind::Ode {
                        dep,
                        var,
                        sides: (ga.clone(), gb.clone()),
                        dep_giac: gd,
                    };
                    chosen = Some("desolve".into());
                } else {
                    let var = main_var(&used);
                    let gv = w.names.var(&var);
                    command = format!("solve({ga}={gb},{gv})");
                    kind = Kind::Solve {
                        var: var.clone(),
                        lhs: latex_of(&ga, w.names)?,
                        rhs: latex_of(&gb, w.names)?,
                    };
                    chosen = Some("solve".into());
                    choices = vec![choice(
                        "giac:solve",
                        &format!("Solve for ${}$", name_latex(&var)),
                    )];
                    if others
                        .iter()
                        .any(|o| crate::parse(o).is_ok_and(|s| extra::is_equation_row(&s, &vars)))
                    {
                        choices.push(choice("giac:system", "Solve with the other equations"));
                    }
                }
            }
            _ => return Err("Giac solves equations with =".into()),
        }
    }

    let mut setup = setup_lines(&defs, &used, &mut names, &funcs, &vars);
    setup.extend(extra::assumptions(&conditions, &mut names, &funcs, &vars)?);

    Ok(Plan {
        setup,
        command,
        op: format!("giac:{}", chosen.unwrap_or_default()),
        choices,
        names,
        kind,
        question,
        others: others.to_vec(),
        assumed: (!conditions.is_empty())
            .then(|| {
                latex
                    .rfind("\\left\\{")
                    .map(|at| restriction_text(&latex[at..]))
            })
            .flatten(),
    })
}

/// `\left\{x>0\right\}` as `x>0`.
fn restriction_text(r: &str) -> String {
    r.trim()
        .trim_start_matches("\\left\\{")
        .trim_end_matches("\\right\\}")
        .to_owned()
}

/// The lines Giac runs before the problem: the angle mode, then the
/// definitions the problem reads, in the order they were written.
fn setup_lines(
    defs: &[Statement],
    used: &[String],
    names: &mut Names,
    funcs: &HashSet<String>,
    vars: &HashSet<String>,
) -> Vec<String> {
    let mut setup = vec![
        "restart".to_owned(),
        format!("angle_radian:={}", if degrees() { 0 } else { 1 }),
    ];
    // In degrees, every solution of a trig equation (360n + 30, ...), as
    // the radian solver gives them with k.
    if degrees() {
        setup.push("all_trig_solutions:=1".to_owned());
    }
    for d in defs {
        let mut w = Writer {
            names: &mut *names,
            funcs,
            vars,
        };
        match d {
            Statement::Relation(Expr::Var(n), Relation::Eq, rhs)
                if !matches!(n.as_str(), "x" | "y" | "pi" | "e") && used.iter().any(|u| u == n) =>
            {
                if let Ok(r) = w.expr(rhs) {
                    let n = w.names.var(n);
                    setup.push(format!("{n}:={r}"));
                }
            }
            Statement::Relation(Expr::Apply(f, params), Relation::Eq, body) => {
                let params: Option<Vec<String>> = params
                    .iter()
                    .map(|p| match p {
                        Expr::Var(v) => Some(w.names.var(v)),
                        _ => None,
                    })
                    .collect();
                if let (Some(params), Ok(body)) = (params, w.expr(body)) {
                    let f = w.names.var(f);
                    setup.push(format!("{f}({}):={body}", params.join(",")));
                }
            }
            _ => {}
        }
    }

    setup
}

fn name_latex(name: &str) -> String {
    crate::format::name_latex(name)
}

// ---------------------------------------------------------------------------
// Giac's answers back to LaTeX

#[derive(Clone, Debug, PartialEq)]
enum G {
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

struct Reader<'a> {
    s: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.at < self.s.len() && self.s[self.at] == b' ' {
            self.at += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.s.get(self.at).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn top(&mut self) -> Result<G, String> {
        let a = self.sum()?;
        if self.eat(b'=') {
            let b = self.sum()?;
            return Ok(G::Eq(Box::new(a), Box::new(b)));
        }
        Ok(a)
    }
    fn sum(&mut self) -> Result<G, String> {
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
    fn product(&mut self) -> Result<G, String> {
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
    fn unary(&mut self) -> Result<G, String> {
        if self.eat(b'-') {
            return Ok(G::Neg(Box::new(self.unary()?)));
        }
        if self.eat(b'+') {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Result<G, String> {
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
    fn atom(&mut self) -> Result<G, String> {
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
    fn items(&mut self, close: u8) -> Result<Vec<G>, String> {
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

fn read_giac(text: &str) -> Result<G, String> {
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

const GREEK: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi", "psi",
    "omega", "Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Upsilon", "Phi", "Psi",
    "Omega",
];

struct Printer<'a> {
    names: &'a Names,
}

impl Printer<'_> {
    fn sym(&self, s: &str) -> Result<String, String> {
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

    fn paren(&self, g: &G) -> Result<String, String> {
        Ok(format!("\\left({}\\right)", self.latex(g)?))
    }

    /// Whether `g` needs brackets as a factor of a product.
    fn loose(g: &G) -> bool {
        matches!(g, G::Add(_) | G::Neg(_) | G::Eq(..))
    }

    fn latex(&self, g: &G) -> Result<String, String> {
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

    fn call(&self, f: &str, args: &[G]) -> Result<String, String> {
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
fn series_latex(g: &G, p: &Printer) -> Result<String, String> {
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
fn tidy_tex(tex: &str, names: &Names) -> String {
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

// ---------------------------------------------------------------------------
// Numeric checks

/// The values of `rows` (LaTeX), worked out together; the last `n` are
/// read.
/// The engine's analysis of `input`, in degrees in degree mode.
fn analyze_inputs(input: &[RowInput]) -> Vec<crate::RowAnalysis> {
    let deg = degrees();
    std::panic::catch_unwind(|| analyze_angles(input, &mut Cache::default(), Mode::Flat, deg))
        .unwrap_or_default()
}

fn analyze_rows(rows: &[String]) -> Vec<crate::RowAnalysis> {
    let input: Vec<RowInput> = rows
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.clone(),
            ..Default::default()
        })
        .collect();
    analyze_inputs(&input)
}

fn values(rows: &[String]) -> Vec<Option<(f64, f64)>> {
    let input: Vec<RowInput> = rows
        .iter()
        .enumerate()
        .map(|(i, l)| RowInput {
            id: i as u64,
            latex: l.clone(),
            ..Default::default()
        })
        .collect();
    let out = analyze_inputs(&input);
    out.iter()
        .map(|r| match &r.value {
            Some(Value::Number(v)) if v.is_finite() => Some((*v, 0.0)),
            Some(Value::Complex(a, b)) if a.is_finite() && b.is_finite() => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// `question` with its upper bound ∞ replaced by `n`, when it has one.
pub(crate) fn with_upper(question: &str, n: u32) -> Option<String> {
    let q = question.replacen("^{\\infty}", &format!("^{{{n}}}"), 1);
    (q != question).then_some(q)
}

pub fn number_of_public(latex: &str, others: &[String]) -> Option<f64> {
    number_of(latex, others)
}

fn number_of(latex: &str, others: &[String]) -> Option<f64> {
    let t = latex.trim();
    if t == "\\infty" || t == "+\\infty" {
        return Some(f64::INFINITY);
    }
    if t == "-\\infty" {
        return Some(f64::NEG_INFINITY);
    }
    let mut rows = others.to_vec();
    rows.push(latex.to_owned());
    values(&rows).last().copied().flatten().map(|v| v.0)
}

fn close(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let m = (b.0.powi(2) + b.1.powi(2)).sqrt();
    d <= tol * (1.0 + m)
}

#[derive(Debug, PartialEq)]
enum Check {
    Passed(usize),
    Failed,
    NotDone,
}

const POINTS: [f64; 6] = [0.37, 1.13, 2.41, -0.58, 0.83, 3.7];

/// Compares `f` and `g` (LaTeX in `var`) at a few points.
fn same_function(f: &str, g: &str, var: &str, others: &[String]) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({v}\\right)={f}"));
    rows.push(format!("G_{{chk}}\\left({v}\\right)={g}"));
    let base = rows.len();
    for p in POINTS {
        rows.push(format!("F_{{chk}}\\left({p}\\right)"));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..POINTS.len() {
        if let (Some(a), Some(b)) = (vals[base + 2 * k], vals[base + 2 * k + 1]) {
            if !close(a, b, 1e-6) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

/// Checks F' = f at a few points, F' by central differences.
fn antiderivative_check(body: &str, result: &str, var: &str, others: &[String]) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({v}\\right)={result}"));
    rows.push(format!("G_{{chk}}\\left({v}\\right)={body}"));
    let base = rows.len();
    let h = 1e-5;
    for p in POINTS {
        rows.push(format!("F_{{chk}}\\left({}\\right)", p + h));
        rows.push(format!("F_{{chk}}\\left({}\\right)", p - h));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..POINTS.len() {
        if let (Some(a), Some(b), Some(f)) = (
            vals[base + 3 * k],
            vals[base + 3 * k + 1],
            vals[base + 3 * k + 2],
        ) {
            let d = ((a.0 - b.0) / (2.0 * h), (a.1 - b.1) / (2.0 * h));
            if !close(d, f, 1e-4) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

fn value_check(question: &str, result: &str, others: &[String], tol: f64) -> Check {
    let mut rows = others.to_vec();
    rows.push(question.to_owned());
    rows.push(result.to_owned());
    let vals = values(&rows);
    match (vals[vals.len() - 2], vals[vals.len() - 1]) {
        (Some(a), Some(b)) if close(a, b, tol) => Check::Passed(1),
        (Some(_), Some(_)) => Check::Failed,
        _ => Check::NotDone,
    }
}

/// An infinite sum's partial sums to N and 2N: the answer must lie about
/// as close to the second as the two are to each other, so slowly
/// converging sums such as 1/n² still check.
fn infinite_sum_check(question: &str, result: &str, others: &[String]) -> Check {
    let upto = |n: u32| with_upper(question, n).unwrap_or_default();
    if with_upper(question, 1).is_none() {
        return Check::NotDone;
    }
    // Fewer terms when many overflow, as n! does.
    for n in [5000, 150, 30] {
        let mut rows = others.to_vec();
        rows.extend([upto(n), upto(2 * n), result.to_owned()]);
        let vals = values(&rows);
        let k = vals.len();
        let (Some(s1), Some(s2), Some(r)) = (vals[k - 3], vals[k - 2], vals[k - 1]) else {
            continue;
        };
        let step = ((s2.0 - s1.0).powi(2) + (s2.1 - s1.1).powi(2)).sqrt();
        let off = ((r.0 - s2.0).powi(2) + (r.1 - s2.1).powi(2)).sqrt();
        return if off <= 2.0 * step + 1e-9 * (1.0 + r.0.abs()) {
            Check::Passed(1)
        } else {
            Check::Failed
        };
    }
    Check::NotDone
}

// ---------------------------------------------------------------------------
// The report

/// An infinite sum or product from Giac's `[S, S_N, lim S_N]` (or `[S]`):
/// the exact value at once, or by the partial sum's limit, checked against
/// the engine's numeric value; or why it diverges.
fn infinite_series(
    mut report: Report,
    plan: &Plan,
    text: &str,
    question: &str,
    product: bool,
    var: &str,
    partial: Option<&str>,
) -> Report {
    let what = if product { "product" } else { "sum" };
    let others = &plan.others;
    let p = Printer { names: &plan.names };
    let items: Vec<G> = match read_giac(text) {
        Ok(G::List(items)) => items,
        Ok(g) => vec![g],
        Err(e) => {
            report.error = Some(format!("Giac's answer couldn't be read: {e}"));
            return report;
        }
    };
    let outcome = crate::series::outcome_of(question, others);
    // Whether Giac's answer is a value: not unevaluated, undefined or a
    // bounded oscillation.
    let closed = |g: &G| -> Option<String> {
        let l = p.latex(g).ok()?;
        let bad = ["sum", "product", "undef", "bounded", "limit", "?"];
        (!bad.iter().any(|b| l.contains(b))).then_some(l)
    };
    let infinite = |l: &str| match l.trim() {
        "\\infty" | "+\\infty" => Some(1i8),
        "-\\infty" => Some(-1),
        _ => None,
    };
    let mut found: Option<String> = items.first().and_then(closed);
    if found.is_some() {
        report.steps.push(Step {
            note: format!("Giac finds the {what}"),
            latex: format!("{question}={}", found.as_deref().unwrap_or_default()),
        });
    } else if let (Some(n), Some(sn), Some(lim)) = (
        partial,
        items.get(1).and_then(closed),
        items.get(2).and_then(closed),
    ) {
        let nl = name_latex(n);
        let upto = question.replacen("^{\\infty}", &format!("^{{{nl}}}"), 1);
        report.steps.push(Step {
            note: format!("Work out the partial {what} up to ${nl}$"),
            latex: format!("{upto}={sn}"),
        });
        report.steps.push(Step {
            note: format!("Let ${nl}\\to\\infty$"),
            latex: format!("\\lim_{{{nl}\\to\\infty}}{}={lim}", paren_latex(&sn)),
        });
        found = Some(lim);
    }
    let Some(exact) = found else {
        // No exact form: the numeric value, or the reason it diverges.
        return match outcome {
            Some(o @ crate::series::Outcome::Converges { value, error }) => {
                let _ = o;
                let shown = crate::symbolic::infinite::shown(value, error);
                report.steps.push(Step {
                    note: format!(
                        "Giac has no closed form for this {what}, so it is worked out numerically: up to a million terms, with the rest estimated from how the partial {what}s settle"
                    ),
                    latex: format!("{question}\\approx {shown}"),
                });
                report.result = Some(format!("\\approx {shown}"));
                report.answer = Some(shown);
                report
            }
            Some(o) => match crate::symbolic::infinite::divergence(&o, product, var) {
                Some((note, result)) if !result.is_empty() => {
                    report.steps.push(Step {
                        note,
                        latex: String::new(),
                    });
                    report.result = Some(result);
                    report
                }
                Some((note, _)) => {
                    report.error = Some(note);
                    report
                }
                None => unreachable!(),
            },
            None => {
                report.error = Some(format!("Giac couldn't find this {what}"));
                report
            }
        };
    };
    // ±∞: it diverges, and the numbers must say so too.
    if let Some(sign) = infinite(&exact) {
        let inf = if sign > 0 { "\\infty" } else { "-\\infty" };
        report.steps.push(Step {
            note: format!("So the partial {what}s grow without bound: the {what} diverges"),
            latex: String::new(),
        });
        report.result = Some(format!("\\text{{diverges to }}{inf}"));
        let agrees = matches!(outcome, Some(crate::series::Outcome::Infinite(s)) if s == sign);
        report.steps.push(Step {
            note: if agrees {
                "Checked numerically".into()
            } else {
                "This answer couldn't be checked numerically".into()
            },
            latex: String::new(),
        });
        return report;
    }
    let value = number_of(&exact, others).filter(|v| v.is_finite());
    let mut result = exact.clone();
    if let Some(v) = value {
        if !is_decimal(&exact) && crate::format::value_latex(v) != exact {
            result = format!("{exact}\\approx {}", crate::format::value_latex(v));
        }
    }
    report.result = Some(result);
    report.answer = Some(exact.clone());
    let note = match (value, outcome) {
        (Some(v), Some(crate::series::Outcome::Converges { value: n, error })) => {
            if (v - n).abs() <= (10.0 * error).max(1e-9 * (1.0 + v.abs())) {
                "Checked numerically".to_owned()
            } else {
                "The numeric check doesn't agree with this answer, so treat it with care".to_owned()
            }
        }
        (Some(_), Some(o))
            if crate::symbolic::infinite::divergence(&o, product, var)
                .is_some_and(|d| !d.1.is_empty()) =>
        {
            // Giac gave a value, but the terms say it diverges.
            let (note, result) = crate::symbolic::infinite::divergence(&o, product, var).unwrap();
            report.steps.push(Step {
                note: format!("Giac gives ${exact}$, but numerically: {note}"),
                latex: String::new(),
            });
            report.result = Some(result);
            report.answer = None;
            "The numeric check doesn't agree with Giac's answer, so the numeric verdict is shown"
                .to_owned()
        }
        _ => "This answer couldn't be checked numerically".to_owned(),
    };
    report.steps.push(Step {
        note,
        latex: String::new(),
    });
    report
}

/// LaTeX in brackets when it is more than one term.
fn paren_latex(l: &str) -> String {
    if l.contains('+') || l.contains('-') {
        format!("\\left({l}\\right)")
    } else {
        l.to_owned()
    }
}

fn decimal(latex: &str, others: &[String]) -> Option<String> {
    let mut rows = others.to_vec();
    rows.push(latex.to_owned());
    let v = values(&rows).last().copied().flatten()?;
    if v.1 != 0.0 {
        return None;
    }
    let shown = crate::format::value_latex(v.0);
    (shown != latex).then_some(shown)
}

/// Whether LaTeX is a plain decimal number, as Giac's numeric answers are.
fn is_decimal(l: &str) -> bool {
    let t = l.trim().trim_start_matches('-');
    t.contains('.')
        && t.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == 'e' || c == '-')
}

/// A definite integral or sum with no closed form: its value from the
/// engine's own numeric work, marked as approximate.
fn numeric_only(
    mut report: Report,
    q: &str,
    question: &str,
    others: &[String],
    what: &str,
) -> Report {
    match number_of(question, others).filter(|v| v.is_finite()) {
        Some(v) => {
            let shown = crate::format::value_latex(v);
            report.steps.push(Step {
                note: format!(
                    "There's no closed form for this {what}, so it is worked out numerically"
                ),
                latex: format!("{q}\\approx {shown}"),
            });
            report.result = Some(format!("\\approx {shown}"));
            report.answer = Some(shown);
        }
        None => report.error = Some(format!("Giac couldn't find this {what} exactly")),
    }
    report
}

/// The Report for `plan`, given Giac's answer: its own syntax and its
/// LaTeX, or what went wrong.
/// Giac's answer for a number, simplified by Solve's own algebra when that
/// makes it shorter (2π/4 is π/2, √(1/4) is 1/2), with the working as steps.
/// Checked against Giac's form numerically.
fn simplified(shown: &str, others: &[String]) -> Option<(String, Vec<Step>)> {
    let Ok(Statement::Expr(e)) = crate::parse(shown) else {
        return None;
    };
    let defs = crate::symbolic::convert::Defs::from_rows(others);
    let s = crate::symbolic::convert::to_sym(&e, &defs).ok()?;
    let mut st = crate::symbolic::Steps::new();
    // −i erf(ix)·√π/2 is √π/2 erfi(x): erf(iu) = i erfi(u).
    let s = match real_erf(&s) {
        Some(r) if r != s && !r.has("i") => {
            st.push(
                "Use $\\operatorname{erf}(iu)=i\\operatorname{erfi}(u)$",
                format!("={}", crate::symbolic::latex::latex(&r)),
            );
            r
        }
        _ => s,
    };
    let names = s.names();
    if names.len() > 1 || s.has("i") {
        return None;
    }
    let nice = crate::symbolic::nice(&s);
    let tidy_note = |a: &str| {
        a.replace("\\left", "")
            .replace("\\right", "")
            .replace(' ', "")
    };
    let first = crate::symbolic::latex::latex(&nice);
    if tidy_note(&first) != tidy_note(shown) {
        st.push("Simplify Giac's answer", format!("={first}"));
    }
    let best = crate::symbolic::tidy::final_form(&nice, &mut st);
    let out = crate::symbolic::latex::latex(&best);
    let (o, w) = (tidy_note(&out), tidy_note(shown));
    if o == w || o.len() + usize::from(!names.is_empty()) * 2 > w.len() {
        return None;
    }
    if let Some(v) = names.first() {
        // The same function: compare at a few points.
        let mut same = 0;
        for t in [0.37, 1.3, 2.2, 3.1] {
            let (a, b) = (best.at(v, t), s.at(v, t));
            if a.is_finite() && b.is_finite() {
                if (a - b).abs() > 1e-9 * b.abs().max(1.0) {
                    return None;
                }
                same += 1;
            }
        }
        if same < 2 {
            return None;
        }
    } else {
        let (a, b) = (best.value(), number_of(shown, others)?);
        if !close((a, 0.0), (b, 0.0), 1e-9) {
            return None;
        }
    }
    Some((out, st.into_steps()))
}

pub fn finish(plan: &Plan, answer: Result<(String, String), String>) -> Report {
    let mut report = Report {
        op: plan.op.clone(),
        choices: plan.choices.clone(),
        ..Default::default()
    };
    let (text, tex) = match answer {
        Ok(a) => a,
        Err(e) => {
            report.error = Some(format!("Giac couldn't do this: {e}"));
            return report;
        }
    };
    let others = &plan.others;
    // Giac's integer parameters n_0, n_1, ... are any integer: k.
    let mut names = plan.names.clone();
    let k_name = names.var("k");
    let periodic = matches!(plan.kind, Kind::Solve { .. }) && has_integer_parameter(&text);
    let text = if periodic {
        integer_parameters_as(&text, &k_name)
    } else {
        text
    };
    let ours = latex_of(&text, &names);
    let shown = match &ours {
        Ok(l) => l.clone(),
        Err(_) => tidy_tex(&tex, &plan.names),
    };
    let readable = ours.is_ok();
    let q = &plan.question;
    let mut check = Check::NotDone;
    let mut note = "Giac works it out".to_owned();
    if let Some(a) = &plan.assumed {
        report.steps.push(Step {
            note: "Giac takes the restriction as given".into(),
            latex: a.clone(),
        });
    }
    let mut more = None;
    match &plan.kind {
        Kind::System { .. }
        | Kind::Inequality { .. }
        | Kind::Recurrence { .. }
        | Kind::Matrix { .. }
        | Kind::Fourier { .. }
        | Kind::Nicest { .. } => match extra::finish(plan, &text, &shown, readable, &mut report) {
            Some(c) => more = Some(c),
            None => return report,
        },
        Kind::Antiderivative { var, body } => {
            if text.contains("integrate(") {
                report.error =
                    Some("Giac found no antiderivative in terms of the functions it knows".into());
                return report;
            }
            report.steps.push(Step {
                note: "Giac integrates it".into(),
                latex: format!("{q}={shown}+C"),
            });
            let mut shown = shown.clone();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.extend(steps);
                shown = tidier;
            }
            report.result = Some(format!("{shown}+C"));
            if readable {
                report.answer = Some(shown.clone());
                check = antiderivative_check(body, &shown, var, others);
            }
        }
        Kind::Definite { question } => {
            if text.contains("integrate(") {
                // No closed form: the engine's own numeric value.
                return numeric_only(report, q, question, others, "integral");
            }
            report.steps.push(Step {
                note: "Giac evaluates the integral".into(),
                latex: format!("{q}={shown}"),
            });
            let mut shown = shown.clone();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.extend(steps);
                shown = tidier;
            }
            let mut result = shown.clone();
            if readable {
                if let Some(d) = decimal(&shown, others) {
                    result = format!("{shown}\\approx {d}");
                }
                check = value_check(question, &shown, others, 1e-6);
                // A wrong closed form is worse than none: give the number.
                if matches!(check, Check::Failed) {
                    report.steps.clear();
                    return numeric_only(report, q, question, others, "integral");
                }
            }
            report.result = Some(result);
        }
        Kind::Sum {
            question,
            infinite: Some((product, var, partial)),
        } => {
            return infinite_series(
                report,
                plan,
                &text,
                question,
                *product,
                var,
                partial.as_deref(),
            );
        }
        Kind::Sum { question, .. } if text.contains("sum(") || text.contains("product(") => {
            return numeric_only(report, q, question, others, "sum");
        }
        Kind::Sum { question, .. } => {
            let mut shown = shown.clone();
            let mut tidy_steps = Vec::new();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.push(Step {
                    note: "Giac finds the sum".into(),
                    latex: format!("{q}={shown}"),
                });
                tidy_steps = steps;
                shown = tidier;
            }
            let mut result = shown.clone();
            if readable {
                if let Some(d) = decimal(&shown, others) {
                    result = format!("{shown}\\approx {d}");
                }
                check = if question.contains("\\infty") {
                    infinite_sum_check(question, &shown, others)
                } else {
                    value_check(question, &shown, others, 1e-9)
                };
            }
            if tidy_steps.is_empty() {
                report.steps.push(Step {
                    note: "Giac finds the sum".into(),
                    latex: format!("{q}={shown}"),
                });
            }
            report.steps.extend(tidy_steps);
            report.result = Some(result);
        }
        Kind::Limit {
            var,
            body,
            point,
            dir,
            both: Some(point_latex),
        } => {
            let p = Printer { names: &plan.names };
            let sides: Vec<String> = match read_giac(&text) {
                Ok(G::List(items)) if items.len() == 2 => {
                    items.iter().filter_map(|g| p.latex(g).ok()).collect()
                }
                _ => Vec::new(),
            };
            if sides.len() != 2 {
                report.error = Some("Giac couldn't take this limit from both sides".into());
                return report;
            }
            let v = name_latex(var);
            let one = |sign: &str, value: &str| {
                format!("\\lim_{{{v}\\to {point_latex}^{sign}}}{body}={value}")
            };
            report.steps.push(Step {
                note: "Giac takes the limit from the left".into(),
                latex: one("-", &sides[0]),
            });
            report.steps.push(Step {
                note: "and from the right".into(),
                latex: one("+", &sides[1]),
            });
            if sides[0] != sides[1] {
                report.steps.push(Step {
                    note: "The two sides disagree, so the limit doesn't exist".into(),
                    latex: format!("{q}\\ \\text{{does not exist}}"),
                });
                report.result = Some("\\text{does not exist}".into());
                return report;
            }
            let shown = sides[1].clone();
            report.steps.push(Step {
                note: "The two sides agree".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if !shown.contains("infty") {
                check = limit_check(var, body, *point, *dir, &shown, others);
            }
        }
        Kind::Limit {
            var,
            body,
            point,
            dir,
            both: None,
        } => {
            // Bounded but never settling, as sin x does at ∞; or undefined.
            if text.contains("bounded_function") || text.trim() == "undef" {
                let v = name_latex(var);
                let gone = number_of(q, others).is_none_or(|n| n.is_nan());
                report.steps.push(Step {
                    note: if text.contains("bounded_function") {
                        format!("Giac finds the function stays bounded but keeps oscillating as ${v}$ goes there, so it never settles on a value")
                    } else {
                        "Giac finds no single value it approaches".into()
                    },
                    latex: format!("{q}\\ \\text{{does not exist}}"),
                });
                report.result = Some("\\text{does not exist}".into());
                report.steps.push(Step {
                    note: if gone {
                        "Checked numerically".into()
                    } else {
                        "The numeric check doesn't agree with this answer, so treat it with care"
                            .into()
                    },
                    latex: String::new(),
                });
                return report;
            }
            note = "Giac takes the limit".into();
            report.steps.push(Step {
                note: note.clone(),
                latex: format!("{q}={shown}"),
            });
            let mut shown = shown.clone();
            if let Some((tidier, steps)) = simplified(&shown, others) {
                report.steps.extend(steps);
                shown = tidier;
            }
            report.result = Some(shown.clone());
            if readable {
                check = limit_check(var, body, *point, *dir, &shown, others);
            }
        }
        Kind::Solve { var, lhs, rhs } => {
            let v = name_latex(var);
            let items: Vec<G> = match read_giac(&text) {
                Ok(G::List(items)) => items,
                Ok(other) => vec![other],
                Err(_) => Vec::new(),
            };
            let p = Printer { names: &plan.names };
            let sols: Vec<String> = items
                .iter()
                .filter_map(|g| p.latex(g).ok())
                .map(|s| plain_decimal(&s))
                // A numeric root within 10⁻⁹ of 0 (2.35×10⁻¹² for s = sin s)
                // is the root 0 missed by rounding.
                .map(|s| {
                    let t = s.replace("\\times10^{", "e").replace('}', "");
                    match t.parse::<f64>() {
                        Ok(v) if v != 0.0 && v.abs() < 1e-9 => "0".to_owned(),
                        _ => s,
                    }
                })
                .collect();
            if readable && sols.is_empty() {
                report.steps.push(Step {
                    note: "Giac solves it".into(),
                    latex: q.clone(),
                });
                report.result = Some(format!("\\text{{No solutions for }}{v}"));
                return report;
            }
            // Decimals mean Giac found no exact form and solved numerically.
            let numeric = sols.iter().all(|s| is_decimal(s));
            if numeric && readable {
                report.steps.push(Step {
                    note: "There's no exact form for these, so Giac finds them numerically".into(),
                    latex: String::new(),
                });
            }
            let joined = if readable {
                sols.iter()
                    .map(|s| {
                        if is_decimal(s) {
                            format!("{v}\\approx {s}")
                        } else {
                            format!("{v}={s}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\\quad\\text{or}\\quad ")
            } else {
                format!("{v}\\in {shown}")
            };
            report.steps.push(Step {
                note: if periodic {
                    "Giac solves it, for any integer $k$".into()
                } else {
                    "Giac solves it".into()
                },
                latex: joined.clone(),
            });
            report.result = Some(joined);
            // Checked at k = 1, one of the solutions.
            let others = &if periodic && var != "k" {
                [others.clone(), vec!["k=1".to_owned()]].concat()
            } else {
                others.clone()
            };
            if readable {
                if !periodic {
                    report.answer = Some(format!("{v}=\\left[{}\\right]", sols.join(",")));
                }
                let mut all = Check::NotDone;
                for s in &sols {
                    match value_check(
                        &format!("L_{{chk}}\\left({s}\\right)"),
                        "0",
                        &[
                            others.clone(),
                            vec![format!(
                                "L_{{chk}}\\left({v}\\right)={lhs}-\\left({rhs}\\right)"
                            )],
                        ]
                        .concat(),
                        1e-6,
                    ) {
                        Check::Failed => {
                            all = Check::Failed;
                            break;
                        }
                        Check::Passed(_) => {
                            all = Check::Passed(match all {
                                Check::Passed(n) => n + 1,
                                _ => 1,
                            })
                        }
                        Check::NotDone => {}
                    }
                }
                check = all;
            }
        }
        Kind::Ode {
            dep,
            var,
            sides,
            dep_giac,
        } => {
            let d = name_latex(dep);
            let items: Vec<String> = match read_giac(&text) {
                Ok(G::List(items)) => {
                    let p = Printer { names: &plan.names };
                    items.iter().filter_map(|g| p.latex(g).ok()).collect()
                }
                _ => vec![shown.clone()],
            };
            // Giac says it failed in words, or with an empty list.
            let failed = text.contains("Unable to solve")
                || items
                    .iter()
                    .all(|s| s.trim().is_empty() || s.contains("Unable"));
            if failed {
                report.error = Some(
                    "Neither Solve nor Giac could solve this differential equation exactly".into(),
                );
                return report;
            }
            let joined = items
                .iter()
                .map(|s| format!("{d}={s}"))
                .collect::<Vec<_>>()
                .join("\\quad\\text{or}\\quad ");
            report.steps.push(Step {
                note: "Giac solves the differential equation; $c_{0}$, $c_{1}$, … are constants"
                    .into(),
                latex: joined.clone(),
            });
            report.result = Some(joined);
            if readable && items.len() == 1 && !items[0].contains('=') {
                check = ode_check(&items[0], var, sides, dep_giac, &plan.names, others);
            }
        }
        Kind::Derivative { var, question } => {
            report.steps.push(Step {
                note: "Giac differentiates it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                report.answer = Some(shown.clone());
                check = same_function(question, &shown, var, others);
            }
        }
        Kind::Rewrite { var, original } => {
            report.steps.push(Step {
                note: "Giac rewrites it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if let (Some(var), true) = (var, readable) {
                check = same_function(original, &shown, var, others);
            } else if readable {
                check = value_check(original, &shown, others, 1e-9);
            }
        }
        Kind::Series { var, original } => {
            report.steps.push(Step {
                note: "Giac's series, to order 6".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                let poly = shown.split("+O\\left(").next().unwrap_or(&shown);
                report.answer = Some(poly.to_owned());
                check = series_check(original, poly, var, others);
            }
        }
        Kind::ZTransform {
            inverse,
            var,
            original,
        } => {
            if !*inverse {
                let v = name_latex(var);
                report.steps.push(Step {
                    note: "The Z-transform is this sum".into(),
                    latex: format!(
                        "\\mathcal{{Z}}\\left\\{{{original}\\right\\}}=\\sum_{{{v}=0}}^{{\\infty}}\\left({original}\\right)z^{{-{v}}}"
                    ),
                });
            }
            report.steps.push(Step {
                note: "Giac transforms it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                report.answer = Some(shown.clone());
                check = if *inverse {
                    z_check(&shown, "n", original, var, others)
                } else {
                    z_check(original, var, &shown, "z", others)
                };
            }
        }
        Kind::Laplace {
            inverse,
            var,
            original,
        } => {
            if !*inverse {
                let v = name_latex(var);
                report.steps.push(Step {
                    note: "The Laplace transform is this integral".into(),
                    latex: format!(
                        "\\mathcal{{L}}\\left\\{{{original}\\right\\}}=\\int_{{0}}^{{\\infty}}\\left({original}\\right)e^{{-s{v}}}d{v}"
                    ),
                });
            }
            report.steps.push(Step {
                note: "Giac transforms it".into(),
                latex: format!("{q}={shown}"),
            });
            report.result = Some(shown.clone());
            if readable {
                report.answer = Some(shown.clone());
                check = if *inverse {
                    laplace_check(&shown, "t", original, var, others)
                } else {
                    laplace_check(original, var, &shown, "s", others)
                };
            }
        }
    }
    let _ = note;
    if let Some(c) = more {
        check = c;
    }
    report.steps.push(Step {
        note: match check {
            Check::Passed(n) if n > 1 => format!("Checked numerically at {n} points"),
            Check::Passed(_) => "Checked numerically".into(),
            Check::Failed => {
                "The numeric check doesn't agree with this answer, so treat it with care".into()
            }
            Check::NotDone => "This answer couldn't be checked numerically".into(),
        },
        latex: String::new(),
    });
    report
}

/// A series agrees with its function close to 0: their difference shrinks
/// like a high power of x.
fn series_check(f: &str, poly: &str, var: &str, others: &[String]) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({v}\\right)={f}"));
    rows.push(format!("G_{{chk}}\\left({v}\\right)={poly}"));
    let at = [0.01, -0.013, 0.007];
    let base = rows.len();
    for p in at {
        rows.push(format!("F_{{chk}}\\left({p}\\right)"));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..at.len() {
        if let (Some(a), Some(b)) = (vals[base + 2 * k], vals[base + 2 * k + 1]) {
            // Terms from x^6 on are left out: under 1e-12 here, times the
            // size of the coefficients.
            if !close(a, b, 1e-8) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

/// Compares the transform of `f` (in `t`) worked out numerically with `big`
/// (in `s`) at a few values of s. Values where the integral doesn't settle
/// (s too small for f's growth) are skipped.
fn laplace_check(f: &str, t: &str, big: &str, s: &str, others: &[String]) -> Check {
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({}\\right)={f}", name_latex(t)));
    rows.push(format!("G_{{chk}}\\left({}\\right)={big}", name_latex(s)));
    let at = [4.3, 6.1, 8.7];
    let base = rows.len();
    for p in at {
        // e^{-pu} is below 1e-30 long before u = 80/p.
        let end = crate::format::value_latex(80.0 / p);
        rows.push(format!(
            "\\int_{{0}}^{{{end}}}e^{{-{p}u_{{chk}}}}F_{{chk}}\\left(u_{{chk}}\\right)du_{{chk}}"
        ));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..at.len() {
        if let (Some(a), Some(b)) = (vals[base + 2 * k], vals[base + 2 * k + 1]) {
            if !close(a, b, 1e-6) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

/// Σ f(n) z⁻ⁿ added up to n = 400 against F(z), at z well outside every
/// pole; a sum that grows too fast is skipped.
fn z_check(f: &str, n: &str, big: &str, z: &str, others: &[String]) -> Check {
    let mut rows = others.to_vec();
    rows.push(format!("F_{{chk}}\\left({}\\right)={f}", name_latex(n)));
    rows.push(format!("G_{{chk}}\\left({}\\right)={big}", name_latex(z)));
    let at = [7.3, 11.9];
    let base = rows.len();
    for p in at {
        rows.push(format!(
            "\\sum_{{k_{{chk}}=0}}^{{400}}F_{{chk}}\\left(k_{{chk}}\\right){p}^{{-k_{{chk}}}}"
        ));
        rows.push(format!("G_{{chk}}\\left({p}\\right)"));
    }
    let vals = values(&rows);
    let mut passed = 0;
    for k in 0..at.len() {
        if let (Some(a), Some(b)) = (vals[base + 2 * k], vals[base + 2 * k + 1]) {
            if !close(a, b, 1e-6) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed >= 2 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

/// Puts `solution` (LaTeX in `var`, with constants c₀, c₁, …) into both
/// sides of the equation (Giac text, `dep` written `dep_giac`) and compares
/// them at a few points, with the constants given values.
fn ode_check(
    solution: &str,
    var: &str,
    sides: &(String, String),
    dep_giac: &str,
    names: &Names,
    others: &[String],
) -> Check {
    let v = name_latex(var);
    let mut rows = others.to_vec();
    for (k, c) in [0.7, -0.4, 0.3, 0.55, -0.25].iter().enumerate() {
        rows.push(format!("c_{{{k}}}={c}"));
    }
    rows.push(format!("Y_{{chk}}\\left({v}\\right)={solution}"));
    let side = |giac: &str| -> Option<String> {
        let (text, most) = mark_dep(giac, dep_giac);
        let mut latex = latex_of(&text, names).ok()?;
        for k in 0..=most {
            latex = latex.replace(
                &format!("\\Q{k}chk"),
                &format!("Y_{{chk}}{}\\left({v}\\right)", "'".repeat(k)),
            );
        }
        Some(latex)
    };
    let (Some(lhs), Some(rhs)) = (side(&sides.0), side(&sides.1)) else {
        return Check::NotDone;
    };
    same_function(&lhs, &rhs, var, &rows)
}

/// `giac` with each `dep`, `dep'`, `dep''`, … written `QQQ0chk`,
/// `QQQ1chk`, …, and the most primes seen.
fn mark_dep(giac: &str, dep: &str) -> (String, usize) {
    let b = giac.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = String::new();
    let mut most = 0;
    let mut i = 0;
    while i < b.len() {
        let starts = giac[i..].starts_with(dep)
            && (i == 0 || !ident(b[i - 1]))
            && !b.get(i + dep.len()).is_some_and(|&c| ident(c));
        if starts {
            let mut j = i + dep.len();
            while b.get(j) == Some(&b'\'') {
                j += 1;
            }
            let k = j - i - dep.len();
            most = most.max(k);
            out.push_str(&format!("QQQ{k}chk"));
            i = j;
        } else {
            let c = giac[i..].chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
        }
    }
    (out, most)
}

fn limit_check(
    var: &str,
    body: &str,
    point: Option<f64>,
    dir: i8,
    result: &str,
    others: &[String],
) -> Check {
    let Some(point) = point else {
        return Check::NotDone;
    };
    let mut rows = others.to_vec();
    let v = name_latex(var);
    rows.push(format!("L_{{chk}}\\left({v}\\right)={body}"));
    rows.push(result.to_owned());
    let base = rows.len();
    let near: Vec<f64> = if point.is_infinite() {
        vec![1e6 * point.signum(), 1e7 * point.signum()]
    } else {
        match dir {
            1 => vec![point + 1e-6, point + 1e-7],
            -1 => vec![point - 1e-6, point - 1e-7],
            _ => vec![point + 1e-6, point - 1e-6],
        }
    };
    for p in &near {
        rows.push(format!(
            "L_{{chk}}\\left({}\\right)",
            crate::format::value_latex(*p)
        ));
    }
    let vals = values(&rows);
    let target = vals[base - 1];
    let Some(target) = target else {
        // An infinite limit: the values should grow.
        return Check::NotDone;
    };
    let mut passed = 0;
    for k in 0..near.len() {
        if let Some(v) = vals[base + k] {
            if !close(v, target, 1e-3) {
                return Check::Failed;
            }
            passed += 1;
        }
    }
    if passed > 0 {
        Check::Passed(passed)
    } else {
        Check::NotDone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn giac_of(latex: &str) -> String {
        plan(latex, &[], None).unwrap().command
    }

    #[test]
    fn writes_problems_for_giac() {
        assert_eq!(
            giac_of("\\int_{ }^{ }x^2e^xdx"),
            "integrate(((QQx^2)*exp(QQx)),QQx)"
        );
        assert_eq!(
            giac_of("\\int_0^{\\infty}e^{-x^2}dx"),
            "integrate(exp((-(QQx^2))),QQx,0,inf)"
        );
        assert_eq!(giac_of("x^2-5x+6=0"), "solve((((QQx^2)-(5*QQx))+6)=0,QQx)");
        assert_eq!(
            giac_of("y''+y=\\sin\\left(x\\right)"),
            "desolve((QQy''+QQy)=sin(QQx),QQx,QQy)"
        );
        assert_eq!(
            giac_of("\\lim_{x\\to0}\\frac{\\sin x}{x}"),
            "[limit((sin(QQx)/QQx),QQx,0,-1),limit((sin(QQx)/QQx),QQx,0,1)]"
        );
        assert_eq!(
            giac_of("\\lim_{x\\to\\infty}\\frac{1}{x}"),
            "limit((1/QQx),QQx,inf)"
        );
        assert_eq!(
            giac_of("\\lim_{x\\to 0^{+}}x\\ln x"),
            "limit((QQx*ln(QQx)),QQx,0,1)"
        );
        assert_eq!(
            giac_of("\\sum_{n=1}^{\\infty}\\frac{1}{n^2}"),
            "[try{simplify(sum((1/(QQn^2)),QQn,1,inf))}catch(e){undef},try{simplify(sum((1/(QQn^2)),QQn,1,QQN))}catch(e){undef},try{limit(simplify(sum((1/(QQn^2)),QQn,1,QQN)),QQN,inf)}catch(e){undef}]"
        );
        assert_eq!(giac_of("0.25x"), "simplify(((25/100)*QQx))");
        assert_eq!(giac_of("\\Gamma\\left(x\\right)"), "simplify(Gamma(QQx))");
        assert_eq!(giac_of("J_{0}\\left(x\\right)"), "simplify(BesselJ(0,QQx))");
        let p = plan("\\frac{1}{x^2-1}", &[], Some("giac:partfrac")).unwrap();
        assert_eq!(p.command, "partfrac((1/((QQx^2)-1)),QQx)");
    }

    #[test]
    fn working_out_is_not_done_twice() {
        let p = plan("\\int_{ }^{ }e^{-x^2}dx", &[], Some("giac:integrate")).unwrap();
        assert_eq!(p.command, "integrate(exp((-(QQx^2))),QQx)");
        let p = plan("\\int_{0}^{1}x dx", &[], Some("giac:simplify")).unwrap();
        assert_eq!(p.command, "integrate(QQx,QQx,0,1)");
        let mut names = Names::default();
        names.var("x");
        assert_eq!(
            tidy_tex("\\mathrm{QQx}^{2}+\\operatorname{rootof}(QQx)", &names),
            "x^{2}+\\operatorname{rootof}(x)"
        );
    }

    #[test]
    fn uses_definitions_from_other_rows() {
        let p = plan(
            "\\int_0^af\\left(x\\right)dx",
            &["a=2".into(), "f\\left(t\\right)=t^2".into(), "b=5".into()],
            None,
        )
        .unwrap();
        assert_eq!(
            p.setup,
            vec!["restart", "angle_radian:=1", "QQa:=2", "QQf(QQt):=(QQt^2)"]
        );
        assert_eq!(p.command, "integrate(QQf(QQx),QQx,0,QQa)");
    }

    #[test]
    fn reads_giac_answers() {
        let mut names = Names::default();
        names.var("x");
        let l = |t: &str| latex_of(t, &names).unwrap();
        assert_eq!(
            l("1/2*sqrt(pi)*erf(QQx)"),
            "\\frac{1}{2}\\sqrt{\\pi}\\operatorname{erf}\\left(x\\right)"
        );
        assert_eq!(
            l("QQx^2*exp(QQx)-2*QQx*exp(QQx)+2*exp(QQx)"),
            "x^{2}e^{x}-2\\cdot x e^{x}+2\\cdot e^{x}"
                .replace("\\cdot x e", "xe")
                .replace("\\cdot e", "e")
        );
        assert_eq!(l("[2,3]"), "\\left[2,3\\right]");
        assert_eq!(l("list[2,3]"), "\\left[2,3\\right]");
        assert_eq!(l("-(QQx+1)"), "-\\left(x+1\\right)");
        assert_eq!(l("sin(QQx)^2"), "\\sin^{2}\\left(x\\right)");
        assert_eq!(l("Gamma(1/3)"), "\\Gamma\\left(\\frac{1}{3}\\right)");
        assert_eq!(l("BesselJ(0,QQx)"), "J_{0}\\left(x\\right)");
        assert_eq!(l("c_0*cos(QQx)"), "c_{0}\\cos\\left(x\\right)");
        assert_eq!(l("pi^2/6"), "\\frac{\\pi^{2}}{6}");
        // As the Windows worker prints them.
        assert_eq!(l("√pi/4"), "\\frac{\\sqrt{\\pi}}{4}");
        assert_eq!(
            l("-√2/8*ln(QQx^2-√2*QQx+1)"),
            l("-sqrt(2)/8*ln(QQx^2-sqrt(2)*QQx+1)")
        );
        assert_eq!(l("(QQx-(-√2)/2)"), l("(QQx-(-sqrt(2))/2)"));
        assert_eq!(l("+infinity"), "\\infty");
        assert_eq!(
            l("QQx+QQx^2+QQx^3/3+QQx^6*order_size(QQx)"),
            "x+x^{2}+\\frac{x^{3}}{3}+O\\left(x^{6}\\right)"
        );
        assert!(latex_of("rootof([1,0,-2],[1,0,1])", &names).is_err());
    }

    #[test]
    fn finishes_and_checks_answers() {
        // ∫x² eˣ dx, as Giac answers it.
        let p = plan("\\int_{ }^{ }x^2e^xdx", &[], None).unwrap();
        let r = finish(&p, Ok(("(QQx^2-2*QQx+2)*exp(QQx)".into(), String::new())));
        assert_eq!(
            r.result.as_deref(),
            Some("\\left(x^{2}-2x+2\\right)e^{x}+C"),
            "{r:?}"
        );
        assert_eq!(
            r.steps.last().unwrap().note,
            "Checked numerically at 6 points"
        );
        // A wrong answer is caught.
        let r = finish(&p, Ok(("(QQx^2+2)*exp(QQx)".into(), String::new())));
        assert!(
            r.steps.last().unwrap().note.contains("doesn't agree"),
            "{r:?}"
        );
        // A definite integral, with its decimal.
        let p = plan("\\int_0^{\\infty}x^2e^{-x^2}dx", &[], None).unwrap();
        let r = finish(&p, Ok(("sqrt(pi)/4".into(), String::new())));
        assert_eq!(
            r.result.as_deref(),
            Some("\\frac{\\sqrt{\\pi}}{4}\\approx 0.443113462726"),
            "{r:?}"
        );
        assert!(r.steps.last().unwrap().note.starts_with("Checked"), "{r:?}");
        // Equations.
        let p = plan("x^3-6x^2+11x-6=0", &[], None).unwrap();
        let r = finish(&p, Ok(("list[1,2,3]".into(), String::new())));
        assert_eq!(
            r.result.as_deref(),
            Some("x=1\\quad\\text{or}\\quad x=2\\quad\\text{or}\\quad x=3")
        );
        assert_eq!(
            r.steps.last().unwrap().note,
            "Checked numerically at 3 points",
            "{r:?}"
        );
        // Limits.
        let p = plan("\\lim_{x\\to0}\\frac{\\sin x}{x}", &[], None).unwrap();
        let r = finish(&p, Ok(("[1,1]".into(), String::new())));
        assert_eq!(r.result.as_deref(), Some("1"), "{r:?}");
        assert!(r.steps.last().unwrap().note.starts_with("Checked"), "{r:?}");
        // Sides that disagree: no limit, and each side shown.
        let p = plan("\\lim_{x\\to0}\\frac{\\left|x\\right|}{x}", &[], None).unwrap();
        let r = finish(&p, Ok(("[-1,1]".into(), String::new())));
        assert_eq!(r.result.as_deref(), Some("\\text{does not exist}"), "{r:?}");
        assert!(r.steps[0].latex.ends_with("=-1"), "{r:?}");
        assert!(r.steps[1].latex.ends_with("=1"), "{r:?}");
        // One side only.
        let p = plan("\\lim_{x\\to0^-}\\frac{\\left|x\\right|}{x}", &[], None).unwrap();
        let r = finish(&p, Ok(("-1".into(), String::new())));
        assert_eq!(r.result.as_deref(), Some("-1"), "{r:?}");
        // Special functions in the answer are checked too.
        let p = plan("\\int_{ }^{ }e^{-x^2}dx", &[], None).unwrap();
        let r = finish(&p, Ok(("1/2*sqrt(pi)*erf(QQx)".into(), String::new())));
        assert!(r.steps.last().unwrap().note.starts_with("Checked"), "{r:?}");
        // Rewrites.
        let p = plan("x^4-1", &[], Some("giac:factor")).unwrap();
        let r = finish(&p, Ok(("(QQx-1)*(QQx+1)*(QQx^2+1)".into(), String::new())));
        assert!(r.steps.last().unwrap().note.starts_with("Checked"), "{r:?}");
        // Answers as the Windows worker prints them.
        let p = plan("\\int_{ }^{ }\\frac{1}{x^4+1}dx", &[], None).unwrap();
        let text = "-√2/8*ln(QQx^2-√2*QQx+1)+√2/4*atan((QQx-√2/2)/(√2/2))+√2/8*ln(QQx^2+√2*QQx+1)+√2/4*atan((QQx-(-√2)/2)/(√2/2))";
        let r = finish(&p, Ok((text.into(), String::new())));
        assert!(r.steps.last().unwrap().note.starts_with("Checked"), "{r:?}");
        let p = plan("y''+y=\\sin\\left(x\\right)", &[], None).unwrap();
        let text = "c_0*cos(QQx)+c_1*sin(QQx)+(-2*QQx*cos(QQx)+sin(QQx))/4";
        let r = finish(&p, Ok((text.into(), String::new())));
        assert_eq!(
            r.steps.last().unwrap().note,
            "Checked numerically at 6 points",
            "{r:?}"
        );
        let text = "c_0*cos(QQx)+c_1*sin(QQx)+(-2*QQx*cos(QQx)+QQx)/4";
        let r = finish(&p, Ok((text.into(), String::new())));
        assert!(
            r.steps.last().unwrap().note.contains("doesn't agree"),
            "{r:?}"
        );
        let p = plan("\\sin\\left(2t\\right)", &[], Some("giac:laplace")).unwrap();
        let r = finish(&p, Ok(("2/(QQs^2+4)".into(), String::new())));
        assert_eq!(
            r.steps.last().unwrap().note,
            "Checked numerically at 3 points",
            "{r:?}"
        );
        let r = finish(&p, Ok(("2/(QQs^2+2)".into(), String::new())));
        assert!(
            r.steps.last().unwrap().note.contains("doesn't agree"),
            "{r:?}"
        );
        let p = plan("\\frac{1}{s^{2}+1}", &[], Some("giac:ilaplace")).unwrap();
        let r = finish(&p, Ok(("sin(QQt)".into(), String::new())));
        assert_eq!(
            r.steps.last().unwrap().note,
            "Checked numerically at 3 points",
            "{r:?}"
        );
        assert!(r.error.is_none(), "{r:?}");
        // Infinite sums, by their partial sums.
        let p = plan("\\sum_{n=1}^{\\infty}\\frac{1}{n^{2}}", &[], None).unwrap();
        let r = finish(&p, Ok(("pi^2/6".into(), String::new())));
        assert_eq!(r.steps.last().unwrap().note, "Checked numerically", "{r:?}");
        let r = finish(&p, Ok(("pi^2/7".into(), String::new())));
        assert!(
            r.steps.last().unwrap().note.contains("doesn't agree"),
            "{r:?}"
        );
        let p = plan("\\sum_{n=0}^{\\infty}\\frac{1}{n!}", &[], None).unwrap();
        let r = finish(&p, Ok(("e".into(), String::new())));
        assert_eq!(r.steps.last().unwrap().note, "Checked numerically", "{r:?}");
        // Series and derivatives.
        let p = plan("e^{x}\\sin\\left(x\\right)", &[], Some("giac:series")).unwrap();
        let text = "QQx+QQx^2+1/3*QQx^3-1/30*QQx^5-1/90*QQx^6+QQx^7*order_size(QQx)";
        let r = finish(&p, Ok((text.into(), String::new())));
        assert_eq!(
            r.steps.last().unwrap().note,
            "Checked numerically at 3 points",
            "{r:?}"
        );
        let r = finish(
            &p,
            Ok(("QQx+QQx^2+QQx^7*order_size(QQx)".into(), String::new())),
        );
        assert!(
            r.steps.last().unwrap().note.contains("doesn't agree"),
            "{r:?}"
        );
        let p = plan(
            "\\frac{d}{dx}\\left(x^{2}\\sin\\left(x\\right)\\right)",
            &[],
            None,
        )
        .unwrap();
        let r = finish(
            &p,
            Ok(("2*QQx*sin(QQx)+QQx^2*cos(QQx)".into(), String::new())),
        );
        assert!(r.steps.last().unwrap().note.starts_with("Checked"), "{r:?}");
        let p = plan("x^{2}\\sin\\left(x\\right)", &[], Some("giac:diff")).unwrap();
        let r = finish(&p, Ok(("2*QQx*sin(QQx)".into(), String::new())));
        assert!(
            r.steps.last().unwrap().note.contains("doesn't agree"),
            "{r:?}"
        );
        // Errors.
        let r = finish(&p, Err("Bad argument".into()));
        assert!(r.error.is_some());
    }
}
