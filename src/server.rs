use crate::models;
use crate::{config, Action, Shared};
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{
        sse::{Event, KeepAlive},
        Html, IntoResponse, Response, Sse,
    },
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::{collections::HashMap, convert::Infallible, fs, time::Instant};
fn render(_overlay: bool) -> Html<String> {
    Html(
        "<!doctype html><meta charset=\"utf-8\"><title>Hoodie Avatar</title>\
         <body style=\"margin:0;background:#0c0f16;color:#eef2f7;font:15px system-ui;display:grid;place-items:center;height:100vh\">\
         <div style=\"text-align:center;max-width:460px;padding:24px\">\
         <h1 style=\"margin:0 0 8px;font-size:22px\">Hoodie Avatar (Native Rust)</h1>\
         <p style=\"color:#9aa8be;line-height:1.5\">The Studio and Avatar renderer now run natively in Rust (wgpu + WGSL). Use the native Hoodie Avatar window and connect OBS via Syphon (macOS) or Spout2 (Windows).</p>\
         </div></body>"
            .to_owned(),
    )
}
pub fn router(app: Shared) -> Router {
    let port = app.port;
    let mut r = Router::new();
    for p in ["/", "/studio", "/Vorschau.html", "/preview/index.html"] {
        r = r.route(p, get(|| async { render(false) }))
    }
    for p in ["/avatar", "/OBS.html"] {
        r = r.route(p, get(|| async { render(true) }))
    }
    r.route("/avatar.png", get(avatar_png))
        .route("/avatar.frag", get(shader))
        .route("/rig", get(profile).post(save_profile))
        .route(
            "/models/upload",
            post(upload_model).layer(DefaultBodyLimit::max(17 * 1024 * 1024)),
        )
        .route("/light", get(events).post(send_light))
        .route("/{action}", post(api))
        .layer(DefaultBodyLimit::max(8192))
        .layer(middleware::from_fn(
            move |req: Request<Body>, next: Next| async move {
                let host = req
                    .headers()
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if !(host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"))
                    || (req.method() == "POST"
                        && req
                            .headers()
                            .get(header::ORIGIN)
                            .and_then(|v| v.to_str().ok())
                            != Some(&format!("http://{host}")))
                {
                    return StatusCode::FORBIDDEN.into_response();
                }
                let mut res = next.run(req).await;
                for (k, v) in [
                    ("cache-control", "no-store"),
                    ("x-frame-options", "DENY"),
                    ("cross-origin-resource-policy", "same-origin"),
                ] {
                    res.headers_mut().insert(k, HeaderValue::from_static(v));
                }
                res
            },
        ))
        .with_state(app)
}
async fn avatar_png(State(a): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let cfg = a.get();
    let id = q
        .get("m")
        .map(String::as_str)
        .or(cfg["model"].as_str())
        .unwrap_or("default");
    if let Ok(dir) = models::folder(&a.file, id) {
        if let Ok(bytes) = fs::read(dir.join("avatar.png")) {
            return ([("content-type", "image/png")], bytes).into_response();
        }
    }
    StatusCode::NOT_FOUND.into_response()
}
async fn shader(State(a): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    if let Ok(dir) = models::folder(&a.file, q.get("m").map(String::as_str).unwrap_or("default")) {
        if let Ok(code) = fs::read_to_string(dir.join("avatar.frag")) {
            return code.into_response();
        }
    }
    StatusCode::NOT_FOUND.into_response()
}
async fn profile(State(a): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let id = q.get("m").map(String::as_str).unwrap_or("default");
    match models::folder(&a.file, id).and_then(|d| models::read(&d)) {
        Ok(v) => Json(v).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
async fn save_profile(State(a): State<Shared>, Json(data): Json<Value>) -> StatusCode {
    let Ok(dir) = models::folder(&a.file, data["model"].as_str().unwrap_or("")) else {
        return StatusCode::BAD_REQUEST;
    };
    let v = &data["rig"];
    if models::validate(v).is_err() {
        return StatusCode::BAD_REQUEST;
    }
    let _guard = a.settings.lock().unwrap();
    if config::store(&dir.join("rig.json"), v).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    a.send("rig", data);
    StatusCode::NO_CONTENT
}
async fn upload_model(State(a): State<Shared>, Json(data): Json<Value>) -> Response {
    let result = (|| -> anyhow::Result<String> {
        let raw_name = data["name"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing name"))?;
        let name = config::safe_model_name(raw_name)
            .ok_or_else(|| anyhow::anyhow!("filename must end in .png"))?;
        let b64 = data["data"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing image data"))?;
        let payload = b64.split_once(',').map(|(_, p)| p).unwrap_or(b64);
        let bytes = B64.decode(payload)?;
        models::import(&a.file, &name, &bytes)?;
        let name = format!("{}.png", &name[..name.len() - 4]);
        let models = models::scan(&a.file)?;
        a.report(json!({"models": models}));
        a.patch(json!({"model": name}), false)?;
        Ok(name)
    })();
    match result {
        Ok(name) => Json(json!({"ok": true, "model": name})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}
struct Viewer(Shared, i64);
impl Viewer {
    fn adjust(&self, n: i64) {
        let mut st = self.0.status.lock().unwrap();
        st["avatars"] = json!(st["avatars"].as_i64().unwrap() + self.1 * n);
        self.0.send("status", st.clone())
    }
}
impl Drop for Viewer {
    fn drop(&mut self) {
        self.adjust(-1)
    }
}
async fn events(
    State(a): State<Shared>,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let avatar = q.get("role").is_none_or(|s| s != "studio");
    let view = Viewer(a.clone(), avatar as i64);
    view.adjust(1);
    let mut rx = a.bus.subscribe();
    let stream = async_stream::stream! {
    let _view=view;
    let status=a.status.lock().unwrap().clone();let init=[("settings",a.get()),("status",status.clone()),("geometry",a.geo.lock().unwrap().clone()),("typing",json!(status["typingActive"]==true)),("meter",status["meter"].clone())];
    let mut it=init.into_iter();
    loop{
     let (k,v)=if let Some(e)=it.next(){e}else{match rx.recv().await{Ok(e)=>e,Err(_)=>break}};
     if avatar&&matches!(k,"meter"|"status"|"geometry"|"palette")||!avatar&&k=="light"||k=="meter"&&v.is_null(){continue}
     let event=Event::default().data(v.to_string());
     yield Ok::<_,Infallible>(if k=="light"{event}else{event.event(k)});
    }
    };
    Sse::new(stream).keep_alive(KeepAlive::default())
}
async fn send_light(State(a): State<Shared>, Json(v): Json<Vec<f64>>) -> StatusCode {
    if v.len() != 19 || v.iter().any(|x| !(0.0..=1.0).contains(x)) {
        return StatusCode::BAD_REQUEST;
    }
    let cfg = a.get();
    if cfg["send"] == true && cfg["obsSource"] == "" {
        a.send("light", json!(v))
    }
    StatusCode::NO_CONTENT
}
async fn api(
    State(a): State<Shared>,
    Path(path): Path<String>,
    Json(data): Json<Value>,
) -> Response {
    let result = (|| -> anyhow::Result<()> {
        match path.as_str() {
            "settings" => {
                if let Some(id) = data.get("model").and_then(Value::as_str) {
                    anyhow::ensure!(
                        models::folder(&a.file, id)?.join("avatar.png").is_file(),
                        "Unknown model"
                    );
                }
                a.patch(data, false)?
            }
            "open-models" => crate::mac::open(config::models_dir(&a.file).to_str().unwrap()),
            "connect" => {
                let key = data["password"].as_str().unwrap_or("");
                let s = a.get();
                if s["obsPort"] != data["obsPort"] {
                    anyhow::ensure!(
                        s["saved"] != true || !key.is_empty(),
                        "A password is required for a new port"
                    );
                    a.patch(
                        json!({"obsPort":data["obsPort"],"enabled":false,"saved":false}),
                        true,
                    )?;
                }
                a.cmd.send(Action::Connect(key.to_owned()))?;
            }
            "disconnect" | "forget" => {
                a.patch(json!({"enabled":false}), true)?;
                a.cmd.send(if path == "forget" {
                    Action::Forget
                } else {
                    Action::Disconnect
                })?;
            }
            "refresh" => a.send("refresh", Value::Null),
            "create-source" => {
                anyhow::ensure!(
                    a.status.lock().unwrap()["connected"] == true,
                    "OBS disconnected"
                );
                a.report(json!({"sourceFeedback": "Creating Browser Source in OBS…"}));
                a.send("create_source", Value::Null);
            }
            "models-refresh" => {
                let models = models::scan(&a.file)?;
                a.send("reload", Value::Null);
                a.report(json!({"models": models}));
            }
            "autostart" => {
                crate::mac::autostart(
                    data["enabled"]
                        .as_bool()
                        .ok_or_else(|| anyhow::anyhow!("enabled"))?,
                )?;
                a.report(json!({"autostart":crate::mac::startup_enabled()}))
            }
            "crop-preview" => {}
            _ => anyhow::bail!("Unknown action"),
        }
        Ok(())
    })();
    if result.is_err() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if path == "crop-preview" {
        *a.preview.lock().unwrap() = Some(Instant::now());
        if let Some((at, bytes)) = &*a.image.lock().unwrap() {
            if at.elapsed().as_secs() < 2 {
                return ([("content-type", "image/png")], bytes.clone()).into_response();
            }
        }
    }
    StatusCode::NO_CONTENT.into_response()
}
