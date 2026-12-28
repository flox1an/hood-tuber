The first release with downloads: v0.1.0 was tagged, but its Windows and macOS packages were never built. This one contains everything planned for it.

## New

- **Live, Setup and Studio**: The window has three views. **Live** is for streaming, **Setup** holds the settings, and **Studio** shows how a character is built.
- **Multi-platform builds (macOS, Windows, Linux)**: Native GPU-accelerated releases for Apple Silicon macOS (`.dmg` & `.zip` with Syphon), Windows x86_64 (`.zip` with DirectX/Spout), and Linux x86_64 (`.deb` & `.tar.gz`).
- **New characters — Peach & Ash**:
  - **Peach**: Cross-legged pink-hoodie character with natural idle sway, rigid seated legs, static sneakers, and procedural floor shadow.
  - **Ash**: Quiet, brooding emo hoodie character with extracted transparent floor shadow overlay, heavy-lidded eyes (`Heavy lids` slider), `Sigh` and `Slow nod` actions, two-bone rigid leg/shoe motion (`Legs & shoes` slider), and artifact-free mouth animation.
- **Physics signal graph (`trail` & `pendulum` nodes)**: Real follow-through and swinging physics for hair, jewelry, and accessories with slider-coupled inertia and damping.
- **Layered HD characters (`Mina` & `Starlight Layered`)**: Multi-layer rigging, HD facial plates, toggle actions, and live rig controls.
- **Offline & GitHub Pages documentation**: Platform setup guides for macOS, Windows, and Linux, model gallery, and AI character creation manual (`hoodtuber guide`).

## Improved

- **Faster rendering**: Mina and Starlight Layered render about 40 % faster (time per frame on an Apple M4 at 1120 px: 0.82 → 0.46 ms and 0.80 → 0.50 ms); other layered characters gain less. Each layer gets a shader with only the code it uses. Colors can differ from before by at most 2 of 255.
- **Lighter window**: The preview redraws about 30 times a second as intended, instead of more than 50.
- **Smoother operation**: Characters load in the background, and the current one stays on screen until the new one is ready. Invalid values in the settings file are reset one by one.
- **Editor & Live Control Deck**: Refreshed studio UI, model settings persistence, global hotkeys, and live hot-reload when editing or installing characters.
- **CLI workflow**: Offline `validate`, `render` (including 2×/3× `outputScale`), `bench`, `install --replace`, `select`, `play`, and `snapshot`.

## Fixed

- The Windows version compiles again, including Spout output.

## Good to know

- **macOS**: The app is ad-hoc signed and not notarized, so macOS warns on first launch. Allow it in **System Settings → Privacy & Security → Open Anyway**, or run `xattr -dr com.apple.quarantine /Applications/HoodTuber.app` in Terminal.
- **Windows**: Includes native Spout output for OBS (use the Spout2 OBS plugin). Windows GPU output is newer than macOS Syphon — please report any driver quirks.
- **Linux**: Requires a working Vulkan or OpenGL driver (`mesa-vulkan-drivers` or proprietary driver) and GTK 3 for file dialogs. Capture the transparent window directly in OBS via PipeWire/Window Capture.
