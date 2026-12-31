use crate::{animation::Pose, package::Manifest};
use bytemuck::{Pod, Zeroable};

/// Six colors (RGB) followed by ambient light strength.
pub type Lights = [f32; 19];

/// Pre-parsed rig parameters (Copy, stack-only — parsed once on model load).
#[derive(Copy, Clone, Debug)]
pub struct RigParams {
    pub skin: [f32; 3],
    pub left: [f32; 2],
    pub right: [f32; 2],
    pub mouth: [f32; 2],
    pub neck: [f32; 2],
    pub eye_width: f32,
    pub mouth_width: f32,
    pub curve: f32,
    pub facial: f32,
}

impl RigParams {
    /// Neutral landmarks stand in for a missing face: some shaders divide by
    /// the widths even though nothing is drawn.
    pub fn new(m: &Manifest) -> Self {
        let face = m.face.as_ref();
        Self {
            skin: parse_hex(face.map_or("#ffd0ad", |f| &f.skin)),
            left: face.map_or([490.0, 462.0], |f| f.eyes.left),
            right: face.map_or([764.0, 462.0], |f| f.eyes.right),
            mouth: face.map_or([627.0, 620.0], |f| f.mouth.at),
            neck: m.neck,
            eye_width: face.map_or(70.0, |f| f.eyes.width),
            mouth_width: face.map_or(60.0, |f| f.mouth.width),
            curve: face.map_or(0.0, |f| f.mouth.curve),
            facial: if face.is_some() { 1.0 } else { 0.0 },
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct AvatarUniforms {
    pub lights: [[f32; 4]; 6],
    pub skin_lighting: [f32; 4],
    pub motion0: [f32; 4],
    pub motion1: [f32; 4],
    pub taps_eye: [f32; 4],
    pub eyes_lr: [f32; 4],
    pub lip_neck: [f32; 4],
    pub extra: [f32; 4],
    pub secondary: [[f32; 4]; 2],
}

impl AvatarUniforms {
    pub fn from_state(pose: Pose, rig: &RigParams, lights: &Lights) -> Self {
        let mut l = [[0.0f32; 4]; 6];
        for (i, slot) in l.iter_mut().enumerate() {
            slot[0] = lights[i * 3];
            slot[1] = lights[i * 3 + 1];
            slot[2] = lights[i * 3 + 2];
        }
        Self {
            lights: l,
            skin_lighting: [rig.skin[0], rig.skin[1], rig.skin[2], lights[18]],
            motion0: [pose.head, pose.nod, pose.eyes, pose.contact],
            motion1: [pose.blink, pose.mouth, pose.hood, rig.facial],
            taps_eye: [pose.taps[0], pose.taps[1], rig.eye_width, rig.mouth_width],
            eyes_lr: [rig.left[0], rig.left[1], rig.right[0], rig.right[1]],
            lip_neck: [rig.mouth[0], rig.mouth[1], rig.neck[0], rig.neck[1]],
            secondary: [[0.; 4]; 2],
            extra: [rig.curve, 0.0, 0.0, 0.0],
        }
    }
}

fn parse_hex(hex: &str) -> [f32; 3] {
    if hex.len() == 7 && hex.starts_with('#') {
        let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(255) as f32 / 255.0;
        let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(208) as f32 / 255.0;
        let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(173) as f32 / 255.0;
        return [r, g, b];
    }
    [1.0, 0.816, 0.678]
}
