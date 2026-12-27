# Hoodie Avatar — Architecture Concept (Native Rust, macOS & Windows)

## Vision

Rebuild Hoodie Avatar into a **native, pure-Rust desktop application** that acts as a **live control deck and GPU avatar engine** for streaming — with identical rendering on both preview and OBS output, no browser required, and **macOS + Windows** treated as first-class platforms from day one.

```text
                Hoodie Avatar (Native Rust)
                            │
           ┌────────────────┴────────────────┐
           │                                 │
   Native UI (egui)                  Animation Engine
   ├── Live Mode (Stream Deck)       (per-channel priority stack)
   └── Studio Mode (Rig & Setup)             │
           │                                 ▼
           │                           wgpu / WGSL
           └───────────────────►  Transparent GPU Texture
                                      (1120 × 1120)
                                ┌────────────┴────────────┐
                                ▼                         ▼
                          Live Preview               AvatarOutput
                                                ┌─────────┼─────────┐
                                                ▼         ▼         ▼
                                              macOS    Windows    Linux*
                                              Metal    DX12      Vulkan
                                                │         │         │
                                              Syphon    Spout2   DMA-BUF
                                                │         │         │
                                                ▼         ▼         ▼
                                               OBS       OBS       OBS
```
*\*Linux planned for a later phase.*

**Two independent OBS channels:**
- **OBS WebSocket (Input):** microphone level & mute state, background scene frames for ambient lighting, avatar position tracking.
- **Syphon / Spout2 (Output):** zero-copy transparent GPU texture straight into OBS — no browser source, no greenscreen, no video compression.

---

## Core Design Decisions

| Layer | Technology | Notes |
| --- | --- | --- |
| Language & Runtime | Rust + Tokio | Single self-contained binary |
| Native UI | `eframe` + `egui` | Cross-platform, immediate-mode, ideal for live buttons, sliders, meters, and crop editors |
| GPU Renderer | `wgpu` + WGSL | Metal on macOS, DirectX 12 on Windows; one shader codebase |
| Animation Engine | Pure Rust (`src/engine/animation.rs`) | Per-channel priority stack shared by preview and OBS output |
| macOS Output | Syphon Metal Server | Built into OBS on macOS (supports transparency out of the box) |
| Windows Output | Spout2 | Open-source OBS Spout2 plugin (same GPU required on dual-GPU laptops); transparent Game Capture as fallback |
| OBS Control Input | `tokio-tungstenite` (existing) | WebSocket v5: auth, mic meters, scene items, screenshots, `CreateInput` |
| Platform Services | `src/platform/{macos,windows}.rs` | Keychain / Credential Manager, autostart, keyboard activity, tray menu |

---

## Target Module Layout

```text
src/
├── main.rs                  Entry point, CLI flags, Ctrl+C shutdown
├── state.rs                 Typed single source of truth (Settings, Status, Rig, LiveState)
├── config.rs                Atomic JSON persistence & validation
├── engine/
│   ├── animation.rs         Procedural motion + per-channel priority stack
│   ├── character.rs         Model folders, PNG validation, rig.json presets
│   ├── lighting.rs          OBS transform math & 6-patch linear-light sampler
│   └── renderer.rs          wgpu pipeline, rim-distance texture, 1120×1120 render target
├── shaders/
│   ├── avatar.wgsl          Hoodie avatar shader (ported from GLSL)
│   └── portrait.wgsl        Generic portrait shader (ported from GLSL)
├── output/
│   ├── mod.rs               AvatarOutput trait
│   ├── syphon.rs            macOS Syphon Metal Server
│   ├── spout.rs             Windows Spout2 sender
│   └── http_legacy.rs       Optional HTTP/SSE bridge during migration
├── obs.rs                   OBS WebSocket v5 client
├── platform/
│   ├── mod.rs               Platform trait (secrets, autostart, typing activity, tray)
│   ├── macos.rs             Keychain, LaunchAgent, CGEventSource, NSStatusBar
│   └── windows.rs           Credential Manager, Registry/Startup, GetLastInputInfo, tray
└── ui/
    ├── mod.rs               eframe app shell & Live / Studio mode switcher
    ├── live.rs              Stream-time control deck (expressions, actions, presets, hotkeys)
    ├── studio.rs            Setup guide, OBS, Mic (with threshold marker), Light, Motion, App
    └── crop.rs              Interactive light-sampling crop editor
```

---

## Key Abstractions

### 1. Cross-Platform Texture Output (`AvatarOutput`)

```rust
pub trait AvatarOutput: Send {
    fn start(&mut self) -> anyhow::Result<()>;
    fn publish(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture) -> anyhow::Result<()>;
    fn stop(&mut self);
}
```

### 2. Per-Channel Animation Priority Stack

Every channel (`head`, `nod`, `eyes`, `blink`, `mouth`, `hood`, `arms`, `expression`) resolves independently from highest to lowest priority:

1. **Manual Action** (Trigger / Toggle / Hold / Sequence)
2. **Expression / Emotion** (Happy, Laugh, Wow, Smirk, Tired, Angry…)
3. **Speech Reaction** (OBS mixer lip-sync)
4. **Keyboard Activity** (macOS / Windows idle-time polling)
5. **Idle Animation** (breathing, blinking, subtle gaze)

This allows combining states naturally (e.g., smiling and looking at the camera while typing and speaking).

---

## UI Modes

- **Live Mode** (used while streaming):
  - Large live GPU preview (exact same texture sent to OBS)
  - Expression buttons (Trigger, Toggle, Hold, Preset, Sequence)
  - Action buttons (Look at camera, Typing, Drink coffee, Wave…)
  - Bottom bar: live mic level meter, Auto Light toggle, Pause, Settings switch
  - Future-ready for global hotkeys, MIDI, and Stream Deck
- **Studio Mode** (used for setup & tweaking):
  - 5-step Setup Guide
  - Character manager & rig editor
  - OBS WebSocket connection & source tracking (adapted for Syphon/Spout2 sources as well as legacy Browser Sources)
  - Mic meter with visual open/close (`-4 dB` hysteresis) threshold marker
  - Ambient lighting & interactive crop editor

---

## Phased Migration Plan

Keep the current working web-based app intact while building the native engine step by step:

1. **Phase 1 — Core Foundation:** Typed `serde` state (`state.rs`), `engine/animation.rs` with per-channel priority stack, `AvatarOutput` trait.
2. **Phase 2 — `wgpu` Renderer:** Port `avatar.frag` & `portrait.frag` to WGSL, generate rim-distance texture in Rust, render transparent `1120 × 1120` texture offscreen.
3. **Phase 3 — macOS Syphon Prototype:** Publish the `wgpu` Metal texture via Syphon at 60 FPS and verify transparency inside OBS (`Syphon Client`).
4. **Phase 4 — Native UI (`eframe` + `egui`):** Build Live Mode + Studio Mode + Crop Editor + Model Switcher on top of the shared engine.
5. **Phase 5 — Windows Support:** Implement `platform/windows.rs` and `output/spout.rs` (Spout2 sender), then test on Windows with OBS.

---

## Compatibility During Migration

- Existing `settings.json`, `models/` folders, and macOS Keychain entry (`local.hoodie-avatar.obs`) remain fully compatible.
- `output/http_legacy.rs` keeps `http://127.0.0.1:4173/avatar` working until Syphon (macOS) and Spout2 (Windows) are verified.
