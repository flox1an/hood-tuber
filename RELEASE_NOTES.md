## New

- **Multi-platform builds (macOS, Windows, Linux)**: Native GPU-accelerated releases for Apple Silicon macOS (`.dmg` & `.zip` with Syphon), Windows x86_64 (`.zip` with DirectX/Spout), and Linux x86_64 (`.deb` & `.tar.gz`).
- **New characters — Peach & Ash**:
  - **Peach**: Cross-legged pink-hoodie character with natural idle sway, rigid seated legs, static sneakers, and procedural floor shadow.
  - **Ash**: Quiet, brooding emo hoodie character with extracted transparent floor shadow overlay, heavy-lidded eyes (`Heavy lids` slider), `Sigh` and `Slow nod` actions, two-bone rigid leg/shoe motion (`Legs & shoes` slider), and artifact-free mouth animation.
- **Physics signal graph (`trail` & `pendulum` nodes)**: Real follow-through and swinging physics for hair, jewelry, and accessories with slider-coupled inertia and damping.
- **Layered HD characters (`Mina` & `Starlight Layered`)**: Multi-layer rigging, HD facial plates, toggle actions, and live rig controls.
- **Offline & GitHub Pages documentation**: Platform setup guides for macOS, Windows, and Linux, model gallery, and AI character creation manual (`hoodtuber guide`).

## Improved

- **Editor & Live Control Deck**: Refreshed studio UI, model settings persistence, global hotkeys, and live hot-reload when editing or installing characters.
- **CLI workflow**: Offline `validate`, `render` (including 2×/3× `outputScale`), `bench`, `install --replace`, `select`, `play`, and `snapshot`.

## Good to know

- **macOS**: The app is ad-hoc signed and not notarized, so macOS warns on first launch. Allow it in **System Settings → Privacy & Security → Open Anyway**, or run `xattr -dr com.apple.quarantine /Applications/HoodTuber.app` in Terminal.
- **Windows**: Includes native Spout output for OBS (use the Spout2 OBS plugin). Windows GPU output is newer than macOS Syphon — please report any driver quirks.
- **Linux**: Requires a working Vulkan or OpenGL driver (`mesa-vulkan-drivers` or proprietary driver) and GTK 3 for file dialogs. Capture the transparent window directly in OBS via PipeWire/Window Capture.
