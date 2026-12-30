use crate::builtins::Builtin;
use crate::units::Quantity;

/// What stands for both bounds of an integral written without any, which
/// means an antiderivative.
pub const INDEFINITE: &str = "\u{7}indefinite";

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    /// A variable such as `x`, `a_1` or `theta`.
    Var(String),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Call(Builtin, Vec<Expr>),
    /// `f(a, b)`: a call when `f` is a defined function, otherwise a product
    /// (`a(x+1)` means a times x+1). Decided once all rows are known.
    Apply(String, Vec<Expr>),
    Factorial(Box<Expr>),
    /// `(a, b)`: a point, or a parametric curve when it reads `t`.
    Point(Box<Expr>, Box<Expr>),
    /// `(a, b, c)`: a point in 3D, or a 3D curve when it reads `t`.
    Point3(Box<Expr>, Box<Expr>, Box<Expr>),
    /// `[1, 2, 3]`.
    List(Vec<Expr>),
    /// `[1...10]` or `[1, 3, ..., 11]`: the start, an optional second
    /// element that sets the step, and the end.
    Range(Box<Expr>, Option<Box<Expr>>, Box<Expr>),
    /// `L[2]`: an element or sublist of a list. When the base turns out not
    /// to be a list this is a product, as `a[1, 2]` is in Desmos.
    Index(Box<Expr>, Box<Expr>),
    /// `L[L > 0]`: the elements of a list where a condition holds. The
    /// second part is the condition as `{L > 0: 1}`, so it is 1 where the
    /// element stays and undefined where it goes.
    Filter(Box<Expr>, Box<Expr>),
    /// `p.x`, `p.y` and `p.z`.
    Coord(Box<Expr>, Coord),
    /// `[n^2 for n = [1...5]]`: the body and each variable with its list.
    Comprehension(Box<Expr>, Vec<(String, Expr)>),
    /// `{x < 0: -x, x}`: conditions with their values, then an optional
    /// value for everything else. A branch without a value is worth 1, so
    /// `{x > 0}` restricts whatever it multiplies.
    Piecewise(Vec<(Condition, Expr)>, Option<Box<Expr>>),
    /// `\frac{d}{dx} body`: the derivative of `body` with respect to `x`,
    /// at the current value of `x`.
    Derivative(String, Box<Expr>),
    /// `f''(a)`: function `f` differentiated twice, at `a`.
    Prime(String, u32, Vec<Expr>),
    /// `\sum_{n=1}^{10} body` or `\prod`: the variable, the bounds and the body.
    Repeat(Repeat, String, Box<Expr>, Box<Expr>, Box<Expr>),
    /// `\int_a^b body dt`: the variable, the bounds and the body.
    Integral(String, Box<Expr>, Box<Expr>, Box<Expr>),
    /// A function that works on whole lists or builds shapes rather than
    /// numbers: `polygon(...)`, `join(...)`, `sort(...)`.
    Shape(ShapeFn, Vec<Expr>),
    /// `a \to a + 1`: an action that sets `a` when it runs.
    Update(String, Box<Expr>),
    /// Several actions run together: `a \to 1, b \to 2`.
    Actions(Vec<Expr>),
    /// A unit or constant written as text, as in `5\text{m/s}`. Rows are
    /// worked out with units replaced by their SI factors.
    Unit(Box<Quantity>),
    /// `… \text{in km}`: the answer shown in another unit.
    Convert(Box<Expr>, Box<Quantity>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeFn {
    Polygon,
    Join,
    Sort,
    Unique,
    Distance,
    Midpoint,
    Real,
    Imag,
    Conj,
    Arg,
    /// Rows that draw iteration: the Mandelbrot and Julia sets, a cobweb
    /// diagram and a bifurcation diagram. Each is a whole row.
    Mandelbrot,
    Julia,
    Cobweb,
    Bifurcation,
    /// Chaos tools that draw a whole row: the Lyapunov exponent of a map,
    /// and the orbit of a map.
    Lyapunov,
    Orbit,
    /// Calculus tools that draw a whole row: Taylor polynomials, Riemann
    /// sums, secant lines, Newton's method, ε-δ bands and solids of
    /// revolution.
    Taylor,
    Riemann,
    Secant,
    Newton,
    EpsilonDelta,
    Revolve,
    /// Curves through a list of points: `spline(P)` through every point,
    /// `curvefit(P, n)` the closest polynomial curve. Each is a whole row.
    Spline,
    CurveFit,
    /// Moves for 3D fractals, on 3D points: `boxfold(p)` reflects each
    /// coordinate back inside -1 to 1, `spherefold(p)` turns the inside
    /// of the unit ball out (the Mandelbox's two folds), and `qpow(p, d)`
    /// raises p to a power as the quaternion x + yi + zj.
    BoxFold,
    SphereFold,
    QPow,
    /// `normaldist(μ, σ)` and the other distributions.
    Dist(crate::stats::DistKind),
    /// `D.pdf(x)`, `D.cdf(a, b)`, `D.random(n)`: the distribution is the
    /// first argument.
    Method(Method),
    /// `random()`, `random(n)`, `random(L, n)`, `random(D, n)`, with an
    /// optional seed last.
    Random,
    /// `shuffle(L)`, with an optional seed.
    Shuffle,
    /// Probability simulations (analyze/probability.rs).
    RandomWalk,
    PlaneWalk,
    WalkEnds,
    Markov,
    Stationary,
    SampleMeans,
    /// `freq(L, F)`: each value of L repeated as F says.
    Freq,
    /// `A ∪ B`, `A ∩ B` and `A ∖ B` for lists: the result sorted, without
    /// repeats.
    Union,
    Intersect,
    SetMinus,
    /// `x ∈ A` for a list A: 1 or 0 (for each x when x is a list).
    Member,
    /// Rows that show a statistics table or plot: `histogram(L)`,
    /// `ttest(L, μ₀)`, `stats(L)` and the like. Each is a whole row.
    StatRow(StatRow),
    /// A value read off a test or interval, as in Desmos: `T.p`,
    /// `T.score`, `T.conf(0.95).lower`. The first argument is the test.
    TestValue(TestProp),
    /// Geometry, as in desmos.com/geometry: `segment(A, B)`, `circle(C, r)`,
    /// `intersection(l, m)` and the rest.
    Geo(crate::geometry::GeoFn),
    /// Ray optics, each a whole row: `lens`, `mirror`, `lenses`, `refract`.
    Optics(crate::analyze::OpticsFn),
}

/// What can be read off a test or an interval after a '.'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestProp {
    P,
    PLeft,
    PRight,
    Score,
    Dof,
    StdErr,
    Estimate,
    /// `.lower` and `.upper` of an interval, or of `T.conf(c)`: then the
    /// level is the second argument.
    Lower,
    Upper,
    /// `T.null(v)`: the same test with another null hypothesis, and
    /// `T.conf(c)`: its interval at level c. Not numbers; only what comes
    /// after another '.' reads them.
    Null,
    Conf,
}

