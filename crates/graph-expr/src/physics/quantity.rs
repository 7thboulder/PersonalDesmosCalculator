//! The quantities of a problem: each has a letter (m_A, θ, μ_k, T) that the
//! working is written in, and either a value typed for it, nothing (it
//! stays a letter in the answer), or `?` (it is to be found).

use super::scene::Field;
use crate::ast::Statement;
use crate::symbolic::convert::{to_sym, Defs};
use crate::symbolic::sym::{self, div, mul, num_f64, pi, var, Sym};

/// What a quantity's unit is, for reading degrees and for the answer line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Mass,
    Length,
    Time,
    Speed,
    Accel,
    Force,
    /// Typed in degrees, worked in radians.
    Angle,
    Stiffness,
    Charge,
    FieldStrength,
    Energy,
    Momentum,
    AngularAccel,
    Coulomb,
}

impl Unit {
    /// As the answer shows it (after a thin space).
    pub fn symbol(self) -> &'static str {
        match self {
            Unit::None | Unit::Angle => "",
            Unit::Mass => "\\text{kg}",
            Unit::Length => "\\text{m}",
            Unit::Time => "\\text{s}",
            Unit::Speed => "\\text{m/s}",
            Unit::Accel => "\\text{m/s}^{2}",
            Unit::Force => "\\text{N}",
            Unit::Stiffness => "\\text{N/m}",
            Unit::Charge => "\\text{C}",
            Unit::FieldStrength => "\\text{N/C}",
            Unit::Energy => "\\text{J}",
            Unit::Momentum => "\\text{kg}\\cdot\\text{m/s}",
            Unit::AngularAccel => "\\text{rad/s}^{2}",
            Unit::Coulomb => "\\text{N}\\cdot\\text{m}^{2}/\\text{C}^{2}",
        }
    }

    /// Whether only a positive answer makes sense (a mass, a time, a
    /// length, a speed, a coefficient).
    pub fn positive(self) -> bool {
        matches!(
            self,
            Unit::Mass | Unit::Length | Unit::Time | Unit::Speed | Unit::Stiffness | Unit::Angle
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Value(Sym),
    /// Left blank: stays a letter.
    Letter,
    /// `?`, or a force the diagram adds (N, T, f_s): to be found.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Qty {
    /// The engine's name for it: m_A, theta, mu_k.
    pub name: String,
    pub given: Given,
    pub unit: Unit,
    /// What it is, in words, for the answer list: "Tension in the rope".
    pub what: String,
    /// Asked for with `?` (rather than found along the way).
    pub asked: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Quantities {
    pub list: Vec<Qty>,
}

/// A number typed in a box, if it is one.
pub fn number(f: &Field) -> Option<f64> {
    let s = parse_field(&f.0)?;
    let v = s.value();
    v.is_finite().then_some(v)
}

/// What a box holds, read as exact maths. Degree signs are dropped (the
/// caller knows the unit) and × 10^n is read as a power of ten.
pub fn parse_field(latex: &str) -> Option<Sym> {
    let t = latex
        .replace("^{\\circ}", "")
        .replace("^\\circ", "")
        .replace("\\degree", "")
        .replace('°', "")
        .replace("\\ ", "")
        .replace("\\times", "\\cdot");
    let t = t.trim();
    if t.is_empty() || t == "?" {
        return None;
    }
    let Ok(Statement::Expr(e)) = crate::parse(t) else {
        return None;
    };
    to_sym(&e, &Defs::default()).ok()
}

/// Degrees as an exact multiple of π where it is one.
pub fn degrees(s: &Sym) -> Sym {
    mul(vec![s.clone(), div(pi(), sym::n(180))])
}

impl Quantities {
    pub fn get(&self, name: &str) -> Option<&Qty> {
        self.list.iter().find(|q| q.name == name)
    }

    pub fn is_unknown(&self, name: &str) -> bool {
        self.get(name).is_some_and(|q| q.given == Given::Unknown)
    }

    pub fn unknowns(&self) -> Vec<String> {
        self.list
            .iter()
            .filter(|q| q.given == Given::Unknown)
            .map(|q| q.name.clone())
            .collect()
    }

    /// The value typed for a quantity, if any.
    pub fn value(&self, name: &str) -> Option<&Sym> {
        match &self.get(name)?.given {
            Given::Value(v) => Some(v),
            _ => None,
        }
    }

    /// A quantity read from a box: its letter, with what the box says
    /// recorded. A box holding just another letter renames it (typing M in
    /// a mass box makes the mass M).
    pub fn field(&mut self, name: &str, f: &Field, unit: Unit, what: &str) -> Sym {
        let mut name = name.to_owned();
        let given = if f.is_unknown() {
            Given::Unknown
        } else if f.is_empty() {
            Given::Letter
        } else {
            match parse_field(&f.0) {
                Some(Sym::Var(v)) if !sym::is_constant_name(&v) => {
                    name = v;
                    Given::Letter
                }
                Some(s) => {
                    let s = if unit == Unit::Angle { degrees(&s) } else { s };
                    Given::Value(s)
                }
                None => Given::Letter,
            }
        };
        self.add(&name, given, unit, what, f.is_unknown())
    }

    /// A quantity with a fixed value (a length taken from the drawing).
    pub fn fixed(&mut self, name: &str, value: Sym, unit: Unit, what: &str) -> Sym {
        self.add(name, Given::Value(value), unit, what, false)
    }

    /// A quantity the working finds (a normal force, a tension).
    pub fn unknown(&mut self, name: &str, unit: Unit, what: &str) -> Sym {
        self.add(name, Given::Unknown, unit, what, false)
    }

    fn add(&mut self, name: &str, given: Given, unit: Unit, what: &str, asked: bool) -> Sym {
        if let Some(q) = self.list.iter_mut().find(|q| q.name == name) {
            // A value typed in one place wins over a letter elsewhere.
            if q.given == Given::Letter && given != Given::Letter {
                q.given = given;
            }
            q.asked |= asked;
            return var(name);
        }
        self.list.push(Qty {
            name: name.to_owned(),
            given,
            unit,
            what: what.to_owned(),
            asked,
        });
        var(name)
    }

    /// Puts every typed value in.
    pub fn put_values(&self, s: &Sym) -> Sym {
        let mut out = s.clone();
        for q in &self.list {
            if let Given::Value(v) = &q.given {
                if out.has(&q.name) {
                    out = out.subs_var(&q.name, v);
                }
            }
        }
        out
    }

    /// The value with numbers for every letter that has one, or NaN.
    pub fn eval(&self, s: &Sym) -> f64 {
        let s = self.put_values(s);
        s.eval(&|_| None)
    }

    /// Whether `s` has a letter left once the typed values are in.
    pub fn has_letters(&self, s: &Sym) -> bool {
        !self.put_values(s).names().is_empty()
    }

    /// A rough value for every letter, for choosing directions when the
    /// problem is all letters: typed values, else 1 (angles 30°).
    pub fn guess(&self, s: &Sym) -> f64 {
        let s = self.put_values(s);
        s.eval(&|name| {
            Some(match self.get(name).map(|q| q.unit) {
                Some(Unit::Angle) => std::f64::consts::PI / 6.0,
                Some(Unit::Accel) if name == "g" => 9.81,
                _ if name == "g" => 9.81,
                _ => 1.0,
            })
        })
    }
}

/// A decimal as an exact number where it is one.
pub fn exact(v: f64) -> Sym {
    num_f64((v * 1e6).round() / 1e6)
}
