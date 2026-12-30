//! `gravity(m, P, V)` and `gravity(m, P, V, G)`: bodies of masses m (a
//! list, or one number for all) starting at the points P with velocities
//! V, moving under their mutual gravity. The row plays like a PDE
//! simulation; see crate::nbody.

use super::*;
use crate::nbody::NBody;

const USAGE: &str = "Try gravity(m, P, V): masses m, starting points P and velocities V, as lists; gravity(m, P, V, G) sets G (1 unless given)";

pub(super) fn draws_row(f: ShapeFn) -> bool {
    f == ShapeFn::Gravity
}

/// A list of points from a value, in space with z = 0 in the plane, and
/// whether any was in space.
fn points(v: Value) -> Option<(Vec<[f64; 3]>, bool)> {
    Some(match v {
        Value::Point(x, y) => (vec![[x, y, 0.0]], false),
        Value::Points(ps) => (ps.into_iter().map(|[x, y]| [x, y, 0.0]).collect(), false),
        Value::Point3(p) => (vec![p], true),
        Value::Points3(ps) => (ps, true),
        _ => return None,
    })
}

impl Env {
    pub(super) fn gravity_row(&mut self, id: u64, args: &[Expr]) -> RowAnalysis {
        let mut row = RowAnalysis::new(id, RowKind::Curve);
        let mut problems = Problems::default();
        let result = self.gravity(args, &mut problems);
        row.missing = slider_names(&problems.missing);
        row.error = problems.first_message();
        match result {
            Err(e) => {
                row.error.get_or_insert(e);
            }
            Ok(spec) if row.error.is_none() && row.missing.is_empty() => row.orbit = spec,
            Ok(_) => {}
        }
        row
    }

    fn gravity(&mut self, args: &[Expr], problems: &mut Problems) -> Result<Option<NBody>, String> {
        let (m, p, v, g) = match args {
            [m, p, v] => (m, p, v, None),
            [m, p, v, g] => (m, p, v, Some(g)),
            _ => return Err(USAGE.into()),
        };
        let (Some(m), Some(p), Some(v)) = (
            self.constant(m, problems),
            self.constant(p, problems),
            self.constant(v, problems),
        ) else {
            return Ok(None);
        };
        let g = match g {
            None => 1.0,
            Some(g) => match self.constant(g, problems) {
                Some(Value::Number(g)) if g.is_finite() => g,
                None => return Ok(None),
                _ => return Err("G must be a number".into()),
            },
        };
        let (pos, p3) =
            points(p).ok_or("The starting positions P must be points, such as [(1,0),(-1,0)]")?;
        let (vel, v3) = points(v).ok_or(
            "The velocities V must be points too, one per body, such as [(0,0.5),(0,-0.5)]",
        )?;
        if pos.len() != vel.len() {
            return Err(format!(
                "There are {} starting points but {} velocities; give one of each per body",
                pos.len(),
                vel.len()
            ));
        }
        let masses = match m {
            Value::Number(m) => vec![m; pos.len()],
            Value::Numbers(ms) if ms.len() == pos.len() => ms,
            Value::Numbers(ms) => {
                return Err(format!(
                    "There are {} masses for {} bodies; give one mass per body",
                    ms.len(),
                    pos.len()
                ))
            }
            _ => return Err("The masses m must be numbers".into()),
        };
        if masses.iter().any(|m| !(m.is_finite() && *m >= 0.0)) {
            return Err("Masses must be 0 or more".into());
        }
        if pos.iter().chain(&vel).flatten().any(|c| !c.is_finite()) {
            return Err("A starting point or velocity is undefined".into());
        }
        if pos.len() > 64 {
            return Err("gravity() moves at most 64 bodies".into());
        }
        if pos.is_empty() {
            return Err(USAGE.into());
        }
        Ok(Some(NBody {
            masses,
            pos,
            vel,
            g,
            dims: if p3 || v3 { 3 } else { 2 },
        }))
    }
}
