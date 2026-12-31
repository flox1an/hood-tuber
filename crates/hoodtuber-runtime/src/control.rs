//! Local control of the running app for `hoodtuber status|select|play|snapshot`.
//! One JSON line per request over a Unix socket that only this user can open.
use super::render::Renderer;
use anyhow::{bail, Context, Result};
use hoodtuber_core::{
    data::DataDir,
    settings::Channel,
    state::{control_values, Shared},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
#[cfg(unix)]
use std::os::unix::{
    fs::PermissionsExt,
    net::{UnixListener, UnixStream},
};
use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    thread,
    time::{Duration, Instant},
};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

/// The CLI and the local server share one wire format.
#[derive(Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
pub enum Request {
    Status,
    Rescan,
    Select { id: String },
    Play { name: String },
    Snapshot,
}

/// A missing instance is normal when installing a character from the CLI.
pub fn ask(data: &DataDir, request: Request) -> Result<Option<Value>> {
    let mut stream = match UnixStream::connect(data.socket()) {
        Ok(s) => s,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            return Ok(None)
        }
        Err(e) => return Err(e.into()),
    };
    stream.set_read_timeout(Some(Duration::from_secs(40)))?;
    writeln!(stream, "{}", serde_json::to_string(&request)?)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(Some(serde_json::from_str(&line)?))
}

struct Server {
    state: Shared,
    renderer: Renderer,
    /// Shows a change made from outside in the window.
    refresh: Box<dyn Fn() + Send>,
}

pub(super) fn spawn(state: Shared, renderer: Renderer, refresh: impl Fn() + Send + 'static) {
    let path = state.data.socket();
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
        state,
        renderer,
        refresh: Box::new(refresh),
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
            let reply = serde_json::from_str(&line)
                .map_err(Into::into)
                .and_then(|request| server.handle(request))
                .unwrap_or_else(|error| json!({"ok":false,"error":format!("{error:#}")}));
            let _ = writeln!(stream, "{reply}");
        }
    });
}

impl Server {
    fn handle(&self, request: Request) -> Result<Value> {
        self.renderer.keep_awake();
        match request {
            Request::Status => Ok(self.status()),
            Request::Rescan => {
                self.state.rescan()?;
                (self.refresh)();
                Ok(json!({"ok":true}))
            }
            Request::Select { id } => self.select(&id),
            Request::Play { name } => {
                let note = self.renderer.play(&name)?;
                Ok(json!({"ok":true,"note":note}))
            }
            Request::Snapshot => {
                // Written beside the settings; the caller copies it where it wants it.
                let file = self.state.data.snapshot();
                self.renderer.snapshot()?.save_png(&file)?;
                Ok(json!({"ok":true,"file":file}))
            }
        }
    }

    fn select(&self, wanted: &str) -> Result<Value> {
        let models = self.state.rescan()?;
        let id = models
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(wanted))
            .map(|m| &m.id)
            .with_context(|| format!("No model {wanted}"))?;
        self.state.library.manifest(id)?;
        self.state.configure(|s| s.model = id.clone());
        (self.refresh)();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
            self.renderer.keep_awake();
            let settings = self.state.settings.get();
            let chosen = &settings.model;
            if chosen != id {
                bail!("{chosen} was selected in the meantime");
            }
            let status = self.state.status.get();
            if status.active_model.as_ref() == Some(id) && status.render_error.is_empty() {
                return Ok(json!({"ok":true,"activeModel":id}));
            }
            if status.render_error.starts_with(&format!("{id} · ")) {
                bail!("{}", status.render_error);
            }
        }
        bail!("{id} was selected but did not load in time")
    }

    fn status(&self) -> Value {
        let settings = self.state.settings.get();
        let status = self.state.status.get();
        let controls = self.state.controls.get();
        let live = self.renderer.live();
        let (mut actions, mut on, mut expressions, mut sliders) = (vec![], vec![], vec![], vec![]);
        if let Some(active) = self.renderer.active() {
            let m = &active.manifest;
            for (i, a) in m.actions.iter().enumerate() {
                actions.push(a.label.clone());
                if live.is_on(i) {
                    on.push(a.label.clone());
                }
            }
            expressions.extend(m.expressions.iter().map(|e| e.label()));
            sliders.extend(control_values(&controls, &active.id, m).map(|(c, value)| {
                json!({"id":c.id,"label":c.label,"value":value,"min":c.min,"max":c.max})
            }));
        }
        // Channels held by hand instead of running automatically.
        let manual: Map<String, Value> = Channel::ALL
            .into_iter()
            .filter(|c| !settings.channels[*c].auto)
            .map(|c| (c.key().to_owned(), settings.channels[c].value.into()))
            .collect();
        json!({
            "ok": true,
            "model": settings.model,
            "activeModel": status.active_model,
            "renderError": status.render_error,
            "running": settings.running,
            "streaming": self.renderer.is_streaming(),
            "models": status.models.as_ref(),
            "actions": actions,
            "toggledOn": on,
            "expressions": expressions,
            "modelSettings": sliders,
            "manualChannels": manual,
        })
    }
}
