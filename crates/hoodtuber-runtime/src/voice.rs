//! Optional microphone analysis for mouth shapes. OBS only reports levels, so
//! telling an O from an I needs the audio itself. Nothing is stored or sent.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use hoodtuber_core::{
    settings::{AudioSource, Settings},
    state::Shared,
};
use hoodtuber_engine::Analyzer;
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
    devices: Mutex<Arc<[String]>>,
}

impl Voice {
    /// Device names from the most recent scan; no lock held by the view.
    pub fn devices(&self) -> Arc<[String]> {
        self.devices.lock().unwrap().clone()
    }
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
            let devices = list().into();
            *voice.devices.lock().unwrap() = devices;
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
