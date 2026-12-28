use crate::Shared;
use anyhow::{bail, Result};
use std::{process::Command, time::Duration};

pub fn read() -> Result<String> {
    bail!("Credential storage is not yet implemented on this platform")
}

pub fn save(_key: &str) -> Result<()> {
    bail!("Credential storage is not yet implemented on this platform")
}

pub fn forget() -> Result<()> {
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

pub async fn typing(_a: Shared) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}
