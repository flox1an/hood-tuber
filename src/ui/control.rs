//! Local control of the running app for `hoodtuber status|select|play|snapshot`.
//! One JSON line per request over a Unix socket that only this user can open.
use super::{RenderBridge, RenderMsg, Shared};
use crate::engine::{offline, package};
use crate::{cli::socket_path, models};
use anyhow::{anyhow, bail, Context, Result};
use eframe::egui;
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::{fs::PermissionsExt, net::UnixListener};
#[cfg(windows)]
use uds_windows::UnixListener;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    sync::{atomic::Ordering, mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

/// How long the renderer keeps running after a request although no window or stream needs it.
const AWAKE: Duration = Duration::from_secs(10);

struct Server {
    shared: Shared,
    bridge: Arc<RenderBridge>,
    render: mpsc::Sender<RenderMsg>,
    ui: egui::Context,
}

pub(super) fn spawn(
    shared: Shared,
    bridge: Arc<RenderBridge>,
    render: mpsc::Sender<RenderMsg>,
    ui: egui::Context,
) {
    let path = socket_path(&shared.file);
    // The instance lock is ours, so a socket left behind by an earlier run is stale.
    let _ = fs::remove_file(&path);
    let bind_result = UnixListener::bind(&path);
    #[cfg(unix)]
    let bind_result = bind_result
        .and_then(|l| fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map(|()| l));
    let listener = match bind_result {
        Ok(l) => l,
        Err(error) => {
            eprintln!("Command line control is unavailable: {error}");
            return;
        }
    };
    let server = Server {
        shared,
        bridge,
        render,
        ui,
    };
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let mut line = String::new();
            if BufReader::new((&stream).take(65536))
                .read_line(&mut line)
                .is_err()
            {
                continue;
            }
            let reply = serde_json::from_str::<Value>(&line)
                .map_err(Into::into)
                .and_then(|request| server.handle(&request))
                .unwrap_or_else(|error| json!({"ok":false,"error":format!("{error:#}")}));
            let _ = writeln!(stream, "{reply}");
        }
    });
}

impl Server {
    fn wake(&self) {
        *self.bridge.awake_until.lock().unwrap() = Some(Instant::now() + AWAKE);
    }

    fn handle(&self, request: &Value) -> Result<Value> {
        self.wake();
        let text = |k: &str| {
            request[k]
                .as_str()
                .with_context(|| format!("Missing {k}"))
        };
        match text("cmd")? {
            "status" => Ok(self.status()),
            "rescan" => {
                let found = models::scan(&self.shared.file)?;
                self.shared.report(json!({"models": found}));
                self.ui.request_repaint();
                Ok(json!({"ok":true}))
            }
            "select" => self.select(text("id")?),
            "play" => {
                let (tx, rx) = mpsc::channel();
                self.ask(RenderMsg::Play(text("name")?.to_owned(), tx))?;
                let note = self.answer(rx)?.map_err(|e| anyhow!(e))?;
                Ok(json!({"ok":true,"note":note}))
            }
            "snapshot" => {
                let (tx, rx) = mpsc::channel();
                self.ask(RenderMsg::Snapshot(tx))?;
                let (mut pixels, size) = self.answer(rx)?.map_err(|e| anyhow!(e))?;
                // Written beside the settings; the caller copies it where it wants it.
                let file = self.shared.file.with_file_name("snapshot.png");
                offline::write_png(&file, &mut pixels, size)?;
                Ok(json!({"ok":true,"file":file}))
            }
            other => bail!("Unknown command {other}"),
        }
    }

    fn ask(&self, message: RenderMsg) -> Result<()> {
        self.render
            .send(message)
            .map_err(|_| anyhow!("No renderer is running; restart HoodTuber"))
    }

    fn answer<T>(&self, rx: mpsc::Receiver<T>) -> Result<T> {
        rx.recv_timeout(Duration::from_secs(10))
            .context("The renderer did not answer")
    }

    fn select(&self, wanted: &str) -> Result<Value> {
        let found = models::scan(&self.shared.file)?;
        self.shared.report(json!({"models": found}));
        let id = found
            .iter()
            .filter_map(|m| m["id"].as_str())
            .find(|id| id.eq_ignore_ascii_case(wanted))
            .with_context(|| format!("No model {wanted}"))?
            .to_owned();
        package::read(&models::folder(&self.shared.file, &id)?)?;
        self.shared.patch(json!({"model": id}), false)?;
        self.ui.request_repaint();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
            self.wake();
            let status = self.shared.status.lock().unwrap().clone();
            if status["activeModel"] == id.as_str() && status["renderError"] == "" {
                return Ok(json!({"ok":true,"activeModel":id}));
            }
            let error = status["renderError"].as_str().unwrap_or("");
            if error.starts_with(&format!("{id} · ")) {
                bail!("{error}");
            }
        }
        bail!("{id} was selected but did not load in time")
    }

    fn status(&self) -> Value {
        let cfg = self.shared.get();
        let status = self.shared.status.lock().unwrap().clone();
        let active = self.bridge.active.lock().unwrap().clone();
        let controls = self.bridge.controls.lock().unwrap().clone();
        let (actions, expressions, sliders) = match &active {
            Some((id, m)) => (
                m.actions.iter().map(|a| a.label.clone()).collect(),
                m.expressions.iter().map(|e| format!("{e:?}")).collect(),
                m.controls
                    .iter()
                    .map(|c| {
                        let value = controls[id][&c.id].as_f64().unwrap_or(c.default as f64);
                        json!({"id":c.id,"label":c.label,"value":value,"min":c.min,"max":c.max})
                    })
                    .collect(),
            ),
            None => (Vec::<String>::new(), Vec::<String>::new(), Vec::new()),
        };
        // Channels held by hand instead of running automatically.
        let manual: serde_json::Map<String, Value> = cfg
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, v)| k.starts_with("auto") && **v == false)
            .filter_map(|(k, _)| {
                let channel = &k[4..];
                Some((channel.to_owned(), cfg.get(channel)?.clone()))
            })
            .collect();
        let toggled = self.bridge.live.lock().unwrap().toggled;
        let on: Vec<&str> = active.iter().fold(vec![], |_, (_, m)| {
            let actions = m.actions.iter().enumerate();
            actions
                .filter(|(i, _)| toggled & (1 << i) != 0)
                .map(|(_, a)| a.label.as_str())
                .collect()
        });
        json!({
            "ok": true,
            "model": cfg["model"],
            "activeModel": status["activeModel"],
            "renderError": status["renderError"],
            "running": cfg["running"],
            "streaming": self.bridge.syphon_clients.load(Ordering::Relaxed),
            "models": status["models"],
            "actions": actions,
            "toggledOn": on,
            "expressions": expressions,
            "modelSettings": sliders,
            "manualChannels": manual,
        })
    }
}
