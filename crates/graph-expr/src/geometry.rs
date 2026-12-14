//! Euclidean constructions, as in desmos.com/geometry: segments, lines,
//! rays, vectors, circles, arcs and angles, with intersections, parallels,
//! perpendiculars, angle bisectors, gliders, measurements and the four
//! transformations. Every object is built from constant points, as a
//! polygon is.

use std::f64::consts::{PI, TAU};

pub type P = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub enum Geo {
    Segment(P, P),
    /// Through the first point, towards the second.
    Line(P, P),
    /// From the first point through the second.
    Ray(P, P),
    /// From the first point to the second, drawn with an arrowhead.
    Vector(P, P),
    /// Centre and radius.
    Circle(P, f64),
    /// From the first point through the second to the third, on the circle
    /// through all three.
    Arc(P, P, P),
    /// The angle at `vertex` from the ray towards `a` to the ray towards
    /// `c`: unsigned (0 to π) or, when `directed`, counterclockwise.
    Angle {
        a: P,
        vertex: P,
        c: P,
        directed: bool,
    },
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn norm(a: P) -> f64 {
    a[0].hypot(a[1])
}

pub fn distance(a: P, b: P) -> f64 {
    norm(sub(a, b))
}

fn at_angle(c: P, r: f64, t: f64) -> P {
    [c[0] + r * t.cos(), c[1] + r * t.sin()]
}

/// The circle through three points, unless they are in a line.
pub fn circumcircle(a: P, b: P, c: P) -> Option<(P, f64)> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    let size = norm(sub(b, a)).max(norm(sub(c, a))).max(1e-300);
    if d.abs() < 1e-12 * size * size {
        return None;
    }
    let sq = |p: P| dot(p, p);
    let ux = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    let uy = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    let centre = [ux, uy];
    Some((centre, distance(centre, a)))
}

/// An arc's circle, the angle it starts at and how far it turns
/// (positive counterclockwise), so that it passes through b.
pub fn arc_parts(a: P, b: P, c: P) -> Option<(P, f64, f64, f64)> {
    let (centre, r) = circumcircle(a, b, c)?;
    let angle = |p: P| (p[1] - centre[1]).atan2(p[0] - centre[0]);
    let (ta, tb, tc) = (angle(a), angle(b), angle(c));
    let ccw = |from: f64, to: f64| (to - from).rem_euclid(TAU);
    let sweep = if ccw(ta, tb) <= ccw(ta, tc) {
        ccw(ta, tc)
    } else {
        ccw(ta, tc) - TAU
    };
    Some((centre, r, ta, sweep))
}

/// The angle at `vertex` from `a` to `c`: in [0, π], or counterclockwise
/// in (−π, π] when `directed`.
pub fn angle_between(a: P, vertex: P, c: P, directed: bool) -> f64 {
    let (u, v) = (sub(a, vertex), sub(c, vertex));
    let t = cross(u, v).atan2(dot(u, v));
    if directed {
        t.rem_euclid(TAU)
    } else {
        t.abs()
    }
}

impl Geo {
    /// Every number that fixes the object, after a number for its kind.
    pub fn numbers(&self) -> Vec<f64> {
        let tag = NAMES
            .iter()
            .position(|(n, _)| *n == self.kind())
            .unwrap_or(0) as f64;
        let mut out = vec![tag];
        match *self {
            Geo::Segment(a, b) | Geo::Line(a, b) | Geo::Ray(a, b) | Geo::Vector(a, b) => {
                out.extend([a[0], a[1], b[0], b[1]])
            }
            Geo::Circle(c, r) => out.extend([c[0], c[1], r]),
            Geo::Arc(a, b, c) => out.extend([a[0], a[1], b[0], b[1], c[0], c[1]]),
            Geo::Angle {
                a,
                vertex,
                c,
                directed,
            } => out.extend([
                a[0],
                a[1],
                vertex[0],
                vertex[1],
                c[0],
                c[1],
                directed as u8 as f64,
            ]),
        }
        out
    }

