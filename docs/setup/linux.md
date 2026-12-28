# Linux Setup Guide

**Status:** Actively supported (Vulkan + **Window Capture** & **obs-vkcapture**, FreeDesktop Secret Service, `.desktop` autostart).

## Requirements

- Modern Linux distribution (e.g., Ubuntu 24.04+, Fedora, Arch Linux)
- GPU with **Vulkan** support (`mesa-vulkan-drivers` or proprietary NVIDIA driver)
- **OBS Studio** (with built-in WebSocket v5)
- Audio stack: **PipeWire** (recommended) or **PulseAudio** / **ALSA**
- Optional for password storage: `libsecret-tools` (`secret-tool`)
- Optional for zero-copy Vulkan capture: **`obs-vkcapture`** (`obs-gamecapture`)
- For building from source: [Rust](https://rustup.rs/), `pkg-config`, ALSA, Vulkan, GTK3 (for file dialogs)

### Install Build Dependencies

:::os
@linux
```sh
# Debian / Ubuntu
sudo apt update
sudo apt install -y build-essential pkg-config libasound2-dev libvulkan-dev libxkbcommon-dev libwayland-dev libgtk-3-dev libsecret-tools

# Fedora
sudo dnf install -y gcc pkgconfig alsa-lib-devel vulkan-loader-devel libxkbcommon-devel wayland-devel gtk3-devel libsecret

# Arch Linux
sudo pacman -S base-devel pkgconf alsa-lib vulkan-icd-loader libxkbcommon wayland gtk3 libsecret
```
@macos
```sh
# Install Xcode Command Line Tools and Rust
xcode-select --install
```
@windows
```powershell
# Install Visual Studio Build Tools (C++ workload) and Rust MSVC toolchain
winget install Rustlang.Rustup
```
:::

## 1. Build, Package, or Run HoodTuber

:::os
@linux
```sh
# Build and run from source
cargo run --release

# Or build dist/HoodTuber-Linux and dist/HoodTuber-Linux.tar.gz
./scripts/package-linux.sh

# Launch with Window Capture (stock OBS):
./dist/HoodTuber-Linux/hoodtuber

# Or launch with obs-vkcapture (zero-copy Vulkan DMA-BUF):
OBS_VKCAPTURE=1 ./dist/HoodTuber-Linux/hoodtuber
```
@macos
```sh
cargo run --release
./scripts/package.sh
open dist/HoodTuber.app
```
@windows
```powershell
cargo run --release
.\scripts\package.ps1
.\dist\HoodTuber-Windows\hoodtuber.exe
```
:::

## 2. Enable OBS WebSocket

1. In OBS, open **Tools → WebSocket Server Settings**.
2. Enable **WebSocket Server** and **Authentication** (default port: `4455`).
3. Copy the password from **Show Connect Info**.
4. In HoodTuber under **Setup → OBS**, enter port `4455` and the password, then click **Connect to OBS**.

Your password is stored via the FreeDesktop Secret Service (`secret-tool`, backed by GNOME Keyring or KDE KWallet).

## 3. Add the Avatar Source in OBS (Window Capture or obs-vkcapture)

Under **Setup → OBS**, HoodTuber supports **both** Linux capture methods:

1. Toggle **Clean capture output window** ON to open the transparent **`HoodTuber Output`** window containing only the avatar (no UI controls or sidebar).
2. Pick your **Capture method**:

### Option A: `Window Capture` (works with stock OBS — no plugin required)

- **Wayland:** Click **Create Avatar Source in OBS** (creates `pipewire-window-capture-source`) and choose the **`HoodTuber Output`** window in the PipeWire picker.
- **X11:** Click **Create Avatar Source in OBS** (creates `xcomposite_input` targeting **`HoodTuber Output`**).

### Option B: `obs-vkcapture` (zero-copy Vulkan DMA-BUF)

1. Install **`obs-vkcapture`** for your distro / OBS Flatpak.
2. Launch HoodTuber with `OBS_VKCAPTURE=1 hoodtuber` (or `obs-gamecapture hoodtuber`).
3. In HoodTuber under **Setup → OBS**, select **obs-vkcapture** (the UI confirms when `OBS_VKCAPTURE=1` is detected) and click **Create Avatar Source in OBS** — this creates a `vkcapture` source with `allow_transparency: true`.

Keep the OBS source named `Avatar` so automatic position tracking for Ambient Lighting works.

## 4. Audio & Lip-Sync (PipeWire / PulseAudio / ALSA)

![HoodTuber Setup → Audio with sensitivity meter and mouth shapes](../assets/screenshots/app-studio-audio.png)

Under **Setup → Audio**, the same three modes are available:

- **`OBS` (recommended):** An OBS mixer input (e.g., `Mic/Aux`) provides volume levels and mute state. Optionally enable a local microphone under **MOUTH SHAPES** for vowel shapes (**O, E, I, S**).
- **`Microphone`:** A local input device via `cpal` (ALSA / PipeWire-ALSA) drives lip-sync and optional mouth shapes — no duplicate picker.
- **`No input`:** Disables audio capture completely.

### PipeWire Tip

If multiple inputs show up under **Microphone**, use `pavucontrol` or `pw-top` to confirm which device is your actual microphone. Ensure `pipewire-alsa` is installed so `cpal` lists PipeWire inputs cleanly.

## 5. Ambient Lighting

1. Place background sources in a separate OBS scene (without the avatar).
2. Select that scene under **Setup → Light**.
3. Verify the 6 sampling patches using **Inspect & Adjust Light Crop**.

## 6. Local Storage & Autostart

- Settings: `~/.config/HoodTuber/settings.json` (or `$XDG_CONFIG_HOME/HoodTuber/settings.json`)
- Characters/models: `~/.config/HoodTuber/models/`
- OBS password: FreeDesktop Secret Service (`secret-tool`)
- Launch at login: `~/.config/autostart/hoodtuber.desktop`, toggled in **Setup → App**
- Local CLI IPC: Unix socket `~/.config/HoodTuber/control.sock`

## Troubleshooting

- **Transparent background shows black in OBS:** Place another source (or color source) underneath `Avatar` in OBS — OBS's empty canvas itself is black. For `obs-vkcapture`, confirm **Allow Transparency** is enabled on the `vkcapture` source.
- **`cpal` finds no microphone / `Unsupported microphone format`:** Check that `pipewire-alsa` or `pulseaudio-alsa` is installed and the device supports 32-bit float (`F32`).
- **OBS password not remembered:** Install `libsecret-tools` / `libsecret` so `secret-tool` is available; otherwise the password is kept for the current session only.
- **Vulkan fails to initialize:** Verify your GPU drivers with `vulkaninfo --summary`.
