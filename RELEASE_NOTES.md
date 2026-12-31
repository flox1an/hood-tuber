HoodTuber’s first release of 2027 adds two portraits, **Iris** and **Vega Blue**, and new reactions for **Peach** and **Ash**.

## Characters

- **Iris** is a watercolor portrait with fine, transparent hair edges and a soft fade at the hem. She can wink, nod, shake her head, blush, show heart eyes, listen, think, sleep and look at the camera.
- **Vega Blue** has a pearl that orbits while she listens, a constellation that appears while she thinks and a moon that glows while she sleeps.
- **Peach and Ash** now have Listening, Thinking and Sleeping actions. Watch for Peach’s heart-shaped pupils and jumping sheep.

## For creators and developers

- Try the new portraits with `examples/showcase-iris.json` and `examples/showcase-vega-blue.json`. For example, run `hoodtuber render character/iris examples/showcase-iris.json frames` from the source checkout.
- Embed a character in a Rust app with `hoodtuber-engine` and `AvatarPlayer`, or use `hoodtuber-rig` for animation, signal graphs and audio analysis without a GPU.
- Existing character packages and settings need no conversion. The CLI and live snapshots now use the same transparent PNG export.

## Good to know

- **macOS**: The app is ad-hoc signed and not notarized, so macOS warns on first launch. Allow it in **System Settings → Privacy & Security → Open Anyway**, or run `xattr -dr com.apple.quarantine /Applications/HoodTuber.app` in Terminal.
- **Windows**: Includes native Spout output for OBS (use the Spout2 OBS plugin). Windows GPU output is newer than macOS Syphon — please report any driver quirks.
- **Linux**: Requires a working Vulkan or OpenGL driver (`mesa-vulkan-drivers` or proprietary driver) and GTK 3 for file dialogs. Capture the transparent window directly in OBS via PipeWire/Window Capture.
