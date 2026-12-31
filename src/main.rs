//! HoodTuber. See ARCHITECTURE.md for how the modules fit together.
mod cli;

use anyhow::{bail, Result};
use hoodtuber_core::{
    data::DataDir,
    library::{self, Library},
    settings::Settings,
    state::{AppState, Shared, Status},
};
use hoodtuber_platform as platform;
use hoodtuber_runtime::Services;
use serde_json::{json, Value};
use std::env;

/// Returns false if the arguments only asked for information.
fn start_desktop(command: Option<&str>) -> Result<bool> {
    match command {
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
    let command = args.first().map(String::as_str);
    if command.is_some_and(|cmd| cli::COMMANDS.contains(&cmd)) {
        return report(cli::run(&args));
    }
    if !start_desktop(command)? {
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
    let result = hoodtuber_ui::run(Services::start(state.clone()));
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
        models: models.into(),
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
