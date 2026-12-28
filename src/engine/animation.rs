use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Priority levels from lowest to highest.
/// Higher priorities override lower ones independently per motion channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Idle = 0,
    Keyboard = 1,
    Speech = 2,
    Expression = 3,
    Manual = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Expression {
    Neutral,
    Happy,
    Laugh,
    Wow,
    Smirk,
    Tired,
    Focused,
}

impl Expression {
    pub const ALL: &'static [Expression] = &[
        Expression::Neutral,
        Expression::Happy,
        Expression::Laugh,
        Expression::Wow,
        Expression::Smirk,
        Expression::Tired,
        Expression::Focused,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Expression::Neutral => "Neutral",
            Expression::Happy => "Happy",
            Expression::Laugh => "Laugh",
            Expression::Wow => "Wow",
            Expression::Smirk => "Smirk",
            Expression::Tired => "Tired",
            Expression::Focused => "Focused",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LiveAction {
    LookAtCamera,
    Wink,
    NodYes,
    BurstTyping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypingMode {
    Demo,
    Keys,
    Off,
}

/// Pre-parsed animation settings (Copy, stack-only — zero per-frame JSON lookups or allocations).
#[derive(Debug, Clone, Copy)]
pub struct AnimSettings {
    pub running: bool,
    pub typing: TypingMode,
    pub accepts_typing: bool,
    pub mic_active: bool,
    pub head: f32,
    pub nod: f32,
    pub eyes: f32,
    pub contact: f32,
    pub blink: f32,
    pub mouth: f32,
    pub hood: f32,
    pub arms: f32,
    /// Head turned away from the camera, -1..1.
    pub yaw: f32,
    pub auto_yaw: bool,
    /// Eyebrows: -1 frown .. 1 raised.
    pub brow: f32,
    pub auto_brow: bool,
    pub auto_head: bool,
    pub auto_nod: bool,
    pub auto_eyes: bool,
    pub auto_contact: bool,
    pub auto_blink: bool,
    pub auto_mouth: bool,
    pub auto_hood: bool,
    pub auto_arms: bool,
}

impl AnimSettings {
    pub fn from_value(v: &Value) -> Self {
        let f = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32 / 100.0;
        let b = |k: &str| v[k].as_bool().unwrap_or(true);
        let typing = match v["typing"].as_str().unwrap_or("demo") {
            "keys" => TypingMode::Keys,
            "off" => TypingMode::Off,
            _ => TypingMode::Demo,
        };
        Self {
            running: b("running"),
            typing,
            accepts_typing: true,
            mic_active: match v["audioSource"].as_str() {
                Some("obs") => !v["mic"].as_str().unwrap_or("").is_empty(),
                Some("mic") => true,
                _ => false,
            },
            head: f("head"),
            nod: f("nod"),
            eyes: f("eyes"),
            contact: f("contact"),
            blink: f("blink"),
            mouth: f("mouth"),
            hood: f("hood"),
            arms: f("arms"),
            yaw: f("yaw"),
            auto_yaw: b("autoyaw"),
            brow: f("brow"),
            auto_brow: b("autobrow"),
            auto_head: b("autohead"),
            auto_nod: b("autonod"),
            auto_eyes: b("autoeyes"),
            auto_contact: b("autocontact"),
            auto_blink: b("autoblink"),
            auto_mouth: b("automouth"),
            auto_hood: b("autohood"),
            auto_arms: b("autoarms"),
        }
    }
}

/// Final resolved pose sent to the GPU shader (and optionally mirrored to OBS).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pose {
    pub head: f32,
    pub nod: f32,
    pub eyes: f32,
    pub contact: f32,
    pub blink: f32,
    pub mouth: f32,
    pub hood: f32,
    pub arms: f32,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub brow: f32,
    /// Lip shape: -1 round .. 1 wide. Set from the microphone analysis.
    #[serde(default)]
    pub form: f32,
    pub taps: [f32; 2],
    #[serde(default)]
    pub wink: bool,
}

#[derive(Debug, Clone, Copy)]
struct OverrideVal {
    priority: Priority,
    value: f32,
}

#[derive(Default)]
struct ChannelResolver {
    best: Option<OverrideVal>,
}

impl ChannelResolver {
    fn offer(&mut self, priority: Priority, value: f32) {
        if self.best.is_none_or(|b| priority >= b.priority) {
            self.best = Some(OverrideVal { priority, value });
        }
    }
    fn resolve(&self, fallback: f32) -> f32 {
        self.best.map_or(fallback, |b| b.value)
    }
}

/// Deterministic PRNG (xorshift32) so tests and runtime need no extra crate.
struct Rng(u32);
impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32) / (u32::MAX as f32)
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }
}

