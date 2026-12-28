//! Local control of the running app for `hoodtuber status|select|play|snapshot`.
//! One JSON line per request over a Unix socket that only this user can open.
use super::render::Renderer;
use crate::{engine::offline, settings::Channel, state::Shared};
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
#[cfg(unix)]
use std::os::unix::{fs::PermissionsExt, net::UnixListener};
#[cfg(windows)]
use uds_windows::UnixListener;
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    thread,
    time::{Duration, Instant},
};

struct Server {
    state: Shared,
    renderer: Renderer,
    /// Shows a change made from outside in the window.
    refresh: Box<dyn Fn() + Send>,
}

pub fn spawn(state: Shared, renderer: Renderer, refresh: impl Fn() + Send + 'static) {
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
            let reply = serde_json::from_str::<Value>(&line)
                .map_err(Into::into)
                .and_then(|request| server.handle(&request))
                .unwrap_or_else(|error| json!({"ok":false,"error":format!("{error:#}")}));
            let _ = writeln!(stream, "{reply}");
        }
    });
}

impl Server {
    fn handle(&self, request: &Value) -> Result<Value> {
        self.renderer.keep_awake();
        let text = |k: &str| {
            request[k]
                .as_str()
                .with_context(|| format!("Missing {k}"))
        };
        match text("cmd")? {
            "status" => Ok(self.status()),
            "rescan" => {
                self.state.rescan()?;
                (self.refresh)();
                Ok(json!({"ok":true}))
            }
            "select" => self.select(text("id")?),
            "play" => {
                let note = self.renderer.play(text("name")?)?;
                Ok(json!({"ok":true,"note":note}))
            }
            "snapshot" => {
                let (mut pixels, size) = self.renderer.snapshot()?;
                // Written beside the settings; the caller copies it where it wants it.
                let file = self.state.data.snapshot();
                offline::write_png(&file, &mut pixels, size)?;
                Ok(json!({"ok":true,"file":file}))
            }
            other => bail!("Unknown command {other}"),
        }
    }

    fn select(&self, wanted: &str) -> Result<Value> {
        let models = self.state.rescan()?;
        let id = models
            .iter()
            .map(|m| m.id.clone())
            .find(|id| id.eq_ignore_ascii_case(wanted))
            .with_context(|| format!("No model {wanted}"))?;
        self.state.library.manifest(&id)?;
        self.state.configure(|s| s.model = id.clone());
        (self.refresh)();
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
            self.renderer.keep_awake();
            let chosen = self.state.settings.get().model.clone();
            if chosen != id {
                bail!("{chosen} was selected in the meantime");
            }
            let status = self.state.status.get();
            if status.active_model.as_ref() == Some(&id) && status.render_error.is_empty() {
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
            let saved = controls.get(&active.id);
            sliders.extend(m.controls.iter().map(|c| {
                let value = saved.and_then(|s| s.get(&c.id)).unwrap_or(&c.default);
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
            "models": status.models,
            "actions": actions,
            "toggledOn": on,
            "expressions": expressions,
            "modelSettings": sliders,
            "manualChannels": manual,
        })
    }
}
