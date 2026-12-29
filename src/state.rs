//! State shared by all services and the window.
//!
//! - [`Observable`]: settings and status. Readers take a snapshot or wait for a change.
//! - [`Signals`]: values that change many times a second. Only the latest one counts.
//! - Requests do not belong here; each service has a handle with a channel for them.
use crate::{
    data::{write_atomic, DataDir},
    engine::package::Capabilities,
    library::{Library, ModelInfo},
    lighting::{Area, Lights},
    settings::Settings,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::Duration,
};
use tokio::sync::watch;

/// How long changes are collected before a file is written.
const SAVE_DELAY: Duration = Duration::from_millis(300);

/// A value whose readers get cheap snapshots and can wait for changes.
pub struct Observable<T>(watch::Sender<Arc<T>>);

impl<T> Clone for Observable<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<T: Clone + PartialEq> Observable<T> {
    pub fn new(value: T) -> Self {
        Self(watch::Sender::new(Arc::new(value)))
    }
    pub fn get(&self) -> Arc<T> {
        self.0.borrow().clone()
    }
    pub fn subscribe(&self) -> watch::Receiver<Arc<T>> {
        self.0.subscribe()
    }
    /// Changes the value; nobody is woken if it stays the same.
    pub fn update(&self, change: impl FnOnce(&mut T)) -> bool {
        self.try_update(|v| {
            change(v);
            Ok(())
        })
        .unwrap_or(false)
    }
    /// Like `update`, but an error keeps the old value.
    pub fn try_update(&self, change: impl FnOnce(&mut T) -> Result<()>) -> Result<bool> {
        let mut result = Ok(false);
        self.0.send_if_modified(|current| {
            let mut next = T::clone(current);
            result = change(&mut next).map(|()| next != **current);
            let changed = matches!(result, Ok(true));
            if changed {
                *current = Arc::new(next);
            }
            changed
        });
        result
    }
}

type Snapshot = Box<dyn FnOnce() -> Result<Vec<u8>> + Send>;

/// Writes files away from the threads that change them. Dragging a slider
/// changes a setting on every frame, but the disk sees only the last value.
#[derive(Default)]
pub struct Store {
    pending: Mutex<HashMap<PathBuf, Snapshot>>,
    /// Held during a write, so that `flush` also waits for one already running.
    writing: Mutex<()>,
    wake: Mutex<Option<mpsc::Sender<()>>>,
}

impl Store {
    /// Saves `value` soon. It is read when the file is written, so that two
    /// changes in quick succession cannot be stored in the wrong order.
    fn save<T>(&self, file: PathBuf, value: &Observable<T>)
    where
        T: Clone + PartialEq + Serialize + Send + Sync + 'static,
    {
        let value = value.clone();
        let snapshot: Snapshot = Box::new(move || Ok(serde_json::to_vec_pretty(&*value.get())?));
        self.pending.lock().unwrap().insert(file, snapshot);
        if let Some(wake) = &*self.wake.lock().unwrap() {
            let _ = wake.send(());
        }
    }
    /// Writes everything still waiting. Every way out of the program calls this.
    pub fn flush(&self) -> Result<()> {
        let _writing = self.writing.lock().unwrap();
        let pending = std::mem::take(&mut *self.pending.lock().unwrap());
        let mut result = Ok(());
        for (file, snapshot) in pending {
            let written = snapshot().and_then(|bytes| write_atomic(&file, &bytes));
            result = result
                .and(written.map_err(|e| e.context(format!("Cannot save {}", file.display()))));
        }
        result
    }
}

/// Position of the avatar relative to the background, as OBS shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    pub scene: String,
    /// Size of the background source; 0 while unknown.
    pub width: f64,
    pub height: f64,
    pub area: Option<Area>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightState {
    #[default]
    Off,
    Active,
    NoImage,
}

/// What the program is doing, for the window and `hoodtuber status`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub connected: bool,
    pub message: String,
    pub password_error: String,
    pub inputs: Vec<String>,
    pub scenes: Vec<String>,
    pub light: LightState,
    pub placement: Option<Placement>,
    /// Outcome of creating the source in OBS.
    pub source_feedback: String,
    pub models: Vec<ModelInfo>,
    /// The character on screen; `Settings::model` is the wanted one.
    pub active_model: Option<String>,
    pub capabilities: Capabilities,
    pub render_error: String,
    /// Why OBS cannot receive the picture.
    pub output_error: String,
    /// Identifies this program's output to OBS, where the platform has such an id.
    pub output_id: String,
    pub voice: String,
    pub autostart: bool,
}

/// Latest values from the services, read once per frame by the renderer.
pub struct Signals {
    lights: Mutex<Lights>,
    mouth: AtomicU32,
    obs_db: AtomicU32,
    typing: AtomicBool,
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            lights: Mutex::new([0.; 19]),
            mouth: AtomicU32::new(0f32.to_bits()),
            obs_db: AtomicU32::new((-80f32).to_bits()),
            typing: AtomicBool::new(false),
        }
    }
}
impl Signals {
    pub fn lights(&self) -> Lights {
        *self.lights.lock().unwrap()
    }
    pub fn set_lights(&self, lights: Lights) {
        *self.lights.lock().unwrap() = lights;
    }
    /// How far the level in OBS opens the mouth, 0..1.
    pub fn mouth(&self) -> f32 {
        f32::from_bits(self.mouth.load(Ordering::Relaxed))
    }
    pub fn obs_db(&self) -> f32 {
        f32::from_bits(self.obs_db.load(Ordering::Relaxed))
    }
    pub fn set_voice(&self, db: f32, mouth: f32) {
        self.obs_db.store(db.to_bits(), Ordering::Relaxed);
        self.mouth.store(mouth.to_bits(), Ordering::Relaxed);
    }
    pub fn typing(&self) -> bool {
        self.typing.load(Ordering::Relaxed)
    }
    pub fn set_typing(&self, typing: bool) {
        self.typing.store(typing, Ordering::Relaxed);
    }
}

