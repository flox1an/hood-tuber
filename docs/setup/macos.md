# macOS Setup Guide

**Status:** Actively supported (Apple Silicon, Metal + Syphon).

## Requirements

- Apple Silicon Mac (M1 or newer)
- **OBS Studio** for macOS (current release with built-in WebSocket v5 and Syphon Client)
- Optional for building from source: [Rust](https://rustup.rs/) toolchain

## 1. Launch or Build HoodTuber

### Launch the prebuilt package

:::os
@macos
```sh
open dist/HoodTuber.app
# Or run the standalone binary directly:
./dist/hoodtuber
```
@windows
```powershell
.\dist\HoodTuber-Windows\hoodtuber.exe
```
@linux
```sh
./dist/hoodtuber
```
:::

> **macOS note:** The local bundle is ad-hoc signed and not Apple notarized. On first launch, allow it via *Right-click → Open* or *System Settings → Privacy & Security*.

### Build & package from source

:::os
@macos
```sh
cargo run --release
# Create HoodTuber.app and dist/HoodTuber-macOS.zip:
./scripts/package.sh
```
@windows
```powershell
cargo run --release
# Create dist\HoodTuber-Windows and dist\HoodTuber-Windows.zip:
.\scripts\package.ps1
```
@linux
```sh
cargo run --release
```
:::

## 2. Enable OBS WebSocket

1. In OBS, open **Tools → WebSocket Server Settings**.
2. Enable **WebSocket Server** and **Authentication** (default port: `4455`).
3. Click **Show Connect Info** and copy the password.
4. In HoodTuber under **Setup → OBS**, enter port `4455` and the password, then click **Connect to OBS**.

Your password is stored securely in the **macOS Keychain** under service `local.hoodtuber.obs`.

## 3. Add the Avatar Source in OBS (Syphon)

You can create the source automatically using **Create Avatar Source in OBS** (under **Setup → OBS**), or manually:

1. In OBS, click **Sources → + → Syphon Client**.
2. Choose **HoodTuber** as the source.
3. Enable **Allow Transparency** (`allow_transparency`).
4. Keep the source name set to `Avatar` for automatic position tracking.

### Resolution

HoodTuber renders at **1120 × 1120** px by default. Under **Setup → App → Syphon resolution**, you can switch live to **2240 × 2240** or **3360 × 3360**. Check the source size in OBS after switching.

## 4. Configure Audio & Lip-Sync

![HoodTuber Setup → Audio with sensitivity meter and mouth shapes](../assets/screenshots/app-studio-audio.png)

Open **Setup → Audio** and choose an **Input Source**:

### Option A: `OBS` (recommended for OBS setups)

1. Select your active OBS mixer input (e.g., `Mic/Aux`).
2. Watch the live meter and tune **Opening threshold (dB)** (a good starting value is `-45 dB`; closing happens automatically `4 dB` lower).
3. *Optional for vowel mouth shapes (O, E, I, S):* Under **MOUTH SHAPES**, enable **Shape the mouth from speech** and pick a local microphone. OBS stays in charge of volume and mute while the local microphone refines mouth shapes.

### Option B: `Microphone` (without OBS audio)

1. Select your local microphone directly at the top (or *System default microphone*).
2. Tune **Opening threshold (dB)**.
3. Optionally enable **Shape the mouth from speech** under **MOUTH SHAPES** — it automatically reuses the same microphone.

### Option C: `No input`

Disables all audio capture and lip-sync completely.

### macOS Microphone Permission

On first access to a local microphone, macOS asks for permission:
- Launched from the `.app`: **System Settings → Privacy & Security → Microphone → HoodTuber**.
- Launched from a terminal: the permission belongs to your terminal application.

## 5. Set Up Ambient Lighting

1. Place your background/desktop inside a **separate OBS scene** (without the avatar) so the avatar never samples itself.
2. Select that source under **Setup → Light**.
3. Use **Inspect & Adjust Light Crop** to verify the 6 sampling patches and toggle automatic position tracking.

## 6. Local Storage & Privacy

- Settings: `~/Library/Application Support/HoodTuber/settings.json`
- Characters/models: `~/Library/Application Support/HoodTuber/models/`
- OBS password: macOS Keychain (`local.hoodtuber.obs`)
- Typing activity: polls only elapsed time since the last keypress (`CGEventSourceSecondsSinceLastEventType`), never keycodes, text, or window names.
- Network: HoodTuber opens no port and only connects to `127.0.0.1`.

## Global Hotkeys

- `Ctrl+Option+1–9` — Trigger actions for the current model
- `Ctrl+Option+Shift+1–7` — Switch expressions

## Troubleshooting

- **No signal from local microphone:** Check macOS microphone permissions; if you see *No signal* after 3 seconds, restart the app or terminal.
- **OBS won't connect:** Confirm port `4455`, WebSocket enabled, and current password (click *Forget password* if needed).
- **Syphon source is black:** Ensure **Allow transparency** is enabled on the Syphon Client source and that the HoodTuber window or a Syphon client is active.
- **Mouth chatters in silence:** Raise **Opening threshold (dB)** slightly (e.g., from `-45 dB` to `-40 dB`).
