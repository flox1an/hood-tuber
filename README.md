# HoodTuber

A self-contained 2D VTuber studio for OBS on macOS, built in Rust. Your avatar lip-syncs to your microphone level straight from the OBS mixer, types behind its laptop, and adopts the live ambient colors of your scene — no camera or face tracking required.

Characters are plain data folders. The repository ships **Hoodie v2**, **Panda**, **Starlight**, **Starlight Layered**, **Red Duck** and **Mina**; pick one by its picture in the **Live** panel. All use the same transparent Syphon output.

<img src="character/hoodie/avatar.png" width="240" alt="Bearded chibi coder in a black hoodie and glasses behind a laptop">

<img src="character/starlight/avatar.png" width="240" alt="Starlight with silver twin tails and star earrings">

<img src="character/panda/avatar.png" width="240" alt="Seated panda with both feet visible">

## Quick Start

Double-click **dist/HoodTuber.app** on an Apple Silicon Mac. The app includes the Studio and the characters from `character/`. Only developers rebuilding the app need Rust. The package is ad-hoc signed locally and has no Apple notarization.

### Run from the terminal

```sh
cargo run --release
```

Or run the packaged binary directly:

```sh
./dist/hoodtuber
```

Launching the app opens the native control window. Use **Live** for quick actions and **Setup** for settings; **Studio** shows how a character is built.

### CLI options

```text
hoodtuber
hoodtuber validate MODEL_DIR
hoodtuber render MODEL_DIR JOB.json OUTPUT_DIR
hoodtuber bench MODEL_DIR

  -V, --version       Print version information
  -h, --help          Print the help message
```

### Let an agent build a character

Give your agent a picture and this instruction:

> Run `/Applications/HoodTuber.app/Contents/MacOS/hoodtuber guide` and follow it to turn this image into a character.

