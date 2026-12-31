//! The connection against a small stand-in for OBS. The password is always
//! empty: a real one would end up in the password store of this computer.
use super::*;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use hoodtuber_core::{
    data::DataDir,
    library::Library,
    settings::{AudioSource, Settings},
    state::{AppState, Status},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Instant};
use tokio::{net::TcpListener, sync::mpsc::UnboundedSender};
use tokio_tungstenite::{
    accept_async,
    tungstenite::{protocol::CloseFrame, Message},
};

fn red_picture() -> String {
    let mut png = vec![];
    let mut encoder = png::Encoder::new(&mut png, 32, 18);
    encoder.set_color(png::ColorType::Rgb);
    let pixels = [255, 0, 0].repeat(32 * 18);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    format!("data:image/png;base64,{}", B64.encode(png))
}

fn answer(kind: &str) -> Value {
    match kind {
        "GetSceneList" => json!({"scenes": [{"sceneName": "Main"}]}),
        "GetInputList" => json!({"inputs": [{"inputName": "Mic"}, {"inputName": "Desk"}]}),
        "GetCurrentProgramScene" => json!({"currentProgramSceneName": "Main"}),
        "GetInputMute" => json!({"inputMuted": false}),
        "GetSourceScreenshot" => json!({"imageData": red_picture()}),
        "GetSceneItemList" => json!({"sceneItems": [{
            "sourceName": "Desk", "sceneItemEnabled": true,
            "sceneItemTransform": {"sourceWidth": 1920, "sourceHeight": 1080}
        }]}),
        _ => json!({}),
    }
}

/// Serves connections until the test is over. `drop` ends the current one.
async fn serve(
    listener: TcpListener,
    reject: bool,
    asked: UnboundedSender<String>,
    drop: Arc<tokio::sync::Notify>,
) {
    let hash = |text: String| B64.encode(Sha256::digest(text));
    while let Ok((stream, _)) = listener.accept().await {
        let mut ws = accept_async(stream).await.unwrap();
        let _ = asked.send("connection".into());
        let hello = json!({"op": 0, "d": {"authentication": {"salt": "s", "challenge": "c"}}});
        ws.send(Message::text(hello.to_string())).await.unwrap();
        let mut meters = tokio::time::interval(Duration::from_millis(30));
        let mut identified = false;
        loop {
            let message = tokio::select! {
                _ = drop.notified() => break,
                _ = meters.tick(), if identified => {
                    let levels = json!({"inputs": [{"inputName": "Mic", "inputLevelsMul": [[0.5, 0.5, 0.5]]}]});
                    let event = json!({"op": 5, "d": {"eventType": "InputVolumeMeters", "eventData": levels}});
                    let _ = ws.send(Message::text(event.to_string())).await;
                    continue;
                }
                message = ws.next() => message,
            };
            let text = match message {
                Some(Ok(Message::Text(text))) => text,
                Some(Ok(Message::Ping(_))) => continue,
                _ => break,
            };
            let packet: Value = serde_json::from_str(&text).unwrap();
            let d = &packet["d"];
            match packet["op"].as_i64() {
                Some(1) => {
                    assert_eq!(d["authentication"], hash(hash("s".into()) + "c"));
                    if reject {
                        let reason = CloseFrame {
                            code: 4009.into(),
                            reason: "".into(),
                        };
                        let _ = ws.close(Some(reason)).await;
                        break;
                    }
                    identified = true;
                    let _ = ws
                        .send(Message::text(json!({"op": 2, "d": {}}).to_string()))
                        .await;
                }
                Some(6) => {
                    let kind = d["requestType"].as_str().unwrap();
                    let _ = asked.send(kind.into());
                    let reply = json!({"op": 7, "d": {
                        "requestId": d["requestId"],
                        "requestStatus": {"result": true, "code": 100},
                        "responseData": answer(kind),
                    }});
                    let _ = ws.send(Message::text(reply.to_string())).await;
                }
                _ => {}
            }
        }
    }
}

struct Studio {
    state: Shared,
    obs: Obs,
    asked: mpsc::UnboundedReceiver<String>,
    drop: Arc<tokio::sync::Notify>,
}

async fn studio(name: &str, reject: bool) -> Studio {
    let root = std::env::temp_dir().join(format!("hoodtuber-obs-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let settings = Settings {
        obs_port: listener.local_addr().unwrap().port(),
        audio_source: AudioSource::Obs,
        mic: "Mic".into(),
        obs_source: "Desk".into(),
        ..Default::default()
    };
    let mut status = Status::default();
    status.capabilities.ambient = true;
    let state = AppState::new(Library::new(DataDir::new(&root), None), settings, status);
    let (tx, asked) = mpsc::unbounded_channel();
    let drop = Arc::new(tokio::sync::Notify::new());
    tokio::spawn(serve(listener, reject, tx, drop.clone()));
    let obs = spawn(state.clone());
    Studio {
        state,
        obs,
        asked,
        drop,
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "waiting for {what}"
        );
        sleep(Duration::from_millis(10)).await;
    }
}

fn dark(state: &Shared) -> bool {
    state.signals.lights().iter().all(|v| *v == 0.)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_from_connecting_to_leaving() {
    let Studio {
        state,
        obs,
        mut asked,
        drop,
    } = studio("session", false).await;
    obs.connect(state.settings.get().obs_port, String::new());
    until("sources", || state.status.get().inputs.len() == 2).await;
    assert!(state.status.get().connected && state.settings.get().enabled);
    until("light", || {
        !dark(&state) && state.status.get().light == LightState::Active
    })
    .await;
    until("mouth", || state.signals.mouth() > 0.).await;
    until("scene", || {
        state
            .status
            .get()
            .placement
            .as_ref()
            .is_some_and(|p| p.width == 1920.)
    })
    .await;

    obs.create_source();
    until("new source", || {
        state.status.get().source_feedback.starts_with("Created")
    })
    .await;

    // Another character that ignores the light.
    state.status.update(|s| s.capabilities.ambient = false);
    until("darkness", || {
        dark(&state) && state.status.get().light == LightState::Off
    })
    .await;
    state.status.update(|s| s.capabilities.ambient = true);
    until("light again", || !dark(&state)).await;

    // OBS restarts. What was clicked in between must not happen afterwards.
    drop.notify_one();
    until("loss", || !state.status.get().connected).await;
    assert!(dark(&state) && state.signals.mouth() == 0.);
    obs.create_source();
    while asked.try_recv().is_ok() {}
    until("return", || state.status.get().connected).await;
    until("light after return", || !dark(&state)).await;
    let mut later = vec![];
    while let Ok(kind) = asked.try_recv() {
        later.push(kind);
    }
    assert!(!later.contains(&"CreateInput".to_owned()), "{later:?}");

    obs.disconnect();
    until("goodbye", || !state.status.get().connected).await;
    assert!(!state.settings.get().enabled && dark(&state));
    while asked.try_recv().is_ok() {}
    sleep(RETRY * 3).await;
    assert!(asked.try_recv().is_err(), "connected again after leaving");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_password_is_not_tried_again() {
    let Studio {
        state,
        obs,
        mut asked,
        ..
    } = studio("password", true).await;
    obs.connect(state.settings.get().obs_port, String::new());
    until("rejection", || {
        state.status.get().message == "OBS password rejected"
    })
    .await;
    sleep(RETRY * 3).await;
    assert_eq!(asked.recv().await.as_deref(), Some("connection"));
    assert!(asked.try_recv().is_err());
    assert!(!state.settings.get().enabled);
}
