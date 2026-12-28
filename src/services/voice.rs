//! Optional microphone analysis for mouth shapes. OBS only reports levels, so
//! telling an O from an I needs the audio itself. Nothing is stored or sent.

use crate::{settings::{AudioSource, Settings}, state::Shared};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// Latest analysis, written by the audio callback and read once per frame.
#[derive(Default)]
pub struct Voice {
    listening: AtomicBool,
    form: AtomicU32,
    db: AtomicU32,
    frames: AtomicU32,
    pub devices: Mutex<Vec<String>>,
}

impl Voice {
    pub fn listening(&self) -> bool {
        self.listening.load(Ordering::Relaxed)
    }
    /// -1 round (O, U) .. 1 wide (I, E, S).
    pub fn form(&self) -> f32 {
        f32::from_bits(self.form.load(Ordering::Relaxed))
    }
    pub fn db(&self) -> f32 {
        f32::from_bits(self.db.load(Ordering::Relaxed))
    }
    fn set(&self, form: f32, db: f32) {
        self.form.store(form.to_bits(), Ordering::Relaxed);
        self.db.store(db.to_bits(), Ordering::Relaxed);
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
/// energy low down means rounded lips.
pub struct Analyzer {
    low: Band,
    high: Band,
    hiss: Band,
    total: f32,
    count: usize,
    block: usize,
    /// Running average tilt of this voice and microphone.
    usual: f32,
    pub form: f32,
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
            block: (rate * 0.02) as usize,
            usual: -0.8,
            form: 0.0,
            db: -100.0,
        }
    }
    /// Returns true when a block finished and `form` / `db` changed.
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
}

fn open(voice: &Arc<Voice>, wanted: &str) -> anyhow::Result<(cpal::Stream, String)> {
    let host = cpal::default_host();
    let device = if wanted.is_empty() {
        host.default_input_device()
    } else {
        host.input_devices()?
            .find(|d| d.name().is_ok_and(|n| n == wanted))
    }
    .ok_or_else(|| anyhow::anyhow!("Microphone not found"))?;
    let name = device.name()?;
    let supported = device.default_input_config()?;
    anyhow::ensure!(
        supported.sample_format() == cpal::SampleFormat::F32,
        "Unsupported microphone format"
    );
    let channels = supported.channels().max(1) as usize;
    let mut analyzer = Analyzer::new(supported.sample_rate().0 as f32);
    let shared = voice.clone();
    let stream = device.build_input_stream(
        &supported.config(),
        move |data: &[f32], _: &cpal::InputCallbackInfo| {
            for frame in data.chunks(channels) {
                // Loudest channel: interfaces often use only one of two inputs.
                let x = frame
                    .iter()
                    .copied()
                    .fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
                if analyzer.push(x) {
                    shared.set(analyzer.form, analyzer.db);
                    shared.frames.fetch_add(1, Ordering::Relaxed);
                }
            }
        },
        |e| eprintln!("Microphone: {e}"),
        None,
    )?;
    stream.play()?;
    Ok((stream, name))
}

fn list() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .map(|d| d.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// The microphone the settings ask for; `None` to leave all of them alone.
fn wanted(s: &Settings) -> Option<String> {
    let needed = match s.audio_source {
        AudioSource::Mic => true,
        AudioSource::Obs => s.mouth_shapes,
        AudioSource::Off => false,
    };
    needed.then(|| s.mic_device.clone())
}

/// Keeps a capture stream alive only while the settings need one. The stream
/// is not `Send`, so it lives on this thread.
pub fn spawn(state: Shared) -> Arc<Voice> {
    let voice = Arc::new(Voice::default());
    let shared = voice.clone();
    thread::spawn(move || run(&state, &shared));
    voice
}

fn run(state: &Shared, voice: &Arc<Voice>) {
    let report = |text: String| {
        state.status.update(|s| s.voice = text);
    };
    let mut stream: Option<cpal::Stream> = None;
    let mut current: Option<String> = None;
    let mut opened = Instant::now();
    let mut heard = false;
    let mut listed: Option<Instant> = None;
    let mut frames = 0;
    let mut alive = Instant::now();
    let mut retry: Option<Instant> = None;
    loop {
        let wanted = wanted(&state.settings.get());
        // The list is offered only where a microphone is in use.
        if wanted.is_some() && listed.is_none_or(|at| at.elapsed() > Duration::from_secs(5)) {
            *voice.devices.lock().unwrap() = list();
            listed = Some(Instant::now());
        }
        // An unplugged device just stops delivering; retry that and failed opens.
        let seen = voice.frames.load(Ordering::Relaxed);
        if seen != frames || stream.is_none() {
            frames = seen;
            alive = Instant::now();
        }
        let silent = alive.elapsed() > Duration::from_secs(2);
        let again = retry.is_some_and(|at| at.elapsed() > Duration::from_secs(3));
        if wanted != current || silent || again {
            retry = None;
            alive = Instant::now();
            stream = None;
            voice.listening.store(false, Ordering::Relaxed);
            voice.set(0.0, -100.0);
            match wanted.as_ref().map(|device| open(voice, device)) {
                Some(Ok((s, name))) => {
                    stream = Some(s);
                    voice.listening.store(true, Ordering::Relaxed);
                    report(format!("Listening · {name}"));
                }
                Some(Err(e)) => {
                    report(e.to_string());
                    retry = Some(Instant::now());
                }
                None => report(String::new()),
            }
            current = wanted;
            opened = Instant::now();
            heard = false;
        }
        // macOS answers a denied permission with silence, not with an error.
        if stream.is_some() && !heard {
            if voice.db() > -90.0 {
                heard = true;
            } else if opened.elapsed() > Duration::from_secs(3) {
                report("No signal · allow microphone access in System Settings → Privacy".into());
                heard = true;
            }
        }
        thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
