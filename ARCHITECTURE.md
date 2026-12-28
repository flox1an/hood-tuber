# HoodTuber — Architecture

A native Rust desktop application: a control deck and a GPU avatar renderer for streaming on macOS, Windows and Linux. The preview and OBS show the same texture. For the character format and the offline commands see [RIGGING.md](RIGGING.md).

```text
        ui/  ──────── reads snapshots, calls services ────────┐
        cli.rs ── socket ── services/control                  │
                                                              ▼
   services/obs     services/voice     services/typing    state.rs
   (WebSocket)      (microphone)       (keyboard)         Settings · Status
        │                │                  │             Controls · Preferences
        └────────────────┴── Signals ───────┘             Signals
                              │                               │
                              ▼                               │
                    services/render  ◄────────────────────────┘
                    (own thread, 30 or 60 FPS)
                              │
                     engine/ (animation → graph → renderer)
                              │
                    ┌─────────┴─────────┐
                 preview           output/ (AvatarOutput)
                                   Syphon · Spout2 · window capture
```

## Modules

| Path | Responsibility |
| --- | --- |
| `main.rs`, `cli.rs` | Start, shutdown, command line |
| `data.rs` | Every file name in the data folder, atomic writes |
| `settings.rs` | Typed `Settings` with limits; repairs a damaged `settings.json` value by value |
| `state.rs` | `AppState`: everything more than one part of the program needs, and saving it |
| `library.rs` | Characters on disk: seeding, scanning, importing, resetting |
| `lighting.rs` | Scene light from a picture of the background |
| `engine/` | Character format, animation, signal graph and GPU rendering. Knows neither services nor window |
| `output/` | `AvatarOutput`, implemented by Syphon and Spout2 |
| `platform/` | Password store, start at login, keyboard activity, names of things per system |
| `services/obs/` | `mod.rs` decides when to connect, `session.rs` is one connection, `mic.rs` the level |
| `services/render/` | `live.rs` frame loop, `loader.rs` loads in the background, `watch.rs` notices changed files |
| `services/` (others) | `voice`, `typing`, `lipsync`, `hotkeys`, `control` (socket), `characters` (slow library work) |
| `ui/` | One file per view; `setup/` has one per tab, `studio/` one per pane |

## Rules

**Dependencies point one way:** `ui` → `services` → `state` → `engine`, `platform`. A service never imports from `ui`, and `engine` never from `services`.

**State has one owner.** `AppState` holds `Observable` values. `update` changes one and wakes readers only if something is different; `get` returns an `Arc` snapshot, so nobody holds a lock while working. Changes go through `configure`, which refuses invalid settings. Saving happens on a writer thread shortly after the last change, and at once with `flush`. Values that change many times a second (levels, light) are in `Signals` and wake nobody.

**Views are functions of a `Context`.** The window takes one snapshot per frame and passes it to every view. A view keeps only what is not a setting yet, such as half-typed text. To open another view it calls `cx.go(…)`; the window handles that after the frame. Building blocks in `ui/widgets.rs` take values and return changes, and know nothing about the program.

**Nothing slow runs on the window or render thread.** Loading, importing and scanning have threads of their own. A new character replaces the old one only when all of it has loaded; until then, and after an error, the old one stays on screen.

**Work is done once.** Within a character, layers share textures and pipelines (`Assets` in `renderer.rs`). The manifest is parsed again only after `character.json` changed. A failing output is retried every two seconds instead of every frame. Without a visible window or a receiver nothing is rendered.

**Interfaces only where there are several implementations.** That is `AvatarOutput`. Everything else is a plain type.

## Animation priority

Every channel is resolved separately, highest first: value held by hand, action, expression, speech, keyboard, idle motion.

## Compatibility

- `settings.json` keeps the names of v0.1.0. That version refuses to start on a key it does not know, so window preferences are in `ui.json`.
- The JSON printed by the command line is an interface for scripts and agents: add fields, do not rename them.
- Windows needs the DX12 backend because Spout2 shares Direct3D textures (`engine/gpu.rs`).

## Extending

- **Setting:** field and default in `settings.rs`, a limit in `check()`, a row in `ui/setup/`.
- **Output:** implement `AvatarOutput`, return it from `output::create()`.
- **Service:** a module in `services/`, started in `Services::start`; results go to `Status` or `Signals`.
- **Setup tab:** a file in `ui/setup/`, a `Tab`.

## Tests

`cargo test` needs no GPU. `cargo test -- --include-ignored` adds rendering and the live window. `ui/view_test.rs` operates the real window without a screen; `UI_DIR=<folder>` saves pictures of every view. `services/obs/server_test.rs` runs the connection against a stand-in for OBS.
