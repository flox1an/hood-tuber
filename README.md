# Hoodie Avatar

A self-contained 2D VTuber studio for OBS on macOS, built in Rust. Your avatar lip-syncs to your microphone level straight from the OBS mixer, types behind its laptop, and adopts the live ambient colors of your scene — no camera or face tracking required.

**[Studio](http://127.0.0.1:4173/studio)** · **[Transparent Avatar Overlay for OBS](http://127.0.0.1:4173/avatar)**

<img src="character/v2/idle.png" width="240" alt="Bearded chibi coder in a black hoodie and glasses behind a laptop">

## Quick Start

### Run from the terminal

```sh
cargo run --release
```

Or run the packaged binary directly:

```sh
./dist/hoodie-avatar
```

Launching the app starts the local server, puts the glasses icon in your macOS menu bar, and opens the **Studio** in your default browser. If it is already running, launching it again simply opens the Studio tab.

### CLI options

```text
hoodie-avatar [OPTIONS]

OPTIONS:
  -p, --port <PORT>   Local HTTP port (default: 4173, or HOODIE_PORT)
      --no-open       Do not open the Studio in a browser on startup
      --headless      Run without the macOS menu bar icon (for terminal use)
  -V, --version       Print version information
  -h, --help          Print this help message
```

### Build the macOS `.app` bundle

```sh
./scripts/package.sh
```

This builds a release binary, generates the app icon from `character/v2/idle.png`, ad-hoc signs `dist/Hoodie Avatar.app`, copies `dist/hoodie-avatar`, and archives `dist/Hoodie-Avatar-macOS.zip`.

## Guided Setup (5 Steps)

The Studio opens with a guided 5-step setup flow on first launch (and you can re-run it anytime via **Setup Guide**):

1. **OBS Connection** — Enable **Tools → WebSocket Server Settings** in OBS (port `4455`, authentication on). Copy the password from **Show Connect Info** and connect. After connecting once, it is stored securely in your macOS Keychain.
2. **Add Avatar Source** — In OBS, add **Sources → + → Browser** named `Avatar`, uncheck **Local file**, paste `http://127.0.0.1:4173/avatar`, and set the size to **1120 × 1120** (60 FPS optional). Place it above your background layer.
3. **Microphone Lip-Sync** — Pick the same OBS mixer input whose meter moves when you speak (e.g. `Mic/Aux`). Watch the live dB meter and tune the opening threshold (start at `-45 dB`; a 4 dB lower closing threshold prevents mouth chatter).
4. **Ambient Lighting** — Pick the background source or scene behind the avatar. Put your backgrounds in a separate scene so the avatar never samples itself. Use **Inspect & Adjust Light Crop** to verify the 6 sampling patches and toggle automatic OBS position tracking.
5. **Typing Motion & Finish** — Choose between simulated typing, real macOS keyboard activity, or off, then jump into the full Studio.

The legacy URL `http://127.0.0.1:4173/OBS.html` continues to work for existing OBS setups.

## How It Works

```text
OBS mixer  ── audio levels & mute state ──┐
OBS scene  ── frames & transform bounds ──┼─► hoodie-avatar (Rust) ──► /avatar (OBS)
macOS      ── optional typing activity ───┘          ↕
                                                  /studio (browser)
```

- **OBS WebSocket client** runs entirely inside the Rust binary and automatically reconnects every 4 seconds if OBS is not running yet.
- **Browser Source (`/avatar`)** renders with WebGL 2 and transparent background, receiving settings, mouth openness, typing impulses, and ambient lighting colors over Server-Sent Events (SSE).
- **Studio (`/studio`)** is a clean 5-tab control panel (`OBS`, `Mic`, `Light`, `Motion`, `App`) with live status indicators underneath the preview.
- **macOS menu bar** provides quick toggles for pausing animation, microphone lip-sync, OBS light sending, keyboard activity, launching at login, and copying the Avatar URL.

## Privacy & Local Storage

- **Settings**: `~/Library/Application Support/Hoodie Avatar/settings.json` (auto-saved atomically).
- **OBS password**: macOS Keychain under service `local.hoodie-avatar.obs`.
- **Keyboard activity**: polls only `CGEventSourceSecondsSinceLastEventType` (elapsed time since the last keypress). No characters, keycodes, or window names are read or logged.
- **Ambient lighting**: small PNG thumbnails are decoded in memory only. No screenshots or audio recordings are saved.
- **Network**: binds strictly to `127.0.0.1` with Host and Origin checks on mutating requests.

## Project Structure

| Path | Purpose |
| --- | --- |
| `src/main.rs` | Entry point, CLI argument parsing, Tokio runtime, startup banner |
| `src/config.rs` | Settings schema, validation, and atomic JSON persistence |
| `src/server.rs` | Axum HTTP server, embedded web assets, SSE event bus, API routes |
| `src/obs.rs` | OBS WebSocket v5 client, mic metering, scene tracking, frame sampling |
| `src/lighting.rs` | OBS transform math and 6-patch linear-light color extraction |
| `src/mac.rs` | macOS Keychain, LaunchAgent autostart, keyboard activity, menu bar UI |
| `web/index.html` | Studio & Overlay HTML (embedded at compile time) |
| `web/style.css` | Dark studio stylesheet and crop editor layout |
| `web/studio.js` | Guided setup flow, Studio tabs, SSE client, crop editor |
| `web/renderer.js` | WebGL 2 renderer and procedural animation loop |
| `web/shaders/` | Vertex and fragment shaders for face, gaze, mouth, hood, and rim light |
| `character/v2/idle.png` | Transparent master artwork (embedded at compile time) |
| `scripts/package.sh` | Builds and ad-hoc signs `Hoodie Avatar.app` |

## Testing

```sh
cargo test
```
