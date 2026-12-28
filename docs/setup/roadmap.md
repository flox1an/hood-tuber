# Comparison & Roadmap (PNGTuber vs. VTuber Tools)

HoodTuber targets **PNGTubers** and streamers who want a lively, responsive, privacy-first avatar from a PNG (or a small layered folder) — **without a webcam, cloud account, or complex Live2D rigging**.

This page compares HoodTuber with popular tools and documents our current roadmap decisions. *(See `RESEARCH.md` in the repository root for the full reference copy.)*

## Market Overview

| Tool | Category | Strengths | Trade-offs / Limits |
| --- | --- | --- | --- |
| **veadotube mini** | PNGTuber | Extremely lightweight, fast setup, bounce FX, strong noise suppression (Silero) | Simple idle/talking swaps, limited expressive range |
| **PNGTuber Plus** | Advanced PNGTuber | Multi-layer sprites, item/prop toggles, rich state matrices | Heavier resource usage, largely unmaintained |
| **HONK** | Phonetic PNGTuber | Multi-shape audio-reactive lip sync, mouse tracking, wiggle physics | Paid app, less direct OBS system integration |
| **Discord Reactive (Fugitech)** | Web / Collab PNGTuber | Ideal for guests and group streams via Discord voice | Browser source only; no local audio analysis or shaders |
| **VTube Studio** | Live2D VTuber | Gold standard for face tracking, items/props, `uLipSync` vowels, hotkeys/Stream Deck, API | Requires a Live2D rig and typically a webcam/iPhone |
| **Live2D Cubism** | Rigging Suite | Professional mesh deformation, `.exp3.json` expressions, `physics3.json` | Steep learning curve, paid Pro license |

## What HoodTuber Already Ships

- **Zero-copy / clean OBS output (macOS, Windows & Linux):** Transparent Metal/Syphon on macOS, DirectX 12/Spout2 on Windows, and clean transparent Window Capture + `obs-vkcapture` (Vulkan DMA-BUF) on Linux (1120 / 2240 / 3360 px)
- **Flexible audio modes:** `No input`, `OBS` mixer (with mute support), `Microphone` (local via `cpal`), plus **combined mode** (OBS for volume/mute + optional local mic for vowel mouth shapes)
- **Vowel mouth shapes (O, E, I, S):** Local analysis with no cloud or recording
- **Procedural animation & spring physics:** `character.json` + WGSL, even from a single PNG
- **Ambient rim lighting:** Live sampling from your OBS background scene
- **Privacy-friendly typing activity:** Idle-time polling only (`CGEventSourceSecondsSinceLastEventType` on macOS, `GetLastInputInfo` on Windows), no keylogging
- **Global hotkeys:** Actions and expressions on macOS (`Ctrl+Option`) and Windows (`Ctrl+Alt`)
- **AI / agent-friendly package format:** `guide`, `validate`, `render`, `snapshot`, `install` over local AF_UNIX IPC

## Roadmap & Decisions

### Prioritized (Build)
- **Noise suppression / stronger noise gate** — *Yes.* Prevents keyboard clacks and fan noise from triggering the mouth (inspired by *veadotube mini*).

### Worth Exploring
- **Items / Props toggles (accessories)** — Worth testing, built with **generative AI / agent workflows** instead of manual in-app editors.
- **Short voice calibration (A, E, I, O, U, S)** — Inspired by *VTube Studio's `uLipSync`* for more accurate mouth shapes across voices and mics.
- **Stream Deck / MIDI integration** — Optional local triggers.

### Design Decisions & Deferred Ideas
- **Speech-start action hook instead of hardcoded bounce/jump presets:** Rather than baking fixed bounce/jump presets into the engine, an optional action hook (e.g., `bounce` / `on_speak`) in character packages is far more flexible. If a model implements it, HoodTuber triggers it when speech starts — letting each character hop, wiggle, flap wings, or squash & stretch freely.
- **Linux global hotkeys:** *Skipped for now.*
- **Expression transitions / fade:** *Low priority / deferred* — smooth 150–300 ms blending has not felt noticeably missing in practice.

## Deliberately Out of Scope

| Feature | Decision / Rationale |
| --- | --- |
| **Manual PNG-to-Avatar UI flow** | **No.** Too much clicking for users to get great results. We rely on **AI / agent workflows** (`hoodtuber guide` + CLI) instead. |
| **Camera face tracking (webcam / iPhone)** | **Privacy-first:** Many creators don't want an active camera. HoodTuber stays lively *without* one (could only ever be a strictly optional future module). |
| **Full Live2D mesh editor** | Dedicated tools already exist for manual mesh rigging. |
| **Cloud sync / accounts / telemetry** | Everything stays local and works offline. |
| **Built-in video / stream encoder** | Encoding belongs in OBS; HoodTuber outputs a clean transparent texture. |
