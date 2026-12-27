//! What a physics problem is made of: the objects drawn in Physics mode
//! (blocks, surfaces, ropes, pulleys, springs, forces, beams, charges) and
//! what is asked about them.
//!
//! Every number a problem needs is a [`Field`]: what was typed in its box,
//! as LaTeX. An empty box leaves the quantity as a letter (m, θ, μ_k), so the
//! answer comes out in letters; `?` asks for it.

/// What was typed in one of an object's boxes, as LaTeX.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field(pub String);

impl Field {
    pub fn new(s: &str) -> Field {
        Field(s.to_owned())
    }

    pub fn empty() -> Field {
        Field(String::new())
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }

    /// `?`: the quantity is to be found.
    pub fn is_unknown(&self) -> bool {
        self.0.trim() == "?"
    }
}

/// A point on the page, in metres as drawn.
pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Block,
    Ball,
    /// A point mass or charge, drawn as a dot.
    Dot,
}

/// How a body moves, as the problem states it. `Auto` lets the solver
/// decide: at rest if friction can hold it, sliding if not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Auto,
    Rest,
    /// Moving with constant velocity (no acceleration, kinetic friction).
    Steady,
    /// At rest but about to slip: static friction at its largest, μ_s N.
    Verge,
    /// Sliding (kinetic friction), the acceleration to be found.
    Sliding,
    /// Moving in a circle at constant speed.
    Circle,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub id: String,
    /// A, B … or 1, 2 …: the subscript its quantities get.
    pub name: String,
    pub shape: Shape,
    /// Its centre as drawn.
    pub at: P,
    /// Width and height as drawn (a ball uses the width).
    pub size: [f64; 2],
    pub mass: Field,
    /// Charge in coulombs; empty means uncharged.
    pub charge: Field,
    pub state: State,
    /// The surface (or beam, or other body) it rests on, if any.
    pub on: Option<String>,
    /// Which way it moves along its path, when the problem says so:
    /// a direction on the page, or none to let the solver decide.
    pub moves: Option<P>,
    // Motion, energy and collision questions.
    /// Speed at the start.
    pub v0: Field,
    /// Launch angle above the horizontal, in degrees (free bodies).
    pub launch: Field,
    /// Speed at the end.
    pub v: Field,
    /// Distance travelled along its path.
    pub d: Field,
    /// Time taken.
    pub t: Field,
    /// Height dropped (energy), or launch height above the landing ground.
    pub h: Field,
    /// A projectile's range and greatest height above the landing ground.
    pub range: Field,
    pub peak: Field,
    /// Velocity before and after a collision, positive to the right, with
    /// the angle each makes with the x axis (two-dimensional collisions).
    pub u: Field,
    pub u_angle: Field,
    pub w: Field,
    pub w_angle: Field,
    /// Circular motion: the centre (as drawn), radius and speed.
    pub center: Option<P>,
    pub radius: Field,
    /// Where on a beam it sits, as a distance from the beam's first end.
    pub at_beam: Field,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SurfaceKind {
    #[default]
    Floor,
    Ramp,
    Wall,
    Ceiling,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub id: String,
    pub kind: SurfaceKind,
    /// The ends as drawn: for a ramp, its foot then its top.
    pub a: P,
    pub b: P,
    /// A ramp's angle in degrees; empty leaves it as θ.
    pub angle: Field,
    /// Coefficients of friction; both empty means frictionless.
    pub mu_s: Field,
    pub mu_k: Field,
    /// For several surfaces: 1, 2 … as subscripts.
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pulley {
    pub id: String,
    pub at: P,
    pub r: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Anchor {
    pub id: String,
    pub at: P,
}

/// Where a rope or spring is tied: a body, a pulley it passes over, a fixed
/// anchor, or a point on a beam (a distance from its first end).
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Body(String),
    Pulley(String),
    Anchor(String),
    Beam(String, Field),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rope {
    pub id: String,
    /// T, or T₁, T₂ … with several ropes.
    pub name: String,
    pub nodes: Vec<Node>,
    /// The angle each straight piece makes with the +x axis, in degrees,
    /// when typed; empty takes it from the drawing.
    pub angles: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    pub id: String,
    pub name: String,
    pub a: Node,
    pub b: Node,
    pub k: Field,
    /// How far it is stretched (negative: compressed) in metres.
    pub stretch: Field,
}

/// What kind of force an arrow is, for the diagram's colour and label and
/// for checking a diagram drawn by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash, PartialOrd, Ord)]
pub enum ForceKind {
    Gravity,
    Normal,
    Friction,
    Tension,
    Spring,
    #[default]
    Applied,
    Electric,
    /// A hinge's or pivot's push on a beam.
    Reaction,
}

impl ForceKind {
    pub fn name(self) -> &'static str {
        match self {
            ForceKind::Gravity => "gravity",
            ForceKind::Normal => "normal",
            ForceKind::Friction => "friction",
            ForceKind::Tension => "tension",
            ForceKind::Spring => "spring",
            ForceKind::Applied => "applied",
            ForceKind::Electric => "electric",
            ForceKind::Reaction => "reaction",
        }
    }

    pub fn from_name(s: &str) -> Option<ForceKind> {
        [
            ForceKind::Gravity,
            ForceKind::Normal,
            ForceKind::Friction,
            ForceKind::Tension,
            ForceKind::Spring,
            ForceKind::Applied,
            ForceKind::Electric,
            ForceKind::Reaction,
        ]
        .into_iter()
        .find(|k| k.name() == s)
    }

    /// In words, for the diagram's list.
    pub fn words(self) -> &'static str {
        match self {
            ForceKind::Gravity => "Gravity (weight)",
            ForceKind::Normal => "Normal force",
            ForceKind::Friction => "Friction",
            ForceKind::Tension => "Tension",
            ForceKind::Spring => "Spring force",
            ForceKind::Applied => "Applied force",
            ForceKind::Electric => "Electric force",
            ForceKind::Reaction => "Support force",
        }
    }
}

