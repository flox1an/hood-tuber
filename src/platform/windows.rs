use crate::Shared;
use anyhow::{anyhow, Result};
use serde_json::json;
use std::{env, ffi::OsStr, os::windows::ffi::OsStrExt, process::Command, time::Duration};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND},
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
            CRED_TYPE_GENERIC,
        },
        System::{
            Registry::{
                RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
                HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
            },
            SystemInformation::GetTickCount,
        },
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    },
};

const TARGET: &str = "local.hoodtuber.obs";
const OLD_TARGET: &str = "local.hoodie-avatar.obs";
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "HoodTuber";

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn read_target(target: &str) -> Result<String> {
    let target_w = wide(target);
    let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, 0, &mut ptr)?;
        if ptr.is_null() {
            return Err(anyhow!("Empty Windows Credential Manager entry"));
        }
        let cred = &*ptr;
        let bytes = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
                .to_vec()
        };
        CredFree(ptr.cast());
        Ok(String::from_utf8(bytes)?)
    }
}

pub fn read() -> Result<String> {
    if let Ok(key) = read_target(TARGET) {
        return Ok(key);
    }
    let key = read_target(OLD_TARGET)?;
    let _ = save(&key);
    Ok(key)
}

pub fn save(key: &str) -> Result<()> {
    let mut target_w = wide(TARGET);
    let mut user_w = wide("127.0.0.1");
    let mut blob = key.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user_w.as_mut_ptr()),
        ..Default::default()
    };
    unsafe {
        CredWriteW(&cred, 0)?;
    }
    Ok(())
}

pub fn forget() -> Result<()> {
    for target in [TARGET, OLD_TARGET] {
        let target_w = wide(target);
        unsafe {
            match CredDeleteW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, 0) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

pub fn open(url: &str) {
    let _ = Command::new("explorer.exe").arg(url).spawn();
}

pub fn startup_enabled() -> bool {
    let subkey_w = wide(RUN_SUBKEY);
    let name_w = wide(RUN_VALUE);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let exists = RegQueryValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            None,
            None,
            None,
            None,
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn autostart(enabled: bool) -> Result<()> {
    let subkey_w = wide(RUN_SUBKEY);
    let name_w = wide(RUN_VALUE);
    let mut hkey = HKEY::default();
    unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .ok()?;
        let res = if enabled {
            let exe = env::current_exe()?;
            let cmd = format!("\"{}\"", exe.display());
            let data_w = wide(&cmd);
            let bytes = std::slice::from_raw_parts(
                data_w.as_ptr().cast::<u8>(),
                data_w.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_SZ, Some(bytes)).ok()
        } else {
            let err = RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr()));
            if err == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                err.ok()
            }
        };
        let _ = RegCloseKey(hkey);
        res?;
    }
    Ok(())
}

fn idle_ms() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            GetTickCount().wrapping_sub(info.dwTime)
        } else {
            u32::MAX
        }
    }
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
        // Polls elapsed time since last user input via GetLastInputInfo.
        // No hooks, keycodes, or window names are read.
        let now = keys && idle_ms() < 240;
        if enabled != keys {
            enabled = keys;
            a.report(json!({"keyState": if keys { "Input activity monitoring active" } else { "" }}));
        }
        if active != now {
            active = now;
            a.status.lock().unwrap()["typingActive"] = json!(active);
            a.send("typing", json!(active));
        }
        tokio::time::sleep(Duration::from_millis(if keys { 50 } else { 250 })).await;
    }
}
