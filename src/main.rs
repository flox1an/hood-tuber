mod models;
#[cfg(target_os = "macos")]
#[macro_use]
extern crate objc;
mod cli;
mod config;
mod engine;
mod lighting;
mod obs;
mod output;
mod platform;
mod ui;
mod voice;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::{
    env,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::sync::{broadcast, mpsc};

type Event = (&'static str, Value);
type Shared = Arc<App>;

struct App {
    capabilities: std::sync::atomic::AtomicU8,
    file: PathBuf,
    settings: Mutex<Value>,
    status: Mutex<Value>,
    geo: Mutex<Value>,
    bus: broadcast::Sender<Event>,
    cmd: mpsc::UnboundedSender<Action>,
}

enum Action {
    Connect(String),
    Disconnect,
    Forget,
}

impl App {
    fn get(&self) -> Value {
        self.settings.lock().unwrap().clone()
    }
    fn send(&self, k: &'static str, v: Value) {
        let _ = self.bus.send((k, v));
    }
    fn report(&self, patch: Value) {
        let mut st = self.status.lock().unwrap();
        let Some(obj) = patch.as_object() else {
            return;
        };
        let mut changed = false;
        for (k, v) in obj {
            if st.get(k) != Some(v) {
                st[k] = v.clone();
                changed = true;
            }
        }
        if changed {
            self.send("status", st.clone());
        }
    }
    fn patch(&self, patch: Value, internal: bool) -> Result<()> {
        let mut cfg = self.settings.lock().unwrap();
        let next = config::merge(&cfg, &patch, internal)?;
        config::store(&self.file, &next)?;
        *cfg = next;
        self.send("settings", cfg.clone());
        Ok(())
    }
}

/// Returns false if the arguments only asked for information.
fn parse_args() -> Result<bool> {
    match env::args().nth(1).as_deref() {
        // Login items written by earlier versions still pass --login.
        None | Some("--login") => Ok(true),
        Some("-h" | "--help") => {
            println!(
                "HoodTuber {} — Native Rust VTuber engine & Live Control Deck for OBS

USAGE:
  hoodtuber
  hoodtuber validate MODEL_DIR
  hoodtuber render MODEL_DIR JOB.json OUTPUT_DIR
  hoodtuber bench MODEL_DIR
  Use - for JSON on stdin.

FOR AGENTS AND SCRIPTS:
  hoodtuber guide [FILE]          How to build a character (start here)
  hoodtuber models                Characters in the library
  hoodtuber new PNG NAME          Add a picture as a simple character
  hoodtuber install DIR [--replace]

WITH THE APP RUNNING:
  hoodtuber status
  hoodtuber select ID
  hoodtuber play NAME             Action or expression
  hoodtuber snapshot FILE.png

OPTIONS:
  -V, --version       Print version information
  -h, --help          Print this help message",
                env!("CARGO_PKG_VERSION")
            );
            Ok(false)
        }
        Some("-V" | "--version") => {
            println!("hoodtuber {}", env!("CARGO_PKG_VERSION"));
            Ok(false)
        }
        Some(other) => bail!("unknown argument: {other} (try --help)"),
    }
}

fn main() -> Result<()> {
    if matches!(env::args().nth(1).as_deref(), Some("validate" | "render" | "bench")) {
        match engine::offline::run(&env::args().skip(1).collect::<Vec<_>>()) {
            Ok(result) => println!("{result}"),
            Err(error) => {
                eprintln!("{}", json!({"ok":false,"error":format!("{error:#}")}));
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| cli::COMMANDS.contains(&a.as_str())) {
        match cli::run(&args) {
            Ok(Value::Null) => {}
            Ok(result) => println!("{result}"),
            Err(error) => {
                eprintln!("{}", json!({"ok":false,"error":format!("{error:#}")}));
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if !parse_args()? {
        return Ok(());
    }
    let (file, cfg) = config::load()?;
    // One instance per data folder. The lock ends with the process.
    let lock = std::fs::File::create(file.with_file_name("instance.lock"))?;
    if lock.try_lock().is_err() {
        eprintln!("HoodTuber is already running.");
        return Ok(());
    }
    if let Some(bundled) = models::bundled_dir() {
        if let Err(error) = models::seed(&bundled, &file) {
            eprintln!("Could not install the shipped characters: {error:#}");
        }
    }
    let initial_models = models::scan(&file)?;
    let mut cfg = cfg;
    match models::resolve(&initial_models, cfg["model"].as_str().unwrap_or("")) {
        Some(id) if cfg["model"] != id => {
            cfg["model"] = id.into();
            config::store(&file, &cfg)?;
        }
        Some(_) => {}
        None => eprintln!("No characters found in {}", config::models_dir(&file).display()),
    }
    let caps = models::capabilities(&file, &cfg);
    let (cmd, rx) = mpsc::unbounded_channel();
    let app = Arc::new(App {
        capabilities: std::sync::atomic::AtomicU8::new(caps),
        file,
        settings: Mutex::new(cfg),
        status: Mutex::new(json!({
            "connected": false,
            "message": "OBS disconnected",
            "inputs": [],
            "scenes": [],
            "light": "",
            "autostart": platform::startup_enabled(),
            "models": initial_models,
            "sourceFeedback": ""
        })),
        geo: Mutex::new(Value::Null),
        bus: broadcast::channel(256).0,
        cmd,
    });
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()?;
    let _enter = rt.enter();
    rt.spawn(obs::run(app.clone(), rx));
    rt.spawn(platform::typing(app.clone()));

    println!("HoodTuber {}", env!("CARGO_PKG_VERSION"));
    println!("  Settings: {}", app.file.display());
    rt.spawn(async {
        if tokio::signal::ctrl_c().await.is_ok() {
            println!("\nShutting down HoodTuber...");
            std::process::exit(0);
        }
    });
    ui::run(app)
}