impl TestProp {
    pub fn from_name(name: &str) -> Option<TestProp> {
        Some(match name {
            "p" => TestProp::P,
            "pleft" => TestProp::PLeft,
            "pright" => TestProp::PRight,
            "score" => TestProp::Score,
            "dof" => TestProp::Dof,
            "stderr" => TestProp::StdErr,
            "estimate" => TestProp::Estimate,
            "lower" => TestProp::Lower,
            "upper" => TestProp::Upper,
            "null" => TestProp::Null,
            "conf" => TestProp::Conf,
            _ => return None,
        })
    }
}

/// What can follow a distribution after a '.'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Pdf,
    Cdf,
    Random,
    /// `D.inversecdf(p)`: the value with probability p below it.
    InverseCdf,
}

/// The statistics functions that take a row of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatRow {
    Stats,
    Histogram,
    Dotplot,
    Boxplot,
    TTest,
    ITTest,
    ZTest,
    PropTest,
    TwoPropTest,
    ChisqGof,
    ChisqTest,
    TInterval,
    ITTInterval,
    ZInterval,
    PropInterval,
    TwoPropInterval,
}

pub const STAT_ROWS: &[(&str, StatRow)] = &[
    ("stats", StatRow::Stats),
    ("histogram", StatRow::Histogram),
    ("dotplot", StatRow::Dotplot),
    ("boxplot", StatRow::Boxplot),
    ("ttest", StatRow::TTest),
    ("ittest", StatRow::ITTest),
    ("ztest", StatRow::ZTest),
    ("proptest", StatRow::PropTest),
    ("zproptest", StatRow::PropTest),
    ("twoproptest", StatRow::TwoPropTest),
    ("chisqgof", StatRow::ChisqGof),
    ("chisqtest", StatRow::ChisqTest),
    ("tinterval", StatRow::TInterval),
    ("ittinterval", StatRow::ITTInterval),
    ("zinterval", StatRow::ZInterval),
    ("propinterval", StatRow::PropInterval),
    ("twopropinterval", StatRow::TwoPropInterval),
];

