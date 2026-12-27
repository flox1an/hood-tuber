#![allow(unexpected_cfgs)]
use crate::Shared;
use anyhow::Result;
use security_framework::passwords;
use serde_json::json;
use std::{env, fs, path::PathBuf, process::Command, time::Duration};
const SERVICE: &str = "local.hoodtuber.obs";
// Names used before the app was renamed.
const OLD_SERVICE: &str = "local.hoodie-avatar.obs";
const OLD_LAUNCH_AGENT: &str = "Library/LaunchAgents/local.hoodie-avatar.plist";
const ACCOUNT: &str = "127.0.0.1";
pub fn read() -> Result<String> {
    if let Ok(key) = passwords::get_generic_password(SERVICE, ACCOUNT) {
        return Ok(String::from_utf8(key)?);
    }
    let key = String::from_utf8(passwords::get_generic_password(OLD_SERVICE, ACCOUNT)?)?;
    let _ = save(&key);
    Ok(key)
}
pub fn save(key: &str) -> Result<()> {
    Ok(passwords::set_generic_password(
        SERVICE,
        ACCOUNT,
        key.as_bytes(),
    )?)
}
pub fn forget() -> Result<()> {
    for service in [SERVICE, OLD_SERVICE] {
        match passwords::delete_generic_password(service, ACCOUNT) {
            Ok(()) => {}
            Err(e) if e.code() == -25300 => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn open(url: &str) {
    let _ = Command::new("/usr/bin/open").arg(url).status();
}
fn launch_path() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap())
        .join("Library/LaunchAgents/local.hoodtuber.plist")
}
fn old_launch_path() -> PathBuf {
    PathBuf::from(env::var_os("HOME").unwrap()).join(OLD_LAUNCH_AGENT)
}
/// Replaces the login item of the former app name, so that it does not start instead.
pub fn migrate_autostart() {
    // Test runs with their own data folder leave the login items alone.
    if old_launch_path().is_file() && env::var_os("HOODTUBER_DATA").is_none() {
        let _ = autostart(true);
    }
}
pub fn startup_enabled() -> bool {
    launch_path().is_file()
}
pub fn autostart(enabled: bool) -> Result<()> {
    let path = launch_path();
    if enabled {
        let exe = env::current_exe()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let mut dict = plist::Dictionary::new();
        dict.insert("Label".into(), "local.hoodtuber".into());
        dict.insert(
            "ProgramArguments".into(),
            plist::Value::Array(vec![exe.to_string_lossy().to_string().into()]),
        );
        dict.insert("RunAtLoad".into(), true.into());
        let tmp = path.with_extension("tmp");
        plist::Value::Dictionary(dict).to_file_xml(&tmp)?;
        fs::rename(tmp, &path)?;
        let _ = fs::remove_file(old_launch_path());
    } else if let Err(error) = fs::remove_file(old_launch_path()) {
        anyhow::ensure!(error.kind() == std::io::ErrorKind::NotFound, error);
    }
    if !enabled && path.exists() {
        fs::remove_file(path)?
    }
    Ok(())
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
}
pub async fn typing(a: Shared) {
    let mut active = false;
    let mut enabled = false;
    loop {
        let keys = {
            let cfg = a.settings.lock().unwrap();
            a.capabilities.load(std::sync::atomic::Ordering::Relaxed) & 2 != 0
                && cfg["typing"] == "keys"
        };
        // Combined session state, kCGEventKeyDown. No event tap or key data.
        let now =
            keys && (0.0..0.24).contains(&unsafe { CGEventSourceSecondsSinceLastEventType(0, 10) });
        if enabled != keys {
            enabled = keys;
            a.report(json!({"keyState":if keys{"Keyboard activity monitoring active"}else{""}}))
        }
        if active != now {
            active = now;
            a.status.lock().unwrap()["typingActive"] = json!(active);
            a.send("typing", json!(active));
        }
        tokio::time::sleep(Duration::from_millis(if keys { 50 } else { 250 })).await
    }
}
