//! Native desktop integration. No dependency on rendering or the application state.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const SERVICE: &str = "local.hoodtuber.obs";
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const ACCOUNT: &str = "127.0.0.1";
// The macOS and Windows stores may still contain credentials from before the rename.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const OLD_SERVICE: &str = "local.hoodie-avatar.obs";

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use self::windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod fallback;
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub use fallback::*;

/// Whether [`key_pressed_recently`] can answer at all.
pub const SEES_KEYBOARD: bool = cfg!(any(target_os = "macos", target_os = "windows"));

pub const fn output_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Syphon"
    }
    #[cfg(target_os = "windows")]
    {
        "Spout2"
    }
    #[cfg(target_os = "linux")]
    {
        "Vulkan Capture"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "GPU Output"
    }
}

pub const fn backend_label() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Pure Rust · wgpu Push Constants · Metal + Syphon"
    }
    #[cfg(target_os = "windows")]
    {
        "Pure Rust · wgpu Push Constants · DirectX 12 + Spout2"
    }
    #[cfg(target_os = "linux")]
    {
        "Pure Rust · wgpu Push Constants · Vulkan (Window Capture / obs-vkcapture)"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "Pure Rust · wgpu Push Constants"
    }
}

pub const fn keychain_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS Keychain"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows Credential Manager"
    }
    #[cfg(target_os = "linux")]
    {
        "Secret Service (secret-tool)"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        "System Keyring"
    }
}

pub const fn shortcut_modifier() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Ctrl+Option"
    }
    #[cfg(not(target_os = "macos"))]
    {
        "Ctrl+Alt"
    }
}

pub const fn os_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Linux"
    }
}