    /// The object as LaTeX in the form that makes it, as in
    /// `\operatorname{segment}\left((0,0),(3,4)\right)`, with each number
    /// written by `number`.
    pub fn latex(&self, number: &dyn Fn(f64) -> String) -> String {
        let pt = |p: P| format!("\\left({},{}\\right)", number(p[0]), number(p[1]));
        let args: Vec<String> = match *self {
            Geo::Segment(a, b) | Geo::Line(a, b) | Geo::Ray(a, b) | Geo::Vector(a, b) => {
                vec![pt(a), pt(b)]
            }
            Geo::Circle(c, r) => vec![pt(c), number(r)],
            Geo::Arc(a, b, c) => vec![pt(a), pt(b), pt(c)],
            Geo::Angle { a, vertex, c, .. } => vec![pt(a), pt(vertex), pt(c)],
        };
        let name = match self {
            Geo::Angle { directed: true, .. } => "directedangle",
            g => g.kind(),
        };
        format!("\\operatorname{{{name}}}\\left({}\\right)", args.join(","))
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Geo::Segment(..) => "segment",
            Geo::Line(..) => "line",
            Geo::Ray(..) => "ray",
            Geo::Vector(..) => "vector",
            Geo::Circle(..) => "circle",
            Geo::Arc(..) => "arc",
            Geo::Angle { .. } => "angle",
        }
    }

    /// A point on a straight object and its direction.
    pub fn linear(&self) -> Option<(P, P)> {
        match *self {
            Geo::Segment(a, b) | Geo::Line(a, b) | Geo::Ray(a, b) | Geo::Vector(a, b) => {
                let d = sub(b, a);
                (norm(d) > 0.0).then_some((a, d))
            }
            _ => None,
        }
    }

    /// Centre and radius of a circle or arc.
    pub fn round(&self) -> Option<(P, f64)> {
        match *self {
            Geo::Circle(c, r) => Some((c, r)),
            Geo::Arc(a, b, c) => circumcircle(a, b, c),
            _ => None,
        }
    }

    /// The length of a segment or vector, the circumference of a circle
    /// and the length of an arc.
    pub fn length(&self) -> Option<f64> {
        match *self {
            Geo::Segment(a, b) | Geo::Vector(a, b) => Some(distance(a, b)),
            Geo::Circle(_, r) => Some(TAU * r),
            Geo::Arc(a, b, c) => arc_parts(a, b, c).map(|(_, r, _, s)| r * s.abs()),
            _ => None,
        }
    }

    /// Whether a point on the object's line or circle (as `t` along the
    /// line, or an angle round the circle) is on the object itself.
    fn holds_t(&self, t: f64) -> bool {
        let eps = 1e-9;
        match self {
            Geo::Segment(..) | Geo::Vector(..) => (-eps..=1.0 + eps).contains(&t),
            Geo::Ray(..) => t >= -eps,
            _ => true,
        }
    }

    fn holds_angle(&self, p: P) -> bool {
        match *self {
            Geo::Arc(a, b, c) => match arc_parts(a, b, c) {
                Some((centre, _, start, sweep)) => {
                    let t = (p[1] - centre[1]).atan2(p[0] - centre[0]);
                    let along = if sweep >= 0.0 {
                        (t - start).rem_euclid(TAU)
                    } else {
                        (start - t).rem_euclid(TAU)
                    };
                    along <= sweep.abs() + 1e-9 || along >= TAU - 1e-9
                }
                None => false,
            },
            _ => true,
        }
    }

    /// The point a glider at `t` sits at: 0 at the start and 1 at the end
    /// (once round a circle), and past them along lines and rays.
    pub fn glider(&self, t: f64) -> Option<P> {
        Some(match *self {
            Geo::Segment(a, b) | Geo::Vector(a, b) => add(a, scale(sub(b, a), t.clamp(0.0, 1.0))),
            Geo::Line(a, b) => add(a, scale(sub(b, a), t)),
            Geo::Ray(a, b) => add(a, scale(sub(b, a), t.max(0.0))),
            Geo::Circle(c, r) => at_angle(c, r, TAU * t),
            Geo::Arc(a, b, c) => {
                let (centre, r, start, sweep) = arc_parts(a, b, c)?;
                at_angle(centre, r, start + sweep * t.clamp(0.0, 1.0))
            }
            Geo::Angle { .. } => return None,
        })
    }

    /// The glider position on the object nearest to `p`: the inverse of
    /// `glider`.
    pub fn param_of(&self, p: P) -> Option<f64> {
        match *self {
            Geo::Segment(a, b) | Geo::Vector(a, b) | Geo::Line(a, b) | Geo::Ray(a, b) => {
                let d = sub(b, a);
                let len2 = dot(d, d);
                if len2 == 0.0 {
                    return None;
                }
                let t = dot(sub(p, a), d) / len2;
                Some(match self {
                    Geo::Segment(..) | Geo::Vector(..) => t.clamp(0.0, 1.0),
                    Geo::Ray(..) => t.max(0.0),
                    _ => t,
                })
            }
            Geo::Circle(c, _) => Some((p[1] - c[1]).atan2(p[0] - c[0]).rem_euclid(TAU) / TAU),
            Geo::Arc(a, b, c) => {
                let (centre, _, start, sweep) = arc_parts(a, b, c)?;
                let t = (p[1] - centre[1]).atan2(p[0] - centre[0]);
                let along = if sweep >= 0.0 {
                    (t - start).rem_euclid(TAU)
                } else {
                    (start - t).rem_euclid(TAU)
                };
                let s = along / sweep.abs();
                // Past the end: whichever end is nearer round the circle.
                Some(if s <= 1.0 {
                    s
                } else if along - sweep.abs() < TAU - along {
                    1.0
                } else {
                    0.0
                })
            }
            Geo::Angle { .. } => None,
        }
    }

    /// How far `p` is from the object, in graph units.
    pub fn distance_to(&self, p: P) -> f64 {
        match self {
            Geo::Angle { .. } => f64::INFINITY,
            g => match g.param_of(p).and_then(|t| g.glider(t)) {
                Some(q) => distance(p, q),
                None => f64::INFINITY,
            },
        }
    }

    /// The object moved by a transformation.
    pub fn transformed(&self, t: &Transform) -> Geo {
        let f = |p: P| t.apply(p);
        match *self {
            Geo::Segment(a, b) => Geo::Segment(f(a), f(b)),
            Geo::Line(a, b) => Geo::Line(f(a), f(b)),
            Geo::Ray(a, b) => Geo::Ray(f(a), f(b)),
            Geo::Vector(a, b) => Geo::Vector(f(a), f(b)),
            Geo::Circle(c, r) => Geo::Circle(f(c), r * t.stretch()),
            Geo::Arc(a, b, c) => Geo::Arc(f(a), f(b), f(c)),
            Geo::Angle {
                a,
                vertex,
                c,
                directed,
            } => Geo::Angle {
                a: f(a),
                vertex: f(vertex),
                c: f(c),
                directed,
            },
        }
    }

    /// Polylines that draw the object, in graph units. `view` is the
    /// visible x and y ranges and `px` the size of a pixel, so lines reach
    /// past the edges and arrowheads and angle marks stay the same size.
    pub fn strokes(&self, view: [f64; 4], px: f64) -> Vec<Vec<P>> {
        match *self {
            Geo::Segment(a, b) => vec![vec![a, b]],
            Geo::Line(a, b) | Geo::Ray(a, b) => {
                let ray = matches!(self, Geo::Ray(..));
                clip(a, sub(b, a), view, ray)
                    .map(|(p, q)| vec![vec![p, q]])
                    .unwrap_or_default()
            }
            Geo::Vector(a, b) => {
                let d = sub(b, a);
                let len = norm(d);
                if len == 0.0 {
                    return Vec::new();
                }
                let u = scale(d, 1.0 / len);
                let n = [-u[1], u[0]];
                let head = (12.0 * px).min(len * 0.5);
                let back = sub(b, scale(u, head));
                vec![
                    vec![a, b],
                    vec![
                        add(back, scale(n, head * 0.45)),
                        b,
                        sub(back, scale(n, head * 0.45)),
                    ],
                ]
            }
            Geo::Circle(c, r) => {
                let n = 256;
                vec![(0..=n)
                    .map(|i| at_angle(c, r, TAU * i as f64 / n as f64))
                    .collect()]
            }
            Geo::Arc(a, b, c) => match arc_parts(a, b, c) {
                Some((centre, r, start, sweep)) => {
                    let n = ((sweep.abs() / TAU) * 256.0).ceil().max(8.0) as usize;
                    vec![(0..=n)
                        .map(|i| at_angle(centre, r, start + sweep * i as f64 / n as f64))
                        .collect()]
                }
                // Three points in a line: the segment through them.
                None => vec![vec![a, b, c]],
            },
            Geo::Angle {
                a,
                vertex,
                c,
                directed,
            } => {
                let (u, v) = (sub(a, vertex), sub(c, vertex));
                if norm(u) == 0.0 || norm(v) == 0.0 {
                    return Vec::new();
                }
                let r = 28.0 * px;
                let t = if directed {
                    angle_between(a, vertex, c, true)
                } else {
                    cross(u, v).atan2(dot(u, v))
                };
                let start = u[1].atan2(u[0]);
                // A right angle gets a square.
                if !directed && (t.abs() - PI / 2.0).abs() < 1e-9 {
                    let s = r * 0.6;
                    let (eu, ev) = (scale(u, s / norm(u)), scale(v, s / norm(v)));
                    return vec![vec![
                        add(vertex, eu),
                        add(add(vertex, eu), ev),
                        add(vertex, ev),
                    ]];
                }
                let sweep = t;
                let n = 32;
                vec![(0..=n)
                    .map(|i| at_angle(vertex, r, start + sweep * i as f64 / n as f64))
                    .collect()]
            }
        }
    }
}

