//! The connection to OBS: microphone level, scene light and the avatar's place
//! in the scene. This file decides when to connect; `session` is one connection.
mod mic;
#[cfg(test)]
mod server_test;
mod session;

use hoodtuber_core::state::{LightState, Shared};
use hoodtuber_platform as platform;
use session::End;
use std::time::Duration;
use tokio::{sync::mpsc, time::sleep};

const RETRY: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 4000 });

enum Connection {
    /// Empty to use the stored password.
    Connect(String),
    Disconnect,
    Forget,
}

/// Work for a running connection. Without one it is dropped.
enum Request {
    RefreshSources,
    CreateSource,
}

#[derive(Clone)]
pub struct Obs {
    connection: mpsc::UnboundedSender<Connection>,
    requests: mpsc::UnboundedSender<Request>,
    state: Shared,
}

impl Obs {
    pub fn connect(&self, port: u16, password: String) {
        let changed = self.state.settings.get().obs_port != port;
        if changed {
            // The stored password belongs to the other port.
            self.state.configure(|s| {
                s.obs_port = port;
                s.enabled = false;
                s.saved = false;
            });
        }
        let _ = self.connection.send(Connection::Connect(password));
    }
    pub fn disconnect(&self) {
        self.state.configure(|s| s.enabled = false);
        let _ = self.connection.send(Connection::Disconnect);
    }
    pub fn forget_password(&self) {
        self.state.configure(|s| s.enabled = false);
        let _ = self.connection.send(Connection::Forget);
    }
    pub fn refresh_sources(&self) {
        let _ = self.requests.send(Request::RefreshSources);
    }
    /// Adds the avatar to the scene that is live in OBS.
    pub fn create_source(&self) {
        self.state.status.update(|s| {
            s.source_feedback = format!("Creating {} source in OBS…", platform::output_name());
        });
        let _ = self.requests.send(Request::CreateSource);
    }
}

pub fn spawn(state: Shared) -> Obs {
    let (connection, rx_connection) = mpsc::unbounded_channel();
    let (requests, rx_requests) = mpsc::unbounded_channel();
    tokio::spawn(run(state.clone(), rx_connection, rx_requests));
    Obs {
        connection,
        requests,
        state,
    }
}

async fn run(
    state: Shared,
    mut connection: mpsc::UnboundedReceiver<Connection>,
    mut requests: mpsc::UnboundedReceiver<Request>,
) {
    let report = |message: &str, password_error: String| {
        state.status.update(|s| {
            s.message = message.to_owned();
            s.password_error = password_error;
        });
    };
    let mut next = state
        .settings
        .get()
        .enabled
        .then(|| Connection::Connect(String::new()));
    loop {
        let action = match next.take() {
            Some(action) => action,
            None => match connection.recv().await {
                Some(action) => action,
                None => return,
            },
        };
        let mut password = match action {
            Connection::Connect(password) => password,
            Connection::Disconnect => continue,
            Connection::Forget => {
                let forgotten = platform::forget_password().is_ok();
                if forgotten {
                    state.configure(|s| s.saved = false);
                    state.flush();
                }
                state.status.update(|s| {
                    s.password_error = if forgotten {
                        String::new()
                    } else {
                        format!("Could not update {}.", platform::keychain_name())
                    }
                });
                continue;
            }
        };
        let saved = state.settings.get().saved;
        let mut remember = !password.is_empty() || !saved;
        report("Connecting to OBS…", String::new());
        if saved && password.is_empty() {
            match tokio::task::spawn_blocking(platform::read_password).await {
                Ok(Ok(stored)) => password = stored,
                _ => {
                    report(
                        "OBS disconnected",
                        format!(
                            "{} is locked or unavailable. Allow access or enter the password manually.",
                            platform::keychain_name()
                        ),
                    );
                    continue;
                }
            }
        }
        loop {
            // Clicks from before this connection are not meant for it.
            while requests.try_recv().is_ok() {}
            let end = tokio::select! {
                action = connection.recv() => {
                    next = action;
                    None
                }
                end = session::run(&state, &password, &mut remember, &mut requests) => Some(end),
            };
            disconnected(&state);
            match end {
                None => break,
                Some(End::Password) => {
                    state
                        .status
                        .update(|s| s.message = "OBS password rejected".into());
                    break;
                }
                Some(End::Lost) => {}
            }
            state.status.update(|s| {
                s.message = format!("Waiting for OBS · retrying in {} s", RETRY.as_secs())
            });
            tokio::select! {
                action = connection.recv() => {
                    next = action;
                    break;
                }
                _ = sleep(RETRY) => {}
            }
        }
    }
}

/// Lets go of everything that came from OBS.
fn disconnected(state: &Shared) {
    state.signals.set_lights([0.; 19]);
    state.signals.set_voice(mic::SILENT_DB, 0.);
    state.status.update(|s| {
        s.connected = false;
        s.message = "OBS disconnected".into();
        s.light = LightState::Off;
        s.placement = None;
    });
}
