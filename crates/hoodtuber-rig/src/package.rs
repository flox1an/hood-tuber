use super::animation::{Expression, LiveAction};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Manifest {
    pub version: u32,
    pub name: String,
    /// One sentence shown in the model picker.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Square picture for the model picker, relative to the character folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Art coordinates of the neck: the head pivot and symmetry axis of shaders.
    pub neck: [f32; 2],
    /// Where the face is. Without it there is no face animation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub keyboard: bool,
    #[serde(default)]
    pub ambient: bool,
    #[serde(default = "arms")]
    pub arm_label: String,
    #[serde(default = "breath")]
    pub breath_label: String,
    #[serde(default = "expressions")]
    pub expressions: Vec<Expression>,
    #[serde(default)]
    pub actions: Vec<Button>,
    /// Sliders this model offers; each is the graph signal `ctl.<id>`.
    #[serde(default)]
    pub controls: Vec<Control>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub outputs: Vec<String>,
    #[serde(default)]
    pub pulses: Vec<Pulse>,
}
/// Face landmarks in art coordinates (0..1254).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub eyes: Eyes,
    pub mouth: Mouth,
    /// Color of the closing eyelid, `#rrggbb`.
    pub skin: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Eyes {
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub width: f32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Mouth {
    pub at: [f32; 2],
    pub width: f32,
    /// Smile depth of the lip line.
    pub curve: f32,
}
impl Face {
    fn check(&self) -> Result<()> {
        ensure!(
            [self.eyes.left, self.eyes.right, self.mouth.at]
                .into_iter()
                .all(on_art),
            "Invalid face landmark"
        );
        ensure!(
            (5. ..=250.).contains(&self.eyes.width)
                && (5. ..=250.).contains(&self.mouth.width)
                && (-60. ..=60.).contains(&self.mouth.curve),
            "Invalid face size"
        );
        ensure!(
            self.skin.len() == 7
                && self.skin.starts_with('#')
                && self.skin[1..].bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid skin color"
        );
        Ok(())
    }
}
fn on_art(p: [f32; 2]) -> bool {
    p.iter().all(|x| (0. ..=1254.).contains(x))
}
fn expressions() -> Vec<Expression> {
    Expression::ALL.to_vec()
}
fn arms() -> String {
    "Arms".into()
}
fn breath() -> String {
    "Breathing".into()
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub label: String,
    #[serde(default)]
    pub action: Option<LiveAction>,
    #[serde(default)]
    pub signal: Option<String>,
    #[serde(default)]
    pub duration: f32,
    #[serde(default)]
    pub alternate: bool,
    #[serde(default)]
    pub automatic: bool,
    /// A signal action that stays on until it is triggered again. `duration`
    /// is then only the optional time it takes to fade in or out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub toggle: bool,
}
impl Button {
    /// Whether the action stays on until it is played again.
    pub fn is_switch(&self) -> bool {
        self.toggle
            || matches!(
                self.action,
                Some(LiveAction::LookAtCamera | LiveAction::BurstTyping)
            )
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub id: String,
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pulse {
    pub id: String,
    pub interval: f32,
    pub variation: f32,
    pub rate: f32,
    pub lead: f32,
    pub duration: f32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub input: String,
    #[serde(default)]
    pub kind: NodeKind,
    #[serde(default)]
    pub hz: Rate,
    /// Omitted: 0 for a spring, 1 for a trail, 0.15 for a pendulum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damping: Option<Rate>,
    /// Pendulum only: distance from the pivot to the weight, in the units of `input`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f32>,
    #[serde(default)]
    pub paused: Option<String>,
}
/// What a node returns of the spring that follows its input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    /// The follower itself.
    #[default]
    Spring,
    /// How far the follower is behind: 0 at rest, does not oscillate.
    Trail,
    /// The angle in radians of a weight hanging from a pivot at `input`.
    Pendulum,
}
/// A spring constant: a number, or a formula such as `ctl.stiffness 1.5 *`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Rate {
    Number(f32),
    Formula(String),
}
impl Default for Rate {
    fn default() -> Self {
        Self::Number(0.)
    }
}
impl std::fmt::Display for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number(x) => write!(f, "{x}"),
            Self::Formula(s) => f.write_str(s),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    pub image: String,
    pub shader: String,
    pub parent: Option<String>,
    pub z: i32,
    pub pivot: [f32; 2],
    pub offset: [f32; 2],
    pub scale: f32,
    pub rotation: f32,
    pub opacity: f32,
    pub mask: Option<String>,
    pub clip: Option<String>,
    pub deformers: Vec<Deformer>,
    /// Constants for the layer shader, read as `placement.params`.
    pub params: [f32; 4],
    /// Up to four graph signals, read each frame as `placement.signals`.
    pub signals: Vec<String>,
    /// Output rectangle [x0, y0, x1, y1] in 0..1. Pixels outside are not shaded.
    pub bounds: Option<[f32; 4]>,
    /// Image whose alpha produces the rim-distance field instead of `image`.
    /// Cut-out layers share the whole silhouette so cut edges get no rim light.
    pub rim: Option<String>,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            id: "base".into(),
            image: "avatar.png".into(),
            shader: "sprite".into(),
            parent: None,
            z: 0,
            pivot: [0.5; 2],
            offset: [0.; 2],
            scale: 1.,
            rotation: 0.,
            opacity: 1.,
            mask: None,
            clip: None,
            deformers: vec![],
            params: [0.; 4],
            signals: vec![],
            bounds: None,
            rim: None,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Deformer {
    pub input: String,
    #[serde(default)]
    pub shift: [f32; 2],
    #[serde(default)]
    pub degrees: f32,
    #[serde(default)]
    pub scale: f32,
}

pub fn asset(dir: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.is_empty()
            && Path::new(name)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
        "Invalid asset path {name}"
    );
    let path = dir
        .join(name)
        .canonicalize()
        .with_context(|| format!("Missing {name}"))?;
    ensure!(
        path.starts_with(dir.canonicalize()?) && path.is_file(),
        "Asset outside character folder"
    );
    Ok(path)
}
pub fn read(dir: &Path) -> Result<Manifest> {
    let m: Manifest = serde_json::from_slice(&fs::read(asset(dir, "character.json")?)?)?;
    m.check()?;
    Ok(m)
}
/// What a character reacts to; services stay idle for the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub ambient: bool,
    pub keyboard: bool,
}
impl Manifest {
    pub fn capabilities(&self) -> Capabilities {
        Capabilities {
            ambient: self.ambient,
            keyboard: self.keyboard,
        }
    }
    /// The action with this label or signal.
    pub fn find_action(&self, name: &str) -> Option<usize> {
        self.actions.iter().position(|a| {
            a.label.eq_ignore_ascii_case(name)
                || a.signal
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
        })
    }
    /// Whether anything in the package reads this signal.
    pub fn uses(&self, signal: &str) -> bool {
        let expression = |e: &str| e.split_whitespace().any(|t| t == signal);
        let rate = |r: &Rate| matches!(r, Rate::Formula(f) if expression(f));
        self.nodes.iter().any(|n| {
            expression(&n.input)
                || n.paused.as_deref().is_some_and(expression)
                || rate(&n.hz)
                || n.damping.as_ref().is_some_and(rate)
        }) || self.outputs.iter().any(|o| expression(o))
            || self.layers.iter().any(|l| {
                l.signals.iter().any(|s| s == signal)
                    || l.deformers.iter().any(|d| d.input == signal)
            })
    }
    pub fn check(&self) -> Result<()> {
        ensure!(
            self.controls.len() <= 12
                && self.controls.iter().all(|c| {
                    !c.label.is_empty()
                        && c.min.is_finite()
                        && c.max.is_finite()
                        && c.min < c.max
                        && (c.min..=c.max).contains(&c.default)
                }),
            "Invalid controls"
        );
        ensure!(
            self.version == 2 && !self.name.trim().is_empty(),
            "Unsupported version or missing name"
        );
        ensure!(on_art(self.neck), "Invalid neck");
        if let Some(face) = &self.face {
            face.check()?;
        }
        ensure!(
            (1..=24).contains(&self.layers.len())
                && self.nodes.len() <= 128
                && self.outputs.len() <= 11
                && self.actions.len() <= 32
                && self.pulses.len() <= 16,
            "Invalid package size"
        );
        ensure!(
            self.expressions.contains(&Expression::Neutral),
            "Missing Neutral expression"
        );
        let mut ids = std::collections::HashSet::new();
        for l in &self.layers {
            ensure!(
                l.parent.as_ref().is_none_or(|p| ids.contains(p)),
                "Parent of {} must precede child",
                l.id
            );
            ensure!(
                !l.id.is_empty() && ids.insert(l.id.clone()),
                "Duplicate or empty layer id"
            );
            ensure!(
                (0.01..=10.).contains(&l.scale)
                    && (0.0..=1.).contains(&l.opacity)
                    && l.deformers.len() <= 16
                    && l.signals.len() <= 4
                    && l.params.iter().all(|x| x.is_finite())
                    && l.bounds.is_none_or(|[x0, y0, x1, y1]| {
                        0. <= x0 && x0 < x1 && x1 <= 1. && 0. <= y0 && y0 < y1 && y1 <= 1.
                    }),
                "Invalid layer {}",
                l.id
            );
        }
        for a in &self.actions {
            ensure!(
                a.action.is_some() != a.signal.is_some()
                    && (a.signal.is_none()
                        || (a.toggle && a.duration == 0.)
                        || (0.05..=60.).contains(&a.duration))
                    && (!a.toggle || a.signal.is_some()),
                "Invalid action {}",
                a.label
            );
        }
        for p in &self.pulses {
            ensure!(
                p.interval > p.variation.abs() + p.lead && p.lead >= p.duration && p.duration > 0.,
                "Invalid pulse {}",
                p.id
            );
        }
        Ok(())
    }
}