/// Where the line through `p` along `d` (only forwards for a ray) crosses
/// the view, widened a little so its ends are off screen.
fn clip(p: P, d: P, view: [f64; 4], ray: bool) -> Option<(P, P)> {
    if norm(d) == 0.0 {
        return None;
    }
    let (wx, wy) = (view[1] - view[0], view[3] - view[2]);
    let (x0, x1, y0, y1) = (
        view[0] - wx * 0.1,
        view[1] + wx * 0.1,
        view[2] - wy * 0.1,
        view[3] + wy * 0.1,
    );
    let mut lo = if ray { 0.0 } else { f64::NEG_INFINITY };
    let mut hi = f64::INFINITY;
    for (start, dir, min, max) in [(p[0], d[0], x0, x1), (p[1], d[1], y0, y1)] {
        if dir.abs() < 1e-300 {
            if start < min || start > max {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((min - start) / dir, (max - start) / dir);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    (lo < hi).then(|| (add(p, scale(d, lo)), add(p, scale(d, hi))))
}

/// Where two objects meet: lines, segments, rays and vectors with each
/// other and with circles and arcs.
pub fn intersections(g: &Geo, h: &Geo) -> Vec<P> {
    let mut out: Vec<P> = Vec::new();
    match (g.linear(), h.linear(), g.round(), h.round()) {
        (Some((p, d)), Some((q, e)), _, _) => {
            let den = cross(d, e);
            if den.abs() > 1e-12 * norm(d) * norm(e) {
                let w = sub(q, p);
                let (s, t) = (cross(w, e) / den, cross(w, d) / den);
                if g.holds_t(s) && h.holds_t(t) {
                    out.push(add(p, scale(d, s)));
                }
            }
        }
        (Some((p, d)), None, _, Some((c, r))) | (None, Some((p, d)), Some((c, r)), _) => {
            let (line, round) = if g.linear().is_some() { (g, h) } else { (h, g) };
            let f = sub(p, c);
            let (qa, qb, qc) = (dot(d, d), 2.0 * dot(f, d), dot(f, f) - r * r);
            let disc = qb * qb - 4.0 * qa * qc;
            if disc >= -1e-12 * qb.abs().max(1.0) {
                let s = disc.max(0.0).sqrt();
                let mut ts = vec![(-qb - s) / (2.0 * qa), (-qb + s) / (2.0 * qa)];
                if s == 0.0 {
                    ts.pop();
                }
                for t in ts {
                    let x = add(p, scale(d, t));
                    if line.holds_t(t) && round.holds_angle(x) {
                        out.push(x);
                    }
                }
            }
        }
        (None, None, Some((c1, r1)), Some((c2, r2))) => {
            let dv = sub(c2, c1);
            let dd = norm(dv);
            if dd > 0.0 && dd <= r1 + r2 + 1e-12 && dd >= (r1 - r2).abs() - 1e-12 {
                let a = (r1 * r1 - r2 * r2 + dd * dd) / (2.0 * dd);
                let h2 = (r1 * r1 - a * a).max(0.0);
                let m = add(c1, scale(dv, a / dd));
                let n = scale([-dv[1], dv[0]], h2.sqrt() / dd);
                let mut pts = vec![add(m, n), sub(m, n)];
                if h2.sqrt() < 1e-12 {
                    pts.pop();
                }
                for x in pts {
                    if g.holds_angle(x) && h.holds_angle(x) {
                        out.push(x);
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// A transformation of the plane.
#[derive(Clone, Debug, PartialEq)]
pub enum Transform {
    /// In the line through a point along a direction.
    Reflect(P, P),
    /// About a point, by an angle in radians counterclockwise.
    Rotate(P, f64),
    Translate(P),
    /// From a point, by a factor.
    Dilate(P, f64),
}

impl Transform {
    pub fn apply(&self, x: P) -> P {
        match *self {
            Transform::Reflect(p, d) => {
                let w = sub(x, p);
                let proj = scale(d, dot(w, d) / dot(d, d));
                add(p, sub(scale(proj, 2.0), w))
            }
            Transform::Rotate(c, t) => {
                let w = sub(x, c);
                let (s, co) = t.sin_cos();
                add(c, [w[0] * co - w[1] * s, w[0] * s + w[1] * co])
            }
            Transform::Translate(v) => add(x, v),
            Transform::Dilate(c, k) => add(c, scale(sub(x, c), k)),
        }
    }

    /// How much lengths grow.
    fn stretch(&self) -> f64 {
        match *self {
            Transform::Dilate(_, k) => k.abs(),
            _ => 1.0,
        }
    }
}

/// A polygon's area (positive) and perimeter.
pub fn polygon_area(p: &[P]) -> f64 {
    let n = p.len();
    (0..n)
        .map(|i| cross(p[i], p[(i + 1) % n]))
        .sum::<f64>()
        .abs()
        / 2.0
}

pub fn polygon_perimeter(p: &[P]) -> f64 {
    let n = p.len();
    (0..n).map(|i| distance(p[i], p[(i + 1) % n])).sum()
}

/// A polygon's interior angles (unsigned) or its directed angles at each
/// vertex, from the next vertex to the one before.
pub fn polygon_angles(p: &[P], directed: bool) -> Vec<f64> {
    let n = p.len();
    if n < 3 {
        return Vec::new();
    }
    // Anticlockwise polygons measure from the next vertex round to the
    // previous one, so convex corners come out below 180°.
    let signed: f64 = (0..n).map(|i| cross(p[i], p[(i + 1) % n])).sum();
    (0..n)
        .map(|i| {
            let (prev, next) = (p[(i + n - 1) % n], p[(i + 1) % n]);
            let t = if signed >= 0.0 {
                angle_between(next, p[i], prev, true)
            } else {
                angle_between(prev, p[i], next, true)
            };
            if directed {
                angle_between(next, p[i], prev, true)
            } else {
                t
            }
        })
        .collect()
}

/// The geometry functions, as Desmos names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeoFn {
    Segment,
    Line,
    Ray,
    Vector,
    Circle,
    Arc,
    Angle,
    DirectedAngle,
    Parallel,
    Perpendicular,
    AngleBisector,
    Intersection,
    Glider,
    Area,
    Perimeter,
    Vertices,
    Segments,
    Angles,
    DirectedAngles,
    Radius,
    Center,
    Reflect,
    Rotate,
    Translate,
    Dilate,
    Coterminal,
    Supplement,
}

pub const NAMES: [(&str, GeoFn); 27] = [
    ("segment", GeoFn::Segment),
    ("line", GeoFn::Line),
    ("ray", GeoFn::Ray),
    ("vector", GeoFn::Vector),
    ("circle", GeoFn::Circle),
    ("arc", GeoFn::Arc),
    ("angle", GeoFn::Angle),
    ("directedangle", GeoFn::DirectedAngle),
    ("parallel", GeoFn::Parallel),
    ("perpendicular", GeoFn::Perpendicular),
    ("anglebisector", GeoFn::AngleBisector),
    ("intersection", GeoFn::Intersection),
    ("glider", GeoFn::Glider),
    ("area", GeoFn::Area),
    ("perimeter", GeoFn::Perimeter),
    ("vertices", GeoFn::Vertices),
    ("segments", GeoFn::Segments),
    ("angles", GeoFn::Angles),
    ("directedangles", GeoFn::DirectedAngles),
    ("radius", GeoFn::Radius),
    ("center", GeoFn::Center),
    ("reflect", GeoFn::Reflect),
    ("rotate", GeoFn::Rotate),
    ("translate", GeoFn::Translate),
    ("dilate", GeoFn::Dilate),
    ("coterminal", GeoFn::Coterminal),
    ("supplement", GeoFn::Supplement),
];

impl GeoFn {
    pub fn from_name(name: &str) -> Option<GeoFn> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, f)| *f == self)
            .map(|(n, _)| *n)
            .unwrap_or("")
    }

    /// Functions whose answer is a list however they are called; the rest
    /// are worked out element by element over list arguments.
    pub fn gives_list(self) -> bool {
        matches!(
            self,
            GeoFn::Vertices | GeoFn::Segments | GeoFn::Angles | GeoFn::DirectedAngles
        )
    }

    /// How it is called, for error messages.
    fn usage(self) -> &'static str {
        match self {
            GeoFn::Segment => "segment(A, B) takes two points",
            GeoFn::Line => "line(A, B) takes two points",
            GeoFn::Ray => "ray(A, B) takes two points: where it starts and a point it passes through",
            GeoFn::Vector => "vector(A, B) takes two points: its tail and its head",
            GeoFn::Circle => "circle(C, r) takes a centre and a radius, a point on the circle, or a segment as long as the radius",
            GeoFn::Arc => "arc(A, B, C) takes three points: the ends and a point between them",
            GeoFn::Angle => "angle(A, B, C) takes three points, with the vertex B in the middle",
            GeoFn::DirectedAngle => "directedangle(A, B, C) takes three points, with the vertex B in the middle",
            GeoFn::Parallel => "parallel(l, P) takes a line, segment, ray or vector and a point",
            GeoFn::Perpendicular => "perpendicular(l, P) takes a line, segment, ray or vector and a point",
            GeoFn::AngleBisector => "anglebisector takes an angle, or three points A, B, C",
            GeoFn::Intersection => "intersection takes two lines, segments, rays, circles or arcs",
            GeoFn::Glider => "glider(o, t) takes an object and a number: 0 at its start, 1 at its end",
            GeoFn::Area => "area takes a polygon or a circle",
            GeoFn::Perimeter => "perimeter takes a polygon or a circle",
            GeoFn::Vertices => "vertices takes a polygon",
            GeoFn::Segments => "segments takes a polygon",
            GeoFn::Angles => "angles takes a polygon",
            GeoFn::DirectedAngles => "directedangles takes a polygon",
            GeoFn::Radius => "radius takes a circle or an arc",
            GeoFn::Center => "center takes a circle or an arc",
            GeoFn::Reflect => "reflect(o, l) takes an object and the line to reflect it in",
            GeoFn::Rotate => "rotate(o, C, θ) takes an object, a centre and an angle",
            GeoFn::Translate => "translate(o, A, B) takes an object and two points, or an object and a vector",
            GeoFn::Dilate => "dilate(o, C, k) takes an object, a centre and a scale factor",
            GeoFn::Coterminal => "coterminal takes an angle",
            GeoFn::Supplement => "supplement takes an angle",
        }
    }
}

/// An argument to a geometry function, with every coordinate known.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Num(f64),
    Point(P),
    Geo(Geo),
    Polygon(Vec<P>),
}

/// What a geometry function gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    Num(f64),
    Point(P),
    Geo(Geo),
    Polygon(Vec<P>),
    /// A list, such as both points where a line meets a circle.
    List(Vec<Out>),
}

impl Geo {
    /// The measure of an angle in radians: 0 to π, or counterclockwise 0
    /// to 2π when directed.
    pub fn measure(&self) -> Option<f64> {
        match *self {
            Geo::Angle {
                a,
                vertex,
                c,
                directed,
            } => Some(angle_between(a, vertex, c, directed)),
            _ => None,
        }
    }
}

/// Works out a geometry function. Angles given as numbers are in degrees
/// when `degrees` is set, and measures come out in them.
pub fn apply(f: GeoFn, args: &[Arg], degrees: bool) -> Result<Out, String> {
    let unit = if degrees { PI / 180.0 } else { 1.0 };
    let bad = || Err(f.usage().to_owned());
    use Arg as A;
    let two_points = |make: fn(P, P) -> Geo| match args {
        [A::Point(a), A::Point(b)] => Ok(Out::Geo(make(*a, *b))),
        _ => bad(),
    };
    Ok(match f {
        GeoFn::Segment => two_points(Geo::Segment)?,
        GeoFn::Line => match args {
            // line(segment) runs on through the segment's ends.
            [A::Geo(g)] => match g.linear() {
                Some((p, d)) => Out::Geo(Geo::Line(p, add(p, d))),
                None => return bad(),
            },
            _ => two_points(Geo::Line)?,
        },
        GeoFn::Ray => two_points(Geo::Ray)?,
        GeoFn::Vector => two_points(Geo::Vector)?,
        GeoFn::Circle => match args {
            [A::Point(c), A::Num(r)] => Out::Geo(Geo::Circle(*c, r.abs())),
            [A::Point(c), A::Point(p)] => Out::Geo(Geo::Circle(*c, distance(*c, *p))),
            [A::Point(c), A::Geo(g)] => match g.length() {
                Some(r) if g.linear().is_some() => Out::Geo(Geo::Circle(*c, r)),
                _ => return bad(),
            },
            _ => return bad(),
        },
        GeoFn::Arc => match args {
            [A::Point(a), A::Point(b), A::Point(c)] => Out::Geo(Geo::Arc(*a, *b, *c)),
            _ => return bad(),
        },
        GeoFn::Angle | GeoFn::DirectedAngle => match args {
            [A::Point(a), A::Point(b), A::Point(c)] => Out::Geo(Geo::Angle {
                a: *a,
                vertex: *b,
                c: *c,
                directed: f == GeoFn::DirectedAngle,
            }),
            _ => return bad(),
        },
        GeoFn::Parallel | GeoFn::Perpendicular => match args {
            [A::Geo(g), A::Point(p)] | [A::Point(p), A::Geo(g)] => match g.linear() {
                Some((_, d)) => {
                    let d = if f == GeoFn::Parallel {
                        d
                    } else {
                        [-d[1], d[0]]
                    };
                    Out::Geo(Geo::Line(*p, add(*p, d)))
                }
                None => return bad(),
            },
            _ => return bad(),
        },
        GeoFn::AngleBisector => {
            let (a, vertex, c, directed) = match args {
                [A::Point(a), A::Point(b), A::Point(c)] => (*a, *b, *c, false),
                [A::Geo(Geo::Angle {
                    a,
                    vertex,
                    c,
                    directed,
                })] => (*a, *vertex, *c, *directed),
                _ => return bad(),
            };
            let (u, v) = (sub(a, vertex), sub(c, vertex));
            if norm(u) == 0.0 || norm(v) == 0.0 {
                return Err("The angle's arms have no length".into());
            }
            let t = if directed {
                angle_between(a, vertex, c, true)
            } else {
                cross(u, v).atan2(dot(u, v))
            };
            let start = u[1].atan2(u[0]);
            Out::Geo(Geo::Ray(vertex, at_angle(vertex, 1.0, start + t / 2.0)))
        }
        GeoFn::Intersection => match args {
            [A::Geo(g), A::Geo(h)] => {
                let points = intersections(g, h);
                if g.linear().is_some() && h.linear().is_some() {
                    match points.first() {
                        Some(p) => Out::Point(*p),
                        None => Out::Point([f64::NAN, f64::NAN]),
                    }
                } else {
                    Out::List(points.into_iter().map(Out::Point).collect())
                }
            }
            _ => return bad(),
        },
        GeoFn::Glider => match args {
            [A::Geo(g), A::Num(t)] => match g.glider(*t) {
                Some(p) => Out::Point(p),
                None => return bad(),
            },
            [A::Polygon(p), A::Num(t)] if p.len() >= 2 => {
                // Round the edges in turn, each a share of the way.
                let n = p.len();
                let s = t.rem_euclid(1.0) * n as f64;
                let i = (s.floor() as usize).min(n - 1);
                let (a, b) = (p[i], p[(i + 1) % n]);
                Out::Point(add(a, scale(sub(b, a), s - i as f64)))
            }
            _ => return bad(),
        },
        GeoFn::Area => match args {
            [A::Polygon(p)] => Out::Num(polygon_area(p)),
            [A::Geo(Geo::Circle(_, r))] => Out::Num(PI * r * r),
            _ => return bad(),
        },
        GeoFn::Perimeter => match args {
            [A::Polygon(p)] => Out::Num(polygon_perimeter(p)),
            [A::Geo(g @ Geo::Circle(..))] => Out::Num(g.length().unwrap_or(f64::NAN)),
            _ => return bad(),
        },
        GeoFn::Vertices => match args {
            [A::Polygon(p)] => Out::List(p.iter().map(|q| Out::Point(*q)).collect()),
            _ => return bad(),
        },
        GeoFn::Segments => match args {
            [A::Polygon(p)] => {
                let n = p.len();
                Out::List(
                    (0..n)
                        .map(|i| Out::Geo(Geo::Segment(p[i], p[(i + 1) % n])))
                        .collect(),
                )
            }
            _ => return bad(),
        },
        GeoFn::Angles | GeoFn::DirectedAngles => match args {
            [A::Polygon(p)] => {
                let n = p.len();
                let signed: f64 = (0..n).map(|i| cross(p[i], p[(i + 1) % n])).sum();
                Out::List(
                    (0..n)
                        .map(|i| {
                            let (prev, next) = (p[(i + n - 1) % n], p[(i + 1) % n]);
                            let (a, c) = if signed >= 0.0 {
                                (next, prev)
                            } else {
                                (prev, next)
                            };
                            Out::Geo(Geo::Angle {
                                a,
                                vertex: p[i],
                                c,
                                directed: f == GeoFn::DirectedAngles,
                            })
                        })
                        .collect(),
                )
            }
            _ => return bad(),
        },
        GeoFn::Radius | GeoFn::Center => match args {
            [A::Geo(g)] => match g.round() {
                Some((c, r)) => {
                    if f == GeoFn::Radius {
                        Out::Num(r)
                    } else {
                        Out::Point(c)
                    }
                }
                None => return bad(),
            },
            _ => return bad(),
        },
        GeoFn::Reflect | GeoFn::Rotate | GeoFn::Translate | GeoFn::Dilate => {
            let Some((object, rest)) = args.split_first() else {
                return bad();
            };
            let t = match (f, rest) {
                (GeoFn::Reflect, [A::Geo(g)]) => match g.linear() {
                    Some((p, d)) => Transform::Reflect(p, d),
                    None => return bad(),
                },
                // In a point: a half turn.
                (GeoFn::Reflect, [A::Point(c)]) => Transform::Dilate(*c, -1.0),
                (GeoFn::Rotate, [A::Point(c), A::Num(t)]) => Transform::Rotate(*c, t * unit),
                (GeoFn::Rotate, [A::Point(c), A::Geo(g)]) => match (g, g.measure()) {
                    (
                        Geo::Angle {
                            a,
                            vertex,
                            c: e,
                            directed,
                        },
                        Some(m),
                    ) => {
                        // An unsigned angle turns the way it opens.
                        let turn = if *directed {
                            m
                        } else {
                            let (u, v) = (sub(*a, *vertex), sub(*e, *vertex));
                            cross(u, v).atan2(dot(u, v))
                        };
                        Transform::Rotate(*c, turn)
                    }
                    _ => return bad(),
                },
                (GeoFn::Translate, [A::Point(a), A::Point(b)]) => Transform::Translate(sub(*b, *a)),
                (GeoFn::Translate, [A::Geo(Geo::Vector(a, b))]) => {
                    Transform::Translate(sub(*b, *a))
                }
                (GeoFn::Dilate, [A::Point(c), A::Num(k)]) => Transform::Dilate(*c, *k),
                _ => return bad(),
            };
            match object {
                A::Point(p) => Out::Point(t.apply(*p)),
                A::Geo(g) => Out::Geo(g.transformed(&t)),
                A::Polygon(p) => Out::Polygon(p.iter().map(|q| t.apply(*q)).collect()),
                A::Num(_) => {
                    return Err("Only points, polygons and geometric objects can be moved".into())
                }
            }
        }
        GeoFn::Coterminal | GeoFn::Supplement => match args {
            [A::Geo(Geo::Angle {
                a,
                vertex,
                c,
                directed,
            })] => {
                let (a, vertex, c) = (*a, *vertex, *c);
                if f == GeoFn::Supplement {
                    // From the far side of the first arm.
                    let far = sub(scale(vertex, 2.0), a);
                    Out::Geo(Geo::Angle {
                        a: c,
                        vertex,
                        c: far,
                        directed: *directed,
                    })
                } else {
                    // The rest of the turn: counterclockwise the other way.
                    let ccw = angle_between(a, vertex, c, true);
                    let (from, to) = if *directed || ccw <= PI {
                        (c, a)
                    } else {
                        (a, c)
                    };
                    Out::Geo(Geo::Angle {
                        a: from,
                        vertex,
                        c: to,
                        directed: true,
                    })
                }
            }
            _ => return bad(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: P, b: P) -> bool {
        distance(a, b) < 1e-9
    }

    #[test]
    fn meeting_points() {
        let x = intersections(
            &Geo::Line([0.0, 0.0], [1.0, 1.0]),
            &Geo::Segment([0.0, 2.0], [2.0, 0.0]),
        );
        assert!(close(x[0], [1.0, 1.0]));
        // A segment that stops short meets nothing.
        assert!(intersections(
            &Geo::Segment([0.0, 0.0], [0.5, 0.5]),
            &Geo::Segment([0.0, 2.0], [2.0, 0.0])
        )
        .is_empty());
        let x = intersections(
            &Geo::Line([-5.0, 0.0], [5.0, 0.0]),
            &Geo::Circle([0.0, 0.0], 2.0),
        );
        assert_eq!(x.len(), 2);
        let x = intersections(&Geo::Circle([0.0, 0.0], 1.0), &Geo::Circle([1.0, 0.0], 1.0));
        assert_eq!(x.len(), 2);
        assert!((x[0][0] - 0.5).abs() < 1e-12);
        // Only the arc's half of the circle counts.
        let arc = Geo::Arc([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]);
        let x = intersections(&Geo::Line([0.0, -5.0], [0.0, 5.0]), &arc);
        assert_eq!(x.len(), 1);
        assert!(close(x[0], [0.0, 1.0]));
    }

    #[test]
    fn arcs_angles_and_transformations() {
        let (_, r, start, sweep) = arc_parts([1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]).unwrap();
        assert!((r - 1.0).abs() < 1e-12 && start.abs() < 1e-12);
        assert!((sweep + PI).abs() < 1e-12, "clockwise through (0,-1)");
        let t = angle_between([1.0, 0.0], [0.0, 0.0], [0.0, 1.0], true);
        assert!((t - PI / 2.0).abs() < 1e-12);
        let t = angle_between([0.0, 1.0], [0.0, 0.0], [1.0, 0.0], true);
        assert!(
            (t - 1.5 * PI).abs() < 1e-12,
            "directed angles go counterclockwise"
        );
        let r = Transform::Reflect([0.0, 0.0], [1.0, 1.0]).apply([2.0, 0.0]);
        assert!(close(r, [0.0, 2.0]));
        let r = Transform::Rotate([1.0, 1.0], PI / 2.0).apply([2.0, 1.0]);
        assert!(close(r, [1.0, 2.0]));
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert_eq!(polygon_area(&square), 4.0);
        assert!(polygon_angles(&square, false)
            .iter()
            .all(|a| (a - PI / 2.0).abs() < 1e-12));
        let line = clip([0.0, 0.0], [1.0, 0.0], [-10.0, 10.0, -5.0, 5.0], false).unwrap();
        assert!((line.0[0] + 12.0).abs() < 1e-9 && (line.1[0] - 12.0).abs() < 1e-9);
    }
}