Adjust the path to where the app is. The guide (this repository's `RIGGING.md`, built into the program) explains everything, and these commands let the agent work and check its result:

```text
hoodtuber guide [FILE]          the guide and its helper scripts
hoodtuber models                characters in the library
hoodtuber new PNG NAME          add a picture as a simple character
hoodtuber install DIR [--replace]
hoodtuber status | select ID | play NAME | snapshot FILE.png   (app running)
```

The last four talk to the running app over a Unix socket in the data folder that only your user can open. HoodTuber opens no network port.

### Build the macOS `.app` bundle

```sh
./scripts/package.sh
```

This builds a release binary, generates the app icon from `assets/icon.png`, ad-hoc signs `dist/HoodTuber.app`, copies `dist/hoodtuber`, and archives `dist/HoodTuber-macOS.zip`.

## Guided Setup (5 Steps)

A guided 5-step setup opens on first launch (run it again anytime via **Setup → App → Open Guide**):

1. **OBS Connection** — Enable **Tools → WebSocket Server Settings** in OBS (port `4455`, authentication on). Copy the password from **Show Connect Info** and connect. After connecting once, it is stored securely in your macOS Keychain.
2. **Add Avatar Source** — In OBS, add **Sources → + → Syphon Client**, select **HoodTuber** and allow transparency. Keep the source named `Avatar` for tracking. The default is 1120 × 1120. Under **Setup → App → Syphon resolution**, choose 2240 or 3360 pixels per side for closer shots. The change applies live to the preview, Syphon texture and snapshots. Check the source size in OBS after switching. The two higher settings render four and nine times as many pixels respectively. The OBS canvas and encoder settings stay unchanged.

3. **Microphone Lip-Sync** — Pick the same OBS mixer input whose meter moves when you speak (e.g. `Mic/Aux`). Watch the live dB meter and tune the opening threshold (start at `-45 dB`; a 4 dB lower closing threshold prevents mouth chatter).
4. **Ambient Lighting** — Pick the background source or scene behind the avatar. Put your backgrounds in a separate scene so the avatar never samples itself. Use **Open Crop Editor…** to verify the 6 sampling patches and toggle automatic OBS position tracking.
5. **Done** — See what is set up, then open Live. Typing motion (simulated, following your keyboard, or off) is in **Setup → Model**.

## Characters and animation

### Where characters come from

The program knows no character by name. Each folder with a `character.json` is one character, and the folder name is its id.

- Shipped characters live in `character/`. Packaging copies them into `HoodTuber.app/Contents/Resources/characters`; the standalone binary looks for `characters/` beside it, and `HOODTUBER_CHARACTERS` overrides both.
- At startup they are copied into your library, `~/Library/Application Support/HoodTuber/models/`. A character you edited is never overwritten, one you deleted stays deleted, and untouched ones receive updates.
- **Reload** also picks up newer shipped characters. To discard your own changes, use **Studio → Advanced → Reset to original** (the previous version is kept in `replaced/`).
- To add your own, put a folder (or just a PNG) into the library, or a folder into `character/` to ship it.
- `name`, `description` and `icon` (a square PNG) in `character.json` fill the card in the picker.

OBS needs the Syphon source pointed at **HoodTuber**.

Select a character in **Live**. Switching updates the preview and Syphon output together. The selection persists.

- **Hoodie v2** keeps its existing laptop, typing and ambient light shader.
- **Starlight** uses the original PNG framing. Her head turns around the neck. Two damped followers animate each ponytail from root to tip. Earrings and sleeves respond to movement, and the torso and clothing follow the breathing cycle. Keyboard activity drives sleeve gestures. The PNG is a single layer, so overlapping strands cannot move completely independently.
- **Panda** keeps both feet planted. The forepaws drift slowly with breathing, independent of keyboard activity and typing simulations. **Live → Dance** is a switch: the seated panda rocks and bounces, moves its head, pumps its paws and smiles until you untick it. **Wink** closes one eye. **Nod yes**, **Look at camera**, microphone speech and **Laugh** drive the head, eyes and muzzle. In **Setup → Model**, the Paws slider controls the left paw below zero and the right paw above zero.
- **Lighting** pauses OBS background sampling for Starlight and Panda. Switching back restores the configured source. The microphone and motion controls remain shared.

### Rig view and offline previews

**Studio** is a read-only view of the selected character: layers, pivots, masks, motion bindings, face landmarks, springs and actions. Characters are edited in their files (see `RIGGING.md`), in `~/Library/Application Support/HoodTuber/models/` or in `character/`. Changes to the active folder reload automatically. A rejected shader leaves the previous scene running. New PNG imports start with the portrait template.

See [RIGGING.md](RIGGING.md) for the package format and reproducible agent workflow.

```sh
./dist/hoodtuber validate character/panda
./dist/hoodtuber render character/panda examples/panda.json /tmp/panda-preview
```

### Panda motion controls

**Model settings** has sliders for **Ear bounce** (0–2) and **Paw lift** (0–1.5). Both default to 1. The gesture and dynamics live in `character/panda/character.json`. Eye patches, paw contours and mouth geometry live in `character/panda/avatar.wgsl`.

### Starlight motion controls

**Model settings** has sliders for **Hair bounce** and **Bodice bounce** (0–2, default 1). Zero removes the added spring response while the base pose still follows the head and breathing cycle.

The shared animation engine generates a normalized mouth opening from OBS audio levels or the Live expression. Starlight blends in a second, wider mouth between 0.65 and 0.96. Use **Live → Laugh** to test without audio. This is a volume response, with no automatic laugh detection.

The shared engine evaluates the spring definitions in `character/starlight/character.json`. The local WGSL file maps them to the drawing. Edit the installed files to change the running character. Project files are templates for fresh installs.

### Checking the renderer

Run `cargo test --release -- --include-ignored` on a Metal-capable Mac to include the offscreen GPU test. It checks transparency, switches from Hoodie through Starlight and Panda and back, and compares frames with different light values. The test does not publish to Syphon.

## Privacy & Local Storage

- **Settings**: `~/Library/Application Support/HoodTuber/settings.json` (auto-saved atomically).
- **OBS password**: macOS Keychain under service `local.hoodtuber.obs`.
- **Keyboard activity**: polls only `CGEventSourceSecondsSinceLastEventType` (elapsed time since the last keypress). No characters, keycodes, or window names are read or logged.
- **Ambient lighting**: small PNG thumbnails are decoded in memory only. No screenshots or audio recordings are saved.
- **Network**: HoodTuber opens no port. It only connects to the OBS WebSocket server on `127.0.0.1`.

## Project Structure

| Path | Purpose |
| --- | --- |
| `src/main.rs`, `src/cli/` | Desktop startup, shutdown, CLI and offline rendering |
| `crates/hoodtuber-rig/` | Character format, animation, audio analysis, springs and signal graph; no GPU |
| `crates/hoodtuber-engine/` | GPU renderer, shaders, image I/O and embeddable `AvatarPlayer` |
| `crates/hoodtuber-core/` | Settings, shared state, character library and scene lighting |
| `crates/hoodtuber-platform/` | OS credentials, autostart and keyboard activity |
| `crates/hoodtuber-output/` | Native texture sharing via Syphon or Spout2 |
| `crates/hoodtuber-obs/` | OBS WebSocket connection, microphone levels and scene tracking |
| `crates/hoodtuber-runtime/` | Live rendering, microphone capture, hotkeys and local control socket |
| `crates/hoodtuber-ui/` | Live, Setup and Studio |
| `character/<id>/` | One character: artwork, `character.json`, shader, `icon.png` |
| `assets/icon.png` | App icon |
| `scripts/package.sh` | Builds and ad-hoc signs `HoodTuber.app` |

See [ARCHITECTURE.md](ARCHITECTURE.md) for how these fit together.

## Testing

```sh
cargo test --workspace --locked
```

## Hotkeys and mouth shapes

Global hotkeys work while other apps are focused: Ctrl+Option+1–9 runs the current model's actions, Ctrl+Option+Shift+1–7 sets the expression.

Mouth shapes (off by default, **Setup → Audio**) analyse the microphone inside the app to tell rounded from spread vowels. OBS still opens the mouth and handles mute. macOS asks for microphone access; started from a terminal, the permission belongs to the terminal app. Audio is neither stored nor sent.

