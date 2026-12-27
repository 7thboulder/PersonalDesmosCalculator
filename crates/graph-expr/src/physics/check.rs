//! Checking a free body diagram drawn by hand against the one the scene
//! gives: forces missing, forces that nothing exerts, and forces drawn the
//! wrong way.

use super::scene::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Missing,
    Extra,
    WrongWay,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub body: String,
    pub verdict: Verdict,
    pub kind: ForceKind,
    /// The drawn force it is about, if any.
    pub force: Option<String>,
    pub text: String,
}

fn angle_between(a: P, b: P) -> f64 {
    let la = (a[0] * a[0] + a[1] * a[1]).sqrt();
    let lb = (b[0] * b[0] + b[1] * b[1]).sqrt();
    if la < 1e-12 || lb < 1e-12 {
        return 180.0;
    }
    ((a[0] * b[0] + a[1] * b[1]) / (la * lb))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// Words for a direction on the page: "up", "down the slope", "up and to the left".
pub fn way(d: P) -> String {
    let ang = d[1].atan2(d[0]).to_degrees();
    let names = [
        (0.0, "to the right"),
        (45.0, "up and to the right"),
        (90.0, "up"),
        (135.0, "up and to the left"),
        (180.0, "to the left"),
        (-180.0, "to the left"),
        (-135.0, "down and to the left"),
        (-90.0, "down"),
        (-45.0, "down and to the right"),
    ];
    names
        .iter()
        .min_by(|a, b| (a.0 - ang).abs().total_cmp(&(b.0 - ang).abs()))
        .map(|n| n.1.to_owned())
        .unwrap_or_default()
}

/// Compares each body's hand-drawn forces with the right ones.
pub fn check(scene: &Scene) -> Vec<Finding> {
    let mut clean = scene.clone();
    clean.forces.retain(|f| !f.drawn);
    let mut truth = super::solve(&clean).diagrams;
    // Applied forces belong to the problem: drawn ones don't count twice.
    let drawn: Vec<&Force> = scene.forces.iter().filter(|f| f.drawn).collect();
    let mut out = Vec::new();
    for d in &mut truth {
        let mut mine: Vec<(&Force, P)> = drawn
            .iter()
            .filter(|f| f.on == d.id)
            .map(|f| {
                let a = super::quantity::number(&f.angle)
                    .unwrap_or(0.0)
                    .to_radians();
                (*f, [a.cos(), a.sin()])
            })
            .collect();
        for want in &d.forces {
            // A push or pull the problem gives is on the picture already.
            if want.kind == ForceKind::Applied
                && scene.forces.iter().any(|f| !f.drawn && f.on == d.id)
            {
                continue;
            }
            // Static friction of unknown size may point either way along
            // the surface.
            let either = want.kind == ForceKind::Friction
                && want.value.is_none()
                && want.name.starts_with("f_s");
            let best = mine
                .iter()
                .enumerate()
                .filter(|(_, (f, _))| f.kind == want.kind)
                .map(|(i, (_, dir))| {
                    let mut a = angle_between(*dir, want.dir);
                    if either {
                        a = a.min(180.0 - a);
                    }
                    (i, a)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((i, a)) if a <= 20.0 => {
                    let (f, _) = mine.remove(i);
                    out.push(Finding {
                        body: d.id.clone(),
                        verdict: Verdict::Right,
                        kind: want.kind,
                        force: Some(f.id.clone()),
                        text: format!("{} from {}", want.kind.words(), want.by),
                    });
                }
                Some((i, _)) => {
                    let (f, _) = mine.remove(i);
                    out.push(Finding {
                        body: d.id.clone(),
                        verdict: Verdict::WrongWay,
                        kind: want.kind,
                        force: Some(f.id.clone()),
                        text: format!(
                            "{} from {} should point {}",
                            want.kind.words(),
                            want.by,
                            way(want.dir)
                        ),
                    });
                }
                None => out.push(Finding {
                    body: d.id.clone(),
                    verdict: Verdict::Missing,
                    kind: want.kind,
                    force: None,
                    text: format!(
                        "Missing: {} from {}, pointing {}",
                        want.kind.words().to_lowercase(),
                        want.by,
                        way(want.dir)
                    ),
                }),
            }
        }
        for (f, _) in mine {
            out.push(Finding {
                body: d.id.clone(),
                verdict: Verdict::Extra,
                kind: f.kind,
                force: Some(f.id.clone()),
                text: format!(
                    "Extra: nothing in the picture gives {} a {} here",
                    d.words,
                    f.kind.words().to_lowercase()
                ),
            });
        }
    }
    out
}