pub struct AnimationEngine {
    rng: Rng,
    t: f32,
    blink_at: f32,
    next_pose: f32,
    next_look: f32,
    yaw: f32,
    pitch: f32,
    look: f32,
    contact: f32,
    target_x: f32,
    target_y: f32,
    target_look: f32,
    demo_typing: bool,
    mode_end: f32,
    speaking: bool,
    speech_start: f32,
    speech_end: f32,
    strokes: [f32; 2],
    velocity: [f32; 2],
    next_stroke: f32,
    hand: usize,
    mouth_pose: f32,

    // Live control deck state
    pub expression: Expression,
    pub look_at_camera_hold: bool,
    pub look_at_camera_toggle: bool,
    pub burst_typing_hold: bool,
    wink_timer: f32,
    nod_timer: f32,
}

impl Default for AnimationEngine {
    fn default() -> Self {
        Self {
            rng: Rng::new(0x5EED_CAFE),
            t: 0.0,
            blink_at: 1.6,
            next_pose: 0.0,
            next_look: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            look: 0.0,
            contact: 0.0,
            target_x: 0.0,
            target_y: 0.0,
            target_look: 0.0,
            demo_typing: false,
            mode_end: 2.2,
            speaking: true,
            speech_start: 0.0,
            speech_end: 2.6,
            strokes: [0.0; 2],
            velocity: [0.0; 2],
            next_stroke: 0.0,
            hand: 0,
            mouth_pose: 0.0,
            expression: Expression::Neutral,
            look_at_camera_hold: false,
            look_at_camera_toggle: false,
            burst_typing_hold: false,
            wink_timer: 0.0,
            nod_timer: 0.0,
        }
    }
}

/// Seconds a wink takes.
const WINK: f32 = 0.75;

impl AnimationEngine {
    pub fn trigger(&mut self, action: LiveAction) {
        match action {
            LiveAction::LookAtCamera => self.look_at_camera_toggle = !self.look_at_camera_toggle,
            LiveAction::Wink => self.wink_timer = WINK,
            LiveAction::NodYes => self.nod_timer = 0.9,
            LiveAction::BurstTyping => self.burst_typing_hold = !self.burst_typing_hold,
        }
    }

    pub fn set_expression(&mut self, expr: Expression) {
        self.expression = expr;
    }