/// A force drawn on a body: a push or pull the problem gives, or (in a
/// diagram drawn by hand) any force at all, to be checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Force {
    pub id: String,
    pub name: String,
    pub on: String,
    pub kind: ForceKind,
    pub magnitude: Field,
    /// Degrees from the +x axis, anticlockwise.
    pub angle: Field,
    /// On a beam: the distance from its first end.
    pub at: Field,
    /// Drawn by hand to be checked, rather than part of the problem.
    pub drawn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SupportKind {
    /// A pin: pushes any way (two unknown components).
    #[default]
    Hinge,
    /// A fulcrum or knife edge: pushes straight up.
    Pivot,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Support {
    pub id: String,
    pub kind: SupportKind,
    pub beam: String,
    /// Distance from the beam's first end.
    pub at: Field,
}

/// A rigid rod, plank or ladder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beam {
    pub id: String,
    pub name: String,
    pub a: P,
    pub b: P,
    pub mass: Field,
    pub length: Field,
    /// Angle above the horizontal in degrees; empty takes the drawing's.
    pub angle: Field,
    /// Turning about a hinge rather than balanced: the angular
    /// acceleration is asked for.
    pub rotating: bool,
    /// About to slip: friction where it touches a surface is at its
    /// largest, μ_s N.
    pub verge: bool,
}

/// A uniform electric field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EField {
    pub id: String,
    pub magnitude: Field,
    pub angle: Field,
    /// Where its arrows are drawn.
    pub at: P,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Analysis {
    /// Newton's laws: forces and accelerations (and torques on beams).
    #[default]
    Forces,
    /// Forces, then where the bodies get to: projectiles, distances, times.
    Motion,
    /// Work and energy from start to end.
    Energy,
    /// A collision: momentum before and after.
    Collision,
}

impl Analysis {
    pub fn name(self) -> &'static str {
        match self {
            Analysis::Forces => "forces",
            Analysis::Motion => "motion",
            Analysis::Energy => "energy",
            Analysis::Collision => "collision",
        }
    }

    pub fn from_name(s: &str) -> Analysis {
        match s {
            "motion" => Analysis::Motion,
            "energy" => Analysis::Energy,
            "collision" => Analysis::Collision,
            _ => Analysis::Forces,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CollisionKind {
    #[default]
    Elastic,
    /// The bodies stick together.
    Inelastic,
    /// Bounce with a coefficient of restitution e.
    Restitution,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub bodies: Vec<Body>,
    pub surfaces: Vec<Surface>,
    pub pulleys: Vec<Pulley>,
    pub anchors: Vec<Anchor>,
    pub ropes: Vec<Rope>,
    pub springs: Vec<Spring>,
    pub forces: Vec<Force>,
    pub beams: Vec<Beam>,
    pub supports: Vec<Support>,
    pub fields: Vec<EField>,
    pub analysis: Analysis,
    pub collision: CollisionKind,
    /// The coefficient of restitution, for that kind of collision.
    pub restitution: Field,
    /// g; empty keeps the letter g.
    pub g: Field,
    /// Coulomb's constant; empty keeps the letter k_e.
    pub ke: Field,
    /// The forces are drawn by hand, to be checked, instead of found.
    pub drawn: bool,
}

impl Scene {
    pub fn body(&self, id: &str) -> Option<&Body> {
        self.bodies.iter().find(|b| b.id == id)
    }

    pub fn surface(&self, id: &str) -> Option<&Surface> {
        self.surfaces.iter().find(|s| s.id == id)
    }

    pub fn pulley(&self, id: &str) -> Option<&Pulley> {
        self.pulleys.iter().find(|p| p.id == id)
    }

    pub fn anchor(&self, id: &str) -> Option<&Anchor> {
        self.anchors.iter().find(|a| a.id == id)
    }

    pub fn beam(&self, id: &str) -> Option<&Beam> {
        self.beams.iter().find(|b| b.id == id)
    }

    /// Where a rope or spring end is on the page.
    pub fn node_at(&self, n: &Node) -> Option<P> {
        match n {
            Node::Body(id) => self.body(id).map(|b| b.at),
            Node::Pulley(id) => self.pulley(id).map(|p| p.at),
            Node::Anchor(id) => self.anchor(id).map(|a| a.at),
            Node::Beam(id, at) => {
                let b = self.beam(id)?;
                let len = ((b.b[0] - b.a[0]).powi(2) + (b.b[1] - b.a[1]).powi(2)).sqrt();
                let s = super::quantity::number(at)
                    .unwrap_or(len)
                    .clamp(0.0, len.max(1e-9));
                let k = if len > 0.0 { s / len } else { 0.0 };
                Some([
                    b.a[0] + (b.b[0] - b.a[0]) * k,
                    b.a[1] + (b.b[1] - b.a[1]) * k,
                ])
            }
        }
    }
}