impl StatRow {
    pub fn name(self) -> &'static str {
        STAT_ROWS
            .iter()
            .find(|(_, r)| *r == self)
            .map(|(n, _)| *n)
            .unwrap_or("?")
    }
}

impl Method {
    pub fn from_name(name: &str) -> Option<Method> {
        Some(match name {
            "pdf" => Method::Pdf,
            "cdf" => Method::Cdf,
            "random" => Method::Random,
            "inversecdf" => Method::InverseCdf,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Method::Pdf => "pdf",
            Method::Cdf => "cdf",
            Method::Random => "random",
            Method::InverseCdf => "inversecdf",
        }
    }
}

impl ShapeFn {
    pub fn from_name(name: &str) -> Option<ShapeFn> {
        Some(match name {
            // Desmos 3D's triangle(A, B, C) is a filled polygon.
            "polygon" | "triangle" => ShapeFn::Polygon,
            "join" => ShapeFn::Join,
            "sort" => ShapeFn::Sort,
            "unique" => ShapeFn::Unique,
            "distance" => ShapeFn::Distance,
            "midpoint" => ShapeFn::Midpoint,
            "real" => ShapeFn::Real,
            "imag" => ShapeFn::Imag,
            "conj" => ShapeFn::Conj,
            "arg" => ShapeFn::Arg,
            "mandelbrot" => ShapeFn::Mandelbrot,
            "julia" => ShapeFn::Julia,
            "cobweb" => ShapeFn::Cobweb,
            "bifurcation" => ShapeFn::Bifurcation,
            "lyapunov" => ShapeFn::Lyapunov,
            "orbit" => ShapeFn::Orbit,
            "taylor" => ShapeFn::Taylor,
            "riemann" => ShapeFn::Riemann,
            "secant" => ShapeFn::Secant,
            "newton" => ShapeFn::Newton,
            "epsilondelta" => ShapeFn::EpsilonDelta,
            "revolve" => ShapeFn::Revolve,
            "spline" => ShapeFn::Spline,
            "curvefit" => ShapeFn::CurveFit,
            "boxfold" => ShapeFn::BoxFold,
            "spherefold" => ShapeFn::SphereFold,
            "qpow" => ShapeFn::QPow,
            "random" => ShapeFn::Random,
            "shuffle" => ShapeFn::Shuffle,
            "randomwalk" => ShapeFn::RandomWalk,
            "planewalk" => ShapeFn::PlaneWalk,
            "walkends" => ShapeFn::WalkEnds,
            "markov" => ShapeFn::Markov,
            "stationary" => ShapeFn::Stationary,
            "samplemeans" => ShapeFn::SampleMeans,
            // Desmos's name is repeat(values, counts).
            "freq" | "repeat" => ShapeFn::Freq,
            other => {
                if let Some(o) = crate::analyze::OpticsFn::from_name(other) {
                    return Some(ShapeFn::Optics(o));
                }
                if let Some(g) = crate::geometry::GeoFn::from_name(other) {
                    return Some(ShapeFn::Geo(g));
                }
                if let Some(kind) = crate::stats::DistKind::from_name(other) {
                    return Some(ShapeFn::Dist(kind));
                }
                return STAT_ROWS
                    .iter()
                    .find(|(n, _)| *n == other)
                    .map(|(_, r)| ShapeFn::StatRow(*r));
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Sum,
    Product,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coord {
    X,
    Y,
    Z,
}

/// A comparison, possibly chained as in `0 < x < 2`: `operands` has one
/// more entry than `relations`.
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub operands: Vec<Expr>,
    pub relations: Vec<Relation>,
}

impl Condition {
    fn visit_names(&self, f: &mut dyn FnMut(&str, bool)) {
        self.operands.iter().for_each(|e| e.visit_names(f));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Expr(Expr),
    Relation(Expr, Relation, Expr),
    /// A chained inequality such as `-1 < y < x`, shaded where every
    /// comparison holds.
    Chain(Condition),
    /// `y_1 \sim m x_1 + b`: fit the undefined names on the right so the
    /// two sides agree as closely as they can.
    Regression(Expr, Expr),
}

impl Expr {
    pub fn bin(op: fn(Box<Expr>, Box<Expr>) -> Expr, a: Expr, b: Expr) -> Expr {
        op(Box::new(a), Box::new(b))
    }

    /// `a(b)^n` or `a(b)!` where `a` turns out not to be a function: the
    /// power (or factorial) belongs to the bracket alone, so this is
    /// a·(b)^n, as in Desmos. The parser reads `a(b)` as one call before it
    /// sees the `^`, and only the rows decide whether `a` is a function, so
    /// whatever reads the expression asks here with its own `is_function`.
    /// None when the expression isn't a power or factorial of such a
    /// product, or when `a` is a function.
    pub fn product_power(&self, is_function: &dyn Fn(&str) -> bool) -> Option<Expr> {
        fn split(e: &Expr, is_function: &dyn Fn(&str) -> bool) -> Option<(String, Expr)> {
            match e {
                Expr::Apply(name, args)
                    if args.len() == 1 && !name.ends_with('_') && !is_function(name) =>
                {
                    Some((name.clone(), args[0].clone()))
                }
                Expr::Pow(base, p) => {
                    let (name, rest) = split(base, is_function)?;
                    Some((name, Expr::Pow(Box::new(rest), p.clone())))
                }
                Expr::Factorial(base) => {
                    let (name, rest) = split(base, is_function)?;
                    Some((name, Expr::Factorial(Box::new(rest))))
                }
                _ => None,
            }
        }
        if !matches!(self, Expr::Pow(..) | Expr::Factorial(..)) {
            return None;
        }
        let (name, rest) = split(self, is_function)?;
        Some(Expr::Mul(Box::new(Expr::Var(name)), Box::new(rest)))
    }

    /// Calls `f` on every name this expression reads, including the names
    /// of applied functions.
    pub fn visit_names(&self, f: &mut dyn FnMut(&str, bool)) {
        match self {
            Expr::Num(_) | Expr::Unit(_) => {}
            Expr::Var(name) => f(name, false),
            Expr::Neg(a) | Expr::Factorial(a) | Expr::Coord(a, _) | Expr::Convert(a, _) => {
                a.visit_names(f)
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b)
            | Expr::Point(a, b)
            | Expr::Index(a, b)
            | Expr::Filter(a, b) => {
                a.visit_names(f);
                b.visit_names(f);
            }
            Expr::List(items) => items.iter().for_each(|a| a.visit_names(f)),
            Expr::Point3(a, b, c) => {
                a.visit_names(f);
                b.visit_names(f);
                c.visit_names(f);
            }
            Expr::Range(a, b, c) => {
                a.visit_names(f);
                if let Some(b) = b {
                    b.visit_names(f);
                }
                c.visit_names(f);
            }
            Expr::Derivative(_, body) => body.visit_names(f),
            Expr::Prime(name, _, args) => {
                f(name, true);
                args.iter().for_each(|a| a.visit_names(f));
            }
            Expr::Repeat(_, var, lo, hi, body) | Expr::Integral(var, lo, hi, body) => {
                lo.visit_names(f);
                hi.visit_names(f);
                // The variable is bound inside the body.
                body.visit_names(&mut |n, applied| {
                    if applied || n != var {
                        f(n, applied)
                    }
                });
            }
            Expr::Comprehension(body, generators) => {
                // The comprehension's own variables are not free names.
                let bound: Vec<&str> = generators.iter().map(|(n, _)| n.as_str()).collect();
                body.visit_names(&mut |n, applied| {
                    if applied || !bound.contains(&n) {
                        f(n, applied)
                    }
                });
                generators.iter().for_each(|(_, list)| list.visit_names(f));
            }
            Expr::Piecewise(branches, otherwise) => {
                for (condition, value) in branches {
                    condition.visit_names(f);
                    value.visit_names(f);
                }
                if let Some(e) = otherwise {
                    e.visit_names(f);
                }
            }
            Expr::Call(_, args) | Expr::Shape(_, args) | Expr::Actions(args) => {
                args.iter().for_each(|a| a.visit_names(f))
            }
            Expr::Update(name, value) => {
                f(name, false);
                value.visit_names(f);
            }
            Expr::Apply(name, args) => {
                f(name, true);
                args.iter().for_each(|a| a.visit_names(f));
            }
        }
    }

    /// Calls `f` on this expression and every expression inside it.
    pub fn walk(&self, f: &mut dyn FnMut(&Expr)) {
        f(self);
        match self {
            Expr::Num(_) | Expr::Var(_) | Expr::Unit(_) => {}
            Expr::Neg(a)
            | Expr::Factorial(a)
            | Expr::Coord(a, _)
            | Expr::Derivative(_, a)
            | Expr::Convert(a, _) => a.walk(f),
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b)
            | Expr::Point(a, b)
            | Expr::Index(a, b)
            | Expr::Filter(a, b) => {
                a.walk(f);
                b.walk(f);
            }
            Expr::Update(_, a) => a.walk(f),
            Expr::List(items)
            | Expr::Call(_, items)
            | Expr::Shape(_, items)
            | Expr::Actions(items)
            | Expr::Apply(_, items)
            | Expr::Prime(_, _, items) => items.iter().for_each(|a| a.walk(f)),
            Expr::Point3(a, b, c) => {
                a.walk(f);
                b.walk(f);
                c.walk(f);
            }
            Expr::Range(a, b, c) => {
                a.walk(f);
                if let Some(b) = b {
                    b.walk(f);
                }
                c.walk(f);
            }
            Expr::Repeat(_, _, a, b, c) | Expr::Integral(_, a, b, c) => {
                a.walk(f);
                b.walk(f);
                c.walk(f);
            }
            Expr::Comprehension(body, generators) => {
                body.walk(f);
                generators.iter().for_each(|(_, l)| l.walk(f));
            }
            Expr::Piecewise(branches, otherwise) => {
                for (condition, value) in branches {
                    condition.operands.iter().for_each(|a| a.walk(f));
                    value.walk(f);
                }
                if let Some(e) = otherwise {
                    e.walk(f);
                }
            }
        }
    }

    /// Whether this is an action by its form: `a \to 1`, several of them,
    /// or a piecewise choice between them. A name that refers to an action
    /// is only known once every row is.
    pub fn is_action(&self) -> bool {
        match self {
            Expr::Update(..) | Expr::Actions(_) => true,
            Expr::Piecewise(branches, otherwise) => {
                branches.iter().any(|(_, v)| v.is_action())
                    || otherwise.as_ref().is_some_and(|o| o.is_action())
            }
            _ => false,
        }
    }

    /// Whether this is written as a point (2D or 3D), or a list of them.
    pub fn is_point_like(&self) -> bool {
        match self {
            Expr::Point(..) | Expr::Point3(..) => true,
            Expr::List(items) => !items.is_empty() && items.iter().all(Expr::is_point_like),
            _ => false,
        }
    }

    /// Whether this is written as a point in space, or a list of them.
    pub fn is_point3_like(&self) -> bool {
        match self {
            Expr::Point3(..) => true,
            Expr::List(items) => !items.is_empty() && items.iter().all(Expr::is_point3_like),
            _ => false,
        }
    }

    pub fn mentions(&self, name: &str) -> bool {
        let mut found = false;
        self.visit_names(&mut |n, _| found |= n == name);
        found
    }

    /// The literal number this expression spells, if it is one (`3`, `-2.5`).
    pub fn as_literal(&self) -> Option<f64> {
        match self {
            Expr::Num(v) => Some(*v),
            Expr::Neg(inner) => match **inner {
                Expr::Num(v) => Some(-v),
                _ => None,
            },
            _ => None,
        }
    }
}
