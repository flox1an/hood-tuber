# Windows Setup Guide

**Status:** Actively supported (Windows 10 / 11 x64, DirectX 12 + Spout2 + Windows Credential Manager + Global Hotkeys).

## Requirements

- Windows 10 (1803 or newer) or Windows 11 (64-bit)
- GPU with **DirectX 12** support
- **OBS Studio** for Windows (with built-in WebSocket v5)
- **OBS Spout2 Plugin** (`obs-spout2-plugin`) for zero-copy transparent GPU texture output
- Optional for building from source: [Rust](https://rustup.rs/) with MSVC toolchain (`x86_64-pc-windows-msvc`) and Visual Studio Build Tools

## 1. Install Spout2 for OBS

1. Download and install the latest **OBS Spout2 Plugin** (`obs-spout2-plugin`) into your OBS Studio installation.
2. Restart OBS Studio.
3. Under **Sources → +**, verify that **Spout2 Capture** is listed.

> **Dual-GPU laptop note:** Make sure HoodTuber and OBS run on the **same GPU** (*Windows Settings → System → Display → Graphics*). Otherwise DirectX / Spout2 cannot share the texture across GPUs.

## 2. Build, Package, or Launch HoodTuber

:::os
@windows
```powershell
# Build and run from source
cargo run --release

# Or build a distributable folder + dist\HoodTuber-Windows.zip
.\scripts\package.ps1

# Launch packaged binary
.\dist\HoodTuber-Windows\hoodtuber.exe
```
@macos
```sh
cargo run --release
./scripts/package.sh
open dist/HoodTuber.app
```
@linux
```sh
cargo run --release
```
:::

## 3. Enable OBS WebSocket

1. In OBS, open **Tools → WebSocket Server Settings**.
2. Enable **WebSocket Server** and **Authentication** (default port: `4455`).
3. Copy the password from **Show Connect Info**.
4. In HoodTuber under **Setup → OBS**, enter port `4455` and the password, then click **Connect to OBS**.

Your password is stored securely in **Windows Credential Manager** under target `local.hoodtuber.obs`.

## 4. Add the Avatar Source in OBS (Spout2)

You can create the source in one click via **Create Avatar Source in OBS** (under **Setup → OBS**), or manually:

1. Click **Sources → + → Spout2 Capture**.
2. Select sender **HoodTuber**.
3. Set **Composite Mode** to **Alpha** (transparency enabled).
4. Keep the source name set to `Avatar` for automatic position tracking.

*Fallback without Spout2:* **Game Capture** with **Allow Transparency** targeting the HoodTuber window.

### Resolution & Output FPS

HoodTuber renders at **1120 × 1120** px by default. Under **Setup → App**, you can change **Spout2 resolution** (`1120`, `2240`, `3360`) and **Spout2 Output FPS** (`30 FPS` or `60 FPS`) live.

## 5. Configure Audio & Lip-Sync

![HoodTuber Setup → Audio with sensitivity meter and mouth shapes](../assets/screenshots/app-studio-audio.png)

Under **Setup → Audio**, choose an **Input Source**:

- **`OBS` (recommended):** An OBS mixer input (e.g., `Mic/Aux`) drives open/close and mute. Optionally enable **Shape the mouth from speech** under **MOUTH SHAPES** with a local microphone for vowel shapes (**O, E, I, S**).
- **`Microphone`:** A local WASAPI input device drives lip-sync and optional mouth shapes directly (no duplicate picker).
- **`No input`:** Disables audio capture completely.

### Windows Microphone Privacy

If no audio level arrives:
- Open **Settings → Privacy & Security → Microphone**.
- Enable **Microphone access** and **Let desktop apps access your microphone**.

## 6. Ambient Lighting

1. Keep background sources in a separate OBS scene without the avatar.
2. Select that scene under **Setup → Light**.
3. Verify the 6 sampling patches with **Inspect & Adjust Light Crop**.

## 7. Local Storage, Autostart & Global Hotkeys

- Settings: `%APPDATA%\HoodTuber\settings.json`
- Characters/models: `%APPDATA%\HoodTuber\models\`
- OBS password: Windows Credential Manager (`local.hoodtuber.obs`)
- Launch at login: Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`HoodTuber`), toggled in **Setup → App**
- Input activity: Polls elapsed idle time via `GetLastInputInfo` (no hooks, keycodes, or window names)
- Global hotkeys: `Ctrl+Alt+1–9` (actions), `Ctrl+Alt+Shift+1–7` (expressions)

## Troubleshooting

- **Spout2 shows nothing:** Ensure OBS and HoodTuber run on the same GPU (set both to the same GPU in Windows Graphics settings) and restart OBS after installing `obs-spout2-plugin`.
- **No microphone signal:** Check Windows microphone privacy settings and make sure another app hasn't locked the device in exclusive mode.
- **OBS WebSocket rejects connection:** Confirm port `4455` and password; click *Forget password* in **Setup → OBS** to clear Windows Credential Manager if needed.
