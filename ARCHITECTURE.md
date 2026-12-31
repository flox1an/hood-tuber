# HoodTuber — Architecture

The workspace builds one desktop executable (`hoodtuber`). `src/main.rs` owns startup, the instance lock, the Tokio runtime and shutdown. `src/cli/` runs before desktop initialization: offline commands use a headless GPU, live commands contact the running instance. See [RIGGING.md](RIGGING.md) for the character format.

## Dependencies

Each name below stands for `crates/hoodtuber-<name>`. Arrows point from caller to dependency. Cargo manifests are the source of truth for direct dependencies.

```text
ui ───► runtime ───► obs ─────► platform
            │          └──────► core ───► rig
            ├──────► output ──► engine ─► rig
            └──────► core, engine, platform
```

- **rig** owns the package format, audio analysis, pose resolution, signal graph and uniform layout. It needs neither a GPU nor an application window. Channels resolve in priority order: manual override, action, expression, speech, keyboard, idle.
- **engine** owns the GPU device, shaders, layers and image readback. `AvatarPlayer` is the embedding interface; it also works without the desktop app. The engine exposes the same rig types that the CPU-only crates use. `Scene::trigger_action` routes a button to either the animator or a package signal. `Image::save_png` consumes premultiplied RGBA and writes straight alpha.
- **core** owns `DataDir`, `Library`, validated settings, scene-light sampling and `AppState`. It has no windowing, microphone, GPU or socket dependency. `Library::add` accepts a validator so the CLI can validate staged assets on the GPU without coupling storage to rendering.
- **platform** isolates OS credentials, startup, keyboard activity and platform labels. **output** implements the engine's `AvatarOutput` for Syphon and Spout2. Linux uses window capture. Spout shares Direct3D textures; the Windows engine selects DX12.
- **obs** owns the WebSocket protocol. `Obs` sends requests; the connection loop handles retries, `session` handles one connection, and `mic` translates meter events.
- **runtime** starts input and OBS workers, runs the live renderer and handles hotkeys and local control. `control::Request` is the shared CLI/server wire format. No worker imports a view.
- **ui** owns the eframe window, Live, Setup and Studio. `run(Services)` is its entry point. Views receive a `Context` for the current frame. The window applies navigation requests after drawing.

## Ownership and threading

`AppState` publishes cheap `Arc` snapshots. Changes to persisted values go through `configure`, `set_controls` or `prefer`. Invalid settings are refused as a whole; equal values do not wake observers. The writer coalesces changes and writes atomically. `flush` also waits for a write already in progress. Per-frame levels, lighting and typing go through `Signals`, not the settings writer.

The window and renderer share the device and preview texture. The live thread owns the active GPU scene. A loader watches asset timestamps and compiles replacements off-thread. The old scene stays visible until a complete replacement is ready, including after a failed reload. Assets share textures and pipelines. A failed output retries every two seconds. An invisible preview sleeps unless there is a receiver or a control request.

## Extending the app

- **Setting:** add its default and validation to `core/src/settings.rs`, then its view in `ui/src/setup/`. Keep the v0.1 settings keys; window preferences live in `ui.json`.
- **Rig operator:** update `rig/src/graph.rs` and test the expression there. GPU code changes only when the shader contract changes.
- **Output:** implement `AvatarOutput` and select it in `output::create`.
- **Live command:** update `runtime/src/control.rs` and the CLI dispatcher together. Existing command names and JSON response fields are a scripting interface.
- **Setup tab:** add the view and register the tab in `ui/src/setup/`.

## Checks

`cargo check --workspace --all-targets --locked` includes test targets. `cargo test --workspace --locked` does not require a GPU. For a smaller CPU-only loop, use `cargo test -p hoodtuber-rig -p hoodtuber-core -p hoodtuber-obs --locked`. OBS tests use a local test server.

On a GPU with push constants, `cargo test --workspace --locked -- --include-ignored` adds the GPU integration test in `tests/gpu.rs` and the window tests in `hoodtuber-ui`. Set `UI_DIR` to save pictures of the views.