# HoodTuber Offline Setup & Documentation

Welcome to the documentation for **HoodTuber** — a native 2D VTuber studio built in Rust for OBS.

This guide works **completely offline** (both as plain Markdown files and via the static docs site `docs/index.html`) and covers setup on **macOS**, **Windows**, and **Linux**. Use the **macOS / Windows / Linux** switch on any example (or in the top bar) to adapt all commands to your OS.

![HoodTuber interface — Hoodie v2 preview and Setup → Audio](../assets/screenshots/app-studio-audio.png)

> **Tip:** In the latest app build, **Setup → Audio** provides a segmented control to switch between **No input**, **OBS** (with optional mouth shapes), and **Microphone**.

## Platform Status at a Glance

| Platform | GPU / Renderer | OBS Output | Status |
| --- | --- | --- | --- |
| **macOS** (Apple Silicon) | Metal (`wgpu`) | Syphon Metal Server (with transparency) | Actively supported |
| **Windows** (10 / 11 x64) | DirectX 12 (`wgpu`) | Spout2 (`D3D11On12` shared texture) | Actively supported |
| **Linux** (Wayland & X11) | Vulkan (`wgpu`) | Window Capture & `obs-vkcapture` (DMA-BUF) | Actively supported |

## Quick Launch & Build

:::os
@macos
```sh
# Launch prebuilt app bundle
open dist/HoodTuber.app

# Or build & run from source
cargo run --release
```
@windows
```powershell
# Launch packaged executable
.\dist\HoodTuber-Windows\hoodtuber.exe

# Or build & run from source
cargo run --release
```
@linux
```sh
# Build & run from source (Window Capture)
cargo run --release

# Or launch with obs-vkcapture (zero-copy Vulkan DMA-BUF)
OBS_VKCAPTURE=1 ./dist/HoodTuber-Linux/hoodtuber
```
:::

## Audio & Lip-Sync Modes

Under **Setup → Audio**, HoodTuber offers three main input modes for mouth animation:

1. **No input** — Disables audio capture and lip-sync completely.
2. **OBS** — Reads volume levels and mute state straight from a selected OBS mixer input (e.g., `Mic/Aux`).
   - *Optional combined mode:* Under **Mouth Shapes**, you can also enable a local microphone to detect vowel shapes (**O, E, I, S**). OBS stays in charge of opening/closing and mute.
3. **Microphone** — A single local microphone (system default or specific device) drives both opening/closing (with `-4 dB` hysteresis) and optional vowel mouth shapes — with no duplicate device selector.

> **Privacy:** Audio is analyzed exclusively in memory. Nothing is recorded, stored, or sent over the network.

## Local Data Folder & Shortcuts

:::os
@macos
- **Settings:** `~/Library/Application Support/HoodTuber/settings.json`
- **Models:** `~/Library/Application Support/HoodTuber/models/`
- **OBS Output:** Syphon (`HoodTuber`)
- **Hotkeys:** `Ctrl+Option+1–9` (actions), `Ctrl+Option+Shift+1–7` (expressions)
@windows
- **Settings:** `%APPDATA%\HoodTuber\settings.json`
- **Models:** `%APPDATA%\HoodTuber\models\`
- **OBS Output:** Spout2 (`HoodTuber`)
- **Hotkeys:** `Ctrl+Alt+1–9` (actions), `Ctrl+Alt+Shift+1–7` (expressions)
@linux
- **Settings:** `~/.config/HoodTuber/settings.json`
- **Models:** `~/.config/HoodTuber/models/`
- **OBS Output:** Window Capture (`HoodTuber Output`) or `obs-vkcapture`
- **Autostart:** `~/.config/autostart/hoodtuber.desktop`
:::

## Offline Setup Guides

- [macOS Setup Guide](macos.md) — Apple Silicon, Syphon, and Keychain
- [Windows Setup Guide](windows.md) — DirectX 12, Spout2, Credential Manager, and Hotkeys
- [Linux Setup Guide](linux.md) — Build notes, PipeWire/PulseAudio, and OBS integration
- [Models & Gallery](models.md) — All 6 shipped avatars at a glance
- [Create Your Own Model with AI](create-with-ai.md) — Example prompt and `hoodtuber guide` CLI workflow
- [Comparison & Roadmap](roadmap.md) — How HoodTuber compares to VTube Studio, Live2D, veadotube mini, PNGTuber Plus, and HONK

## Recommended Setup (5 Steps)

1. **Enable OBS WebSocket** (port `4455`, authentication enabled).
2. **Add the Avatar Source** in OBS (macOS: Syphon Client `HoodTuber`; Windows: Spout2 Capture `HoodTuber`; keep the source named `Avatar`).
3. **Configure Audio & Lip-Sync** under **Setup → Audio** (`No input`, `OBS`, optional + mouth shapes, or `Microphone`).
4. **Configure Ambient Lighting** using a separate background scene so the avatar never samples itself.
5. **Verify Typing Activity & Hotkeys** for your platform.
