// Compile package expressions to indexed operations once, outside the frame loop.
use super::{
    animation::Pose,
    package::{Manifest, Node, NodeKind, Rate},
    spring::Spring,
    uniforms::AvatarUniforms,
};
use anyhow::{bail, ensure, Result};
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Op {
    Num(f32),
    Read(usize),
    Add,
    Sub,
    Mul,
    Sin,
    Min,
    Max,
    Square,
    Select,
}
struct Expr(Vec<Op>);
impl Expr {
    fn compile(s: &str, ids: &HashMap<String, usize>) -> Result<Self> {
        let mut depth = 0i32;
        let mut ops = vec![];
        for word in s.split_whitespace() {
            let (op, n) = match word {
                "+" => (Op::Add, 2),
                "-" => (Op::Sub, 2),
                "*" => (Op::Mul, 2),
                "sin" => (Op::Sin, 1),
                "min" => (Op::Min, 2),
                "max" => (Op::Max, 2),
                "sq" => (Op::Square, 1),
                "?" => (Op::Select, 3),
                _ if ids.contains_key(word) => (Op::Read(ids[word]), 0),
                _ => {
                    let Ok(v) = word.parse::<f32>() else {
                        bail!("Unknown signal {word} in {s}")
                    };
                    ensure!(v.is_finite(), "Invalid number");
                    (Op::Num(v), 0)
                }
            };
            ensure!(
                depth >= n && depth - n < 32 && ops.len() < 128,
                "Invalid expression {s}"
            );
            depth += 1 - n;
            ops.push(op);
        }
        ensure!(depth == 1, "Expected one result in {s}");
        Ok(Self(ops))
    }
    fn eval(&self, v: &[f32]) -> f32 {
        let mut s = [0.; 32];
        let mut i = 0;
        for op in &self.0 {
            match *op {
                Op::Num(x) => {
                    s[i] = x;
                    i += 1
                }
                Op::Read(k) => {
                    s[i] = v[k];
                    i += 1
                }
                Op::Sin => s[i - 1] = s[i - 1].sin(),
                Op::Square => s[i - 1] *= s[i - 1],
                Op::Select => {
                    i -= 2;
                    s[i - 1] = if s[i - 1] > 0. { s[i] } else { s[i + 1] }
                }
                _ => {
                    i -= 1;
                    let (a, b) = (s[i - 1], s[i]);
                    s[i - 1] = match op {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Min => a.min(b),
                        _ => a.max(b),
                    }
                }
            }
        }
        if s[0].is_finite() {
            s[0].clamp(-10000., 10000.)
        } else {
            0.
        }
    }
}
struct Follower {
    index: usize,
    goal: Expr,
    paused: Option<Expr>,
    state: Spring,
    /// False until the first running step after a reset.
    started: bool,
    kind: NodeKind,
    length: f32,
    hz: Constant,
    damping: Constant,
}
/// A spring constant and the range its value is clamped to.
struct Constant(Expr, f32, f32);
impl Constant {
    fn compile(
        rate: &Rate,
        ids: &HashMap<String, usize>,
        number: (f32, f32),
        formula: (f32, f32),
        node: &str,
    ) -> Result<Self> {
        Ok(match rate {
            &Rate::Number(x) => {
                ensure!((number.0..=number.1).contains(&x), "Invalid spring {node}");
                Self(Expr(vec![Op::Num(x)]), x, x)
            }
            Rate::Formula(s) => Self(Expr::compile(s, ids)?, formula.0, formula.1),
        })
    }
    fn eval(&self, v: &[f32]) -> f32 {
        self.0.eval(v).clamp(self.1, self.2)
    }
}
impl Follower {
    /// Compiles everything that may name a signal, once all ids exist.
    fn compile(&mut self, spec: &Node, ids: &HashMap<String, usize>) -> Result<()> {
        let id = &spec.id;
        // A formula never reaches 0 Hz: a slider must not switch the spring off.
        // Without a spring a trail or pendulum would always be 0.
        let lowest = if spec.kind == NodeKind::Spring {
            0.
        } else {
            0.05
        };
        self.hz = Constant::compile(&spec.hz, ids, (lowest, 8.), (0.05, 8.), id)?;
        let (default, number, formula) = match spec.kind {
            NodeKind::Spring => (0., (0., 2.), (0., 2.)),
            NodeKind::Trail => (1., (1., 2.), (1., 2.)),
            NodeKind::Pendulum => (0.15, (0.01, 2.), (0.01, 2.)),
        };
        let damping = spec.damping.clone().unwrap_or(Rate::Number(default));
        self.damping = Constant::compile(&damping, ids, number, formula, id)?;
        self.length = match (spec.kind, spec.length) {
            (NodeKind::Pendulum, Some(l)) if (1.0..=2000.).contains(&l) => l,
            (NodeKind::Spring | NodeKind::Trail, None) => 0.,
            _ => bail!("Only a pendulum has a length, 1 to 2000: {id}"),
        };
        self.goal = Expr::compile(&spec.input, ids)?;
        self.paused = spec
            .paused
            .as_ref()
            .map(|s| Expr::compile(s, ids))
            .transpose()?;
        Ok(())
    }
    fn step(&mut self, v: &[f32], running: bool, h: f32) -> f32 {
        let goal = self.goal.eval(v);
        if !running {
            self.state = Spring::default();
            self.started = false;
            return self.paused.as_ref().map_or(0., |e| e.eval(v));
        }
        let hz = self.hz.eval(v);
        if hz == 0. {
            return goal;
        }
        // A trail or pendulum starts at rest instead of catching up from 0.
        if !self.started && self.kind != NodeKind::Spring {
            self.state.x = goal;
        }
        self.started = true;
        let x = self.state.follow(goal, hz, self.damping.eval(v), h);
        match self.kind {
            NodeKind::Spring => x,
            NodeKind::Trail => x - goal,
            // The follower's offset obeys the equation of a pendulum driven by
            // the acceleration of its pivot; atan keeps the angle within a quarter turn.
            NodeKind::Pendulum => ((x - goal) / self.length).atan(),
        }
    }
}
#[derive(Default)]
struct Event {
    index: usize,
    side: usize,
    time: f32,
    /// Toggle actions: the wanted state and how far the fade has got.
    on: bool,
    level: f32,
}
pub struct Graph {
    ids: HashMap<String, usize>,
    values: Vec<f32>,
    nodes: Vec<Follower>,
    outputs: Vec<Expr>,
    pulses: Vec<Event>,
    actions: Vec<Option<Event>>,
}
const BASE: [&str; 17] = [
    "time", "head", "nod", "eyes", "contact", "blink", "mouth", "breath", "arms", "left", "right",
    "wink", "autoArms", "running", "yaw", "brow", "form",
];
impl Graph {
    pub fn compile(m: &Manifest) -> Result<Self> {
        let mut ids = HashMap::new();
        let mut values = vec![];
        fn add(
            ids: &mut HashMap<String, usize>,
            values: &mut Vec<f32>,
            name: &str,
            x: f32,
        ) -> Result<usize> {
            let i = values.len();
            ensure!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
                    && ids.insert(name.into(), i).is_none(),
                "Invalid or duplicate signal {name}"
            );
            values.push(x);
            Ok(i)
        }
        for k in BASE {
            add(&mut ids, &mut values, k, 0.)?;
        }
        for c in &m.controls {
            add(&mut ids, &mut values, &format!("ctl.{}", c.id), c.default)?;
        }
        let mut event = |k: &str| -> Result<Event> {
            let index = add(&mut ids, &mut values, k, 0.)?;
            for part in ["left", "right"] {
                add(&mut ids, &mut values, &format!("{k}.{part}"), 0.)?;
            }
            Ok(Event {
                index,
                ..Default::default()
            })
        };
        let mut actions = vec![];
        for a in &m.actions {
            actions.push(a.signal.as_deref().map(&mut event).transpose()?);
        }
        let mut pulses = vec![];
        for p in &m.pulses {
            pulses.push(event(&p.id)?);
        }
        let mut nodes = vec![];
        for node in &m.nodes {
            let index = add(&mut ids, &mut values, &node.id, 0.)?;
            add(&mut ids, &mut values, &format!("{}.v", node.id), 0.)?;
            nodes.push(Follower {
                index,
                goal: Expr(vec![]),
                paused: None,
                state: Spring::default(),
                started: false,
                kind: node.kind,
                length: 0.,
                hz: Constant(Expr(vec![]), 0., 0.),
                damping: Constant(Expr(vec![]), 0., 0.),
            });
        }
        for (n, spec) in nodes.iter_mut().zip(&m.nodes) {
            n.compile(spec, &ids)?;
        }
        let outputs = m
            .outputs
            .iter()
            .map(|s| Expr::compile(s, &ids))
            .collect::<Result<_>>()?;
        Ok(Self {
            ids,
            values,
            nodes,
            outputs,
            pulses,
            actions,
        })
    }
    pub fn index(&self, id: &str) -> Result<usize> {
        self.ids
            .get(id)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("Unknown layer input {id}"))
    }
    /// Sets a slider of the package, clamped to the range it declares.
    pub fn set_control(&mut self, m: &Manifest, id: &str, value: f32) {
        let Some(c) = m.controls.iter().find(|c| c.id == id) else {
            return;
        };
        if let Ok(i) = self.index(&format!("ctl.{id}")) {
            self.values[i] = value.clamp(c.min, c.max);
        }
    }
    pub fn value(&self, i: usize) -> f32 {
        self.values[i]
    }
    pub fn trigger(&mut self, m: &Manifest, i: usize) {
        if let Some(Some(e)) = self.actions.get_mut(i) {
            if m.actions[i].toggle {
                e.on = !e.on;
                if e.on && m.actions[i].alternate {
                    e.side = 1 - e.side;
                }
            } else if e.time <= 0. {
                e.time = m.actions[i].duration;
                if m.actions[i].alternate {
                    e.side = 1 - e.side;
                }
            }
        }
    }
    /// Bit `i` is set while toggle action `i` is switched on.
    pub fn toggled(&self) -> u32 {
        self.actions
            .iter()
            .enumerate()
            .filter(|(_, e)| e.as_ref().is_some_and(|e| e.on))
            .fold(0, |mask, (i, _)| mask | 1 << i)
    }
    pub fn apply(
        &mut self,
        m: &Manifest,
        u: &mut AvatarUniforms,
        p: Pose,
        dt: f32,
        running: bool,
        auto: bool,
    ) {
        let v = &mut self.values;
        v[1..17].copy_from_slice(&[
            p.head,
            p.nod,
            p.eyes,
            p.contact,
            p.blink,
            p.mouth,
            p.hood,
            p.arms,
            p.taps[0],
            p.taps[1],
            p.wink as u8 as f32,
            auto as u8 as f32,
            running as u8 as f32,
            p.yaw,
            p.brow,
            p.form,
        ]);
        if self.nodes.is_empty()
            && self.pulses.is_empty()
            && self.actions.iter().all(Option::is_none)
        {
            v[0] = if running {
                v[0] + dt.clamp(0., 0.06)
            } else {
                0.
            };
        } else {
            let mut left = dt.clamp(0., 0.06);
            loop {
                let h = left.min(1. / 180.);
                left -= h;
                if running {
                    v[0] += h;
                } else {
                    v[0] = 0.;
                }
                for (slot, a) in self.actions.iter_mut().zip(&m.actions) {
                    if let Some(e) = slot {
                        let value = if a.toggle {
                            // Stays switched on through a pause and fades back in.
                            let fade = if a.duration > 0. { a.duration } else { 0.5 };
                            let step = h / fade;
                            e.level = if !running {
                                0.
                            } else if e.on {
                                (e.level + step).min(1.)
                            } else {
                                (e.level - step).max(0.)
                            };
                            (std::f32::consts::FRAC_PI_2 * e.level).sin().powi(2)
                        } else {
                            e.time = if running { (e.time - h).max(0.) } else { 0. };
                            (std::f32::consts::PI * e.time / a.duration).sin().powi(2)
                        };
                        v[e.index..e.index + 3].fill(0.);
                        v[e.index] = value;
                        v[e.index + 1 + e.side] = value;
                    }
                }
                for (e, pulse) in self.pulses.iter_mut().zip(&m.pulses) {
                    if !running {
                        e.time = 0.;
                        e.side = 0;
                    } else if v[0] >= e.time {
                        e.side = 1 - e.side;
                        e.time =
                            v[0] + pulse.interval + pulse.variation * (v[0] * pulse.rate).sin();
                    }
                    let val = (running
                        && (0.0..pulse.duration).contains(&(v[0] - e.time + pulse.lead)))
                        as u8 as f32;
                    v[e.index..e.index + 3].fill(0.);
                    v[e.index] = val;
                    v[e.index + 1 + e.side] = val;
                }
                for n in &mut self.nodes {
                    let x = n.step(v, running, h);
                    v[n.index] = x;
                    v[n.index + 1] = n.state.v;
                }
                if left <= 0. || !running {
                    break;
                }
            }
        }
        for (i, expr) in self.outputs.iter().enumerate() {
            let x = expr.eval(v);
            if i < 8 {
                u.secondary[i / 4][i % 4] = x
            } else {
                u.extra[i - 7] = x
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{package, uniforms::RigParams};
    fn setup(name: &str) -> (Manifest, Graph, AvatarUniforms) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../character")
            .join(name);
        let mut m = package::read(&dir).unwrap();
        m.name = "Copy".into();
        let g = Graph::compile(&m).unwrap();
        let u = AvatarUniforms::from_state(Pose::default(), &RigParams::new(&m), &[0.; 19]);
        (m, g, u)
    }
    #[test]
    fn spring_lag_and_settling() {
        for fps in [30, 60] {
            let (m, mut g, mut u) = setup("starlight");
            let p = Pose {
                nod: 1.,
                ..Default::default()
            };
            let mut peak = 0_f32;
            let i = g.index("verticalL").unwrap();
            for _ in 0..3 * fps {
                g.apply(&m, &mut u, p, 1. / fps as f32, true, false);
                peak = peak.max(g.value(i));
            }
            assert!(peak > 11. && (g.value(i) - 10.).abs() < 0.3);
            g.apply(&m, &mut u, Pose::default(), 0.016, false, false);
            assert_eq!(u.secondary, [[0.; 4]; 2]);
            assert_eq!(u.extra[1..], [0.; 3]);
            let p = Pose {
                head: 1.,
                ..Default::default()
            };
            g.apply(&m, &mut u, p, 0.033, true, true);
            assert!(u.secondary[0][1] < u.secondary[0][0]);
            for _ in 0..90 {
                g.apply(&m, &mut u, p, 0.033, true, true);
            }
            assert!((u.secondary[0][1] - 1.).abs() < 0.25);
        }
    }
    /// One node on `yaw`, run with the slider `ctl.k`; returns its value per frame.
    fn run(node: &str, k: f32, yaw: impl Fn(f32) -> f32, fps: u32) -> Vec<f32> {
        let (mut m, _, mut u) = setup("hoodie");
        m.controls =
            vec![
                serde_json::from_str(r#"{"id":"k","label":"K","min":0,"max":4,"default":1}"#)
                    .unwrap(),
            ];
        m.nodes = vec![serde_json::from_str(node).unwrap()];
        m.check().unwrap();
        let mut g = Graph::compile(&m).unwrap();
        g.set_control(&m, "k", k);
        let i = g.index("n").unwrap();
        (0..4 * fps)
            .map(|frame| {
                let p = Pose {
                    yaw: yaw(frame as f32 / fps as f32),
                    ..Default::default()
                };
                g.apply(&m, &mut u, p, 1. / fps as f32, true, false);
                g.value(i)
            })
            .collect()
    }
    fn ramp(t: f32) -> f32 {
        t.min(0.5)
    }
    #[test]
    fn trail_stays_behind_without_overshoot() {
        let node = r#"{"id":"n","input":"yaw","kind":"trail","hz":"ctl.k"}"#;
        let slow = run(node, 0.6, ramp, 60);
        let fast = run(node, 3., ramp, 60);
        let worst = |v: &[f32]| v.iter().copied().fold(0., f32::min);
        assert!(slow.iter().chain(&fast).all(|&x| x <= 1e-3));
        assert!(worst(&slow) < 2. * worst(&fast));
        assert!(slow.last().unwrap().abs() < 1e-2);
        // A slider at 0 stays a very slow spring instead of switching it off.
        assert!(run(node, 0., ramp, 60).iter().all(|x| x.is_finite()));
    }
    #[test]
    fn pendulum_hangs_swings_through_and_starts_at_rest() {
        let node = r#"{"id":"n","input":"yaw 100 *","kind":"pendulum","hz":1.5,"damping":0.1,"length":50}"#;
        assert!(run(node, 1., |_| 0.8, 60).iter().all(|&x| x == 0.));
        for fps in [30, 60] {
            let swing = run(node, 1., ramp, fps);
            let quarter = std::f32::consts::FRAC_PI_2;
            assert!(swing.iter().all(|x| x.abs() < quarter));
            assert!(swing.iter().any(|&x| x < -0.1) && swing.iter().any(|&x| x > 0.1));
        }
    }
    #[test]
    fn reject_invalid_nodes() {
        let (mut m, _, _) = setup("hoodie");
        for node in [
            r#"{"id":"n","input":"yaw","kind":"pendulum","hz":1}"#,
            r#"{"id":"n","input":"yaw","hz":1,"length":5}"#,
            r#"{"id":"n","input":"yaw","kind":"trail","hz":1,"damping":0.5}"#,
            r#"{"id":"n","input":"yaw","hz":9}"#,
            r#"{"id":"n","input":"yaw","kind":"trail"}"#,
            r#"{"id":"n","input":"yaw","hz":"unknown 2 *"}"#,
        ] {
            m.nodes = vec![serde_json::from_str(node).unwrap()];
            assert!(Graph::compile(&m).is_err(), "{node}");
        }
    }
    #[test]
    fn signal_gestures_alternate_and_ignore_taps() {
        let (mut m, _, mut u) = setup("panda");
        assert!(!m.keyboard && !m.ambient);
        m.actions[3].toggle = false;
        m.actions[3].alternate = true;
        m.actions[3].duration = 3.2;
        let mut g = Graph::compile(&m).unwrap();
        let signal = g.index("dance").unwrap();
        for side in [1, 0] {
            g.trigger(&m, 3);
            for frame in 0..210 {
                let p = Pose {
                    taps: [1.; 2],
                    ..Default::default()
                };
                g.apply(&m, &mut u, p, 1. / 60., true, true);
                if frame == 95 {
                    assert!(g.value(signal + 1 + side) > 0.9);
                    assert!(g.value(signal + 2 - side) == 0.);
                }
            }
        }
    }
    #[test]
    fn toggle_actions_hold_until_triggered_again() {
        let (mut m, _, mut u) = setup("panda");
        m.actions[3].duration = 0.;
        m.check().unwrap();
        let mut g = Graph::compile(&m).unwrap();
        let dance = g.index("dance").unwrap();
        let mut run = |g: &mut Graph, frames| {
            for _ in 0..frames {
                g.apply(&m, &mut u, Pose::default(), 1. / 60., true, true);
            }
            g.value(dance)
        };
        g.trigger(&m, 3);
        assert_eq!(g.toggled(), 1 << 3);
        assert!(run(&mut g, 600) > 0.999);
        g.trigger(&m, 3);
        assert_eq!(g.toggled(), 0);
        assert!(run(&mut g, 60) < 0.001);
    }
    #[test]
    fn reject_invalid_packages() {
        let (mut m, _, _) = setup("hoodie");
        for expr in ["unknown", "sin", "2 +", "1 2", "NaN", ""] {
            m.outputs = vec![expr.to_owned()];
            assert!(Graph::compile(&m).is_err());
        }
        m.layers[0].parent = Some(m.layers[0].id.clone());
        assert!(m.check().is_err());
        assert!(package::asset(std::path::Path::new("character"), "../Cargo.toml").is_err());
    }
}
