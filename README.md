# Hoodie Avatar

A self-contained 2D VTuber studio for OBS on macOS, built in Rust. Your avatar lip-syncs to your microphone level straight from the OBS mixer, types behind its laptop, and adopts the live ambient colors of your scene — no camera or face tracking required.

**[Studio](http://127.0.0.1:4173/studio)** · **[Transparent Avatar Overlay for OBS](http://127.0.0.1:4173/avatar)**

<img src="character/v2/idle.png" width="240" alt="Bearded chibi coder in a black hoodie and glasses behind a laptop">

## Quick Start

Double-click **dist/Hoodie Avatar.app** on an Apple Silicon Mac. The app includes the server, Studio, default character and shaders. Only developers rebuilding the app need Rust. The package is ad-hoc signed locally and has no Apple notarization.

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

## Characters and shaders

Go to **Motion → Upload PNG** and choose a transparent, front-facing static PNG (up to 4096 × 4096 and 12 MiB). Use a unique filename. The app preserves the aspect ratio. **Set face points** opens the calibration view. Drag L and R to the eye centers as viewed on screen, M to the mouth line at the height of its corners, and N to the neck pivot. Adjust the widths, smile curve and eyelid color. Click **Save character**. Use **Zero** and the individual sliders to inspect each pose, then **All Auto** to resume.

Switch characters in **Motion → Character model**. Studio and all open overlays follow the selection. OBS keeps the same URL. **Open folder** reveals the library in Finder.

```text
~/Library/Application Support/Hoodie Avatar/
  settings.json
  models/
    Hoodie v2/
      avatar.png
      avatar.frag
      rig.json
```

Copy a whole character folder under a new name to make a variation. Click **↻** to discover folders and reload image or shader edits. Existing flat PNGs in the library are copied into folders on the first scan. Previously saved settings are reused. On a first launch from the project tree, the app imports the old `.local/settings.json` if no Application Support settings exist. The OBS connection, password, selected character, light settings and motion controls are shared across characters. The password stays in Keychain.

### Eye contact while speaking

Under **Motion → Eye contact**, leave **Auto** on to glance toward the viewer during speech. The eyes move first and the head follows. Pauses shorter than about half a second keep the phrase together. **Horizontal gaze**, **Nod** and **Head turn** must also be on Auto for the full coordinated motion. Drag **Eye contact** to 0 for the original gaze or 100 to hold a forward gaze. The Studio simulates speech when no microphone is selected. OBS uses live mixer levels.

### What moves a still picture?

The browser generates motion parameters over time. Each frame, a WebGL fragment shader looks up the original PNG at displaced coordinates. A soft mask blends head motion to zero around the neck. The shader draws eyelids and a mouth interior over the sampled face. It gets six ambient colors from the server and a distance map made from the PNG alpha channel. The artwork on disk stays unchanged.

**Hoodie v2** has a tailored shader. It keeps laptop pixels fixed in front of two moving sleeves, protects glasses from rim light and recolors selected folds. The **portrait** template supplied for new PNGs supports head, breathing, gaze, blink, mouth and rim light. Face effects start disabled until calibration. Specific hand movements, props and overlapping parts require custom shader work. A profile cannot recover hidden artwork or generate a side view.

### Authoring a character

- `avatar.png` is the unposed image. The editor fits it inside a 1254 × 1254 square with centered padding. Coordinates start at the upper left.
- `rig.json` stores the eye centers, mouth anchor and neck pivot in that square. Width values are radii. The `face` flag enables face effects. The `hoodie` flag selects the fallback template if the shader file is missing.
- `avatar.frag` is GLSL ES 3.00. The app supplies the version directive. Start from the generated shader. The inputs include `art`, `rim`, `lights[6]`, `lighting`, `head`, `nod`, `eyes`, `blink`, `mouth`, `hood`, `taps` and the calibration uniforms. Output premultiplied RGBA. If a shader fails to compile, the previous working picture stays visible and Studio shows the error. Fix the file and rescan. Custom shaders are preserved on updates. Unmodified bundled shaders can receive automatic updates. The optional float uniform `contact` ranges from 0 to 1.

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
| `src/models.rs` | Character library, PNG import, calibration and shader templates |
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