/// Slider values: character, then control.
pub type Controls = BTreeMap<String, BTreeMap<String, f32>>;

/// What the window remembers between two starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    /// Keep the preview moving while another program has the focus.
    pub animate_unfocused: bool,
    pub live_panel: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            animate_unfocused: false,
            live_panel: true,
        }
    }
}

/// Short messages for the person at the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

pub struct AppState {
    pub data: DataDir,
    pub library: Library,
    pub settings: Observable<Settings>,
    pub status: Observable<Status>,
    pub controls: Observable<Controls>,
    pub preferences: Observable<Preferences>,
    pub signals: Signals,
    store: Store,
    notices: Mutex<Vec<Notice>>,
}
pub type Shared = Arc<AppState>;

impl AppState {
    pub fn new(library: Library, settings: Settings, status: Status) -> Shared {
        let data = library.data().clone();
        let state = Arc::new(Self {
            controls: Observable::new(read_controls(&data)),
            preferences: Observable::new(
                fs::read(data.preferences())
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default(),
            ),
            data,
            library,
            settings: Observable::new(settings),
            status: Observable::new(status),
            signals: Default::default(),
            store: Default::default(),
            notices: Default::default(),
        });
        let (tx, rx) = mpsc::channel();
        *state.store.wake.lock().unwrap() = Some(tx);
        let writer = Arc::downgrade(&state);
        thread::spawn(move || {
            while rx.recv().is_ok() {
                thread::sleep(SAVE_DELAY);
                while rx.try_recv().is_ok() {}
                let Some(state) = writer.upgrade() else {
                    return;
                };
                if let Err(error) = state.store.flush() {
                    state.fail(&error);
                }
            }
        });
        state
    }

    /// Changes the settings and saves them. Invalid values are refused as a whole.
    pub fn configure(&self, change: impl FnOnce(&mut Settings)) {
        let result = self.settings.try_update(|s| {
            change(s);
            s.check()
        });
        match result {
            Ok(true) => self.store.save(self.data.settings(), &self.settings),
            Ok(false) => {}
            Err(error) => self.fail(&error),
        }
    }
    pub fn set_controls(&self, change: impl FnOnce(&mut Controls)) {
        if self.controls.update(change) {
            self.store.save(self.data.controls(), &self.controls);
        }
    }
    pub fn prefer(&self, change: impl FnOnce(&mut Preferences)) {
        if self.preferences.update(change) {
            self.store.save(self.data.preferences(), &self.preferences);
        }
    }
    /// Stores what is still unsaved. Call before the process ends.
    pub fn flush(&self) {
        if let Err(error) = self.store.flush() {
            eprintln!("{error:#}");
        }
    }

    /// Reads the library again and publishes the list of characters.
    pub fn rescan(&self) -> Result<Vec<ModelInfo>> {
        let models = self.library.scan()?;
        self.status.update(|s| s.models = models.clone());
        Ok(models)
    }

    pub fn notify(&self, text: impl Into<String>) {
        self.push(text.into(), false);
    }
    pub fn fail(&self, error: &anyhow::Error) {
        eprintln!("{error:#}");
        self.push(format!("{error:#}"), true);
    }
    fn push(&self, text: String, error: bool) {
        let mut notices = self.notices.lock().unwrap();
        // Nobody may be looking; keep the list short.
        if notices.len() < 8 {
            notices.push(Notice { text, error });
        }
    }
    pub fn take_notices(&self) -> Vec<Notice> {
        std::mem::take(&mut *self.notices.lock().unwrap())
    }
}

/// A damaged entry is skipped and leaves the others alone.
fn read_controls(data: &DataDir) -> Controls {
    let raw: BTreeMap<String, serde_json::Value> = fs::read(data.controls())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    raw.into_iter()
        .filter_map(|(model, values)| Some((model, serde_json::from_value(values).ok()?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(tag: &str) -> Shared {
        let dir = std::env::temp_dir().join(format!("hoodtuber-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        AppState::new(
            Library::new(DataDir::new(dir), None),
            Settings::default(),
            Status::default(),
        )
    }

    #[test]
    fn changes_are_saved_once_and_on_exit() {
        let s = state("store");
        for gate in -60..=-30 {
            s.configure(|c| c.gate = gate);
        }
        assert!(!s.data.settings().exists(), "written on every step");
        s.flush();
        assert_eq!(Settings::load(&s.data).unwrap().gate, -30);
        s.set_controls(|c| {
            c.entry("mina".into())
                .or_default()
                .insert("hair".into(), 0.3);
        });
        // Without a flush the background thread writes it.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !s.data.controls().exists() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(read_controls(&s.data)["mina"]["hair"], 0.3);
        fs::remove_dir_all(s.data.settings().parent().unwrap()).unwrap();
    }

    #[test]
    fn invalid_changes_are_refused_and_equal_ones_wake_nobody() {
        let s = state("refuse");
        let mut changes = s.settings.subscribe();
        changes.mark_unchanged();
        s.configure(|c| c.size = 0);
        assert_eq!(s.settings.get().size, 40);
        assert_eq!(s.take_notices().len(), 1);
        s.configure(|c| c.size = 40);
        assert!(!changes.has_changed().unwrap());
        s.configure(|c| c.size = 41);
        assert!(changes.has_changed().unwrap());
        fs::remove_dir_all(s.data.settings().parent().unwrap()).unwrap();
    }
}
