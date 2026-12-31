use anyhow::{bail, Result};
use std::process::Command;

pub fn read_password() -> Result<String> {
    bail!("Credential storage is not yet implemented on this platform")
}

pub fn save_password(_key: &str) -> Result<()> {
    bail!("Credential storage is not yet implemented on this platform")
}

pub fn forget_password() -> Result<()> {
    Ok(())
}

pub fn open(url: &str) {
    let _ = Command::new("xdg-open").arg(url).spawn();
}

pub fn startup_enabled() -> bool {
    false
}

pub fn autostart(_enabled: bool) -> Result<()> {
    bail!("Launch at login is not yet implemented on this platform")
}

pub fn key_pressed_recently() -> bool {
    false
}
