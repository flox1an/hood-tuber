mod models;
#[macro_use]
extern crate objc;
mod config;
mod engine;
mod lighting;
mod mac;
mod obs;
mod output;
mod server;
mod ui;
use anyhow::{bail, Result};
use serde_json::{json, Value};
use std::{
    env,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::{broadcast, mpsc};

type Event = (&'static str, Value);
type Shared = Arc<App>;

struct App {
    port: u16,
    file: PathBuf,
    settings: Mutex<Value>,
    status: Mutex<Value>,
    geo: Mutex<Value>,
    image: Mutex<Option<(Instant, Vec<u8>)>>,
    preview: Mutex<Option<Instant>>,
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
    fn url(&self, page: &str) -> String {
        format!("http://127.0.0.1:{}/{page}", self.port)
    }
}

struct Cli {
    port: u16,
    headless: bool,
    web: bool,
    no_open: bool,
    login: bool,
}

fn parse_args() -> Result<Option<Cli>> {
    let mut port = env::var("HOODIE_PORT")
        .unwrap_or_else(|_| "4173".into())
        .parse::<u16>()?;
    let mut headless = false;
    let mut web = false;
    let mut no_open = false;
    let mut login = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "Hoodie Avatar {} — Native Rust VTuber engine & Live Control Deck for OBS

USAGE:
  hoodie-avatar [OPTIONS]

OPTIONS:
  -p, --port <PORT>   Local HTTP port for OBS Bridge (default: 4173, or HOODIE_PORT)
      --web           Use legacy browser Studio + menu bar instead of native window
      --no-open       Do not open the browser Studio when using --web
      --headless      Run HTTP/OBS server only without any GUI
      --login         Internal flag used by LaunchAgent at login
  -V, --version       Print version information
  -h, --help          Print this help message",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("hoodie-avatar {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "-p" | "--port" => {
                let val = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("missing value for {arg}"))?;
                port = val.parse::<u16>()?;
                if port == 0 {
                    bail!("port must be between 1 and 65535");
                }
            }
            "--headless" => headless = true,
            "--web" => web = true,
            "--no-open" => no_open = true,
            "--login" => login = true,
            other => bail!("unknown argument: {other} (try --help)"),
        }
    }
    Ok(Some(Cli {
        port,
        headless,
        web,
        no_open,
        login,
    }))
}

fn main() -> Result<()> {
    let Some(cli) = parse_args()? else {
        return Ok(());
    };
    let listener = match std::net::TcpListener::bind(("127.0.0.1", cli.port)) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && !cli.headless => {
            if cli.web && !cli.no_open {
                let url = format!("http://127.0.0.1:{}/studio", cli.port);
                println!("Hoodie Avatar is already running — opening {url}");
                mac::open(&url);
            } else {
                eprintln!(
                    "Hoodie Avatar is already running on port {}.\nQuit the existing instance first (or pass --port <PORT>).",
                    cli.port
                );
            }
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    listener.set_nonblocking(true)?;
    let (file, cfg) = config::load()?;
    let initial_models = models::scan(&file)?;
    let (cmd, rx) = mpsc::unbounded_channel();
    let app = Arc::new(App {
        port: cli.port,
        file,
        settings: Mutex::new(cfg),
        status: Mutex::new(json!({
            "connected": false,
            "message": "OBS disconnected",
            "avatars": 0,
            "inputs": [],
            "scenes": [],
            "light": "",
            "autostart": mac::startup_enabled(),
            "models": initial_models,
            "sourceFeedback": ""
        })),
        geo: Mutex::new(Value::Null),
        image: Mutex::new(None),
        preview: Mutex::new(None),
        bus: broadcast::channel(256).0,
        cmd,
    });
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()?;
    let _enter = rt.enter();
    let tcp = tokio::net::TcpListener::from_std(listener)?;
    let router = server::router(app.clone());
    let server_task = rt.spawn(async move {
        axum::serve(tcp, router)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
    });
    rt.spawn(obs::run(app.clone(), rx));
    rt.spawn(mac::typing(app.clone()));

    println!("Hoodie Avatar {}", env!("CARGO_PKG_VERSION"));
    println!("  OBS URL:  {}", app.url("avatar"));
    println!("  Web UI:   {}", app.url("studio"));
    println!("  Settings: {}", app.file.display());

    if headless_or_open(cli.headless, cli.no_open, cli.login, &app.url("studio")) {
        println!("Running in headless mode. Press Ctrl+C to stop.");
        rt.block_on(server_task)??;
    } else if cli.web || cli.login {
        println!("Press Ctrl+C in this terminal (or use the menu bar icon) to quit.");
        rt.spawn(async {
            if tokio::signal::ctrl_c().await.is_ok() {
                println!("\nShutting down Hoodie Avatar...");
                std::process::exit(0);
            }
        });
        mac::menu(app, !cli.no_open && !cli.login);
    } else {
        println!("Launching native Rust UI (wgpu + WGSL). Press Ctrl+C or close the window to quit.");
        rt.spawn(async {
            if tokio::signal::ctrl_c().await.is_ok() {
                println!("\nShutting down Hoodie Avatar...");
                std::process::exit(0);
            }
        });
        ui::run(app)?;
    }
    Ok(())
}

fn headless_or_open(headless: bool, no_open: bool, login: bool, studio_url: &str) -> bool {
    if headless {
        if !no_open && !login {
            mac::open(studio_url);
        }
        return true;
    }
    false
}
