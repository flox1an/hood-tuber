# Create Your Own Model with AI

HoodTuber intentionally skips a complex manual PNG-rigging UI. Instead, every character is a plain data folder described by a built-in guide (`RIGGING.md`) that an **AI coding agent** can read and follow end to end.

## What You Need

- A PNG image of your character (ideally transparent background, front-facing)
- An AI agent that can run terminal commands on your machine
- HoodTuber installed (or built from source)

## Example Prompt (Copy & Paste)

Select your OS, give your agent your image, and paste this prompt:

:::os
@macos
```text
Run `/Applications/HoodTuber.app/Contents/MacOS/hoodtuber guide` and follow it to turn the attached image into a HoodTuber character.

When you're done:
1. Validate the package with `hoodtuber validate`.
2. Render preview poses with `hoodtuber render` so we can check the result visually.
3. Install it into my library with `hoodtuber install DIR --replace` and take a snapshot while the app is running.
```
@windows
```text
Run `.\dist\HoodTuber-Windows\hoodtuber.exe guide` and follow it to turn the attached image into a HoodTuber character.

When you're done:
1. Validate the package with `hoodtuber.exe validate`.
2. Render preview poses with `hoodtuber.exe render` so we can check the result visually.
3. Install it into my library with `hoodtuber.exe install DIR --replace` and take a snapshot while the app is running.
```
@linux
```text
Run `./dist/hoodtuber guide` and follow it to turn the attached image into a HoodTuber character.

When you're done:
1. Validate the package with `hoodtuber validate`.
2. Render preview poses with `hoodtuber render` so we can check the result visually.
3. Install it into my library with `hoodtuber install DIR --replace` and take a snapshot while the app is running.
```
:::

> **Path note:** Adjust the binary path if you installed HoodTuber in a different location or run it from `target/release/`.

## Built-in CLI Commands

The built-in guide and helper commands let an agent inspect, build, verify, and preview characters without opening any network port:

:::os
@macos
```sh
./dist/hoodtuber guide [FILE]          # Print the rigging guide or helper scripts
./dist/hoodtuber models                # List installed characters
./dist/hoodtuber new image.png "Name"  # Import a PNG as a starter character
./dist/hoodtuber validate MODEL_DIR    # Check character.json, layers, and assets
./dist/hoodtuber render MODEL_DIR examples/poses.json /tmp/preview
./dist/hoodtuber install MODEL_DIR --replace
```
@windows
```powershell
.\dist\HoodTuber-Windows\hoodtuber.exe guide [FILE]
.\dist\HoodTuber-Windows\hoodtuber.exe models
.\dist\HoodTuber-Windows\hoodtuber.exe new image.png "Name"
.\dist\HoodTuber-Windows\hoodtuber.exe validate MODEL_DIR
.\dist\HoodTuber-Windows\hoodtuber.exe render MODEL_DIR examples\poses.json $env:TEMP\preview
.\dist\HoodTuber-Windows\hoodtuber.exe install MODEL_DIR --replace
```
@linux
```sh
./dist/hoodtuber guide [FILE]          # Print the rigging guide or helper scripts
./dist/hoodtuber models                # List installed characters
./dist/hoodtuber new image.png "Name"  # Import a PNG as a starter character
./dist/hoodtuber validate MODEL_DIR    # Check character.json, layers, and assets
./dist/hoodtuber render MODEL_DIR examples/poses.json /tmp/preview
./dist/hoodtuber install MODEL_DIR --replace
```
:::

### Live Commands (while HoodTuber is running)

These commands talk to the running app over a local Unix domain socket (`control.sock`) inside your data folder — supported on macOS, Windows 10/11, and Linux:

:::os
@macos
```sh
./dist/hoodtuber status
./dist/hoodtuber select panda
./dist/hoodtuber play Laugh
./dist/hoodtuber snapshot /tmp/avatar.png
```
@windows
```powershell
.\dist\HoodTuber-Windows\hoodtuber.exe status
.\dist\HoodTuber-Windows\hoodtuber.exe select panda
.\dist\HoodTuber-Windows\hoodtuber.exe play Laugh
.\dist\HoodTuber-Windows\hoodtuber.exe snapshot $env:TEMP\avatar.png
```
@linux
```sh
./dist/hoodtuber status
./dist/hoodtuber select panda
./dist/hoodtuber play Laugh
./dist/hoodtuber snapshot /tmp/avatar.png
```
:::

## Tips for Good Results

- **Start simple:** A single transparent PNG already works as a lively portrait (blinking, breathing, lip-sync, optional vowel mouth shapes).
- **Go layered when you want physics:** Separate hair, sleeves, or accessories allow spring physics and head turning (see **Starlight Layered** and **Mina** in [Models & Gallery](models.md)).
- **Iterate visually:** Ask your agent to compare rendered poses or snapshots before installing the final version.
