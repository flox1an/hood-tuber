#[derive(Default)]
pub(super) struct Spring {
    pub(super) x: f32,
    pub(super) v: f32,
}

impl Spring {
    pub(super) fn follow(&mut self, goal: f32, frequency: f32, damping: f32, dt: f32) -> f32 {
        let w = std::f32::consts::TAU * frequency;
        self.v += ((goal - self.x) * w * w - 2.0 * damping * w * self.v) * dt;
        self.x += self.v * dt;
        self.x
    }
}
