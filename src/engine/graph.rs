// Compile package expressions to indexed operations once, outside the frame loop.
use super::{animation::Pose, package::Manifest, renderer::AvatarUniforms, spring::Spring};
use anyhow::{bail, ensure, Result};
use serde_json::Value;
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
    hz: f32,
    damping: f32,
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
    pub fn compile(m: &Manifest, rig: &Value) -> Result<Self> {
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
        if let Some(params) = rig["physics"].as_object() {
            for (k, v) in params {
                add(
                    &mut ids,
                    &mut values,
                    &format!("param.{k}"),
                    v.as_f64().unwrap_or(1.).clamp(0., 2.) as f32,
                )?;
            }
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
            ensure!(
                (0.0..=8.).contains(&node.hz) && (0.0..=2.).contains(&node.damping),
                "Invalid spring {}",
                node.id
            );
            let index = add(&mut ids, &mut values, &node.id, 0.)?;
            add(&mut ids, &mut values, &format!("{}.v", node.id), 0.)?;
            nodes.push(Follower {
                index,
                goal: Expr(vec![]),
                paused: None,
                state: Spring::default(),
                hz: node.hz,
                damping: node.damping,
            });
        }
        for (n, spec) in nodes.iter_mut().zip(&m.nodes) {
            n.goal = Expr::compile(&spec.input, &ids)?;
            n.paused = spec
                .paused
                .as_ref()
                .map(|s| Expr::compile(s, &ids))
                .transpose()?;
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
                    let goal = n.goal.eval(v);
                    let x = if !running {
                        n.state = Spring::default();
                        n.paused.as_ref().map_or(0., |e| e.eval(v))
                    } else if n.hz == 0. {
                        goal
                    } else {
                        n.state.follow(goal, n.hz, n.damping, h)
                    };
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
    use crate::{
        engine::{package, renderer::RigParams},
        models,
    };
    fn setup(name: &str) -> (Manifest, Graph, AvatarUniforms) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("character")
            .join(name);
        let mut m = package::read(&dir).unwrap();
        m.name = "Copy".into();
        let r = models::read(&dir).unwrap();
        let g = Graph::compile(&m, &r).unwrap();
        (
            m,
            g,
            AvatarUniforms::from_state(Pose::default(), &RigParams::from_value(&r), &[0.; 19]),
        )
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
    #[test]
    fn signal_gestures_alternate_and_ignore_taps() {
        let (mut m, _, mut u) = setup("panda");
        assert!(!m.keyboard && !m.ambient);
        m.actions[3].toggle = false;
        m.actions[3].alternate = true;
        m.actions[3].duration = 3.2;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("character/panda");
        let mut g = Graph::compile(&m, &models::read(&dir).unwrap()).unwrap();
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
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("character/panda");
        let mut g = Graph::compile(&m, &models::read(&dir).unwrap()).unwrap();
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
            assert!(Graph::compile(&m, &Value::Null).is_err());
        }
        m.layers[0].parent = Some(m.layers[0].id.clone());
        assert!(m.check().is_err());
        assert!(package::asset(std::path::Path::new("character"), "../Cargo.toml").is_err());
    }
}
