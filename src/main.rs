//! HoodTuber. See ARCHITECTURE.md for how the modules fit together.
// The types of the graphics library nest deeper than the default allows.
#![recursion_limit = "256"]
#[cfg(target_os = "macos")]
#[macro_use]
extern crate objc;
mod cli;
mod data;
mod engine;
mod library;
mod lighting;
mod output;
mod platform;
mod services;
mod settings;
mod state;
mod ui;
use anyhow::{bail, Result};
use data::DataDir;
use library::Library;
use serde_json::{json, Value};
use services::Services;
use settings::Settings;
use state::{AppState, Shared, Status};
use std::env;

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

/// Runs a command that prints one JSON line and ends.
fn report(result: Result<Value>) -> Result<()> {
    match result {
        Ok(Value::Null) => {}
        Ok(result) => println!("{result}"),
        Err(error) => {
            eprintln!("{}", json!({"ok":false,"error":format!("{error:#}")}));
            std::process::exit(1);
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("validate" | "render" | "bench") => return report(engine::offline::run(&args)),
        Some(command) if cli::COMMANDS.contains(&command) => return report(cli::run(&args)),
        _ => {}
    }
    if !parse_args()? {
        return Ok(());
    }
    let data = DataDir::locate()?;
    // One instance per data folder. The lock ends with the process.
    let lock = std::fs::File::create(data.lock())?;
    if lock.try_lock().is_err() {
        eprintln!("HoodTuber is already running.");
        return Ok(());
    }
    let state = open_state(data)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let _enter = runtime.enter();
    println!("HoodTuber {}", env!("CARGO_PKG_VERSION"));
    println!("  Settings: {}", state.data.settings().display());
    runtime.spawn(stop_on_signal(state.clone()));
    let result = ui::run(Services::start(state.clone()));
    state.flush();
    result
}

/// Reads settings and library and picks the character to start with.
fn open_state(data: DataDir) -> Result<Shared> {
    let mut settings = Settings::load(&data)?;
    let library = Library::open(data);
    if let Err(error) = library.seed() {
        eprintln!("Could not install the shipped characters: {error:#}");
    }
    let models = library.scan()?;
    match library::resolve(&models, &settings.model) {
        Some(id) => settings.model = id,
        None => eprintln!(
            "No characters found in {}",
            library.data().models().display()
        ),
    }
    let status = Status {
        message: "OBS disconnected".into(),
        autostart: platform::startup_enabled(),
        models,
        ..Default::default()
    };
    Ok(AppState::new(library, settings, status))
}

/// Ctrl+C and `kill` end the program without losing the last change.
async fn stop_on_signal(state: Shared) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let Ok(mut terminate) = signal(SignalKind::terminate()) else {
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    if tokio::signal::ctrl_c().await.is_err() {
        return;
    }
    println!("\nShutting down HoodTuber...");
    state.flush();
    std::process::exit(0);
}
