//! Linux platform services:
//! - Credential storage via FreeDesktop Secret Service (`secret-tool`)
//! - Autostart via FreeDesktop `~/.config/autostart/hoodtuber.desktop`
//! - File/URL opening via `xdg-open`
//! - Display server & `obs-vkcapture` environment detection

use crate::Shared;
use anyhow::{anyhow, bail, Result};
use std::{
    env, fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};

const SERVICE: &str = "local.hoodtuber.obs";
const ACCOUNT: &str = "127.0.0.1";

pub fn is_wayland() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some()
        || env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

pub fn vkcapture_env_active() -> bool {
    env::var("OBS_VKCAPTURE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub fn read() -> Result<String> {
    let out = Command::new("secret-tool")
        .args(["lookup", "service", SERVICE, "account", ACCOUNT])
        .output()
        .map_err(|e| anyhow!("secret-tool unavailable ({e})"))?;
    if !out.status.success() {
        bail!("OBS password not found in Secret Service");
    }
    Ok(String::from_utf8(out.stdout)?.trim_end_matches(&['\r', '\n'][..]).to_owned())
}

pub fn save(key: &str) -> Result<()> {
    let mut child = Command::new("secret-tool")
        .args([
            "store",
            "--label=HoodTuber OBS WebSocket",
            "service",
            SERVICE,
            "account",
            ACCOUNT,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("secret-tool unavailable ({e})"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(key.as_bytes())?;
    }
    let status = child.wait()?;
    if !status.success() {
        bail!("secret-tool failed to store password");
    }
    Ok(())
}

pub fn forget() -> Result<()> {
    let _ = Command::new("secret-tool")
        .args(["clear", "service", SERVICE, "account", ACCOUNT])
        .status();
    Ok(())
}

pub fn open(url: &str) {
    let _ = Command::new("xdg-open").arg(url).spawn();
}

fn autostart_path() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("autostart/hoodtuber.desktop")
}

pub fn startup_enabled() -> bool {
    autostart_path().is_file()
}

pub fn autostart(enabled: bool) -> Result<()> {
    let path = autostart_path();
    if enabled {
        let exe = env::current_exe()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=HoodTuber\n\
             Comment=2D VTuber studio for OBS\n\
             Exec=\"{}\"\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        let tmp = path.with_extension("desktop.tmp");
        fs::write(&tmp, content)?;
        fs::rename(tmp, &path)?;
    } else if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub async fn typing(_a: Shared) {
    // Global keyboard idle polling is restricted on Wayland compositors by design.
    // Simulated typing ("demo") and "off" work identically on all Linux desktops.
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
