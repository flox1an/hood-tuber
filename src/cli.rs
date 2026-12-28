//! Commands for people and agents: manage the library and talk to the running app.
use crate::{config, engine::offline, models};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use uds_windows::UnixStream;
use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind, Write},
    path::{Path, PathBuf},
    time::Duration,
};

pub const COMMANDS: &[&str] = &[
    "guide", "models", "new", "install", "status", "select", "play", "snapshot",
];

/// The guide is the repository's RIGGING.md; these are the files it refers to.
const GUIDE: &str = include_str!("../RIGGING.md");
const GUIDE_FILES: &[(&str, &str)] = &[
    ("grid.py", include_str!("../tools/grid.py")),
    ("sheet.py", include_str!("../tools/sheet.py")),
    ("layerlib.py", include_str!("../tools/layerlib.py")),
    ("cut_starlight.py", include_str!("../tools/cut_starlight.py")),
    ("cut_panda.py", include_str!("../tools/cut_panda.py")),
    ("poses.json", include_str!("../examples/poses.json")),
];

pub fn socket_path(settings: &Path) -> PathBuf {
    settings.with_file_name("control.sock")
}

/// Sends one request to the running app; `None` if it is not running.
fn ask(settings: &Path, request: &Value) -> Result<Option<Value>> {
    let mut stream = match UnixStream::connect(socket_path(settings)) {
        Ok(s) => s,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            return Ok(None)
        }
        Err(e) => return Err(e.into()),
    };
    stream.set_read_timeout(Some(Duration::from_secs(40)))?;
    writeln!(stream, "{request}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(Some(serde_json::from_str(&line)?))
}

fn print(text: &str) -> Result<()> {
    match std::io::stdout().write_all(text.as_bytes()) {
        // `guide | head` closes the pipe early.
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
        other => Ok(other?),
    }
}

fn guide(topic: Option<&str>) -> Result<()> {
    if let Some(name) = topic {
        let file = GUIDE_FILES.iter().find(|(n, _)| *n == name);
        return print(file.with_context(|| format!("No guide file {name}"))?.1);
    }
    let (settings, _) = config::load()?;
    let names: Vec<_> = GUIDE_FILES.iter().map(|(n, _)| *n).collect();
    print(&format!(
        "<!-- This installation\n  program: {}\n  library: {}\n  files:   hoodtuber guide <{}>\n-->\n\n{GUIDE}",
        std::env::current_exe()?.display(),
        config::models_dir(&settings).display(),
        names.join("|"),
    ))
}

pub fn run(args: &[String]) -> Result<Value> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if let ["guide", rest @ ..] = words.as_slice() {
        guide(rest.first().copied())?;
        return Ok(Value::Null);
    }
    let (settings, _) = config::load()?;
    let root = config::models_dir(&settings);
    // A running app learns about new characters; without one there is nothing to tell.
    let announce = || ask(&settings, &json!({"cmd":"rescan"})).map(|r| r.is_some());
    let live = |request: Value| -> Result<Value> {
        let reply = ask(&settings, &request)?.context("HoodTuber is not running")?;
        ensure!(
            reply["ok"] == true,
            "{}",
            reply["error"].as_str().unwrap_or("Request failed")
        );
        Ok(reply)
    };
    Ok(match words.as_slice() {
        ["models"] => {
            let found: Vec<Value> = models::scan(&settings)?
                .into_iter()
                .map(|mut m| {
                    m["path"] = json!(root.join(m["id"].as_str().unwrap_or("")));
                    m
                })
                .collect();
            json!({"ok":true,"library":root,"models":found})
        }
        ["new", image, name] => {
            let bytes = fs::read(image).with_context(|| format!("Cannot read {image}"))?;
            let id = models::import(&settings, &format!("{name}.png"), &bytes)?;
            json!({"ok":true,"id":id,"path":root.join(&id),"appNotified":announce()?})
        }
        ["install", source] | ["install", source, "--replace"] => {
            let source = fs::canonicalize(source)?;
            let id = models::add(&settings, &source, words.len() == 3, |staged| {
                offline::run(&["validate".into(), staged.to_string_lossy().into_owned()])
                    .map(drop)
            })?;
            json!({"ok":true,"id":id,"path":root.join(&id),"appNotified":announce()?})
        }
        ["status"] => live(json!({"cmd":"status"}))?,
        ["select", id] => live(json!({"cmd":"select","id":id}))?,
        ["play", name] => live(json!({"cmd":"play","name":name}))?,
        ["snapshot", target] => {
            let reply = live(json!({"cmd":"snapshot"}))?;
            let file = reply["file"].as_str().context("No picture")?;
            fs::copy(file, target).with_context(|| format!("Cannot write {target}"))?;
            json!({"ok":true,"file":target})
        }
        _ => bail!("Wrong arguments (try --help)"),
    })
}
