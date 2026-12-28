#![allow(unexpected_cfgs)]
use anyhow::Result;
use security_framework::passwords;
use std::{env, fs, path::PathBuf, process::Command};
const SERVICE: &str = "local.hoodtuber.obs";
// Names used before the app was renamed.
const OLD_SERVICE: &str = "local.hoodie-avatar.obs";
const ACCOUNT: &str = "127.0.0.1";
pub fn read_password() -> Result<String> {
    if let Ok(key) = passwords::get_generic_password(SERVICE, ACCOUNT) {
        return Ok(String::from_utf8(key)?);
    }
    let key = String::from_utf8(passwords::get_generic_password(OLD_SERVICE, ACCOUNT)?)?;
    let _ = save_password(&key);
    Ok(key)
}
pub fn save_password(key: &str) -> Result<()> {
    Ok(passwords::set_generic_password(
        SERVICE,
        ACCOUNT,
        key.as_bytes(),
    )?)
}
pub fn forget_password() -> Result<()> {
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
    } else if path.exists() {
        fs::remove_file(path)?
    }
    Ok(())
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
}
/// Whether a key went down a moment ago. Reads a time, never the key.
pub fn key_pressed_recently() -> bool {
    // Combined session state, kCGEventKeyDown.
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(0, 10) };
    (0.0..0.24).contains(&seconds)
}
