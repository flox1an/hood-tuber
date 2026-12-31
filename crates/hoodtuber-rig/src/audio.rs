//! Pure-Rust audio analysis for lip-sync: works with microphones and TTS PCM streams alike.

/// An open mouth closes only this far below the threshold, so that it does not flutter.
pub const HYSTERESIS_DB: f32 = 4.;
/// Loudness range between a barely and a fully open mouth.
const RANGE_DB: f32 = 30.;
const SMALLEST: f32 = 0.09;

#[derive(Clone, Copy, Debug, Default)]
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

/// RBJ band-pass with 0 dB peak gain.
#[derive(Default, Clone)]
struct Band {
    b: f32,
    a1: f32,
    a2: f32,
    x: [f32; 2],
    y: [f32; 2],
    energy: f32,
}

impl Band {
    fn new(low: f32, high: f32, rate: f32) -> Self {
        let high = high.min(rate * 0.45);
        let center = (low * high).sqrt();
        let w = std::f32::consts::TAU * center / rate;
        let alpha = w.sin() * (high - low) / (2.0 * center);
        let a0 = 1.0 + alpha;
        Self {
            b: alpha / a0,
            a1: -2.0 * w.cos() / a0,
            a2: (1.0 - alpha) / a0,
            ..Default::default()
        }
    }
    fn push(&mut self, x: f32) {
        let y = self.b * (x - self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        self.energy += y * y;
    }
}

/// Spectral balance of 20 ms blocks: energy high up means spread lips,
/// energy low down means rounded lips. Feed mono `f32` PCM samples from a
/// microphone or a text-to-speech stream.
pub struct Analyzer {
    low: Band,
    high: Band,
    hiss: Band,
    total: f32,
    count: usize,
    block: usize,
    /// Running average tilt of this voice.
    usual: f32,
    /// Lip shape: -1 round (O, U) .. 1 wide (I, E, S).
    pub form: f32,
    /// Loudness of the last completed 20 ms block, in dBFS.
    pub db: f32,
}

impl Analyzer {
    pub fn new(rate: f32) -> Self {
        Self {
            low: Band::new(200.0, 1000.0, rate),
            high: Band::new(1600.0, 3500.0, rate),
            hiss: Band::new(4500.0, 9000.0, rate),
            total: 0.0,
            count: 0,
            block: (rate * 0.02).max(1.0) as usize,
            usual: -0.8,
            form: 0.0,
            db: -100.0,
        }
    }

    /// Push a single mono PCM sample (-1..1).
    /// Returns true when a 20 ms block finished and `form` / `db` changed.
    pub fn push(&mut self, x: f32) -> bool {
        self.low.push(x);
        self.high.push(x);
        self.hiss.push(x);
        self.total += x * x;
        self.count += 1;
        if self.count < self.block {
            return false;
        }
        self.db = 10.0 * (self.total / self.count as f32 + 1e-10).log10();
        let voiced = self.db > -55.0;
        let goal = if !voiced {
            0.0
        } else if self.hiss.energy > (self.low.energy + self.high.energy) * 0.8 {
            0.8 // S, SCH: teeth and spread lips
        } else {
            let tilt = ((self.high.energy + 1e-9) / (self.low.energy + 1e-9)).log10();
            self.usual += (tilt - self.usual) * 0.003;
            ((tilt - self.usual) * 1.4).clamp(-1.0, 1.0)
        };
        self.form += (goal - self.form) * 0.25;
        self.total = 0.0;
        self.count = 0;
        self.low.energy = 0.0;
        self.high.energy = 0.0;
        self.hiss.energy = 0.0;
        true
    }

    /// Push a slice of mono `f32` PCM samples. Returns true if at least one block updated.
    pub fn push_samples(&mut self, samples: &[f32]) -> bool {
        let mut updated = false;
        for &s in samples {
            updated |= self.push(s);
        }
        updated
    }

    /// Reset loudness and mouth shape back to silence.
    pub fn reset(&mut self) {
        self.total = 0.0;
        self.count = 0;
        self.low.energy = 0.0;
        self.high.energy = 0.0;
        self.hiss.energy = 0.0;
        self.form = 0.0;
        self.db = -100.0;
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

    fn settled(analyzer: &mut Analyzer, partials: &[(f32, f32)]) -> f32 {
        for i in 0..24000 {
            let t = i as f32 / 48000.0;
            let x = partials
                .iter()
                .map(|(hz, amp)| amp * (std::f32::consts::TAU * hz * t).sin())
                .sum();
            analyzer.push(x);
        }
        analyzer.form
    }

    #[test]
    fn vowel_balance_sets_lip_shape() {
        // Rough formant pairs of German /i/ and /u/, then silence.
        let mut a = Analyzer::new(48000.0);
        let wide = settled(&mut a, &[(300.0, 0.2), (2300.0, 0.12)]);
        let round = settled(&mut a, &[(320.0, 0.2), (700.0, 0.12)]);
        assert!(wide > 0.4, "{wide}");
        assert!(round < -0.4, "{round}");
        assert!(settled(&mut a, &[]).abs() < 0.05);
    }
}
