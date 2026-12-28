//! From loudness to an open mouth, the same for OBS and a local microphone.

/// An open mouth closes only this far below the threshold, so that it does not flutter.
pub const HYSTERESIS_DB: f32 = 4.;
/// Loudness range between a barely and a fully open mouth.
const RANGE_DB: f32 = 30.;
const SMALLEST: f32 = 0.09;

#[derive(Default)]
pub struct Gate {
    open: bool,
}

impl Gate {
    /// How far the mouth opens, 0..1.
    pub fn mouth(&mut self, db: f32, threshold: f32) -> f32 {
        let hold = if self.open { HYSTERESIS_DB } else { 0. };
        self.open = db > threshold - hold;
        if self.open {
            ((db - threshold + 3.) / RANGE_DB).clamp(SMALLEST, 1.)
        } else {
            0.
        }
    }
    pub fn close(&mut self) -> f32 {
        self.open = false;
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opens_at_the_threshold_and_closes_below_it() {
        let mut gate = Gate::default();
        assert_eq!(gate.mouth(-46., -45.), 0.);
        assert!(gate.mouth(-44., -45.) > 0.);
        assert_eq!(gate.mouth(-48., -45.), SMALLEST);
        assert_eq!(gate.mouth(-50., -45.), 0.);
        assert_eq!(gate.mouth(-48., -45.), 0.);
        assert_eq!(gate.mouth(0., -45.), 1.);
        gate.close();
        assert_eq!(gate.mouth(-48., -45.), 0.);
    }
}