    pub fn step(
        &mut self,
        dt: f32,
        cfg: &AnimSettings,
        typing_active: bool,
        mouth_goal: f32,
    ) -> Pose {
        let dt = dt.clamp(0.0, 0.06);
        let running = cfg.running;
        let mic_active = cfg.mic_active;

        if running {
            self.t += dt;
            if self.wink_timer > 0.0 {
                self.wink_timer = (self.wink_timer - dt).max(0.0);
            }
            if self.nod_timer > 0.0 {
                self.nod_timer = (self.nod_timer - dt).max(0.0);
            }
            if cfg.accepts_typing && self.t > self.mode_end {
                self.demo_typing = !self.demo_typing;
                self.mode_end = self.t
                    + if self.demo_typing {
                        self.rng.range(1.4, 4.2)
                    } else {
                        self.rng.range(2.0, 5.0)
                    };
                self.next_pose = self.t;
            }
        }

        let keyboard_typing = cfg.accepts_typing
            && match cfg.typing {
                TypingMode::Keys => typing_active,
                TypingMode::Off => false,
                TypingMode::Demo => self.demo_typing,
            };
        let effective_typing = keyboard_typing || (cfg.accepts_typing && self.burst_typing_hold);
        if !cfg.accepts_typing {
            // Discard residual keystrokes and a laptop pose when changing characters.
            self.strokes = [0.; 2];
            self.velocity = [0.; 2];
            if self.target_y > 0.4 {
                self.next_pose = self.t - dt;
            }
        }

        if running {
            if self.t > self.next_pose {
                self.target_x = self.rng.range(-0.9, 0.9);
                self.target_y = if effective_typing {
                    0.86
                } else {
                    self.rng.range(-0.72, 0.4)
                };
                self.next_pose = self.t + self.rng.range(1.3, 4.6);
            }
            if self.t > self.next_look {
                self.target_look = self.rng.range(-1.0, 1.0);
                self.next_look = self.t + self.rng.range(0.45, 2.8);
            }
            let pitch_goal = if effective_typing {
                0.86
            } else {
                self.target_y
            };
            self.yaw += (self.target_x - self.yaw) * (1.0 - (-dt * 3.0).exp());
            self.pitch += (pitch_goal - self.pitch) * (1.0 - (-dt * 4.0).exp());
            self.look += (self.target_look - self.look) * (1.0 - (-dt * 19.0).exp());
            if self.t > self.blink_at + 0.22 {
                self.blink_at = self.t + self.rng.range(2.0, 6.0);
            }
            if self.t > self.speech_end {
                self.speaking = !self.speaking;
                self.speech_start = self.t;
                self.speech_end = self.t
                    + if self.speaking {
                        self.rng.range(0.75, 3.8)
                    } else {
                        self.rng.range(0.38, 2.4)
                    };
            }

            // Typing spring integration per hand
            if effective_typing && self.t >= self.next_stroke {
                if self.rng.next_f32() < 0.78 {
                    self.hand = 1 - self.hand;
                }
                self.velocity[self.hand] = self.rng.range(38.0, 59.0);
                let pause = if self.burst_typing_hold {
                    self.rng.range(0.05, 0.11)
                } else {
                    self.rng.range(0.09, 0.19) + if self.rng.next_f32() < 0.13 { 0.2 } else { 0.0 }
                };
                self.next_stroke = self.t + pause;
            }
            for i in 0..2 {
                let mut left = dt;
                while left > 0.0 {
                    let s = left.min(0.006);
                    self.velocity[i] -= (1450.0 * self.strokes[i] + 41.0 * self.velocity[i]) * s;
                    self.strokes[i] += self.velocity[i] * s;
                    left -= s;
                }
            }
        }

        // Smooth voice lip-sync envelope
        let mouth_rate = if mouth_goal > self.mouth_pose {
            36.0
        } else {
            17.0
        };
        self.mouth_pose += (mouth_goal - self.mouth_pose) * (1.0 - (-dt * mouth_rate).exp());

        let idle_blink = (1.36 - (self.t - self.blink_at - 0.105).abs() * 13.0).clamp(0.0, 1.0);
        let idle_hood = 0.75 * (self.t * 1.52).sin() + 0.25 * (self.t * 2.35).sin();
        let sim_mouth = if self.speaking {
            let env = ((self.t - self.speech_start) * 7.0)
                .min((self.speech_end - self.t) * 7.0)
                .clamp(0.0, 1.0);
            env * (0.42 + 0.36 * (24.0 * self.t).sin() + 0.21 * (39.0 * self.t).sin()).max(0.0)
        } else {
            0.0
        };

        // Per-channel priority stack
        let mut head = ChannelResolver::default();
        let mut nod = ChannelResolver::default();
        let mut eyes = ChannelResolver::default();
        let mut contact = ChannelResolver::default();
        let mut blink = ChannelResolver::default();
        let mut mouth = ChannelResolver::default();
        let mut hood = ChannelResolver::default();
        let mut arms = ChannelResolver::default();

        // Priority 0: Idle
        head.offer(Priority::Idle, self.yaw);
        nod.offer(Priority::Idle, self.pitch - 0.13 * sim_mouth);
        eyes.offer(Priority::Idle, self.look);
        contact.offer(Priority::Idle, 0.0);
        blink.offer(Priority::Idle, idle_blink);
        mouth.offer(Priority::Idle, sim_mouth);
        hood.offer(Priority::Idle, idle_hood);
        arms.offer(Priority::Idle, self.strokes[1] - self.strokes[0]);

        // Priority 1: Keyboard activity
        if keyboard_typing && cfg.typing == TypingMode::Keys {
            nod.offer(Priority::Keyboard, self.pitch.max(0.65));
            arms.offer(Priority::Keyboard, self.strokes[1] - self.strokes[0]);
        }

        // Priority 2: Speech reaction (when mic is active)
        if mic_active {
            mouth.offer(Priority::Speech, self.mouth_pose);
            nod.offer(Priority::Speech, self.pitch - 0.13 * self.mouth_pose);
        }

        // Priority 3: Expression
        match self.expression {
            Expression::Neutral => {}
            Expression::Happy => {
                hood.offer(Priority::Expression, idle_hood * 1.15 + 0.25);
                blink.offer(Priority::Expression, idle_blink.max(0.14));
                contact.offer(Priority::Expression, 0.6);
            }
            Expression::Laugh => {
                let bounce = (self.t * 11.0).sin().abs();
                hood.offer(Priority::Expression, 0.4 + 0.55 * bounce);
                nod.offer(Priority::Expression, -0.35 + 0.35 * bounce);
                blink.offer(Priority::Expression, 0.72);
                mouth.offer(Priority::Expression, 0.7 + 0.28 * bounce);
            }
            Expression::Wow => {
                nod.offer(Priority::Expression, -0.45);
                eyes.offer(Priority::Expression, 0.0);
                contact.offer(Priority::Expression, 1.0);
                blink.offer(Priority::Expression, 0.0);
                mouth.offer(Priority::Expression, mouth_goal.max(0.62));
            }
            Expression::Smirk => {
                head.offer(Priority::Expression, 0.32);
                eyes.offer(Priority::Expression, -0.25);
                contact.offer(Priority::Expression, 0.8);
                blink.offer(Priority::Expression, idle_blink.max(0.18));
            }
            Expression::Tired => {
                nod.offer(Priority::Expression, 0.45);
                blink.offer(Priority::Expression, idle_blink.max(0.45));
                hood.offer(Priority::Expression, idle_hood * 0.65 - 0.3);
            }
            Expression::Focused => {
                nod.offer(Priority::Expression, 0.72);
                eyes.offer(Priority::Expression, 0.0);
                contact.offer(Priority::Expression, 0.0);
            }
        }

        // Priority 4: Manual actions & manual slider overrides
        if self.look_at_camera_hold || self.look_at_camera_toggle {
            head.offer(Priority::Manual, 0.0);
            nod.offer(Priority::Manual, -0.08);
            eyes.offer(Priority::Manual, 0.0);
            contact.offer(Priority::Manual, 1.0);
        }
        if self.wink_timer > 0.0 {
            let p = ((WINK - self.wink_timer) / WINK).clamp(0.0, 1.0);
            // Close quickly, hold, open again.
            let env = ((p * std::f32::consts::PI).sin() * 2.2).min(1.0);
            blink.offer(Priority::Manual, env);
            head.offer(Priority::Manual, 0.22 * env);
        }
        if self.nod_timer > 0.0 {
            let p = ((0.9 - self.nod_timer) / 0.9).clamp(0.0, 1.0);
            let wave = (p * std::f32::consts::PI * 3.0).sin() * (1.0 - p * 0.4);
            nod.offer(Priority::Manual, wave * 0.75);
        }
        if !running || !cfg.auto_head {
            head.offer(Priority::Manual, cfg.head);
        }
        if !running || !cfg.auto_nod {
            nod.offer(Priority::Manual, cfg.nod);
        }
        if !running || !cfg.auto_eyes {
            eyes.offer(Priority::Manual, cfg.eyes);
        }
        if !running || !cfg.auto_contact {
            contact.offer(Priority::Manual, cfg.contact);
        }
        if !running || !cfg.auto_blink {
            blink.offer(Priority::Manual, cfg.blink);
        }
        if !running || !cfg.auto_mouth {
            mouth.offer(Priority::Manual, cfg.mouth);
        }
        if !running || !cfg.auto_hood {
            hood.offer(Priority::Manual, cfg.hood);
        }
        if !running || !cfg.auto_arms {
            arms.offer(Priority::Manual, cfg.arms);
        }

        let target_contact = contact.resolve(0.0);
        self.contact += (target_contact - self.contact) * (1.0 - (-dt * 12.0).exp());
        let final_arms = arms.resolve(0.0);
        let taps = if running && cfg.auto_arms {
            self.strokes
        } else {
            [(-final_arms).max(0.0), final_arms.max(0.0)]
        };

        let looking = self.look_at_camera_hold || self.look_at_camera_toggle;
        Pose {
            form: 0.0,
            head: head.resolve(0.0),
            // The brows follow the expression, lift a little with speech and dip with a blink.
            brow: if cfg.auto_brow {
                let mood = match self.expression {
                    Expression::Neutral => 0.0,
                    Expression::Happy => 0.45,
                    Expression::Laugh => 0.6,
                    Expression::Wow => 1.0,
                    Expression::Smirk => 0.3,
                    Expression::Tired => -0.25,
                    Expression::Focused => -0.8,
                };
                let speech = if mic_active { 0.35 * self.mouth_pose } else { 0.0 };
                let attentive = if looking { 0.35 } else { 0.0 };
                (mood + speech + attentive - 0.2 * blink.resolve(0.0)).clamp(-1.0, 1.0)
            } else {
                cfg.brow
            },
            // Slow idle turn; the slider takes over when Auto is off.
            yaw: if running && cfg.auto_yaw && !looking {
                0.35 * (self.t * 0.23).sin() + 0.2 * (self.t * 0.11).sin()
            } else if cfg.auto_yaw {
                0.0
            } else {
                cfg.yaw
            },
            nod: nod.resolve(0.0),
            eyes: eyes.resolve(0.0),
            contact: if running
                && cfg.auto_contact
                && !self.look_at_camera_hold
                && !self.look_at_camera_toggle
            {
                self.contact
            } else {
                target_contact
            },
            blink: blink.resolve(0.0),
            mouth: mouth.resolve(0.0),
            hood: hood.resolve(0.0),
            arms: final_arms,
            taps,
            wink: self.wink_timer > 0.0 && running && cfg.auto_blink,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults;

    #[test]
    fn panda_ignores_keyboard_demo_and_burst() {
        let mut eng = AnimationEngine::default();
        eng.trigger(LiveAction::BurstTyping);
        let mut v = defaults();

        for mode in ["keys", "demo"] {
            v["typing"] = mode.into();
            let mut cfg = AnimSettings::from_value(&v);
            cfg.accepts_typing = false;
            for _ in 0..360 {
                let pose = eng.step(1. / 60., &cfg, true, 0.);
                assert_eq!(pose.taps, [0., 0.]);
                assert!(pose.nod < 0.5);
            }
        }
        let other = AnimSettings::from_value(&defaults());
        assert!((0..60).any(|_| eng.step(1. / 60., &other, true, 0.).taps != [0., 0.]));
    }

    #[test]
    fn priority_override_order() {
        let mut r = ChannelResolver::default();
        r.offer(Priority::Idle, 0.1);
        r.offer(Priority::Speech, 0.5);
        r.offer(Priority::Keyboard, 0.2); // lower than Speech -> ignored
        assert_eq!(r.resolve(0.0), 0.5);
        r.offer(Priority::Manual, 0.9);
        assert_eq!(r.resolve(0.0), 0.9);
    }

    #[test]
    fn manual_action_beats_expression() {
        let mut eng = AnimationEngine::default();
        let cfg = AnimSettings::from_value(&defaults());
        eng.set_expression(Expression::Smirk);
        eng.look_at_camera_hold = true;
        let pose = eng.step(0.016, &cfg, false, 0.0);
        assert_eq!(pose.contact, 1.0);
        assert_eq!(pose.head, 0.0);
    }
}
