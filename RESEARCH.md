# HoodTuber — Competitive Research & Prioritized Roadmap

HoodTuber focuses on **PNGTubers** and streamers who want a lively, responsive, privacy-first avatar from a PNG (or a small layered folder) — **without requiring a webcam, cloud account, or complex Live2D rigging**.

This document summarizes comparable VTuber and PNGTuber tools, maps what HoodTuber already offers, and records product prioritization decisions.

---

## Comparable Tools

| Tool | Category | Strengths | Trade-offs / Limits |
| --- | --- | --- | --- |
| **veadotube mini** | PNGTuber | Extremely lightweight, fast setup, built-in bounce/jump reaction FX, strong noise suppression (Silero) | Simple idle/talking state swaps, limited expressive range |
| **PNGTuber Plus** | Advanced PNGTuber | Multi-layer sprites, item/prop toggles, rich expression state matrices | Heavier resource usage, largely unmaintained |
| **HONK** | Phonetic PNGTuber | Multi-shape audio-reactive lip sync, mouse tracking, wiggle physics | Paid desktop app, less direct OBS system integration |
| **Discord Reactive (Fugitech)** | Web / Collab PNGTuber | Ideal for guests and group streams driven by Discord voice | Browser source only; no local audio analysis or shaders |
| **VTube Studio** | Live2D VTuber | Gold standard for face tracking, items/props, `uLipSync` vowel detection, hotkeys/Stream Deck, local API | Requires a Live2D rig and typically a webcam/iPhone |
| **Live2D Cubism** | Rigging Suite | Professional mesh deformation, `.exp3.json` expressions (Multiply/Add blending, fade times), `physics3.json` | Steep learning curve, paid Pro license |

---

## What HoodTuber Already Ships

- **Zero-copy / clean OBS output (macOS, Windows & Linux):** Transparent Metal/Syphon texture on macOS, DirectX 12/Spout2 shared texture on Windows, and dedicated transparent Window Capture + `obs-vkcapture` (Vulkan DMA-BUF) on Linux (1120 / 2240 / 3360 px)
- **Flexible audio input modes (`Setup → Audio`):**
  - `No input` — capture disabled
  - `OBS` — mixer volume & mute state from OBS, **plus optional local microphone** solely for vowel mouth shapes
  - `Microphone` — single local `cpal` input driving both lip-sync and optional mouth shapes (no duplicate picker)
- **Vowel mouth-shape detection (O, E, I, S):** Local spectral analysis; no audio is stored or sent
- **Procedural animation & spring physics:** Driven by `character.json` + WGSL shaders (works even from a single PNG)
- **Ambient rim lighting:** Live 6-patch sampling from the OBS background scene
- **Privacy-friendly typing activity:** Polls elapsed idle time only (`CGEventSourceSecondsSinceLastEventType` on macOS, `GetLastInputInfo` on Windows), never keycodes or text
- **Global hotkeys:** Actions (`Ctrl+Option+1–9` / `Ctrl+Alt+1–9`) and expressions (`+Shift+1–7`) on macOS and Windows
- **AI / agent-friendly character pipeline:** `hoodtuber guide`, `validate`, `render`, `snapshot`, `install`, `models`, `new`

---

## Prioritized Roadmap (with Decisions)

### Prioritized (Build)

1. **Noise Suppression & Stronger Noise Gate** — *Priority: Yes*
   - Prevent mechanical keyboards, fans, and room noise from accidentally triggering the mouth (inspired by *veadotube mini*).
2. **Optional Voice Calibration & Audio Refinement** — *Candidate*
   - Short vowel calibration (A, E, I, O, U, S) inspired by *VTube Studio's `uLipSync`* for more accurate mouth shapes across different microphones and voices.
3. **Items / Props Toggles** — *Worth Exploring (AI-assisted)*
   - Toggleable accessories (glasses, headphones, mug, hat) bound to triggers. Assets and placement should rely on **generative AI / agent workflows**, not manual in-app pixel editors.
4. **Stream Deck / Local Control Integration** — *Later*
   - Optional local triggers for Elgato Stream Deck or MIDI hardware.

### Deferred / Evaluation

- **Speech-Start Action Hook (replaces hardcoded Bounce / Jump Presets):** Rather than building fixed bounce/jump presets into the engine, define an optional action hook (e.g., `bounce` / `on_speak`) that character packages can implement. When speech begins, HoodTuber triggers it if present — keeping each character fully customizable (hop, wing flap, ear wiggle, squash & stretch) and keeping the engine simple.
- **Linux Global Hotkeys (Wayland `GlobalShortcuts` Portal):** *Skipped for now* — not a priority.
- **Expression Transitions / Fade:** Smoothly blending between expressions over ~150–300 ms (and Multiply/Add rules as in Live2D). *Decision: Low priority / deferred* — current transitions have not felt jarring in practice.

---

## Deliberately Out of Scope

| Feature | Decision / Rationale |
| --- | --- |
| **Manual PNG-to-Avatar UI Builder** | **No.** Too much clicking and manual setup for end users to get good results. **Use AI / agent-assisted workflows instead** (extending `hoodtuber guide` + CLI). |
| **Camera Face Tracking (Webcam / iPhone)** | **Not a priority (Privacy-First).** HoodTuber's core promise is feeling alive *without* a camera. Could only ever be considered as a strictly optional future module. |
| **Full Live2D Mesh Editor** | Dedicated tools already exist for manual mesh rigging. |
| **Cloud Sync / Accounts / Telemetry** | Everything stays local and works offline. |
| **Built-in Video / Stream Encoder** | Encoding belongs in OBS; HoodTuber outputs a clean transparent texture. |
