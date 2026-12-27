//! Giac, the computer algebra system behind Solve's hardest problems: what
//! to ask it, written in its own language, and its answers back in LaTeX,
//! each checked numerically by this crate's own evaluator.
//!
//! Nothing here runs Giac. The app sends `Plan::setup` and `Plan::command`
//! to its Giac worker and hands the answer to `finish`.

use std::collections::{HashMap, HashSet};

use crate::ast::{Condition, Expr, Relation, Repeat, Statement};

mod checks;
mod extra;
mod plan;
mod printer;
mod report;
use crate::builtins::{self, Builtin};
use crate::symbolic::{Choice, Report, Step};
use crate::{analyze_angles, Cache, Mode, RowInput, Value};
pub use checks::number_of_public;
pub(crate) use checks::with_upper;
use checks::*;
pub use plan::plan;
pub(crate) use plan::split_limit;
use plan::*;
pub use printer::latex_of;
use printer::*;
pub use report::finish;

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
